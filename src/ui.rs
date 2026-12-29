//! 界面共享类型、辅助函数与通用快捷键文本/焦点辅助；各界面区域拆分在 `ui/` 子模块中。
//!
//! 界面拆分结构：
//! - `ui/menus.rs`：顶栏、标签栏、文件/编辑/视图菜单与底部状态栏
//! - `ui/search_filter.rs`：浮动搜索条与条件过滤窗口
//! - `ui/outline.rs`：左侧大纲面板、专注条与独占大纲编辑
//! - `ui/panels.rs`：右侧属性/样式面板与底部备注面板
//! - `ui/dialogs.rs`：导出设置、打印预览与链接/箭头/克隆窗口
//! - `ui/settings.rs`：属性管理器、命令面板、首选项与图标选择小窗
//! - `ui/windows.rs`：其余窗口调度（帮助、关于、确认、备注等）

use crate::app::{
    classify_link, node_time_label, ArrowEditorState, ExportKind, FreemindApp, ImportKind,
    LinkOpenKind, LinkTarget, TextImportKind,
};
use crate::commands::{self, CommandId};
use crate::filter::FilterCompareOp;
use crate::i18n::{tr, Language, UiLocale};
use crate::icons;
use crate::layout::LayoutMode;
use crate::model::{
    node_title_plain, ArrowDirection, ArrowLink, AttributeDuplicatePolicy, ChildSort,
    FilterColorField, FilterCondition, FilterLogic, FilterTimeField, FilterTimeOp, Node, NodeFont,
    NodeId, SearchRange, SearchScope,
};
use crate::templates::TemplateKind;
use crate::theme::{self, MapTheme, ThemeMode};
use eframe::egui::{self, Align2, Color32, Context, Key, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::path::Path;
use std::sync::Arc;

// 界面子模块（按界面区域拆分的 impl FreemindApp；子模块通过 use super::* 复用共享类型与辅助函数）。
mod dialogs;
mod menus;
mod outline;
mod overlays;
mod panels;
mod search_filter;
mod settings;
mod windows;

/// 大纲面板的一行（T69 大纲虚拟化）：按文档顺序预展开的可见节点。
///
/// 折叠节点自身出现但后代不展开，与旧递归绘制的可见集合一致；只保存渲染所需字段，
/// 标签文本缓存于此，避免每帧重复查找节点与克隆。
pub(crate) struct OutlineRow {
    pub(crate) id: NodeId,
    pub(crate) depth: u32,
    pub(crate) has_children: bool,
    pub(crate) folded: bool,
    pub(crate) label: String,
}

/// 大纲行缓存（T69）：仅当 `map_rev`、视图投影（T46/T47 专注根/仅路径）或根节点变化时
/// 重建展开结果；每帧由 `ScrollArea::show_rows` 只创建视口内的行控件，节点总数很大时
/// 帧耗时与可见行数相关。投影身份显式入键，避免专注/仅路径切换后复用旧可见行。
pub(crate) struct OutlineCache {
    pub(crate) map_rev: u64,
    /// 构建本缓存时的视图投影身份（专注临时根/仅路径目标；全图时为 None）
    pub(crate) focus_root: Option<NodeId>,
    pub(crate) path_only: Option<NodeId>,
    pub(crate) root_id: NodeId,
    pub(crate) rows: Arc<Vec<OutlineRow>>,
    /// 估算的最大行宽（含缩进/按钮/标签），用于给虚拟滚动一个稳定的横向内容宽度。
    pub(crate) max_row_width: f32,
}

// 测试计数：本帧实际渲染的大纲行数（验证虚拟滚动只创建可见行；仅测试构建存在）。
// 使用线程局部计数：测试默认并行运行，避免其它线程渲染大纲时干扰当前测试的取值。
#[cfg(test)]
thread_local! {
    static OUTLINE_RENDERED_ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 取出并清零上一次 `outline_panel` 实际渲染的大纲行数（仅测试构建存在）。
#[cfg(test)]
pub(crate) fn take_outline_rendered_rows() -> usize {
    OUTLINE_RENDERED_ROWS.with(|c| c.replace(0))
}

// 测试计数：本帧独占大纲编辑列表（T48/T49）实际渲染的行数（仅测试构建存在）。
#[cfg(test)]
thread_local! {
    static OUTLINE_EDITOR_RENDERED_ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 取出并清零上一次 `outline_editor_ui` 实际渲染的大纲编辑行数（仅测试构建存在）。
#[cfg(test)]
pub(crate) fn take_outline_editor_rendered_rows() -> usize {
    OUTLINE_EDITOR_RENDERED_ROWS.with(|c| c.replace(0))
}

/// T73：带占位符的界面文本（资源缺失时回退中文原文并填充参数）。
fn tr_fmt(lang: UiLocale, zh: &'static str, args: &[&str]) -> String {
    let mut out = tr(lang, zh).to_string();
    for arg in args {
        if let Some(pos) = out.find("{}") {
            out.replace_range(pos..pos + 2, arg);
        }
    }
    out
}

/// 导出设置窗口里的分支名称摘要：折叠空白并限长。
fn export_short_title(text: &str, max_chars: usize) -> String {
    let mut collapsed = String::new();
    let mut last_space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !last_space && !collapsed.is_empty() {
                collapsed.push(' ');
            }
            last_space = true;
        } else {
            collapsed.push(c);
            last_space = false;
        }
    }
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return crate::i18n::trc("（空节点）").to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars).collect();
    if trimmed.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// 属性编辑器面板动作（T40）。
enum AttrPanelAction {
    /// 设置/更新属性（按重名策略）
    Set {
        key: String,
        value: String,
        policy: AttributeDuplicatePolicy,
    },
    /// 修改指定属性行
    Update {
        index: usize,
        key: String,
        value: String,
    },
    /// 调整属性行顺序
    Move { index: usize, delta: isize },
    /// 删除指定属性行
    Remove { index: usize },
    /// 删除某键的全部同名属性行
    RemoveKey { key: String },
    /// 批量赋值到当前选区
    Batch {
        key: String,
        value: String,
        policy: AttributeDuplicatePolicy,
    },
}

/// 条件过滤窗口动作（T23；在窗口绘制结束后执行，避免借用冲突）。
enum FilterPanelAction {
    Apply,
    Clear,
    SelectMatches,
    SavePreset(String),
    LoadPreset(String),
    DeletePreset(String),
    LoadMmfilter,
    SaveMmfilter,
}

/// V-01：条件字段编辑区（顶层条件与 NOT 包裹的简单条件共用；Group 只读摘要）。
fn filter_condition_editor_ui(
    ui: &mut Ui,
    condition: &mut FilterCondition,
    index: usize,
    depth: usize,
) {
    match condition {
        FilterCondition::Icon { icon } => {
            let selected = if icon.trim() == "*" {
                crate::i18n::trc("任意图标").to_string()
            } else if icon.trim().is_empty() {
                crate::i18n::trc("选择图标…").to_string()
            } else {
                icon.clone()
            };
            egui::ComboBox::from_id_salt(("filter_icon", index, depth))
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    ui.selectable_value(icon, "*".to_string(), crate::i18n::trc("任意图标"));
                    for def in icons::CATALOG {
                        ui.selectable_value(
                            icon,
                            def.code.to_string(),
                            format!("{} ({})", def.label, def.code),
                        );
                    }
                });
        }
        FilterCondition::IconNotContained { icon } => {
            let selected = if icon.trim() == "*" {
                crate::i18n::trc("任意图标（无图标）").to_string()
            } else if icon.trim().is_empty() {
                crate::i18n::trc("选择图标…").to_string()
            } else {
                icon.clone()
            };
            egui::ComboBox::from_id_salt(("filter_icon_not", index, depth))
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        icon,
                        "*".to_string(),
                        crate::i18n::trc("任意图标（无图标）"),
                    );
                    for def in icons::CATALOG {
                        ui.selectable_value(
                            icon,
                            def.code.to_string(),
                            format!("{} ({})", def.label, def.code),
                        );
                    }
                });
        }
        FilterCondition::Color { field, hex } => {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("filter_color_field", index, depth))
                    .selected_text(field.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            field,
                            FilterColorField::Text,
                            crate::i18n::trc("文字色"),
                        );
                        ui.selectable_value(
                            field,
                            FilterColorField::Background,
                            crate::i18n::trc("背景色"),
                        );
                        ui.selectable_value(
                            field,
                            FilterColorField::Any,
                            crate::i18n::trc("文字或背景色"),
                        );
                    });
                ui.add(
                    egui::TextEdit::singleline(hex)
                        .desired_width(120.0)
                        .hint_text(crate::i18n::trc("#ff0000 或颜色名")),
                );
            });
        }
        FilterCondition::Time { field, op, days } => {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("filter_time_field", index, depth))
                    .selected_text(field.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            field,
                            FilterTimeField::Modified,
                            crate::i18n::trc("修改时间"),
                        );
                        ui.selectable_value(
                            field,
                            FilterTimeField::Created,
                            crate::i18n::trc("创建时间"),
                        );
                    });
                egui::ComboBox::from_id_salt(("filter_time_op", index, depth))
                    .selected_text(op.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            op,
                            FilterTimeOp::WithinDays,
                            crate::i18n::trc("最近 N 天内"),
                        );
                        ui.selectable_value(
                            op,
                            FilterTimeOp::OlderThanDays,
                            crate::i18n::trc("早于 N 天前"),
                        );
                    });
                ui.add(
                    egui::DragValue::new(days)
                        .range(0..=36500)
                        .suffix(crate::i18n::trc(" 天")),
                );
            });
        }
        FilterCondition::Attribute { key, value } => {
            ui.horizontal(|ui| {
                ui.label(crate::i18n::trc("键"));
                ui.add(
                    egui::TextEdit::singleline(key)
                        .desired_width(90.0)
                        .hint_text(crate::i18n::trc("属性名")),
                );
                ui.label(crate::i18n::trc("值"));
                let mut text = value.clone().unwrap_or_default();
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut text)
                        .desired_width(100.0)
                        .hint_text(crate::i18n::trc("留空=仅要求存在")),
                );
                if resp.changed() {
                    *value = if text.is_empty() { None } else { Some(text) };
                }
            });
        }
        FilterCondition::Text {
            op,
            value,
            ignore_case,
        } => {
            ui.horizontal_wrapped(|ui| {
                ui.label(crate::i18n::trc("操作"));
                egui::ComboBox::from_id_salt(("filter_text_op", index, depth))
                    .selected_text(op.label())
                    .show_ui(ui, |ui| {
                        for candidate in FilterCompareOp::TEXT_ALL {
                            ui.selectable_value(op, candidate, candidate.label());
                        }
                    });
                ui.label(crate::i18n::trc("值"));
                ui.add(
                    egui::TextEdit::singleline(value)
                        .desired_width(140.0)
                        .hint_text(crate::i18n::trc("文字内容（“包含”为空时不匹配）")),
                );
                ui.checkbox(ignore_case, crate::i18n::trc("忽略大小写"));
            });
        }
        FilterCondition::AttributeNotExists { key } => {
            ui.horizontal(|ui| {
                ui.label(crate::i18n::trc("键"));
                ui.add(
                    egui::TextEdit::singleline(key)
                        .desired_width(120.0)
                        .hint_text(crate::i18n::trc("属性名")),
                );
            });
        }
        FilterCondition::AttributeCompare {
            key,
            op,
            value,
            ignore_case,
        } => {
            ui.horizontal_wrapped(|ui| {
                ui.label(crate::i18n::trc("键"));
                ui.add(
                    egui::TextEdit::singleline(key)
                        .desired_width(80.0)
                        .hint_text(crate::i18n::trc("属性名")),
                );
                egui::ComboBox::from_id_salt(("filter_attr_op", index, depth))
                    .selected_text(op.label())
                    .show_ui(ui, |ui| {
                        for candidate in FilterCompareOp::ATTRIBUTE_ALL {
                            ui.selectable_value(op, candidate, candidate.label());
                        }
                    });
                ui.label(crate::i18n::trc("值"));
                ui.add(
                    egui::TextEdit::singleline(value)
                        .desired_width(100.0)
                        .hint_text(crate::i18n::trc("比较值（数值按数值比较）")),
                );
                ui.checkbox(ignore_case, crate::i18n::trc("忽略大小写"));
            });
        }
        FilterCondition::Selected => {
            ui.label(crate::i18n::trc(
                "仅匹配当前选区/选中节点（应用过滤时记录当前选区；空选区不匹配）",
            ));
        }
        FilterCondition::Not(inner) => {
            ui.label(crate::i18n::trc("NOT：对子条件取反"));
            match inner.as_mut() {
                FilterCondition::Group { logic, conditions } => {
                    filter_group_summary_ui(ui, *logic, conditions, depth + 1);
                }
                other => filter_condition_editor_ui(ui, other, index, depth + 1),
            }
        }
        FilterCondition::Group { logic, conditions } => {
            filter_group_summary_ui(ui, *logic, conditions, depth + 1);
        }
    }
}

/// V-01：嵌套组合条件摘要（来自 .mmfilter 或条件取反；当前只读，可删除或整体 NOT）。
fn filter_group_summary_ui(
    ui: &mut Ui,
    logic: FilterLogic,
    conditions: &[FilterCondition],
    depth: usize,
) {
    ui.label(crate::ui_fmt!(
        "组合条件（{} · {} 项，只读；可删除或 NOT 整个组合）",
        logic.label(),
        conditions.len()
    ));
    for (index, condition) in conditions.iter().enumerate() {
        ui.label(format!(
            "{}{}. {}",
            "  ".repeat(depth),
            index + 1,
            condition.summary()
        ));
    }
}

/// 样式面板字体预设（T32）。`None` 表示跟随系统默认字体。
const FONT_PRESETS: &[(&str, Option<&str>)] = &[
    ("默认（系统字体）", None),
    ("SansSerif", Some("SansSerif")),
    ("Serif", Some("Serif")),
    ("Monospaced", Some("Monospaced")),
    ("Microsoft YaHei", Some("Microsoft YaHei")),
    ("SimSun", Some("SimSun")),
    ("SimHei", Some("SimHei")),
    ("KaiTi", Some("KaiTi")),
    ("DengXian", Some("DengXian")),
    ("Arial", Some("Arial")),
    ("Times New Roman", Some("Times New Roman")),
    ("Courier New", Some("Courier New")),
];

/// 颜色输入框本帧的提交结果。
enum ColorSubmit {
    /// 合法提交：`Some(#rrggbb)` 表示应用颜色，`None` 表示清空/恢复默认。
    Apply(Option<String>),
    /// 输入无法解析（已置错误标记，不改节点）。
    Invalid,
}

/// 样式面板收集的外观修改闭包（同一帧合并为一次 `update_node_look`；多选时对每个选中节点应用）。
type NodeLookChange = Box<dyn Fn(&mut Node)>;

/// HEX/RGB 取色输入框（T32）：支持 `#RGB`、`#RRGGBB`、`rgb(r,g,b)`、`rgba(...)`、
/// `r,g,b` 与 `r g b`。仅在回车或点击“应用”时提交，非法输入不修改节点。
fn color_input_row(
    ui: &mut Ui,
    buf: &mut String,
    err: &mut bool,
    placeholder: &str,
) -> Option<ColorSubmit> {
    let mut submitted = false;
    ui.horizontal(|ui| {
        let resp = ui.add(
            egui::TextEdit::singleline(buf)
                .hint_text(placeholder)
                .desired_width(92.0)
                .text_color(if *err {
                    Color32::from_rgb(0xDC, 0x26, 0x26)
                } else {
                    ui.visuals().text_color()
                }),
        );
        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            submitted = true;
        }
        if ui
            .small_button(crate::i18n::trc("应用"))
            .on_hover_text(crate::i18n::trc(crate::i18n::trc(
                "支持 #RRGGBB、#RGB、rgb(r,g,b)、r,g,b；留空恢复默认",
            )))
            .clicked()
        {
            submitted = true;
        }
    });
    if !submitted {
        return None;
    }
    let text = buf.trim();
    if text.is_empty() {
        *err = false;
        buf.clear();
        return Some(ColorSubmit::Apply(None));
    }
    match theme::normalize_color_input(text) {
        Some(hex) => {
            *err = false;
            *buf = hex.clone();
            Some(ColorSubmit::Apply(Some(hex)))
        }
        None => {
            *err = true;
            Some(ColorSubmit::Invalid)
        }
    }
}

/// 清理所有字段都为空的 `<font/>`，避免保存无意义的空元素。
fn normalize_font(n: &mut Node) {
    if let Some(f) = &n.font {
        if f.name.is_none() && f.size.is_none() && !f.bold && !f.italic {
            n.font = None;
        }
    }
}

/// 清理所有字段都为空的 `<edge/>`，避免保存无意义的空元素。
fn normalize_edge(n: &mut Node) {
    if let Some(e) = &n.edge {
        if e.color.is_none() && e.style.is_none() && e.width.is_none() && e.dash.is_none() {
            n.edge = None;
        }
    }
}

/// 链接管理窗口动作（T38；窗口绘制后统一应用，避免借用冲突）。
enum LinkWindowAction {
    Add(String),
    Remove(usize),
    Promote(usize),
    Open(String),
    LinkTo(NodeId),
    CopyLocal,
    CopyCross,
    Close,
}

/// 链接解析结果的简短类型标签（链接管理窗口显示用）。
fn link_kind_label(target: LinkTarget) -> &'static str {
    match target {
        LinkTarget::LocalNode { .. } => crate::i18n::trc("图内节点"),
        LinkTarget::CrossMapNode { .. } => crate::i18n::trc("跨图节点"),
        LinkTarget::MapFile { .. } => crate::i18n::trc("导图文件"),
        LinkTarget::Url(_) => crate::i18n::trc("外部网址"),
        LinkTarget::LocalPath { .. } => crate::i18n::trc("本地资源（需确认）"),
        LinkTarget::RelativeWithoutBase { .. } => crate::i18n::trc("相对路径（文档未保存）"),
        LinkTarget::Unsafe { .. } => crate::i18n::trc("已阻止的链接"),
        LinkTarget::Invalid { .. } => crate::i18n::trc("无效链接"),
    }
}

impl FreemindApp {
    // -----------------------------------------------------------------------
    // T61：菜单/帮助/命令面板共用的快捷键文本辅助
    // -----------------------------------------------------------------------

    /// 命令当前主快捷键文本（平台感知：macOS 显示 Cmd/Option）。
    fn primary_key_text(&self, id: CommandId) -> String {
        self.prefs.primary_shortcut_text(id)
    }

    /// 命令全部生效快捷键文本（多个别名用 ` / ` 连接）。
    fn all_keys_text(&self, id: CommandId) -> String {
        self.prefs.shortcut_text(id)
    }

    /// 菜单标签后缀（主快捷键，如 ` (Ctrl+S)`）；无绑定时为空串。
    fn key_hint(&self, id: CommandId) -> String {
        let text = self.primary_key_text(id);
        if text.is_empty() {
            String::new()
        } else {
            format!(" ({text})")
        }
    }

    /// 全部快捷键的菜单标签后缀（含别名，如 ` (Tab / Insert)`）。
    fn all_keys_hint(&self, id: CommandId) -> String {
        let text = self.all_keys_text(id);
        if text.is_empty() {
            String::new()
        } else {
            format!(" ({text})")
        }
    }

    /// 释放当前文本输入焦点（关闭首选项/命令面板后避免继续拦截画布快捷键）。
    fn release_text_focus(ctx: &Context) {
        if let Some(focused) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(focused));
        }
    }
}

/// 取富文本编辑框的字符选区范围；没有光标信息时落在文本末尾。
fn char_range_bounds(html: &str, range: Option<egui::text::CCursorRange>) -> (usize, usize) {
    match range {
        Some(r) => {
            let a = r.primary.index;
            let b = r.secondary.index;
            (a.min(b), a.max(b))
        }
        None => {
            let n = html.chars().count();
            (n, n)
        }
    }
}

/// 把富文本编辑框的字符选区设置为 `[start, end)`。
fn set_text_cursor(ctx: &Context, id: egui::Id, start: usize, end: usize) {
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(start),
            egui::text::CCursor::new(end),
        )));
    state.store(ctx, id);
}

/// 富文本工具栏动作（T27/T28）：选中文字后包裹样式、插入列表或链接等。
enum RichToolbarAction {
    Wrap(String, String),
    List(bool),
    Link(String),
    Image,
    Plain,
}

/// 绘制富文本工具栏；返回本帧待应用的第一个动作。
///
/// `title_editor` 为 true 时额外提供“插入图片”和“转为纯文本”，
/// 备注常驻面板只提供局部字体/颜色/样式/链接/列表。
fn rich_toolbar(
    ui: &mut Ui,
    link_url: &mut String,
    title_editor: bool,
    enabled: bool,
) -> Option<RichToolbarAction> {
    let mut action = None;
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(crate::i18n::trc("粗体"))
                .on_hover_text(crate::i18n::trc("包裹 <b>"))
                .clicked()
            {
                action = Some(RichToolbarAction::Wrap("<b>".into(), "</b>".into()));
            }
            if ui
                .button(crate::i18n::trc("斜体"))
                .on_hover_text(crate::i18n::trc("包裹 <i>"))
                .clicked()
            {
                action = Some(RichToolbarAction::Wrap("<i>".into(), "</i>".into()));
            }
            if ui
                .button(crate::i18n::trc("下划线"))
                .on_hover_text(crate::i18n::trc("包裹 <u>"))
                .clicked()
            {
                action = Some(RichToolbarAction::Wrap("<u>".into(), "</u>".into()));
            }
            if ui
                .button(crate::i18n::trc("删除线"))
                .on_hover_text(crate::i18n::trc("包裹 <s>"))
                .clicked()
            {
                action = Some(RichToolbarAction::Wrap("<s>".into(), "</s>".into()));
            }
            for (name, hex, rgb) in [
                (crate::i18n::trc("红"), "#e53935", (0xe5u8, 0x39u8, 0x35u8)),
                (crate::i18n::trc("蓝"), "#2563eb", (0x25, 0x63, 0xeb)),
                (crate::i18n::trc("绿"), "#16a34a", (0x16, 0xa3, 0x4a)),
                (crate::i18n::trc("橙"), "#ea580c", (0xea, 0x58, 0x0c)),
                (crate::i18n::trc("紫"), "#7c3aed", (0x7c, 0x3a, 0xed)),
            ] {
                let btn = egui::Button::new(
                    egui::RichText::new(name).color(Color32::from_rgb(rgb.0, rgb.1, rgb.2)),
                );
                if ui
                    .add(btn)
                    .on_hover_text(crate::i18n::trc("局部文字颜色"))
                    .clicked()
                {
                    action = Some(RichToolbarAction::Wrap(
                        format!("<font color=\"{hex}\">"),
                        "</font>".to_string(),
                    ));
                }
            }
            ui.separator();
            // T27：局部字体（写入 FreeMind 兼容的 <font face>）
            for (name, face) in [
                (crate::i18n::trc("等宽"), "Consolas"),
                (crate::i18n::trc("宋体"), "SimSun"),
                (crate::i18n::trc("楷体"), "KaiTi"),
                (crate::i18n::trc("雅黑"), "Microsoft YaHei"),
            ] {
                if ui
                    .button(name)
                    .on_hover_text(crate::ui_fmt!("局部字体：{face}"))
                    .clicked()
                {
                    action = Some(RichToolbarAction::Wrap(
                        format!("<font face=\"{face}\">"),
                        "</font>".to_string(),
                    ));
                }
            }
            ui.separator();
            ui.label(crate::i18n::trc("链接："));
            ui.add(
                egui::TextEdit::singleline(link_url)
                    .desired_width(130.0)
                    .hint_text("https://…"),
            );
            if ui
                .button(crate::i18n::trc("插入链接"))
                .on_hover_text(crate::i18n::trc(crate::i18n::trc(
                    "用 <a href> 包裹选中的文字；未选中时插入“链接文字”",
                )))
                .clicked()
            {
                let url = link_url.trim();
                if url.is_empty() {
                    action = Some(RichToolbarAction::Wrap(String::new(), String::new()));
                } else {
                    action = Some(RichToolbarAction::Link(url.to_string()));
                }
            }
            if ui
                .button(crate::i18n::trc("• 列表"))
                .on_hover_text(crate::i18n::trc("按行转为 <ul><li>"))
                .clicked()
            {
                action = Some(RichToolbarAction::List(false));
            }
            if ui
                .button(crate::i18n::trc("1. 有序列表"))
                .on_hover_text(crate::i18n::trc("按行转为 <ol><li>"))
                .clicked()
            {
                action = Some(RichToolbarAction::List(true));
            }
            if title_editor {
                ui.separator();
                if ui.button(crate::i18n::trc("插入图片…")).clicked() {
                    action = Some(RichToolbarAction::Image);
                }
                if ui.button(crate::i18n::trc("转为纯文本")).clicked() {
                    action = Some(RichToolbarAction::Plain);
                }
            }
        });
    });
    action
}

/// 将工具栏动作应用到编辑中的标记文本，并把光标移到选区内容处。
fn apply_rich_toolbar_action(
    ctx: &Context,
    html: &mut String,
    text_edit_id: egui::Id,
    action: RichToolbarAction,
) -> String {
    let range =
        egui::text_edit::TextEditState::load(ctx, text_edit_id).and_then(|s| s.cursor.char_range());
    let (start, end) = char_range_bounds(html, range);
    match action {
        RichToolbarAction::Wrap(open, close) => {
            if open.is_empty() {
                return crate::i18n::trc("请先填写链接地址").to_string();
            }
            let (new_html, ns, ne) = crate::rich::insert_markup(html, start, end, &open, &close);
            *html = new_html;
            set_text_cursor(ctx, text_edit_id, ns, ne);
            crate::i18n::trc("已套用格式").to_string()
        }
        RichToolbarAction::List(ordered) => {
            let (new_html, _, pos) = crate::rich::insert_list(html, start, end, ordered);
            *html = new_html;
            set_text_cursor(ctx, text_edit_id, pos, pos);
            if ordered {
                crate::i18n::trc("已套用有序列表").to_string()
            } else {
                crate::i18n::trc("已套用列表").to_string()
            }
        }
        RichToolbarAction::Link(url) => {
            let (new_html, ns, ne) = crate::rich::insert_link(html, start, end, &url);
            *html = new_html;
            set_text_cursor(ctx, text_edit_id, ns, ne);
            crate::i18n::trc("已插入链接").to_string()
        }
        RichToolbarAction::Plain => {
            let plain = crate::rich::html_to_plain(html);
            *html = crate::rich::markup_from_plain(&plain);
            let end = html.chars().count();
            set_text_cursor(ctx, text_edit_id, end, end);
            crate::i18n::trc("已转为纯文本（保存后生效）").to_string()
        }
        RichToolbarAction::Image => String::new(),
    }
}

/// 前序展开大纲可见行：折叠节点自身保留、后代不展开；T23 过滤隐藏节点不显示（与旧递归一致）。
fn collect_outline_rows(node: &Node, depth: u32, rows: &mut Vec<OutlineRow>) {
    let label = if node.text.trim().is_empty() {
        crate::i18n::trc("（空节点）").to_string()
    } else {
        node.text.lines().next().unwrap_or("").to_string()
    };
    // T23：只有存在未被过滤隐藏的子节点时才显示展开箭头（与旧递归 has_visible_children 一致）。
    let has_visible_children = node.children.iter().any(|c| !c.filter_hidden);
    rows.push(OutlineRow {
        id: node.id,
        depth,
        has_children: has_visible_children,
        folded: node.is_folded_for_view(),
        label,
    });
    if !node.is_folded_for_view() {
        for c in &node.children {
            // T23：条件过滤隐藏的子树不显示在大纲中。
            if c.filter_hidden {
                continue;
            }
            collect_outline_rows(c, depth.saturating_add(1), rows);
        }
    }
}

/// 图标网格里的单个图标单元：高亮已选（按别名归一化判断），点击返回 true。
fn icon_cell_ui(ui: &mut Ui, def: &icons::IconDef, selected: &[String], cell: f32) -> bool {
    let active = selected.iter().any(|s| icons::same_icon(s, def.code));
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
    let bg = if active {
        theme::with_alpha(theme::SELECTION, 45)
    } else if resp.hovered() {
        ui.visuals().widgets.hovered.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect.shrink(1.0), 4.0, bg);
    if active {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            4.0,
            Stroke::new(1.2_f32, theme::SELECTION),
            StrokeKind::Inside,
        );
    }
    icons::paint(ui.painter(), rect.center(), cell * 0.72, def.code);
    resp.on_hover_text(format!("{}（{}）", def.label, def.code))
        .clicked()
}

/// 估算单行标签横向宽度（宽松估计，只用于稳定横向滚动范围，不参与命中/导出）。
fn estimate_outline_label_width(label: &str) -> f32 {
    label
        .chars()
        .map(|c| if c.is_ascii() { 9.0 } else { 15.0 })
        .sum()
}

/// 大纲虚拟滚动使用的稳定最大行宽估计（缩进 + 折叠按钮/占位点 + 标签）。
fn outline_max_row_width(rows: &[OutlineRow]) -> f32 {
    let mut max_row_width = 0.0_f32;
    for row in rows {
        let width = row.depth as f32 * 14.0 + 64.0 + estimate_outline_label_width(&row.label);
        max_row_width = max_row_width.max(width);
    }
    max_row_width
}

/// 图标选择网格：支持关键词检索与按分组/标识/名称排序，返回被点击的图标代码（T36）。
///
/// T37：同时列出自定义图标（地图 `icons/` 与内存暂存），检索词同时匹配代码与文件名。
pub(crate) fn icon_palette_ui(
    ui: &mut Ui,
    selected: &[String],
    cell: f32,
    base_dir: Option<&Path>,
    scope: u64,
) -> Option<String> {
    // T26：图标选择器的检索/排序/滚动状态按文档 uid 分域，分屏切换焦点窗格或标签页不串检索条件。
    let search_id = egui::Id::new(("fm_icon_search", scope));
    let sort_id = egui::Id::new(("fm_icon_sort", scope));
    let mut query = ui.data_mut(|d| d.get_temp_mut_or_default::<String>(search_id).clone());
    let mut sort_idx = ui.data_mut(|d| *d.get_temp_mut_or_default::<u8>(sort_id));
    if sort_idx as usize >= icons::IconSort::ALL.len() {
        sort_idx = 0;
    }
    let mut sort = icons::IconSort::ALL[sort_idx as usize];
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut query)
                .hint_text(crate::i18n::trc("检索图标（标识/名称）"))
                .desired_width(100.0),
        );
        if !query.is_empty()
            && ui
                .small_button("×")
                .on_hover_text(crate::i18n::trc("清空检索"))
                .clicked()
        {
            query.clear();
        }
        ui.label(
            egui::RichText::new("ⓘ")
                .small()
                .color(ui.visuals().weak_text_color()),
        )
        .on_hover_text(icons::CATALOG_LICENSE);
        egui::ComboBox::from_id_salt(("fm_icon_sort", scope))
            .selected_text(sort.label())
            .width(68.0)
            .show_ui(ui, |ui| {
                for (i, s) in icons::IconSort::ALL.iter().enumerate() {
                    if ui.selectable_label(sort == *s, s.label()).clicked() {
                        sort = *s;
                        sort_idx = i as u8;
                    }
                }
            });
    });
    ui.data_mut(|d| {
        d.insert_temp(search_id, query.clone());
        d.insert_temp(sort_id, sort_idx);
    });
    let defs = icons::filter_sorted(&query, sort);
    let q = query.trim().to_lowercase();
    let custom: Vec<icons::CustomIconInfo> = icons::available_custom_icons(base_dir)
        .into_iter()
        .filter(|e| {
            q.is_empty() || e.code.to_lowercase().contains(&q) || e.name.to_lowercase().contains(&q)
        })
        .collect();
    if defs.is_empty() && custom.is_empty() {
        ui.label(
            egui::RichText::new(crate::i18n::trc("没有匹配的图标"))
                .small()
                .color(ui.visuals().weak_text_color()),
        );
        return None;
    }
    let mut clicked: Option<String> = None;
    // 目录覆盖 FreeMind 1.0.1 全部 75 个内置图标；在面板与菜单中统一限制高度并可滚动，
    // 避免选择器把样式面板/上下文菜单撑出屏幕（T36）。
    egui::ScrollArea::vertical()
        .id_salt(("fm_icon_palette_scroll", scope))
        .max_height(240.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if sort == icons::IconSort::Group {
                for group in icons::IconGroup::ALL {
                    let group_defs: Vec<&icons::IconDef> =
                        defs.iter().copied().filter(|d| d.group == group).collect();
                    if group_defs.is_empty() {
                        continue;
                    }
                    ui.label(
                        egui::RichText::new(group.label())
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                        for def in group_defs {
                            if icon_cell_ui(ui, def, selected, cell) {
                                clicked = Some(def.code.to_string());
                            }
                        }
                    });
                    ui.add_space(2.0);
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                    for def in defs {
                        if icon_cell_ui(ui, def, selected, cell) {
                            clicked = Some(def.code.to_string());
                        }
                    }
                });
            }
            // T37：自定义图标（本地 icons/ 与待保存暂存）分区展示；缺失项仍可点击移除。
            if !custom.is_empty() {
                ui.add_space(3.0);
                ui.label(
                    egui::RichText::new(crate::i18n::trc("自定义图标（用户导入）"))
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                    for info in &custom {
                        if custom_icon_cell_ui(ui, info, selected, cell, base_dir) {
                            clicked = Some(info.code.clone());
                        }
                    }
                });
                ui.label(
                    egui::RichText::new(crate::i18n::trc(
                        "自定义图标仅来自用户导入/地图 icons/；许可由用户确认，不内置于项目",
                    ))
                    .small()
                    .color(ui.visuals().weak_text_color()),
                );
            }
        });
    clicked
}

/// 自定义图标单元格（T37）：显示状态，缺失时回退通用图形，点击返回是否选中。
fn custom_icon_cell_ui(
    ui: &mut Ui,
    info: &icons::CustomIconInfo,
    selected: &[String],
    cell: f32,
    base_dir: Option<&Path>,
) -> bool {
    let active = selected.iter().any(|s| s == &info.code);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
    let bg = if active {
        theme::with_alpha(theme::SELECTION, 45)
    } else if resp.hovered() {
        ui.visuals().widgets.hovered.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect.shrink(1.0), 4.0, bg);
    if active {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            4.0,
            Stroke::new(1.2_f32, theme::SELECTION),
            StrokeKind::Inside,
        );
    }
    icons::paint_node_icon(
        ui.ctx(),
        ui.painter(),
        rect.center(),
        cell * 0.72,
        &info.code,
        base_dir,
    );
    let state_note = if info.state == icons::CustomIconState::Missing {
        crate::i18n::trc("，缺失回退通用图形")
    } else {
        ""
    };
    resp.on_hover_text(format!(
        "{}（{} {}{}）",
        info.name,
        info.state.label(),
        info.code,
        state_note
    ))
    .clicked()
}

/// 已选图标列表：按节点上的原始顺序展示并支持左移/右移/单个移除。
///
/// 返回 `(动作, 下标)`：动作 0=左移、1=右移、2=移除。未知图标保留原名，
/// 仅显示“未知图标”并沿用通用紫色图形，不会被自动改写或丢弃。
pub(crate) fn selected_icons_ui(
    ui: &mut Ui,
    codes: &[String],
    base_dir: Option<&Path>,
) -> Option<(u8, usize)> {
    let mut action = None;
    if codes.is_empty() {
        ui.label(
            egui::RichText::new(crate::i18n::trc("未添加图标"))
                .small()
                .color(ui.visuals().weak_text_color()),
        );
        return None;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(3.0);
        for (i, code) in codes.iter().enumerate() {
            let known = icons::is_known(code);
            let custom = icons::is_custom_icon(code);
            let custom_state = icons::custom_icon_state(base_dir, code);
            let label = icons::label_of(code);
            let frame = egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        icons::paint_node_icon(
                            ui.ctx(),
                            ui.painter(),
                            rect.center(),
                            15.0,
                            code,
                            base_dir,
                        );
                        if known {
                            ui.label(egui::RichText::new(label).small());
                        } else if custom {
                            let text = match custom_state {
                                icons::CustomIconState::Local => crate::i18n::trc("自定义图标"),
                                icons::CustomIconState::Pending => crate::i18n::trc("自定义图标（待保存）"),
                                icons::CustomIconState::Missing => crate::i18n::trc("自定义图标（缺失）"),
                            };
                            let color = if custom_state == icons::CustomIconState::Missing {
                                theme::SEARCH_MATCH
                            } else {
                                Color32::from_rgb(0x0F, 0x76, 0x6E)
                            };
                            ui.label(egui::RichText::new(text).small().color(color));
                        } else {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("未知图标"))
                                    .small()
                                    .color(egui::Color32::from_rgb(0x7C, 0x3A, 0xED)),
                            );
                        }
                        if ui
                            .add_enabled(i > 0, egui::Button::new("◀").small())
                            .on_hover_text(crate::i18n::trc("左移（调整节点上的图标顺序）"))
                            .clicked()
                        {
                            action = Some((0, i));
                        }
                        if ui
                            .add_enabled(i + 1 < codes.len(), egui::Button::new("▶").small())
                            .on_hover_text(crate::i18n::trc("右移（调整节点上的图标顺序）"))
                            .clicked()
                        {
                            action = Some((1, i));
                        }
                        if ui
                            .small_button("×")
                            .on_hover_text(crate::ui_fmt!("移除图标（{}）", code))
                            .clicked()
                        {
                            action = Some((2, i));
                        }
                    });
                });
            let tip = if known {
                format!("{}（{}）", label, code)
            } else if custom {
                match custom_state {
                    icons::CustomIconState::Local => {
                        crate::ui_fmt!("自定义图标：{}（{}，保存时原名与顺序保留）", code, custom_state.label())
                    }
                    icons::CustomIconState::Pending => crate::ui_fmt!(
                        "自定义图标（待保存）：{}（保存时写入 icons/ 并改写引用）",
                        code
                    ),
                    icons::CustomIconState::Missing => crate::ui_fmt!(
                        "自定义图标缺失或名称非法：{}（通用图形回退显示；保存时原名与顺序原样保留，不阻塞打开/保存）",
                        code
                    ),
                }
            } else {
                crate::ui_fmt!(
                    "未知图标：{}（通用图形显示，保存时原名与顺序原样保留）",
                    code
                )
            };
            frame.response.on_hover_text(tip);
        }
    });
    action
}

/// 一行常用图标快捷按钮（右键菜单/工具栏用）。
pub(crate) fn icon_row_ui(
    ui: &mut Ui,
    codes: &[&'static str],
    selected: &[String],
    cell: f32,
) -> Option<&'static str> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(3.0);
        for code in codes {
            let active = selected.iter().any(|s| icons::same_icon(s, code));
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
            let bg = if active {
                theme::with_alpha(theme::SELECTION, 45)
            } else if resp.hovered() {
                ui.visuals().widgets.hovered.bg_fill
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect.shrink(1.0), 4.0, bg);
            if active {
                ui.painter().rect_stroke(
                    rect.shrink(1.0),
                    4.0,
                    Stroke::new(1.2_f32, theme::SELECTION),
                    StrokeKind::Inside,
                );
            }
            icons::paint(ui.painter(), rect.center(), cell * 0.72, code);
            if resp
                .on_hover_text(format!("{}（{}）", icons::label_of(code), code))
                .clicked()
            {
                clicked = Some(*code);
            }
        }
    });
    clicked
}
