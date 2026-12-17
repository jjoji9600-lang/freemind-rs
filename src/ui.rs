//! 顶部菜单与工具栏、搜索条、左侧大纲面板、右侧样式属性面板、底部状态栏与弹窗。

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

    // -----------------------------------------------------------------------
    // 顶部菜单栏与工具栏
    // -----------------------------------------------------------------------

    pub(crate) fn top_bar(&mut self, ctx: &Context) {
        let lang = self.ui_lang();
        // Android 上把系统状态栏/挖孔安全区计入面板内边距，菜单与工具栏不再被系统 UI 遮挡。
        let mut frame = egui::Frame::side_top_panel(&ctx.style());
        crate::platform::apply_safe_area(
            &mut frame,
            crate::platform::safe_area_insets(ctx),
            true,
            false,
        );
        egui::TopBottomPanel::top("toolbar")
            .frame(frame)
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.menu_button(tr(lang, "文件"), |ui| self.file_menu(ui, ctx));
                    ui.menu_button(tr(lang, "编辑"), |ui| self.edit_menu(ui, ctx));
                    ui.menu_button(tr(lang, "视图"), |ui| self.view_menu(ui, ctx));
                    ui.menu_button(tr(lang, "帮助"), |ui| {
                        if ui
                            .button(format!(
                                "{}{}",
                                tr(lang, "快捷键与操作"),
                                self.key_hint(CommandId::Help)
                            ))
                            .clicked()
                        {
                            self.show_help = true;
                            ui.close_menu();
                        }
                        if ui.button(tr(lang, "关于")).clicked() {
                            self.show_about = true;
                            ui.close_menu();
                        }
                    });

                    ui.separator();
                    let has_sel = self.selected.is_some();
                    if ui
                        .add_enabled(has_sel, egui::Button::new(tr(lang, "＋ 子节点")))
                        .on_hover_text(self.all_keys_text(CommandId::AddChild))
                        .clicked()
                    {
                        self.add_child_node(ctx);
                    }
                    if ui
                        .add_enabled(has_sel, egui::Button::new(tr(lang, "＋ 兄弟")))
                        .on_hover_text("Enter")
                        .clicked()
                    {
                        self.add_sibling_node(ctx);
                    }
                    if ui
                        .add_enabled(has_sel, egui::Button::new(tr(lang, "删除")))
                        .on_hover_text("Delete")
                        .clicked()
                    {
                        self.delete_selected(ctx);
                    }
                    ui.separator();
                    if ui
                        .add_enabled(!self.undo.is_empty(), egui::Button::new(tr(lang, "撤销")))
                        .on_hover_text(self.all_keys_text(CommandId::Undo))
                        .clicked()
                    {
                        self.do_undo(ctx);
                    }
                    if ui
                        .add_enabled(!self.redo.is_empty(), egui::Button::new(tr(lang, "重做")))
                        .on_hover_text(self.all_keys_text(CommandId::Redo))
                        .clicked()
                    {
                        self.do_redo(ctx);
                    }
                    ui.separator();
                    if ui
                        .button(tr(lang, "适应窗口"))
                        .on_hover_text(self.all_keys_text(CommandId::FitView))
                        .clicked()
                    {
                        self.fit_pending = true;
                    }
                    if ui
                        .button(tr(lang, "逐层收起"))
                        .on_hover_text(tr(
                            lang,
                            "从最外层开始逐层向内收起一层；多次点击直到只剩根节点展开",
                        ))
                        .clicked()
                    {
                        self.fold_one_level(ctx);
                    }
                    if ui
                        .button(tr(lang, "逐层展开"))
                        .on_hover_text(tr(
                            lang,
                            "从最内侧开始逐层向外展开一层；多次点击可逐层展开整张导图",
                        ))
                        .clicked()
                    {
                        self.unfold_one_level(ctx);
                    }
                    if ui
                        .selectable_label(self.search.open, tr(lang, "🔍 搜索"))
                        .on_hover_text(tr_fmt(
                            lang,
                            "{} 查找；{} 查找替换",
                            &[
                                &self.primary_key_text(CommandId::Find),
                                &self.primary_key_text(CommandId::Replace),
                            ],
                        ))
                        .clicked()
                    {
                        if self.search.open {
                            // T22：关闭搜索时统一恢复临时展开的折叠状态。
                            self.close_search();
                        } else {
                            self.open_search();
                        }
                    }
                    // T23：条件过滤入口（窗口内可编辑条件、AND/OR、保存/加载预设与清除）
                    let filter_label = if self.filter.active {
                        crate::ui_fmt!("{}·{}", tr(lang, "筛选"), self.filter.matches.len())
                    } else {
                        tr(lang, "筛选").to_string()
                    };
                    if ui
                        .selectable_label(self.filter.open, filter_label)
                        .on_hover_text(tr(lang, "条件过滤：图标 / 颜色 / 时间 / 属性（AND/OR）"))
                        .clicked()
                    {
                        self.filter.open = !self.filter.open;
                    }
                    if ui
                        .selectable_label(self.prefs.show_outline, tr(lang, "大纲"))
                        .on_hover_text(tr(lang, "显示/隐藏左侧大纲树"))
                        .clicked()
                    {
                        self.prefs.show_outline = !self.prefs.show_outline;
                        self.prefs.save();
                    }
                    if ui
                        .selectable_label(self.outline_mode, tr(lang, "大纲编辑"))
                        .on_hover_text(
                            tr(lang, "独占大纲编辑（T48）：行内改名、Enter 新增、Tab/Shift+Tab 降/升级、多行粘贴与拖动排序"),
                        )
                        .clicked()
                    {
                        self.set_outline_mode(!self.outline_mode, ctx);
                    }
                    let can_focus = self.focus_root.is_some()
                        || self
                            .selected
                            .map(|id| id != self.map.root.id && self.map.find(id).is_some())
                            .unwrap_or(false);
                    if ui
                        .add_enabled(can_focus, egui::Button::new(tr(lang, "专注")))
                        .on_hover_text(tr(lang, "以主选节点为临时根专注查看；不改原树，Esc 退出还原视图"))
                        .clicked()
                    {
                        if self.focus_root.is_some() {
                            self.exit_focus(ctx);
                        } else {
                            self.enter_focus(ctx);
                        }
                    }
                    if ui
                        .selectable_label(self.prefs.show_inspector, tr(lang, "样式"))
                        .on_hover_text(tr(lang, "显示/隐藏右侧节点属性与样式面板"))
                        .clicked()
                    {
                        self.prefs.show_inspector = !self.prefs.show_inspector;
                        self.prefs.save();
                    }
                    if ui
                        .selectable_label(self.prefs.show_notes_panel, crate::i18n::trc("备注"))
                        .on_hover_text(crate::i18n::trc("显示/隐藏底部常驻富文本备注面板（T28）"))
                        .clicked()
                    {
                        let visible = !self.prefs.show_notes_panel;
                        self.set_notes_panel_visible(visible, ctx);
                    }
                    // FreeMind 风格图标小窗入口：点击直接开关常驻小窗，内部单击图标即可连续增删。
                    if ui
                        .selectable_label(self.show_icon_picker, tr(lang, "图标"))
                        .on_hover_text(format!(
                            "{}{}",
                            tr(
                                lang,
                                "打开图标选择器小窗：点击图标即可添加或移除，可连续点选多个"
                            ),
                            self.key_hint(CommandId::ShowIconPicker)
                        ))
                        .clicked()
                    {
                        self.show_icon_picker = !self.show_icon_picker;
                    }

                    // 右侧显示当前文件名
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.prefs.read_only {
                            ui.label(
                                egui::RichText::new(tr(lang, "只读"))
                                    .color(Color32::from_rgb(0xd9, 0x77, 0x06))
                                    .strong(),
                            )
                            .on_hover_text(tr(lang, "只读模式：禁止修改、撤销重做与保存；在「视图」菜单关闭"));
                        }
                        if self.outline_mode {
                            ui.label(
                                egui::RichText::new(tr(lang, "大纲编辑"))
                                    .color(theme::SELECTION)
                                    .strong(),
                            );
                        }
                        if self.focus_root.is_some() {
                            ui.label(
                                egui::RichText::new(tr(lang, "专注"))
                                    .color(theme::SELECTION)
                                    .strong(),
                            );
                        }
                        if self.fullscreen {
                            ui.label(egui::RichText::new(tr(lang, "全屏")).color(self.prefs.theme.text_muted()));
                        }
                        let name = self
                            .file_path
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| tr(lang, "未命名").to_string());
                        ui.label(
                            egui::RichText::new(if self.dirty {
                                format!("{name} *")
                            } else {
                                name
                            })
                            .color(self.prefs.theme.text_muted()),
                        );
                    });
                });
            });

        // T25：标签页栏紧贴工具栏下方，显示全部已打开文档、固定标记与未保存星号。
        let mut tab_frame = egui::Frame::side_top_panel(&ctx.style());
        crate::platform::apply_safe_area(
            &mut tab_frame,
            crate::platform::safe_area_insets(ctx),
            false,
            false,
        );
        egui::TopBottomPanel::top("tabbar")
            .frame(tab_frame)
            .show(ctx, |ui| self.tab_bar(ui, ctx));
    }

    /// 标签页栏（T25）：点击切换、拖拽排序、右键固定/关闭、× 关闭、＋ 新建、
    /// ↺ 恢复关闭的标签页。标签显示文件名（未命名为“未命名”）、固定图标与未保存星号。
    pub(crate) fn tab_bar(&mut self, ui: &mut Ui, ctx: &Context) {
        let lang = self.ui_lang();
        #[derive(Clone)]
        struct TabView {
            title: String,
            tooltip: String,
            pinned: bool,
            selected: bool,
            /// T26：该标签页正显示在另一窗格
            other_pane: bool,
        }
        /// 拖拽排序载荷：来源标签页索引。
        #[derive(Clone, Copy)]
        struct TabDrag {
            from: usize,
        }
        // 绘制前收集显示信息；闭包内只操作局部变量，动作在闭包结束后统一执行。
        let other_idx = self.split_other_idx();
        let split_active = self.split_enabled();
        let active_idx = self.tabs.active;
        let views: Vec<TabView> = (0..self.tabs.entries.len())
            .map(|i| {
                let pinned = self.tabs.entries[i].pinned;
                let dirty = self.tab_dirty(i);
                let other_pane = Some(i) == other_idx;
                TabView {
                    title: format!(
                        "{}{}{}{}",
                        if pinned { "📌 " } else { "" },
                        if other_pane { "◧ " } else { "" },
                        self.tab_display_name(i),
                        if dirty { " *" } else { "" }
                    ),
                    tooltip: if other_pane {
                        format!("{}（{}）", self.tab_tooltip(i), tr(lang, "显示在另一窗格"))
                    } else {
                        self.tab_tooltip(i)
                    },
                    pinned,
                    selected: i == self.tabs.active,
                    other_pane,
                }
            })
            .collect();
        let has_closed = !self.tabs.closed.is_empty();
        let close_hint = self.all_keys_hint(CommandId::CloseTab);
        let reopened_hint = self.all_keys_hint(CommandId::ReopenTab);
        let new_hint = self.key_hint(CommandId::New);
        let mut clicked: Option<usize> = None;
        let mut close: Option<usize> = None;
        let mut pin_toggle: Option<usize> = None;
        let mut new_tab = false;
        let mut reopen = false;
        let mut moved: Option<(usize, usize, bool)> = None;
        // T26：标签页右键菜单动作
        let mut other_for_tab: Option<usize> = None;
        let mut toggle_split: Option<bool> = None;
        let mut rects: Vec<egui::Rect> = Vec::new();
        egui::ScrollArea::horizontal()
            .id_salt("tabbar_scroll")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (i, view) in views.iter().enumerate() {
                        let drag_id = egui::Id::new(("tab_drag", i));
                        let resp = ui.dnd_drag_source(drag_id, TabDrag { from: i }, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                let label = ui
                                    .selectable_label(view.selected, &view.title)
                                    .on_hover_text(&view.tooltip);
                                if label.clicked() {
                                    clicked = Some(i);
                                }
                                // 右键菜单：固定/取消固定、关闭（固定标签页仍可通过菜单关闭？
                                // 否：固定标签页不提供关闭，需先取消固定）。
                                let _ = label.context_menu(|ui| {
                                    let pin_label = if view.pinned {
                                        tr(lang, "取消固定标签页")
                                    } else {
                                        tr(lang, "固定标签页")
                                    };
                                    if ui.button(pin_label).clicked() {
                                        pin_toggle = Some(i);
                                        ui.close_menu();
                                    }
                                    if !view.pinned
                                        && ui
                                            .button(format!(
                                                "{}{close_hint}",
                                                tr(lang, "关闭标签页")
                                            ))
                                            .clicked()
                                    {
                                        close = Some(i);
                                        ui.close_menu();
                                    }
                                    // T26：与分屏交互——把本标签页放到另一窗格显示 / 开启或关闭分屏。
                                    ui.separator();
                                    if split_active {
                                        if i != active_idx
                                            && !view.other_pane
                                            && ui.button(tr(lang, "在另一窗格显示")).clicked()
                                        {
                                            other_for_tab = Some(i);
                                            ui.close_menu();
                                        }
                                        if ui.button(tr(lang, "关闭分屏")).clicked() {
                                            toggle_split = Some(false);
                                            ui.close_menu();
                                        }
                                    } else if i != active_idx
                                        && ui.button(tr(lang, "在另一窗格打开（分屏）")).clicked()
                                    {
                                        other_for_tab = Some(i);
                                        ui.close_menu();
                                    } else if i == active_idx
                                        && ui.button(tr(lang, "开启左右分屏")).clicked()
                                    {
                                        toggle_split = Some(true);
                                        ui.close_menu();
                                    }
                                });
                                if view.pinned {
                                    ui.label("📌").on_hover_text(tr_fmt(
                                        lang,
                                        "已固定：不会随 {} 关闭，排在最前",
                                        &[&self.primary_key_text(CommandId::CloseTab)],
                                    ));
                                } else if ui
                                    .small_button("×")
                                    .on_hover_text(format!(
                                        "{}{close_hint}",
                                        tr(lang, "关闭标签页")
                                    ))
                                    .clicked()
                                {
                                    close = Some(i);
                                }
                            });
                        });
                        rects.push(resp.response.rect);
                    }
                    if ui
                        .button("＋")
                        .on_hover_text(format!("{}{new_hint}", tr(lang, "新建标签页")))
                        .clicked()
                    {
                        new_tab = true;
                    }
                    if has_closed
                        && ui
                            .button("↺")
                            .on_hover_text(format!(
                                "{}{reopened_hint}",
                                tr(lang, "恢复关闭的标签页")
                            ))
                            .clicked()
                    {
                        reopen = true;
                    }
                });
            });
        // 拖拽释放：指针位于标签栏内时按各标签页中心决定插入位置；拖到栏外忽略。
        if ctx.input(|i| i.pointer.any_released()) {
            if let Some(payload) = egui::DragAndDrop::take_payload::<TabDrag>(ctx) {
                if let Some(pos) = ctx.pointer_interact_pos() {
                    if rects.iter().any(|r| r.contains(pos)) {
                        if let Some((to, _)) =
                            rects.iter().enumerate().find(|(_, r)| pos.x < r.center().x)
                        {
                            moved = Some((payload.from, to, false));
                        } else if let Some(to) = rects.len().checked_sub(1) {
                            moved = Some((payload.from, to, true));
                        }
                    }
                }
            }
        }
        if let Some((from, to, after)) = moved {
            self.move_tab(from, to, after, ctx);
        }
        if let Some(i) = pin_toggle {
            let new_pin = !views.get(i).map(|v| v.pinned).unwrap_or(false);
            self.set_tab_pinned(i, new_pin, ctx);
        }
        if let Some(i) = clicked {
            self.switch_tab(i, ctx);
        }
        if let Some(i) = close {
            self.close_tab_request(i, ctx);
        }
        if let Some(i) = other_for_tab {
            // 无分屏时以该标签页作为另一窗格开启分屏；已有分屏时替换另一窗格的文档。
            self.set_split_other_tab(i, ctx);
        }
        if let Some(enabled) = toggle_split {
            self.set_split_enabled(enabled, ctx);
        }
        if new_tab {
            self.action_new(ctx);
        }
        if reopen {
            self.reopen_closed_tab(ctx);
        }
    }

    fn file_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        let lang = self.ui_lang();
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "新建"),
                self.key_hint(CommandId::New)
            ))
            .clicked()
        {
            self.action_new(ctx);
            ui.close_menu();
        }
        // T34：从内置内容模板新建副本（会议 / 项目 / 学习 / SWOT）。
        ui.menu_button(tr(lang, "从模板新建"), |ui| {
            for kind in TemplateKind::ALL {
                if ui
                    .button(tr(lang, kind.label()))
                    .on_hover_text(tr(lang, "基于内置模板创建一份新副本，不会修改模板"))
                    .clicked()
                {
                    self.action_new_from_template(kind, ctx);
                    ui.close_menu();
                }
            }
        });
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "打开…"),
                self.key_hint(CommandId::Open)
            ))
            .clicked()
        {
            self.action_open(ctx);
            ui.close_menu();
        }
        ui.separator();
        // T25：标签页命令
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "关闭标签页"),
                self.key_hint(CommandId::CloseTab)
            ))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc("关闭当前标签页；有未保存修改时先确认，固定标签页需先取消固定"),
            ))
            .clicked()
        {
            self.close_active_tab(ctx);
            ui.close_menu();
        }
        let has_closed = !self.tabs.closed.is_empty();
        if ui
            .add_enabled(
                has_closed,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "恢复关闭的标签页"),
                    self.key_hint(CommandId::ReopenTab)
                )),
            )
            .on_hover_text(tr(lang, "重新打开最近关闭的标签页"))
            .clicked()
        {
            self.reopen_closed_tab(ctx);
            ui.close_menu();
        }
        let active_pinned = self
            .tabs
            .entries
            .get(self.tabs.active)
            .map(|t| t.pinned)
            .unwrap_or(false);
        if ui
            .button(if active_pinned {
                tr(lang, "取消固定当前标签页")
            } else {
                tr(lang, "固定当前标签页")
            })
            .on_hover_text(tr_fmt(
                lang,
                "固定标签页排在最前，且不会被 {} 直接关闭",
                &[&self.primary_key_text(CommandId::CloseTab)],
            ))
            .clicked()
        {
            self.toggle_pin_active_tab(ctx);
            ui.close_menu();
        }
        ui.separator();
        let recent = self.prefs.recent_files.clone();
        ui.menu_button(tr(lang, "最近打开"), |ui| {
            if recent.is_empty() {
                ui.label(
                    egui::RichText::new(tr(lang, "（暂无记录）"))
                        .color(self.prefs.theme.text_muted())
                        .small(),
                );
            } else {
                for path in &recent {
                    let label = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string());
                    if ui
                        .button(label)
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        // T70：最近/收藏打开走后台线程读取+解析，不阻塞界面。
                        self.open_path_async(path, ctx);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button(tr(lang, "清空最近记录")).clicked() {
                    self.prefs.recent_files.clear();
                    self.prefs.save();
                    ui.close_menu();
                }
            }
        });
        // T25：收藏夹（与最近列表分开保存，不受最近记录清空影响）
        let favorites = self.prefs.favorite_files.clone();
        ui.menu_button(tr(lang, "收藏夹"), |ui| {
            if favorites.is_empty() {
                ui.label(
                    egui::RichText::new(tr(lang, "（暂无收藏；可在下方收藏当前文件）"))
                        .color(self.prefs.theme.text_muted())
                        .small(),
                );
            } else {
                for path in &favorites {
                    let label = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string());
                    if ui
                        .button(format!("★ {label}"))
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        self.open_path_async(path, ctx);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button(tr(lang, "清空收藏")).clicked() {
                    self.prefs.favorite_files.clear();
                    self.prefs.save();
                    ui.close_menu();
                }
            }
        });
        if let Some(current) = self.file_path.clone() {
            let favorite = self.prefs.is_favorite(&current);
            if ui
                .button(if favorite {
                    tr(lang, "取消收藏当前文件")
                } else {
                    tr(lang, "收藏当前文件")
                })
                .on_hover_text(current.display().to_string())
                .clicked()
            {
                self.toggle_favorite_current(ctx);
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.button(tr(lang, "恢复草稿…")).clicked() {
            if !self.reopen_draft_recovery() {
                self.set_status(ctx, tr(lang, "没有发现可恢复的草稿"));
            }
            ui.close_menu();
        }
        if ui.button(tr(lang, "历史版本…")).clicked() {
            self.open_history_view(ctx);
            ui.close_menu();
        }
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "保存"),
                self.key_hint(CommandId::Save)
            ))
            .clicked()
        {
            // T70：保存放入后台线程（资源迁移/风险确认等仍回退同步流程）。
            self.save_document_async(ctx);
            ui.close_menu();
        }
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "另存为…"),
                self.key_hint(CommandId::SaveAs)
            ))
            .clicked()
        {
            self.save_as(ctx);
            ui.close_menu();
        }
        ui.separator();
        ui.menu_button(tr(lang, "导入"), |ui| {
            if ui.button(tr(lang, "Markdown 大纲 (.md)…")).clicked() {
                self.action_import(ctx, ImportKind::Markdown);
                ui.close_menu();
            }
            if ui.button(tr(lang, "OPML 2.0 大纲 (.opml)…")).clicked() {
                self.action_import(ctx, ImportKind::Opml);
                ui.close_menu();
            }
            if ui.button(tr(lang, "JSON 数据 (.json)…")).clicked() {
                self.action_import(ctx, ImportKind::Json);
                ui.close_menu();
            }
            if ui.button(tr(lang, "CSV 表格数据 (.csv)…")).clicked() {
                self.action_import(ctx, ImportKind::Csv);
                ui.close_menu();
            }
            ui.separator();
            if ui.button(tr(lang, "TXT 缩进大纲 (.txt)…")).clicked() {
                self.action_import(ctx, ImportKind::Txt);
                ui.close_menu();
            }
            if ui.button(tr(lang, "结构化 HTML (.html)…")).clicked() {
                self.action_import(ctx, ImportKind::Html);
                ui.close_menu();
            }
            if ui.button(tr(lang, "目录树（预览后导入）…")).clicked() {
                self.action_import(ctx, ImportKind::Directory);
                ui.close_menu();
            }
            if ui.button(tr(lang, "XMind 文件 (.xmind)…")).clicked() {
                self.action_import(ctx, ImportKind::Xmind);
                ui.close_menu();
            }
        });
        ui.menu_button(tr(lang, "导出"), |ui| {
            if ui.button(tr(lang, "PNG 图片…")).clicked() {
                self.open_export_dialog(ExportKind::Png);
                ui.close_menu();
            }
            if ui.button(tr(lang, "JPEG 图片…")).clicked() {
                self.open_export_dialog(ExportKind::Jpeg);
                ui.close_menu();
            }
            if ui.button(tr(lang, "SVG 矢量图…")).clicked() {
                self.open_export_dialog(ExportKind::Svg);
                ui.close_menu();
            }
            // T57：矢量 PDF 导出；文字可选中复制、放大清晰，边/云框/图标为矢量。
            if ui
                .button(tr(lang, "PDF 文档…"))
                .on_hover_text(tr(
                    lang,
                    "单页矢量 PDF：边/云框/图标为矢量，文字可选中复制；嵌入随包 OFL 中文字体子集",
                ))
                .clicked()
            {
                self.open_export_dialog(ExportKind::Pdf);
                ui.close_menu();
            }
            if ui.button(tr(lang, "OPML 大纲…")).clicked() {
                self.open_export_dialog(ExportKind::Opml);
                ui.close_menu();
            }
            if ui.button(tr(lang, "Markdown 文档…")).clicked() {
                self.open_export_dialog(ExportKind::Markdown);
                ui.close_menu();
            }
            if ui.button(tr(lang, "离线 HTML 网页…")).clicked() {
                self.open_export_dialog(ExportKind::Html);
                ui.close_menu();
            }
            ui.separator();
            if ui
                .button(tr(lang, "分支另存为 .mm…"))
                .on_hover_text(tr(lang, "把当前选中分支保存为独立 .mm 文件；不改当前文档"))
                .clicked()
            {
                self.export_selected_branch_mm(ctx);
                ui.close_menu();
            }
            if ui
                .button(tr(lang, "插入导图（.mm）…"))
                .on_hover_text(tr(
                    lang,
                    crate::i18n::trc("把另一个 .mm 文件作为子树插入当前选中节点下；可一步撤销"),
                ))
                .clicked()
            {
                self.insert_map_dialog(ctx);
                ui.close_menu();
            }
        });
        ui.separator();
        // T59/T60：打印预览与系统打印（A4/A3、横纵、边距、单页适配/多页拼接、页码范围与设备选择）
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "打印预览…"),
                self.key_hint(CommandId::PrintPreview)
            ))
            .on_hover_text(tr(
                lang,
                "预览每页真实内容；可输出多页 PDF 或发送到系统打印机（只读文档也可预览）",
            ))
            .clicked()
        {
            self.open_print_preview();
            ui.close_menu();
        }
        ui.separator();
        // T31：附件列表、资源迁移与 ZIP 打包/解包
        if ui
            .button(tr(lang, "图片与附件…"))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc("列出节点与备注引用的图片资源；可放大、重新定位、清理未引用文件、打包或解包 ZIP"),
            ))
            .clicked()
        {
            self.show_resources = true;
            ui.close_menu();
        }
        if ui
            .button(tr(lang, "打包为 ZIP…"))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc("把当前地图与引用的图片资源（相对路径）打包为一个 ZIP"),
            ))
            .clicked()
        {
            self.pack_current_zip(ctx);
            ui.close_menu();
        }
        if ui
            .button(tr(lang, "解包 ZIP…"))
            .on_hover_text(tr(lang, "把 ZIP 解压到新目录并打开其中的 .mm 地图"))
            .clicked()
        {
            self.unpack_zip_dialog(ctx);
            ui.close_menu();
        }
        ui.separator();
        if ui.button(tr(lang, "退出")).clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ui.close_menu();
        }
    }

    fn edit_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        let lang = self.ui_lang();
        if ui
            .add_enabled(
                !self.replace_blocked(),
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "查找与替换"),
                    self.key_hint(CommandId::Replace)
                )),
            )
            .clicked()
        {
            self.open_replace();
            ui.close_menu();
        }
        ui.separator();
        if ui
            .add_enabled(
                !self.undo.is_empty(),
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "撤销"),
                    self.key_hint(CommandId::Undo)
                )),
            )
            .clicked()
        {
            self.do_undo(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                !self.redo.is_empty(),
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "重做"),
                    self.key_hint(CommandId::Redo)
                )),
            )
            .clicked()
        {
            self.do_redo(ctx);
            ui.close_menu();
        }
        ui.separator();
        let has_sel = self.selected.is_some();
        let not_root = self
            .selected
            .map(|id| !self.map.is_root(id))
            .unwrap_or(false);
        let sel_valid = self.selected.filter(|id| self.map.find(*id).is_some());
        let can_promote = sel_valid
            .map(|id| self.map.can_promote(id))
            .unwrap_or(false);
        let can_demote = sel_valid.map(|id| self.map.can_demote(id)).unwrap_or(false);
        let selected_ids = self.selected_ids();
        let selected_count = selected_ids.len();
        let can_delete = selected_ids.iter().any(|id| !self.map.is_root(*id));
        let insert_parent_count = self.batch_top_level_selected().len();
        let can_insert_parent = insert_parent_count > 0;
        let copy_label = if selected_count > 1 {
            format!(
                "复制选中节点（{selected_count} 个）{}",
                self.key_hint(CommandId::Copy)
            )
        } else {
            format!("复制子树{}", self.key_hint(CommandId::Copy))
        };
        let cut_label = if selected_count > 1 {
            format!(
                "剪切选中节点（{selected_count} 个）{}",
                self.key_hint(CommandId::Cut)
            )
        } else {
            format!("剪切子树{}", self.key_hint(CommandId::Cut))
        };
        let paste_label = if self.clipboard.len() > 1 {
            format!(
                "粘贴 {} 个节点为子节点{}",
                self.clipboard.len(),
                self.key_hint(CommandId::Paste)
            )
        } else {
            format!("粘贴为子节点{}", self.key_hint(CommandId::Paste))
        };
        let insert_parent_label = if insert_parent_count > 1 {
            crate::ui_fmt!("插入共同父节点（{insert_parent_count} 个）")
        } else {
            crate::i18n::trc("插入父节点").to_string()
        };
        ui.menu_button(tr(lang, "选择"), |ui| {
            if ui
                .button(format!(
                    "{}{}",
                    tr(lang, "全选"),
                    self.key_hint(CommandId::SelectAll)
                ))
                .clicked()
            {
                self.select_all_nodes(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(not_root, egui::Button::new(tr(lang, "选同级（全部兄弟）")))
                .clicked()
            {
                self.select_siblings(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(has_sel, egui::Button::new(tr(lang, "直接孩子（仅下一层）")))
                .clicked()
            {
                self.select_direct_children(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    has_sel,
                    egui::Button::new(tr(lang, "整分支（含自身及全部后代）")),
                )
                .clicked()
            {
                self.select_branch(ctx);
                ui.close_menu();
            }
        });
        ui.separator();
        if ui
            .add_enabled(has_sel, egui::Button::new(copy_label))
            .clicked()
        {
            self.copy_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "复制节点纯文字"),
                    self.key_hint(CommandId::CopyText)
                )),
            )
            .clicked()
        {
            self.copy_selected_text(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                not_root,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "快速复制分支"),
                    self.key_hint(CommandId::Duplicate)
                )),
            )
            .clicked()
        {
            self.duplicate_selected_branch(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(can_delete, egui::Button::new(cut_label))
            .clicked()
        {
            self.cut_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel && !self.clipboard.is_empty(),
                egui::Button::new(paste_label),
            )
            .clicked()
        {
            self.paste_into_selected(ctx, None);
            ui.close_menu();
        }
        ui.separator();
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "添加子节点"),
                    self.all_keys_hint(CommandId::AddChild)
                )),
            )
            .clicked()
        {
            self.add_child_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "添加兄弟节点"),
                    self.all_keys_hint(CommandId::AddSibling)
                )),
            )
            .clicked()
        {
            self.add_sibling_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "在上方插入兄弟节点"),
                    self.all_keys_hint(CommandId::AddSiblingBefore)
                )),
            )
            .clicked()
        {
            self.add_sibling_before_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(can_insert_parent, egui::Button::new(insert_parent_label))
            .clicked()
        {
            self.insert_parent_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                can_promote,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "升一级"),
                    self.key_hint(CommandId::Promote)
                )),
            )
            .clicked()
        {
            self.promote_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                can_demote,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "降一级"),
                    self.key_hint(CommandId::Demote)
                )),
            )
            .clicked()
        {
            self.demote_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "重命名"),
                    self.key_hint(CommandId::EditNode)
                )),
            )
            .clicked()
        {
            if let Some(id) = self.selected {
                self.edit_node(id, ctx);
            }
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new(tr(lang, "编辑富文本…")))
            .clicked()
        {
            if let Some(id) = self.selected {
                self.open_rich_editor(id, ctx);
            }
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new(tr(lang, "插入图片…")))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc(crate::i18n::trc(
                    "把本地图片插入当前选中节点的富文本（未保存时暂存，保存生成 images/ 相对路径）",
                )),
            ))
            .clicked()
        {
            if let Some(path) =
                crate::platform::pick_file(tr(lang, "插入图片"), crate::media::IMAGE_EXTS)
            {
                self.insert_image_file_into_selected(&path, ctx);
            }
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "插入当前时间 (UTC)"),
                    self.key_hint(CommandId::InsertTime)
                )),
            )
            .clicked()
        {
            self.insert_current_time(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                not_root,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "上移同级顺序"),
                    self.key_hint(CommandId::MoveUp)
                )),
            )
            .clicked()
        {
            self.move_selected_sibling(ctx, -1);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                not_root,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "下移同级顺序"),
                    self.key_hint(CommandId::MoveDown)
                )),
            )
            .clicked()
        {
            self.move_selected_sibling(ctx, 1);
            ui.close_menu();
        }
        if has_sel && not_root {
            ui.menu_button(tr(lang, "排序同级节点"), |ui| {
                for mode in [ChildSort::Text, ChildSort::Natural, ChildSort::Date] {
                    if ui.button(mode.label()).clicked() {
                        self.sort_siblings(mode, ctx);
                        ui.close_menu();
                    }
                }
            });
        }
        if has_sel {
            ui.menu_button(tr(lang, "排序子节点"), |ui| {
                for mode in [ChildSort::Text, ChildSort::Natural, ChildSort::Date] {
                    if ui.button(mode.label()).clicked() {
                        self.sort_selected_children(mode, ctx);
                        ui.close_menu();
                    }
                }
            });
        }
        if ui
            .add_enabled(has_sel, egui::Button::new(tr(lang, "合并相邻同级节点")))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc(crate::i18n::trc(
                    "单选时与下一个同级合并；多选时合并连续的同级节点；备注冲突先预览",
                )),
            ))
            .clicked()
        {
            self.merge_selected_siblings(ctx);
            ui.close_menu();
        }
        let delete_label = if selected_count > 1 {
            format!(
                "删除选中节点（{} 个）{}",
                selected_count,
                self.key_hint(CommandId::Delete)
            )
        } else {
            format!(
                "{}{}",
                tr(lang, "删除节点"),
                self.key_hint(CommandId::Delete)
            )
        };
        if ui
            .add_enabled(can_delete, egui::Button::new(delete_label))
            .clicked()
        {
            self.delete_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                not_root,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "删除节点但保留孩子"),
                    self.all_keys_hint(CommandId::DeleteKeepChildren)
                )),
            )
            .on_hover_text(tr(
                lang,
                crate::i18n::trc(crate::i18n::trc(
                    "把直接孩子按原顺序提升到该节点位置；仅作用于主选节点，根节点不可用",
                )),
            ))
            .clicked()
        {
            self.delete_selected_keep_children(ctx);
            ui.close_menu();
        }
        if selected_count > 0 {
            ui.menu_button(
                crate::ui_fmt!("批量改色（{} 个）", selected_count),
                |ui| {
                    if ui.button(tr(lang, "恢复默认背景")).clicked() {
                        self.set_selected_background(None, ctx);
                        ui.close_menu();
                    }
                    ui.separator();
                    for (label, hex) in theme::PRESET_COLORS {
                        if ui.button(crate::i18n::trc(label)).clicked() {
                            self.set_selected_background(Some(*hex), ctx);
                            ui.close_menu();
                        }
                    }
                },
            );
        }
        // T33：格式刷与按层级规则入口（与右侧样式面板共用同一领域方法）。
        ui.menu_button(crate::i18n::trc("格式刷"), |ui| {
            let source = self.selected;
            if ui
                .add_enabled(
                    source.is_some(),
                    egui::Button::new(crate::i18n::trc("复制选中节点样式")),
                )
                .clicked()
            {
                if let Some(id) = source {
                    self.copy_node_style(id, ctx);
                }
                ui.close_menu();
            }
            if let Some(brush) = self.style_brush.as_ref() {
                let label = brush.source_label.clone();
                let depth = brush.source_depth + 1;
                ui.label(
                    egui::RichText::new(crate::ui_fmt!("来源：{label}（第 {depth} 层）")).small(),
                );
                let targets = self.style_brush_targets(false).len();
                let level_targets = self.style_brush_targets(true).len();
                if ui
                    .add_enabled(
                        targets > 0,
                        egui::Button::new(crate::ui_fmt!("套用到选中（{targets}）")),
                    )
                    .clicked()
                {
                    self.apply_style_to_selected(ctx, false);
                    ui.close_menu();
                }
                if ui
                    .add_enabled(
                        level_targets > 0,
                        egui::Button::new(crate::ui_fmt!("按层级套用到选中（{level_targets}）")),
                    )
                    .on_hover_text(crate::i18n::trc("只作用于当前明确选区中与来源同层级的节点"))
                    .clicked()
                {
                    self.apply_style_to_selected(ctx, true);
                    ui.close_menu();
                }
                if ui.button(crate::i18n::trc("取消格式刷")).clicked() {
                    self.clear_style_brush(ctx);
                    ui.close_menu();
                }
                ui.separator();
            }
            let selected_count = self.selected_ids().len();
            if ui
                .add_enabled(
                    selected_count > 0,
                    egui::Button::new(crate::ui_fmt!("批量清除选中外观（{selected_count} 个）")),
                )
                .on_hover_text(crate::i18n::trc("只清除当前明确选区的自定义外观，一次撤销"))
                .clicked()
            {
                self.clear_selected_appearance(ctx);
                ui.close_menu();
            }
        });
        // N-01：命名物理样式模式（FreeMind patterns.xml）：菜单列出全部模式，
        // 前 18 个槽位显示命令表快捷键；与 T33 格式刷（临时复制外观）职责分开。
        ui.menu_button(crate::i18n::trc("样式模式"), |ui| {
            let path = self.pattern_store_path();
            let snap = crate::patterns::store_snapshot(ui.ctx(), &path);
            if let Some(err) = &snap.error {
                ui.label(egui::RichText::new(err).small().color(theme::SEARCH_MATCH));
            } else if snap.library.patterns.is_empty() {
                ui.label(
                    egui::RichText::new(crate::i18n::trc("暂无样式模式"))
                        .small()
                        .color(self.prefs.theme.text_muted()),
                );
            } else {
                for (slot, pattern) in snap.library.patterns.iter().enumerate() {
                    let base = crate::ui_fmt!("应用：{}", &pattern.name);
                    let label = match crate::patterns::slot_command(slot) {
                        Some(id) => format!("{}{}", base, self.key_hint(id)),
                        None => base,
                    };
                    if ui.button(label).clicked() {
                        self.apply_pattern_slot(slot, ctx);
                        ui.close_menu();
                    }
                }
                if snap.library.patterns.len() > 18 {
                    ui.label(
                        egui::RichText::new(crate::i18n::trc(
                            "仅前 18 个样式模式有快捷键；更多可在管理窗口查看",
                        ))
                        .small()
                        .color(self.prefs.theme.text_muted()),
                    );
                }
                ui.separator();
            }
            if ui.button(crate::i18n::trc("管理样式模式…")).clicked() {
                crate::patterns::open_manager(ui.ctx(), &self.pattern_store_path());
                ui.close_menu();
            }
        });
        ui.separator();
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "查找节点"),
                self.key_hint(CommandId::Find)
            ))
            .clicked()
        {
            self.open_search();
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "折叠/展开"),
                    self.key_hint(CommandId::ToggleFold)
                )),
            )
            .clicked()
        {
            self.toggle_fold(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "编辑备注与链接"),
                    self.key_hint(CommandId::EditNote)
                )),
            )
            .clicked()
        {
            self.open_note_editor(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "打开节点链接"),
                    self.key_hint(CommandId::OpenLink)
                )),
            )
            .clicked()
        {
            self.open_link(ctx);
            ui.close_menu();
        }
        ui.separator();
        ui.menu_button(tr(lang, "链接与导航"), |ui| {
            if ui
                .add_enabled(has_sel, egui::Button::new(tr(lang, "链接管理…")))
                .clicked()
            {
                self.open_link_editor(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    has_sel,
                    egui::Button::new(tr(lang, "复制节点链接（图内 #ID）")),
                )
                .clicked()
            {
                self.copy_node_link_local(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    has_sel,
                    egui::Button::new(tr(lang, "复制跨图相对链接（文件名.mm#ID）")),
                )
                .clicked()
            {
                self.copy_node_link_cross_map(ctx);
                ui.close_menu();
            }
            ui.separator();
            if ui
                .add_enabled(
                    !self.link_history.back.is_empty(),
                    egui::Button::new(tr(lang, "链接后退 (Ctrl+Shift+←)")),
                )
                .clicked()
            {
                self.link_back(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    !self.link_history.forward.is_empty(),
                    egui::Button::new(tr(lang, "链接前进 (Ctrl+Shift+→)")),
                )
                .clicked()
            {
                self.link_forward(ctx);
                ui.close_menu();
            }
            ui.separator();
            let has_arrows = sel_valid
                .and_then(|id| self.map.find(id))
                .map(|n| !n.arrowlinks.is_empty())
                .unwrap_or(false);
            if ui
                .add_enabled(has_arrows, egui::Button::new(tr(lang, "编辑箭头链接…")))
                .on_hover_text(tr(lang, "编辑首条箭头的方向、颜色、形状与倾斜控制点"))
                .clicked()
            {
                if let Some(id) = sel_valid {
                    self.open_arrow_editor(id, 0, ctx);
                }
                ui.close_menu();
            }
        });
        let clone_member = sel_valid
            .map(|id| self.map.is_clone_member(id))
            .unwrap_or(false);
        if ui
            .add_enabled(
                not_root,
                egui::Button::new(tr(lang, "创建克隆节点（双向同步） (Ctrl+Shift+D)")),
            )
            .on_hover_text(tr(
                lang,
                crate::i18n::trc("与普通复制分开：克隆与源节点双向同步子树；保存时写入 FreeMind 克隆 hook，重开可继续同步"),
            ))
            .clicked()
        {
            self.clone_selected_branch(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                clone_member,
                egui::Button::new(tr(lang, "解除克隆（转为独立节点）")),
            )
            .clicked()
        {
            self.detach_clone_selected(ctx);
            ui.close_menu();
        }
    }

    fn view_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        let lang = self.ui_lang();
        // T73：界面语言切换只改偏好，不触碰当前文档、选区与撤销栈。
        let current_locale = self.ui_lang();
        let language_label = if current_locale == UiLocale::En {
            "Language"
        } else {
            tr(lang, "界面语言")
        };
        ui.menu_button(language_label, |ui| {
            let system_name = self.ui_lang().menu_label();
            for language in Language::ALL {
                let selected = self.prefs.language == language;
                let label = match language {
                    Language::System => {
                        if lang == UiLocale::En {
                            format!("Follow system (current: {system_name})")
                        } else {
                            crate::ui_fmt!("跟随系统（当前：{system_name}）")
                        }
                    }
                    Language::ZhCn => tr(lang, "简体中文").to_string(),
                    Language::En => tr(lang, "English").to_string(),
                };
                if ui.selectable_label(selected, label).clicked() {
                    self.set_ui_language(language);
                    self.prefs.save();
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "适应窗口"),
                self.key_hint(CommandId::FitView)
            ))
            .clicked()
        {
            self.fit_pending = true;
            ui.close_menu();
        }
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "放大"),
                self.key_hint(CommandId::ZoomIn)
            ))
            .clicked()
        {
            self.zoom_by(self.canvas, 1.2);
            ui.close_menu();
        }
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "缩小"),
                self.key_hint(CommandId::ZoomOut)
            ))
            .clicked()
        {
            self.zoom_by(self.canvas, 1.0 / 1.2);
            ui.close_menu();
        }
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "实际大小"),
                self.key_hint(CommandId::ZoomReset)
            ))
            .clicked()
        {
            self.zoom_by(self.canvas, 1.0 / self.view.zoom.max(0.0001));
            ui.close_menu();
        }
        ui.separator();
        // T26：左右分屏（双窗格对比）与焦点窗格切换。
        let mut split_enabled = self.split_enabled();
        if ui
            .checkbox(&mut split_enabled, tr(lang, "左右分屏（双窗格对比）"))
            .on_hover_text(tr(
                lang,
                "左右两个窗格各自显示一个标签页文档；焦点窗格决定菜单/快捷键/搜索/撤销/保存作用对象",
            ))
            .changed()
        {
            self.set_split_enabled(split_enabled, ctx);
            ui.close_menu();
        }
        if let Some((left, right)) = self.split_pane_titles() {
            ui.label(
                egui::RichText::new(format!(
                    "{}：{left} · {}：{right}",
                    tr(lang, "左侧"),
                    tr(lang, "右侧")
                ))
                .color(self.prefs.theme.text_muted())
                .small(),
            );
            ui.label(format!(
                "{}：{}",
                tr(lang, "当前焦点"),
                tr(lang, self.focused_pane().label())
            ));
            if ui
                .button(tr(lang, "切换焦点窗格 (F6)"))
                .on_hover_text(tr(lang, "在左右窗格之间切换焦点；也可直接点击另一窗格"))
                .clicked()
            {
                self.toggle_focus_pane(ctx);
                ui.close_menu();
            }
            if ui.button(tr(lang, "关闭分屏")).clicked() {
                self.set_split_enabled(false, ctx);
                ui.close_menu();
            }
        }
        ui.separator();
        // N-03/N-04：属性表显示模式与属性管理器入口
        ui.menu_button(tr(lang, "属性表显示"), |ui| {
            let current = crate::attributes::view_mode(&self.map.attribute_registry);
            for (mode, label) in [
                (crate::attributes::AttributeViewMode::All, "全部属性"),
                (crate::attributes::AttributeViewMode::Selected, "仅可见属性"),
                (crate::attributes::AttributeViewMode::Hide, "隐藏属性表"),
            ] {
                if ui
                    .selectable_label(current == mode, tr(lang, label))
                    .clicked()
                {
                    self.set_attribute_view_mode(mode.as_str(), ctx);
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button(tr(lang, "属性管理器…")).clicked() {
                self.open_attribute_manager();
                ui.close_menu();
            }
        });
        ui.menu_button(tr(lang, "布局模式"), |ui| {
            if ui
                .selectable_label(
                    self.style.mode == LayoutMode::MindMap,
                    tr(lang, "双向思维导图（左右）"),
                )
                .clicked()
            {
                self.set_layout_mode(ctx, LayoutMode::MindMap);
                ui.close_menu();
            }
            if ui
                .selectable_label(
                    self.style.mode == LayoutMode::LogicRight,
                    tr(lang, "逻辑结构图（全向右）"),
                )
                .clicked()
            {
                self.set_layout_mode(ctx, LayoutMode::LogicRight);
                ui.close_menu();
            }
        });
        // T34：界面深浅与导图主题分离为两个独立菜单。
        ui.menu_button(crate::i18n::trc("界面深浅"), |ui| {
            if ui
                .selectable_label(self.prefs.theme == ThemeMode::Light, tr(lang, "浅色纸张"))
                .clicked()
            {
                self.set_theme(ctx, ThemeMode::Light);
                ui.close_menu();
            }
            if ui
                .selectable_label(self.prefs.theme == ThemeMode::Dark, tr(lang, "深色护眼"))
                .clicked()
            {
                self.set_theme(ctx, ThemeMode::Dark);
                ui.close_menu();
            }
        });
        ui.menu_button(crate::i18n::trc("导图主题"), |ui| {
            for theme in MapTheme::ALL {
                let selected = self.style.map_theme == theme;
                if ui
                    .selectable_label(
                        selected,
                        format!("{}（{}）", theme.label(), theme.description()),
                    )
                    .clicked()
                {
                    self.set_map_theme(ctx, theme);
                    ui.close_menu();
                }
            }
            ui.separator();
            ui.label(
                egui::RichText::new(crate::i18n::trc("自定义颜色（修改后自动使用“自定义”主题）"))
                    .small()
                    .color(self.prefs.theme.text_muted()),
            );
            let (bg, root, accent) = self.prefs.custom_map_theme.colors();
            let mut rgb_bg = [bg.r(), bg.g(), bg.b()];
            let mut rgb_root = [root.r(), root.g(), root.b()];
            let mut rgb_accent = [accent.r(), accent.g(), accent.b()];
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.label(crate::i18n::trc("背景"));
                changed |= egui::color_picker::color_edit_button_srgb(ui, &mut rgb_bg).changed();
                ui.label(crate::i18n::trc("根节点"));
                changed |= egui::color_picker::color_edit_button_srgb(ui, &mut rgb_root).changed();
                ui.label(crate::i18n::trc("主色"));
                changed |=
                    egui::color_picker::color_edit_button_srgb(ui, &mut rgb_accent).changed();
            });
            if changed {
                self.set_custom_map_colors(
                    ctx,
                    Color32::from_rgb(rgb_bg[0], rgb_bg[1], rgb_bg[2]),
                    Color32::from_rgb(rgb_root[0], rgb_root[1], rgb_root[2]),
                    Color32::from_rgb(rgb_accent[0], rgb_accent[1], rgb_accent[2]),
                );
            }
            ui.label(
                egui::RichText::new(crate::i18n::trc(
                    "导图主题只影响画布与导出配色；界面深浅独立设置",
                ))
                .small()
                .color(self.prefs.theme.text_muted()),
            );
        });
        let mut wrap = self.prefs.auto_wrap;
        if ui.checkbox(&mut wrap, tr(lang, "长文本自动折行")).changed() {
            self.toggle_auto_wrap(ctx);
            ui.close_menu();
        }
        ui.separator();
        if ui
            .checkbox(&mut self.prefs.show_outline, tr(lang, "左侧大纲面板"))
            .changed()
        {
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .checkbox(&mut self.prefs.show_inspector, tr(lang, "右侧样式属性面板"))
            .changed()
        {
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .checkbox(
                &mut self.prefs.show_minimap,
                tr(lang, "右下角缩略图 (Minimap)"),
            )
            .changed()
        {
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .checkbox(
                &mut self.prefs.show_notes_panel,
                crate::i18n::trc("底部常驻备注面板"),
            )
            .changed()
        {
            if !self.prefs.show_notes_panel {
                self.note_panel.drafts.clear();
                self.note_panel.status.clear();
                self.note_panel.link_url.clear();
            }
            self.prefs.save();
            ui.close_menu();
        }
        ui.separator();
        if ui.button(tr(lang, "折叠全部")).clicked() {
            self.set_all_folded(true, ctx);
            ui.close_menu();
        }
        if ui.button(tr(lang, "展开全部")).clicked() {
            self.set_all_folded(false, ctx);
            ui.close_menu();
        }
        if ui
            .button(tr(lang, "逐层收起"))
            .on_hover_text(tr(
                lang,
                "从最外层开始逐层向内收起一层；多次点击直到只剩根节点展开",
            ))
            .clicked()
        {
            self.fold_one_level(ctx);
            ui.close_menu();
        }
        if ui
            .button(tr(lang, "逐层展开"))
            .on_hover_text(tr(
                lang,
                "从最内侧开始逐层向外展开一层；多次点击可逐层展开整张导图",
            ))
            .clicked()
        {
            self.unfold_one_level(ctx);
            ui.close_menu();
        }
        if ui.button(tr(lang, "左右均衡分配")).clicked() {
            self.balance_sides(ctx);
            ui.close_menu();
        }
        ui.separator();
        // T46：层级折叠、仅路径与恢复原状态。
        let has_sel = self
            .selected
            .map(|id| self.map.find(id).is_some())
            .unwrap_or(false);
        ui.menu_button(tr(lang, "层级折叠 (T46)"), |ui| {
            for (label, levels) in [
                (tr(lang, "展开至 1 层"), 1usize),
                (tr(lang, "展开至 2 层"), 2),
                (tr(lang, "展开至 3 层"), 3),
                (tr(lang, "展开至 4 层"), 4),
            ] {
                if ui.button(label).clicked() {
                    self.fold_to_level_cmd(levels, ctx);
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui
                .add_enabled(has_sel, egui::Button::new(tr(lang, "递归展开当前分支")))
                .clicked()
            {
                self.expand_current_recursive(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(has_sel, egui::Button::new(tr(lang, "折叠其他分支")))
                .clicked()
            {
                self.fold_others_cmd(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(has_sel, egui::Button::new(tr(lang, "仅显示当前路径")))
                .clicked()
            {
                self.show_only_path_cmd(ctx);
                ui.close_menu();
            }
            let can_restore = self.fold_restore.is_some() || self.path_only.is_some();
            if ui
                .add_enabled(can_restore, egui::Button::new(tr(lang, "恢复原状态")))
                .clicked()
            {
                self.restore_fold_state_cmd(ctx);
                ui.close_menu();
            }
        });
        ui.menu_button(tr(lang, "专注与只读 (T47)"), |ui| {
            let can_focus = self
                .selected
                .map(|id| id != self.map.root.id && self.map.find(id).is_some())
                .unwrap_or(false);
            if ui
                .add_enabled(
                    can_focus,
                    egui::Button::new(tr(lang, "专注当前节点（临时根）")),
                )
                .clicked()
            {
                self.enter_focus(ctx);
                ui.close_menu();
            }
            let in_focus = self.focus_root.is_some();
            if ui
                .add_enabled(in_focus, egui::Button::new(tr(lang, "上级（临时根上移）")))
                .clicked()
            {
                self.focus_to_parent(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    in_focus,
                    egui::Button::new(tr(lang, "全图 / 退出专注 (Esc)")),
                )
                .clicked()
            {
                self.exit_focus(ctx);
                ui.close_menu();
            }
            if ui.button(tr(lang, "回到根节点 (Home)")).clicked() {
                self.go_home(ctx);
                ui.close_menu();
            }
            ui.separator();
            let mut fullscreen = self.fullscreen;
            if ui
                .checkbox(&mut fullscreen, tr(lang, "全屏 (F11)"))
                .changed()
            {
                self.toggle_fullscreen(ctx);
                ui.close_menu();
            }
            let mut read_only = self.prefs.read_only;
            if ui
                .checkbox(&mut read_only, tr(lang, "只读模式（禁止修改/撤销/保存）"))
                .changed()
            {
                self.toggle_read_only(ctx);
                ui.close_menu();
            }
        });
        if ui
            .selectable_label(self.outline_mode, tr(lang, "独占大纲编辑 (T48)"))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc(crate::i18n::trc(
                    "行内改名、Enter 新增、Tab/Shift+Tab 降/升级、多行粘贴、拖动排序与批量备注",
                )),
            ))
            .clicked()
        {
            self.set_outline_mode(!self.outline_mode, ctx);
            ui.close_menu();
        }

        // T61/T62：命令面板与首选项入口（快捷键来自统一命令表）。
        if ui
            .button(format!(
                "命令面板…{}",
                self.key_hint(CommandId::OpenPalette)
            ))
            .clicked()
        {
            self.open_command_palette();
            ui.close_menu();
        }
        if ui
            .button(format!(
                "首选项…{}",
                self.key_hint(CommandId::OpenPreferences)
            ))
            .clicked()
        {
            self.open_preferences();
            ui.close_menu();
        }
    }

    // -----------------------------------------------------------------------
    // 浮动搜索条（Ctrl+F）
    // -----------------------------------------------------------------------

    pub(crate) fn search_bar(&mut self, ctx: &Context) {
        let lang = self.ui_lang();
        egui::Area::new(egui::Id::new("search_bar"))
            .anchor(Align2::RIGHT_TOP, Vec2::new(-16.0, 42.0))
            .show(ctx, |ui| {
                egui::Frame::window(ui.style()).show(ui, |ui| {
                    // 限制搜索条最大宽度，避免长结果标签把浮窗无限撑宽（T22）。
                    ui.set_max_width(560.0);
                    let muted = self.prefs.theme.text_muted();
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "查找："));
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search.query)
                                .desired_width(190.0)
                                .hint_text(tr(lang, "搜索标题或备注…")),
                        );
                        if self.search.focus_input {
                            resp.request_focus();
                            self.search.focus_input = false;
                        }
                        if resp.changed() {
                            self.search.confirm_lossy = false;
                            self.refresh_search(true);
                        }
                        let scope_before = self.search.scope;
                        egui::ComboBox::from_id_salt("search_scope")
                            .selected_text(match self.search.scope {
                                SearchScope::Both => tr(lang, "标题+备注"),
                                SearchScope::Title => tr(lang, "仅标题"),
                                SearchScope::Note => tr(lang, "仅备注"),
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.search.scope,
                                    SearchScope::Both,
                                    tr(lang, "标题+备注"),
                                );
                                ui.selectable_value(
                                    &mut self.search.scope,
                                    SearchScope::Title,
                                    tr(lang, "仅标题"),
                                );
                                ui.selectable_value(
                                    &mut self.search.scope,
                                    SearchScope::Note,
                                    tr(lang, "仅备注"),
                                );
                            });
                        if self.search.scope != scope_before {
                            self.search.confirm_lossy = false;
                            self.refresh_search(true);
                        }
                        // T22：查找范围（整图 / 当前分支，当前分支含折叠隐藏后代）
                        let range_before = self.search.range;
                        egui::ComboBox::from_id_salt("search_range")
                            .width(80.0)
                            .selected_text(self.search.range.label())
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.search.range,
                                    SearchRange::WholeMap,
                                    tr(lang, "整图"),
                                );
                                ui.selectable_value(
                                    &mut self.search.range,
                                    SearchRange::Branch,
                                    tr(lang, "当前分支"),
                                );
                            });
                        if self.search.range != range_before {
                            self.search.confirm_lossy = false;
                            self.refresh_search(true);
                        }
                        let enter = resp.has_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
                        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
                        if enter {
                            let shift = ctx.input(|i| i.modifiers.shift);
                            self.search_step(!shift);
                        }
                        if esc {
                            // T22：Esc 与 ×/顶栏关闭一致，恢复搜索前的折叠状态。
                            self.close_search();
                        }

                        let count_text = if self.search.error.is_some() {
                            tr(lang, "表达式错误").to_string()
                        } else if self.search.query.trim().is_empty() {
                            "0/0".to_string()
                        } else if self.search.matches.is_empty() {
                            tr(lang, "无匹配").to_string()
                        } else {
                            if lang == UiLocale::En {
                                format!(
                                    "{}/{} · {} matches",
                                    self.search.current + 1,
                                    self.search.matches.len(),
                                    self.search.occurrences
                                )
                            } else {
                                crate::ui_fmt!(
                                    "{}/{} · {} 处",
                                    self.search.current + 1,
                                    self.search.matches.len(),
                                    self.search.occurrences
                                )
                            }
                        };
                        ui.label(
                            egui::RichText::new(count_text)
                                .color(self.prefs.theme.text_muted())
                                .small(),
                        );

                        if ui
                            .add_enabled(!self.search.matches.is_empty(), egui::Button::new("↑"))
                            .on_hover_text(tr(lang, "上一个 (Shift+Enter)"))
                            .clicked()
                        {
                            self.search_step(false);
                        }
                        if ui
                            .add_enabled(!self.search.matches.is_empty(), egui::Button::new("↓"))
                            .on_hover_text(tr(lang, "下一个 (Enter)"))
                            .clicked()
                        {
                            self.search_step(true);
                        }
                        // T22：结果列表开关；关闭列表时恢复临时展开的折叠状态。
                        let results_open = self.search.show_results;
                        let results_label = if results_open {
                            tr(lang, "隐藏结果").to_string()
                        } else if lang == UiLocale::En {
                            format!("Results ({})", self.search.matches.len())
                        } else {
                            crate::ui_fmt!("结果({})", self.search.matches.len())
                        };
                        if ui
                            .selectable_label(results_open, results_label)
                            .on_hover_text(tr(lang, "显示/隐藏匹配结果列表；点击条目可跳转"))
                            .clicked()
                        {
                            self.set_search_results_visible(!results_open);
                        }
                        if ui.button("×").on_hover_text(tr(lang, "关闭 (Esc)")).clicked() {
                            self.close_search();
                        }
                    });
                    // T22：高级查找选项行（区分大小写 / 正则 / 当前分支提示）
                    ui.horizontal(|ui| {
                        let case_before = self.search.case_sensitive;
                        let regex_before = self.search.regex;
                        ui.checkbox(&mut self.search.case_sensitive, tr(lang, "区分大小写"))
                            .on_hover_text(tr(lang, "字面量与正则均按大小写精确匹配"));
                        ui.checkbox(&mut self.search.regex, tr(lang, "正则"))
                            .on_hover_text(if lang == UiLocale::En {
                                crate::i18n::trc("Match with a regular expression, e.g. ^报告\\d+$; invalid patterns show an error")
                            } else {
                                crate::i18n::trc("按正则表达式匹配，例如 ^报告\\d+$；非法表达式会提示")
                            });
                        // T72：拼音与简繁匹配、结果自然排序（均为可选增强，不修改原文）。
                        let pinyin_before = self.search.pinyin;
                        ui.checkbox(&mut self.search.pinyin, tr(lang, "拼音"))
                            .on_hover_text(tr(lang, "全拼与首字母均可匹配：如 xmgl 可找到“项目管理”；仅字面量模式生效"));
                        let traditional_before = self.search.traditional;
                        ui.checkbox(&mut self.search.traditional, tr(lang, "简繁"))
                            .on_hover_text(tr(lang, "简繁匹配：查询与文本统一按简体比较，不修改原文"));
                        let natural_before = self.search.natural_sort;
                        ui.checkbox(&mut self.search.natural_sort, tr(lang, "自然排序"))
                            .on_hover_text(tr(lang, "结果按标题自然排序（拼音序，数字段按数值）"));
                        if case_before != self.search.case_sensitive
                            || regex_before != self.search.regex
                            || pinyin_before != self.search.pinyin
                            || traditional_before != self.search.traditional
                            || natural_before != self.search.natural_sort
                        {
                            self.search.confirm_lossy = false;
                            self.refresh_search(true);
                        }
                        if self.search.range == SearchRange::Branch {
                            let branch_label = match self
                                .search
                                .branch_root
                                .and_then(|id| self.map.find(id))
                            {
                                Some(node) => {
                                    let mut title = node_title_plain(node)
                                        .replace(['\n', '\r'], " ")
                                        .trim()
                                        .to_string();
                                    if title.is_empty() {
                                        title = tr(lang, "（无标题）").to_string();
                                    }
                                    if title.chars().count() > 14 {
                                        title = title.chars().take(13).collect::<String>() + "…";
                                    }
                                    if lang == UiLocale::En {
                                        format!("Branch: {title}")
                                    } else {
                                        crate::ui_fmt!("分支：{title}")
                                    }
                                }
                                None => {
                                    if lang == UiLocale::En {
                                        "Branch: whole map (no valid selection)".to_string()
                                    } else {
                                        crate::i18n::trc("分支：整图（无有效主选）").to_string()
                                    }
                                }
                            };
                            ui.label(
                                egui::RichText::new(branch_label)
                                    .color(muted)
                                    .small(),
                            );
                        }
                    });
                    // T22：非法正则等错误明确显示在搜索栏内，不显示旧匹配。
                    if let Some(error) = self.search.error.clone() {
                        ui.colored_label(
                            Color32::from_rgb(0xdc, 0x26, 0x26),
                            crate::i18n::tt(&error),
                        );
                    }
                    if self.search.open && self.search.replace_open {
                        ui.horizontal(|ui| {
                            ui.label(tr(lang, "替换："));
                            let replace_resp = ui.add(
                                egui::TextEdit::singleline(&mut self.search.replace)
                                    .desired_width(190.0)
                                    .hint_text(tr(lang, "替换为…")),
                            );
                            if replace_resp.changed() {
                                self.search.confirm_lossy = false;
                            }
                            let can_replace = !self.search.query.trim().is_empty()
                                && !self.search.matches.is_empty()
                                && !self.replace_blocked()
                                && !self.prefs.read_only
                                && !self.replace_advanced_disabled();
                            let allow_lossy = self.search.confirm_lossy;
                            let current_label = if allow_lossy {
                                tr(lang, "确认替换当前")
                            } else {
                                tr(lang, "替换当前")
                            };
                            if ui
                                .add_enabled(can_replace, egui::Button::new(current_label))
                                .on_hover_text(tr(lang, "只替换当前命中节点中的第一处"))
                                .clicked()
                            {
                                self.replace_current(ctx, allow_lossy);
                            }
                            let all_label = if allow_lossy {
                                tr(lang, "确认全部替换")
                            } else {
                                tr(lang, "全部替换")
                            };
                            if ui
                                .add_enabled(can_replace, egui::Button::new(all_label))
                                .on_hover_text(tr(lang, "替换当前范围内的全部出现，一步撤销"))
                                .clicked()
                            {
                                self.replace_all(ctx, allow_lossy);
                            }
                        });
                        // T22：高级模式下替换规则与当前查找不一致，明确禁用提示。
                        if self.replace_advanced_disabled() {
                            ui.colored_label(
                                Color32::from_rgb(0xd9, 0x77, 0x06),
                                crate::i18n::trc("高级查找（正则/区分大小写/当前分支）启用时替换不可用；请切回“整图 + 不区分大小写 + 字面量”。"),
                            );
                        }
                        if self.prefs.read_only {
                            ui.colored_label(
                                Color32::from_rgb(0xd9, 0x77, 0x06),
                                crate::i18n::trc("只读模式：查找仍可用，替换已禁用。"),
                            );
                        }
                        if self.search.confirm_lossy {
                            ui.colored_label(
                                Color32::from_rgb(0xd9, 0x77, 0x06),
                                crate::i18n::trc("部分命中含富文本标题或带格式备注，继续替换将只保留纯文本；请再次点击「确认…」按钮。"),
                            );
                        }
                    }
                    // T22：结果列表（虚拟滚动 + 最大高度，匹配很多时也不卡死、不无限撑高）
                    if self.search.show_results && !self.search.query.trim().is_empty() {
                        if self.search.error.is_none() && self.search.matches.is_empty() {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("没有匹配的节点"))
                                    .color(muted)
                                    .small(),
                            );
                        } else if !self.search.matches.is_empty() {
                            ui.separator();
                            let total = self.search.matches.len();
                            let current = self.search.current.min(total.saturating_sub(1));
                            let row_height =
                                ui.text_style_height(&egui::TextStyle::Body)
                                    + ui.spacing().item_spacing.y;
                            let scroll_to_current = self.search.scroll_to_current;
                            let mut goto: Option<usize> = None;
                            {
                                let search = &self.search;
                                egui::ScrollArea::vertical()
                                    .id_salt("search_results")
                                    .max_height(220.0)
                                    .max_width(540.0)
                                    .auto_shrink([false, true])
                                    .show_rows(ui, row_height, total, |ui, row_range| {
                                        for i in row_range {
                                            let label = search
                                                .labels
                                                .get(i)
                                                .map(String::as_str)
                                                .unwrap_or(tr(lang, "（无标题）"));
                                            let item = ui.selectable_label(
                                                i == current,
                                                format!("{}. {}", i + 1, label),
                                            );
                                            if i == current && scroll_to_current {
                                                item.scroll_to_me(Some(egui::Align::Center));
                                            }
                                            if item.clicked() {
                                                goto = Some(i);
                                            }
                                        }
                                    });
                            }
                            self.search.scroll_to_current = false;
                            if let Some(i) = goto {
                                self.search.current = i;
                                if let Some(&id) = self.search.matches.get(i) {
                                    self.search_jump_to(id);
                                }
                            }
                        }
                    }
                });
            });
    }

    // -----------------------------------------------------------------------
    // 条件过滤窗口（T23）
    // -----------------------------------------------------------------------

    pub(crate) fn filter_window(&mut self, ctx: &Context) {
        let muted = self.prefs.theme.text_muted();
        let mut open = self.filter.open;
        let mut action: Option<FilterPanelAction> = None;
        egui::Window::new(crate::i18n::trc("条件过滤"))
            .open(&mut open)
            .resizable(true)
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(
                        crate::i18n::trc("按图标、颜色、时间、属性、文字或当前选区筛选；支持单个/整体 NOT、显示后代与视图展开。"),
                    )
                    .small()
                    .color(muted),
                );
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("组合逻辑："));
                    ui.selectable_value(
                        &mut self.filter.logic,
                        FilterLogic::And,
                        crate::i18n::trc("AND（全部满足）"),
                    );
                    ui.selectable_value(&mut self.filter.logic, FilterLogic::Or, crate::i18n::trc("OR（任一满足）"));
                });
                ui.checkbox(
                    &mut self.filter.negate,
                    crate::i18n::trc("NOT：取反整个过滤结果"),
                )
                .on_hover_text(crate::i18n::trc(
                    "对 AND/OR 组合后的整体结果取反；单个条件取反请用条件行的 NOT",
                ));
                ui.checkbox(
                    &mut self.filter.show_descendants,
                    crate::i18n::trc("显示匹配项的后代"),
                )
                .on_hover_text(crate::i18n::trc(
                    "匹配节点的后代也显示（FreeMind Show Descendants）；祖先仍显示",
                ));
                ui.checkbox(
                    &mut self.filter.unfold_ancestors,
                    crate::i18n::trc("展开过滤节点（仅视图）"),
                )
                .on_hover_text(crate::i18n::trc(
                    "在视图层临时展开过滤祖先/匹配节点；不修改文档折叠、脏标记或撤销栈",
                ));
                ui.separator();
                ui.label(
                    egui::RichText::new(crate::ui_fmt!("条件（{} 项）", self.filter.conditions.len()))
                        .strong(),
                );
                let mut remove_index: Option<usize> = None;
                let mut toggle_not_index: Option<usize> = None;
                for (i, condition) in self.filter.conditions.iter_mut().enumerate() {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            let is_not = matches!(condition, FilterCondition::Not(_));
                            if ui
                                .selectable_label(is_not, "NOT")
                                .on_hover_text(crate::i18n::trc("取反该条件（NOT）"))
                                .clicked()
                            {
                                toggle_not_index = Some(i);
                            }
                            if let FilterCondition::Not(inner) = &*condition {
                                ui.label(format!(
                                    "{} · NOT · {}",
                                    i + 1,
                                    inner.kind_label()
                                ));
                            } else {
                                ui.label(format!("{} · {}", i + 1, condition.kind_label()));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button(crate::i18n::trc("删除")).clicked() {
                                        remove_index = Some(i);
                                    }
                                },
                            );
                        });
                        if matches!(
                            condition,
                            FilterCondition::Text { .. }
                                | FilterCondition::IconNotContained { .. }
                                | FilterCondition::AttributeNotExists { .. }
                                | FilterCondition::AttributeCompare { .. }
                                | FilterCondition::Selected
                        ) {
                            filter_condition_editor_ui(ui, condition, i, 0);
                        } else {
                            match condition {
                            FilterCondition::Icon { icon } => {
                                let selected = if icon.trim() == "*" {
                                    crate::i18n::trc("任意图标").to_string()
                                } else if icon.trim().is_empty() {
                                    crate::i18n::trc("选择图标…").to_string()
                                } else {
                                    icon.clone()
                                };
                                egui::ComboBox::from_id_salt(("filter_icon", i))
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
                            FilterCondition::Color { field, hex } => {
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_id_salt(("filter_color_field", i))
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
                                    egui::ComboBox::from_id_salt(("filter_time_field", i))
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
                                    egui::ComboBox::from_id_salt(("filter_time_op", i))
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
                            FilterCondition::Not(inner) => {
                                ui.label(crate::i18n::trc("NOT：对子条件取反"));
                                match inner.as_mut() {
                                    FilterCondition::Group { logic, conditions } => {
                                        filter_group_summary_ui(ui, *logic, conditions, 1);
                                    }
                                    other => filter_condition_editor_ui(ui, other, i, 1),
                                }
                            }
                            FilterCondition::Group { logic, conditions } => {
                                filter_group_summary_ui(ui, *logic, conditions, 1);
                            }
                            _ => {}
                        }
                        }
                    });
                }
                if let Some(index) = remove_index {
                    if index < self.filter.conditions.len() {
                        self.filter.conditions.remove(index);
                    }
                }
                if let Some(index) = toggle_not_index {
                    if let Some(slot) = self.filter.conditions.get_mut(index) {
                        let current =
                            std::mem::replace(slot, FilterCondition::Selected);
                        *slot = match current {
                            FilterCondition::Not(inner) => *inner,
                            other => FilterCondition::Not(Box::new(other)),
                        };
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button(crate::i18n::trc("＋ 图标条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Icon {
                            icon: "idea".to_string(),
                        });
                    }
                    if ui.button(crate::i18n::trc("＋ 颜色条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Color {
                            field: FilterColorField::Text,
                            hex: "#ff0000".to_string(),
                        });
                    }
                    if ui.button(crate::i18n::trc("＋ 时间条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Time {
                            field: FilterTimeField::Modified,
                            op: FilterTimeOp::WithinDays,
                            days: 7,
                        });
                    }
                    if ui.button(crate::i18n::trc("＋ 属性条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Attribute {
                            key: String::new(),
                            value: None,
                        });
                    }
                    if ui.button(crate::i18n::trc("＋ 文字条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Text {
                            op: FilterCompareOp::Contains,
                            value: String::new(),
                            ignore_case: false,
                        });
                    }
                    if ui.button(crate::i18n::trc("＋ 图标不含")).clicked() {
                        self.filter.conditions
                            .push(FilterCondition::IconNotContained {
                                icon: "idea".to_string(),
                            });
                    }
                    if ui.button(crate::i18n::trc("＋ 属性不存在")).clicked() {
                        self.filter.conditions
                            .push(FilterCondition::AttributeNotExists {
                                key: String::new(),
                            });
                    }
                    if ui.button(crate::i18n::trc("＋ 属性比较")).clicked() {
                        self.filter.conditions
                            .push(FilterCondition::AttributeCompare {
                                key: String::new(),
                                op: FilterCompareOp::Eq,
                                value: String::new(),
                                ignore_case: false,
                            });
                    }
                    if ui.button(crate::i18n::trc("＋ 选区条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Selected);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::trc("应用过滤")).clicked() {
                        action = Some(FilterPanelAction::Apply);
                    }
                    if ui
                        .add_enabled(self.filter.active, egui::Button::new(crate::i18n::trc("清除过滤")))
                        .clicked()
                    {
                        action = Some(FilterPanelAction::Clear);
                    }
                    if ui
                        .add_enabled(
                            self.filter.active && !self.filter.matches.is_empty(),
                            egui::Button::new(crate::i18n::trc("选中全部匹配")),
                        )
                        .clicked()
                    {
                        action = Some(FilterPanelAction::SelectMatches);
                    }
                });
                let status = if self.filter.active {
                    if self.filter.matches.is_empty() {
                        crate::i18n::trc("已生效：没有匹配节点（仅显示根节点）；可调整条件后重新应用或清除。")
                            .to_string()
                    } else {
                        crate::ui_fmt!(
                            "已生效：{} 个匹配节点（批处理只作用于当前明确选中的节点）。",
                            self.filter.matches.len()
                        )
                    }
                } else {
                    crate::i18n::trc("未应用过滤（编辑条件后点击“应用过滤”）。").to_string()
                };
                ui.label(egui::RichText::new(status).small().color(muted));
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(crate::i18n::trc("加载 .mmfilter…"))
                        .on_hover_text(crate::i18n::trc(
                            "加载 FreeMind 1.0.1 条件过滤文件；损坏文件不修改当前过滤",
                        ))
                        .clicked()
                    {
                        action = Some(FilterPanelAction::LoadMmfilter);
                    }
                    if ui
                        .button(crate::i18n::trc("保存 .mmfilter…"))
                        .on_hover_text(crate::i18n::trc(
                            "导出当前条件为 FreeMind .mmfilter（不含选区/颜色/时间条件）",
                        ))
                        .clicked()
                    {
                        action = Some(FilterPanelAction::SaveMmfilter);
                    }
                    ui.label(
                        egui::RichText::new(crate::i18n::trc(
                            "FreeMind .mmfilter 仅含文字/图标/属性与 AND-OR/NOT；选区、颜色、时间请用本应用预设。",
                        ))
                        .small()
                        .color(muted),
                    );
                });
                ui.separator();
                ui.label(egui::RichText::new(crate::i18n::trc("保存预设")).strong());
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter.preset_name)
                            .desired_width(150.0)
                            .hint_text(crate::i18n::trc("预设名称")),
                    );
                    let name = self.filter.preset_name.trim().to_string();
                    let can_save = !name.is_empty() && !self.filter.conditions.is_empty();
                    if ui
                        .add_enabled(can_save, egui::Button::new(crate::i18n::trc("保存预设")))
                        .clicked()
                    {
                        action = Some(FilterPanelAction::SavePreset(name));
                    }
                });
                if self.prefs.filter_presets.is_empty() {
                    ui.label(egui::RichText::new(crate::i18n::trc("暂无保存的预设")).small().color(muted));
                } else {
                    let presets: Vec<(String, String)> = self
                        .prefs
                        .filter_presets
                        .iter()
                        .map(|preset| {
                            let summary: Vec<String> =
                                preset.conditions.iter().map(|c| c.summary()).collect();
                            let mut flags = String::new();
                            if preset.negate {
                                flags.push_str("NOT ");
                            }
                            if preset.show_descendants {
                                flags.push_str(crate::i18n::trc("显示匹配项的后代"));
                                flags.push(' ');
                            }
                            if preset.unfold_ancestors {
                                flags.push_str(crate::i18n::trc("展开过滤节点（仅视图）"));
                                flags.push(' ');
                            }
                            (
                                preset.name.clone(),
                                format!(
                                    "{}{} · {} · {}",
                                    flags,
                                    preset.logic.label(),
                                    preset.conditions.len(),
                                    summary.join("；")
                                ),
                            )
                        })
                        .collect();
                    for (name, summary) in presets {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{name}：{summary}")).small(),
                            );
                            if ui.small_button(crate::i18n::trc("加载")).clicked() {
                                action = Some(FilterPanelAction::LoadPreset(name.clone()));
                            }
                            if ui.small_button(crate::i18n::trc("删除")).clicked() {
                                action = Some(FilterPanelAction::DeletePreset(name.clone()));
                            }
                        });
                    }
                }
            });
        self.filter.open = open;
        match action {
            Some(FilterPanelAction::Apply) => {
                self.apply_filter(ctx);
            }
            Some(FilterPanelAction::Clear) => self.clear_filter(ctx),
            Some(FilterPanelAction::SelectMatches) => self.select_all_filter_matches(ctx),
            Some(FilterPanelAction::SavePreset(name)) => {
                self.save_filter_preset(&name, ctx);
            }
            Some(FilterPanelAction::LoadPreset(name)) => {
                self.load_filter_preset(&name, ctx);
            }
            Some(FilterPanelAction::DeletePreset(name)) => {
                self.delete_filter_preset(&name, ctx);
            }
            Some(FilterPanelAction::LoadMmfilter) => {
                self.load_filter_mmfilter_dialog(ctx);
            }
            Some(FilterPanelAction::SaveMmfilter) => {
                self.save_filter_mmfilter_dialog(ctx);
            }
            None => {}
        }
    }

    // -----------------------------------------------------------------------
    // 左侧大纲面板
    // -----------------------------------------------------------------------

    /// 获取大纲展开行（必要时按 `map_rev`/投影身份/根节点重建缓存），返回行数组与稳定行宽估计。
    ///
    /// T46/T47：侧栏大纲展示当前显示图（专注临时根/仅路径投影；无投影时为完整地图），
    /// 只展开可见节点：折叠节点自身保留、后代不展开，T23 过滤隐藏子树跳过。行数据跨帧复用，
    /// 地图或投影变化时整表重建一次；每帧渲染交给 `ScrollArea::show_rows` 做视口虚拟化。
    fn outline_rows(&mut self) -> (Arc<Vec<OutlineRow>>, f32) {
        let root_id = self
            .view_projection
            .as_ref()
            .map(|m| m.root.id)
            .unwrap_or(self.map.root.id);
        let stale = !matches!(
            &self.outline_cache,
            Some(cache)
                if cache.map_rev == self.map_rev
                    && cache.root_id == root_id
                    && cache.focus_root == self.focus_root
                    && cache.path_only == self.path_only
        );
        if stale {
            let mut rows = if self.layout_rev == self.map_rev {
                Vec::with_capacity(self.cached_visible_nodes)
            } else {
                Vec::new()
            };
            let display_root = self
                .view_projection
                .as_ref()
                .map(|m| &m.root)
                .unwrap_or(&self.map.root);
            collect_outline_rows(display_root, 0, &mut rows);
            // 估算最大行宽：缩进 + 折叠按钮/占位点 + 标签（与默认字号一致的宽松估计）。
            // 仅用于稳定横向滚动范围，不参与命中测试或导出。
            let max_row_width = outline_max_row_width(&rows);
            self.outline_cache = Some(OutlineCache {
                map_rev: self.map_rev,
                focus_root: self.focus_root,
                path_only: self.path_only,
                root_id,
                rows: Arc::new(rows),
                max_row_width,
            });
        }
        match &self.outline_cache {
            Some(cache) => (Arc::clone(&cache.rows), cache.max_row_width),
            None => (Arc::new(Vec::new()), 0.0),
        }
    }

    /// 独占大纲编辑列表的可见行缓存（T48/T49）：始终基于完整地图（与 `outline_visible_ids`
    /// 的全图语义一致；专注/仅路径投影只影响画布与侧栏大纲，不改变编辑列表范围）。
    /// 复用 `outline_cache`，缓存键包含投影身份 None/None 与根节点，与投影态侧栏缓存互不覆盖。
    fn outline_editor_rows(&mut self) -> Arc<Vec<OutlineRow>> {
        let root_id = self.map.root.id;
        let stale = !matches!(
            &self.outline_cache,
            Some(cache)
                if cache.map_rev == self.map_rev
                    && cache.root_id == root_id
                    && cache.focus_root.is_none()
                    && cache.path_only.is_none()
        );
        if stale {
            let capacity = if self.layout_rev == self.map_rev {
                self.cached_visible_nodes
            } else {
                0
            };
            let mut rows = Vec::with_capacity(capacity);
            collect_outline_rows(&self.map.root, 0, &mut rows);
            let max_row_width = outline_max_row_width(&rows);
            self.outline_cache = Some(OutlineCache {
                map_rev: self.map_rev,
                focus_root: None,
                path_only: None,
                root_id,
                rows: Arc::new(rows),
                max_row_width,
            });
        }
        Arc::clone(&self.outline_cache.as_ref().unwrap().rows)
    }

    pub(crate) fn outline_panel(&mut self, ctx: &Context) {
        let mut outline_click: Option<(NodeId, bool, bool)> = None;
        let mut toggle_fold_id: Option<NodeId> = None;
        let selected_ids = self.selected_ids();
        let muted = self.prefs.theme.text_muted();
        // T69：行列表按投影身份/地图版本/根节点缓存；每帧只渲染视口内的可见行。
        let (rows, max_row_width) = self.outline_rows();

        egui::SidePanel::left("outline_panel")
            .resizable(true)
            .default_width(230.0)
            .min_width(160.0)
            .max_width(420.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(crate::i18n::trc("大纲视图"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button("×")
                            .on_hover_text(crate::i18n::trc("关闭大纲面板"))
                            .clicked()
                        {
                            self.prefs.show_outline = false;
                            self.prefs.save();
                        }
                    });
                });
                ui.separator();
                if rows.is_empty() {
                    return;
                }
                // 固定行高：折叠按钮/可点选标签/占位点的最大自然高度，所有行等高，
                // 虚拟滚动按行号定位才与实际绘制位置一致。
                let row_height = (ui.text_style_height(&egui::TextStyle::Button)
                    + 2.0 * ui.spacing().button_padding.y)
                    .max(ui.text_style_height(&egui::TextStyle::Body))
                    .max(ui.spacing().interact_size.y);
                let row_width = max_row_width.max(ui.available_width());
                egui::ScrollArea::both().id_salt("outline_rows").show_rows(
                    ui,
                    row_height,
                    rows.len(),
                    |ui, row_range| {
                        for i in row_range {
                            let row = &rows[i];
                            #[cfg(test)]
                            OUTLINE_RENDERED_ROWS.with(|c| c.set(c.get() + 1));
                            ui.allocate_ui_with_layout(
                                Vec2::new(row_width, row_height),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    // 标签不换行：超长内容横向扩展（保留 ScrollArea::both 的
                                    // 横向滚动），避免多行文本撑高行导致虚拟滚动错位。
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                    // 交互高度与行高一致，使可点选标签的自然高度 = row_height。
                                    ui.spacing_mut().interact_size.y = row_height;
                                    ui.add_space(row.depth as f32 * 14.0);
                                    if row.has_children {
                                        let arrow = if row.folded { "▸" } else { "▾" };
                                        if ui.small_button(arrow).clicked() {
                                            toggle_fold_id = Some(row.id);
                                        }
                                    } else {
                                        ui.label(egui::RichText::new("·").color(muted));
                                    }
                                    let is_sel = selected_ids.contains(&row.id);
                                    if ui.selectable_label(is_sel, &row.label).clicked() {
                                        let mods = ui.input(|i| i.modifiers);
                                        outline_click = Some((row.id, mods.command, mods.shift));
                                    }
                                },
                            );
                        }
                    },
                );
            });

        if let Some(id) = toggle_fold_id {
            self.select_only(id);
            self.toggle_fold(ctx);
        }
        if let Some((id, command, shift)) = outline_click {
            if command {
                self.toggle_select_node(id);
            } else if shift {
                self.select_range_to(id);
            } else {
                self.jump_to_node(id);
            }
        }
    }

    /// 专注模式面包屑与“上级/全图/退出”工具条（T47）。
    pub(crate) fn focus_bar(&mut self, ctx: &Context) {
        let Some(current) = self.focus_root else {
            return;
        };
        let crumbs = self.focus_breadcrumb();
        let mut jump: Option<NodeId> = None;
        let mut action: Option<&'static str> = None;
        egui::TopBottomPanel::top("focus_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong(crate::i18n::trc("专注："));
                for (i, (id, text)) in crumbs.iter().enumerate() {
                    if i > 0 {
                        ui.label("›");
                    }
                    let first = text.lines().next().unwrap_or("").trim();
                    let label = if first.is_empty() {
                        crate::i18n::trc("（空节点）").to_string()
                    } else if first.chars().count() > 12 {
                        let mut s: String = first.chars().take(12).collect();
                        s.push('…');
                        s
                    } else {
                        first.to_string()
                    };
                    if ui
                        .selectable_label(*id == current, label)
                        .on_hover_text(if text.trim().is_empty() {
                            crate::i18n::trc("（空节点）").to_string()
                        } else {
                            text.clone()
                        })
                        .clicked()
                        && *id != current
                    {
                        jump = Some(*id);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::i18n::trc("退出专注 (Esc)")).clicked() {
                        action = Some("exit");
                    }
                    if ui.button(crate::i18n::trc("全图")).clicked() {
                        action = Some("all");
                    }
                    let can_parent = self.map.parent_of(current).is_some();
                    if ui
                        .add_enabled(can_parent, egui::Button::new(crate::i18n::trc("上级")))
                        .on_hover_text(crate::i18n::trc("临时根上移到父节点；父节点为根时退出专注"))
                        .clicked()
                    {
                        action = Some("parent");
                    }
                });
            });
        });
        if let Some(id) = jump {
            self.focus_jump(id, ctx);
        }
        match action {
            Some("exit") | Some("all") => self.exit_focus(ctx),
            Some("parent") => self.focus_to_parent(ctx),
            _ => {}
        }
    }

    /// 独占大纲编辑界面（T48/T49）：行内改名、Enter 新增、Tab/Shift+Tab 升降级、
    /// 多行粘贴、拖动排序、与画布同步的多选/折叠/撤销栈，以及批量备注。
    pub(crate) fn outline_editor_ui(&mut self, ui: &mut Ui, ctx: &Context) {
        let muted = self.prefs.theme.text_muted();

        // --- 1) 编辑中拦截 Enter/Tab/Shift+Tab/Esc，避免 TextEdit 自行处理 ---
        let editing_id_at_start = self.editing.as_ref().map(|e| e.id);
        let mut key_enter = false;
        let mut key_tab: i8 = 0; // 1 = Tab 降一级，-1 = Shift+Tab 升一级
        let mut key_esc = false;
        if editing_id_at_start.is_some() {
            let ime_active =
                ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))));
            if !ime_active {
                let (enter, tab, backtab, esc) = ctx.input(|i| {
                    (
                        i.key_pressed(Key::Enter)
                            && !i.modifiers.shift
                            && !i.modifiers.command
                            && !i.modifiers.alt,
                        i.key_pressed(Key::Tab)
                            && !i.modifiers.shift
                            && !i.modifiers.command
                            && !i.modifiers.alt,
                        i.key_pressed(Key::Tab)
                            && i.modifiers.shift
                            && !i.modifiers.command
                            && !i.modifiers.alt,
                        i.key_pressed(Key::Escape),
                    )
                });
                if enter {
                    ctx.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, Key::Enter);
                    });
                    key_enter = true;
                }
                if tab || backtab {
                    ctx.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, Key::Tab);
                        i.consume_key(egui::Modifiers::SHIFT, Key::Tab);
                    });
                    key_tab = if tab { 1 } else { -1 };
                }
                if esc {
                    ctx.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, Key::Escape);
                    });
                    key_esc = true;
                }
            }
        }

        // --- 2) 非编辑状态下的多行粘贴、键盘动作 ---
        let not_editing = self.editing.is_none();
        let keyboard_free = !ctx.wants_keyboard_input();
        let paste_text = if not_editing && keyboard_free {
            ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Paste(s) => Some(s.clone()),
                    _ => None,
                })
            })
        } else {
            None
        };
        if paste_text.is_some() {
            ctx.input_mut(|i| {
                i.events.retain(|e| !matches!(e, egui::Event::Paste(_)));
            });
        }
        let mut plain_enter = false;
        let mut plain_f2 = false;
        let mut plain_delete = false;
        let mut plain_esc = false;
        let mut ctrl_z = false;
        let mut ctrl_y = false;
        let mut ctrl_a = false;
        let mut ctrl_c = false;
        let mut ctrl_x = false;
        let mut ctrl_d = false;
        if not_editing && keyboard_free {
            ctx.input(|i| {
                let ctrl = i.modifiers.command;
                let shift = i.modifiers.shift;
                if !ctrl && !i.modifiers.alt {
                    if i.key_pressed(Key::Enter) && !shift {
                        plain_enter = true;
                    }
                    if i.key_pressed(Key::F2) {
                        plain_f2 = true;
                    }
                    if i.key_pressed(Key::Delete) {
                        plain_delete = true;
                    }
                    if i.key_pressed(Key::Escape) {
                        plain_esc = true;
                    }
                }
                if ctrl {
                    if i.key_pressed(Key::Z) {
                        if shift {
                            ctrl_y = true;
                        } else {
                            ctrl_z = true;
                        }
                    }
                    if i.key_pressed(Key::Y) {
                        ctrl_y = true;
                    }
                    if i.key_pressed(Key::A) && !shift {
                        ctrl_a = true;
                    }
                    if i.key_pressed(Key::C) && !shift {
                        ctrl_c = true;
                    }
                    if i.key_pressed(Key::X) && !shift {
                        ctrl_x = true;
                    }
                    if i.key_pressed(Key::D) && !shift {
                        ctrl_d = true;
                    }
                }
            });
        }

        // --- 3) 标题与批量操作工具条 ---
        let mut back_to_canvas = false;
        let mut toggle_batch_note = false;
        let mut apply_note = false;
        ui.horizontal(|ui| {
            ui.strong(crate::i18n::trc("独占大纲编辑"));
            if ui
                .button(crate::i18n::trc("返回画布 (Esc)"))
                .on_hover_text(crate::i18n::trc("回到画布；画布 Tab 仍添加子节点"))
                .clicked()
            {
                back_to_canvas = true;
            }
            ui.label(
                egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                    "双击/F2 改名 · Enter 新增 · Tab 降级 / Shift+Tab 升级 · 多行粘贴 · 拖动行排序",
                )))
                .color(muted)
                .small(),
            );
            if self.filter.active {
                ui.label(
                    egui::RichText::new(crate::ui_fmt!(
                        "已按条件过滤（{} 个匹配隐藏其余）",
                        self.filter.matches.len()
                    ))
                    .color(Color32::from_rgb(0xd9, 0x77, 0x06))
                    .small(),
                );
            }
        });
        let selected_ids = self.selected_ids();
        let selected_count = selected_ids.len();
        ui.horizontal(|ui| {
            if self.prefs.read_only {
                ui.label(
                    egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                        "只读模式：只能查看/选择，不能改名或改备注",
                    )))
                    .color(Color32::from_rgb(0xd9, 0x77, 0x06)),
                );
            }
            ui.label(crate::ui_fmt!("已选 {selected_count} 个节点"));
            if ui
                .selectable_label(self.outline_batch_note_open, crate::i18n::trc("批量备注…"))
                .on_hover_text(crate::i18n::trc(crate::i18n::trc(
                    "为当前选中的全部节点设置同一备注（一次撤销）",
                )))
                .clicked()
            {
                toggle_batch_note = true;
            }
            if self.outline_batch_note_open {
                if ui
                    .button(crate::ui_fmt!("应用备注到 {selected_count} 个节点"))
                    .clicked()
                {
                    apply_note = true;
                }
                if ui.small_button(crate::i18n::trc("清空")).clicked() {
                    self.outline_batch_note.clear();
                }
            }
        });
        if self.outline_batch_note_open {
            ui.add(
                egui::TextEdit::multiline(&mut self.outline_batch_note)
                    .id(egui::Id::new("outline_batch_note"))
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text(crate::i18n::trc("备注文本；留空后应用会清除所选节点备注…")),
            );
        }
        ui.separator();

        // --- 4) 行列表（与画布共用折叠状态与选区；T69：缓存可见行，只渲染视口内行） ---
        let rows = self.outline_editor_rows();
        let editing_id = self.editing.as_ref().map(|e| e.id);
        let editing_just_opened = self
            .editing
            .as_ref()
            .map(|e| e.just_opened)
            .unwrap_or(false);
        let pending_focus = self.outline_pending_focus;
        let mut edit_buf = self.editing.as_ref().map(|e| e.buf.clone());
        let mut clicked: Option<(NodeId, bool, bool)> = None;
        let mut double_clicked: Option<NodeId> = None;
        let mut fold_clicked: Option<NodeId> = None;
        let mut lost_focus: Option<NodeId> = None;
        let mut requested_focus = false;
        let mut row_rects: Vec<(NodeId, egui::Rect)> = Vec::new();
        // 固定行高与侧栏一致：按钮/标签/单行编辑框/「备注」标记取最大自然高度，
        // 使 show_rows 的按行虚拟滚动与实际控件位置一致，长文本不换行撑高。
        let row_height = (ui.text_style_height(&egui::TextStyle::Button)
            + 2.0 * ui.spacing().button_padding.y)
            .max(ui.text_style_height(&egui::TextStyle::Body))
            .max(ui.spacing().interact_size.y);
        // 行内编辑开始（或 Enter/Tab 连续编辑）时目标行可能在视口外：显式滚动到该行，
        // 保证 show_rows 渲染它并请求键盘焦点（虚拟滚动只创建可见行）。
        let focus_scroll_offset =
            if editing_id.is_some() && (pending_focus == editing_id || editing_just_opened) {
                editing_id
                    .and_then(|id| rows.iter().position(|r| r.id == id))
                    .map(|idx| {
                        let step = row_height + ui.spacing().item_spacing.y;
                        (idx as f32 * step - row_height * 2.0).max(0.0)
                    })
            } else {
                None
            };
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("outline_editor_scroll")
            .auto_shrink([false, false]);
        if let Some(offset) = focus_scroll_offset {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        scroll.show_rows(ui, row_height, rows.len(), |ui, row_range| {
            for i in row_range {
                let row = &rows[i];
                let Some(node) = self.map.find(row.id) else {
                    continue;
                };
                #[cfg(test)]
                OUTLINE_EDITOR_RENDERED_ROWS.with(|c| c.set(c.get() + 1));
                let note_preview = node.note.as_ref().map(|s| {
                    let first = s.lines().next().unwrap_or("").trim();
                    if first.chars().count() > 80 {
                        let mut p: String = first.chars().take(80).collect();
                        p.push('…');
                        p
                    } else {
                        first.to_string()
                    }
                });
                let resp = ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), row_height),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        // 行内控件统一单行、固定交互高度，避免换行或高度漂移破坏虚拟滚动定位。
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        ui.spacing_mut().interact_size.y = row_height;
                        ui.add_space(row.depth as f32 * 16.0);
                        let has_visible_children = node.children.iter().any(|c| !c.filter_hidden);
                        if has_visible_children {
                            // 使用 +/- 文本而非撞字体缺字的三角符号，折叠状态与画布/侧栏同步。
                            let arrow = if node.is_folded_for_view() { "+" } else { "-" };
                            if ui
                                .small_button(arrow)
                                .on_hover_text(crate::i18n::trc("折叠/展开（与画布同步）"))
                                .clicked()
                            {
                                fold_clicked = Some(row.id);
                            }
                        } else {
                            ui.label(egui::RichText::new("·").color(muted));
                        }
                        if editing_id == Some(row.id) {
                            let edit_id = egui::Id::new(("outline_inline_edit", row.id));
                            let buf = edit_buf.as_mut().expect("大纲编辑缓冲区应存在");
                            let r = ui.add(
                                egui::TextEdit::singleline(buf)
                                    .id(edit_id)
                                    .desired_width(360.0),
                            );
                            if (pending_focus == Some(row.id) || editing_just_opened)
                                && !ctx.memory(|m| m.has_focus(edit_id))
                            {
                                r.request_focus();
                                requested_focus = true;
                            }
                            if r.lost_focus()
                                && !key_enter
                                && key_tab == 0
                                && !key_esc
                                && !editing_just_opened
                                && pending_focus != Some(row.id)
                            {
                                lost_focus = Some(row.id);
                            }
                        } else {
                            let label = if node.text.trim().is_empty() {
                                crate::i18n::trc("（空节点）").to_string()
                            } else if node.text.contains('\n') {
                                format!("{}…", node.text.lines().next().unwrap_or(""))
                            } else {
                                node.text.clone()
                            };
                            let is_sel = selected_ids.contains(&row.id);
                            let mods = ui.input(|i| i.modifiers);
                            let r = ui.dnd_drag_source(
                                egui::Id::new(("outline_row_drag", row.id)),
                                row.id,
                                |ui| ui.selectable_label(is_sel, label),
                            );
                            if r.inner.clicked() {
                                clicked = Some((row.id, mods.command, mods.shift));
                            }
                            if r.inner.double_clicked() {
                                double_clicked = Some(row.id);
                            }
                        }
                        if let Some(preview) = &note_preview {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("备注"))
                                    .small()
                                    .color(muted),
                            )
                            .on_hover_text(crate::ui_fmt!("备注：{preview}"));
                        }
                    },
                );
                row_rects.push((row.id, resp.response.rect));
            }
        });
        if let Some(buf) = edit_buf {
            if let Some(e) = self.editing.as_mut() {
                e.buf = buf;
            }
        }
        if requested_focus {
            if let Some(e) = self.editing.as_mut() {
                e.just_opened = false;
            }
            self.outline_pending_focus = None;
        }

        // --- 5) 拖动释放：按行上半/下半决定插到目标前/后 ---
        let mut drag_move: Option<(NodeId, NodeId, bool)> = None;
        if ctx.input(|i| i.pointer.any_released()) {
            if let Some(from) = egui::DragAndDrop::take_payload::<NodeId>(ctx) {
                let from = *from;
                if let Some(pos) = ctx.pointer_interact_pos() {
                    if let Some((target, rect)) = row_rects.iter().find(|(_, r)| r.contains(pos)) {
                        if *target != from {
                            drag_move = Some((from, *target, pos.y > rect.center().y));
                        }
                    }
                }
            }
        }

        // --- 6) 执行界面收集到的动作 ---
        if back_to_canvas {
            self.set_outline_mode(false, ctx);
            return;
        }
        if toggle_batch_note {
            self.outline_batch_note_open = !self.outline_batch_note_open;
        }
        if apply_note && self.apply_batch_note_selected(ctx) {
            self.outline_batch_note_open = false;
            self.outline_batch_note.clear();
        }
        if key_esc {
            self.cancel_edit(ctx);
            self.outline_pending_focus = None;
            Self::release_keyboard_focus(ctx);
        } else if key_enter {
            self.outline_enter_new(ctx);
            Self::release_keyboard_focus(ctx);
        } else if key_tab != 0 {
            self.outline_indent(key_tab > 0, ctx);
            Self::release_keyboard_focus(ctx);
        } else if let Some(lost) = lost_focus {
            if self.editing.as_ref().map(|e| e.id) == Some(lost) {
                self.commit_edit(ctx);
                self.outline_pending_focus = None;
                Self::release_keyboard_focus(ctx);
            }
        }

        if let Some(text) = paste_text {
            if self.editing.is_none() {
                self.outline_paste_multiline(&text, ctx);
            }
        }
        if let Some((id, command, shift)) = clicked {
            if self.editing.is_some() {
                self.commit_edit(ctx);
                self.outline_pending_focus = None;
                Self::release_keyboard_focus(ctx);
            }
            if command {
                self.toggle_select_node(id);
            } else if shift {
                self.select_range_to(id);
            } else {
                self.select_only(id);
            }
        }
        if let Some(id) = double_clicked {
            self.outline_begin_edit(id, ctx);
        }
        if let Some(id) = fold_clicked {
            if self.editing.is_some() {
                self.commit_edit(ctx);
                self.outline_pending_focus = None;
                Self::release_keyboard_focus(ctx);
            }
            self.select_only(id);
            self.toggle_fold(ctx);
        }
        if let Some((from, target, after)) = drag_move {
            if self.editing.is_some() {
                self.commit_edit(ctx);
                self.outline_pending_focus = None;
                Self::release_keyboard_focus(ctx);
            }
            let group = self.drag_group_for(from);
            self.move_nodes_relative(&group, target, after, ctx);
        }
        if plain_f2 {
            if let Some(id) = self.selected {
                self.outline_begin_edit(id, ctx);
            }
        }
        if plain_enter {
            self.outline_enter_new(ctx);
            Self::release_keyboard_focus(ctx);
        }
        if plain_delete {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.delete_selected(ctx);
        }
        if plain_esc {
            self.set_outline_mode(false, ctx);
        }
        if ctrl_z {
            self.do_undo(ctx);
        }
        if ctrl_y {
            self.do_redo(ctx);
        }
        if ctrl_a {
            self.select_all_nodes(ctx);
        }
        if ctrl_c {
            self.copy_selected(ctx);
        }
        if ctrl_x {
            self.cut_selected(ctx);
        }
        if ctrl_d {
            self.duplicate_selected_branch(ctx);
        }
    }

    // -----------------------------------------------------------------------
    // 右侧属性与样式面板
    // -----------------------------------------------------------------------

    pub(crate) fn inspector_panel(&mut self, ctx: &Context) {
        let sel = self.selected;
        let muted = self.prefs.theme.text_muted();
        let is_l1 = sel
            .map(|id| self.map.parent_of(id) == Some(self.map.root.id))
            .unwrap_or(false);
        // 没有显式设置字号时，面板显示该节点按层级实际使用的默认字号
        let default_font_size = sel
            .and_then(|id| self.map.depth_of(id))
            .map(|depth| self.style.font_size(depth))
            .unwrap_or(self.style.node_font);
        let snap = sel.and_then(|id| self.map.find(id).cloned());
        // 颜色输入缓冲随选中节点同步（节点未变时保留用户正在编辑的文本）
        if let Some(node) = &snap {
            self.color_inputs.sync(node);
        } else if sel.is_none() {
            self.color_inputs.node = None;
        }
        let sel_clone_members = sel.and_then(|id| self.map.clone_members_of(id));
        let sel_clone_member_of = sel.and_then(|id| self.map.clone_involvement(id));
        let arrow_labels: Vec<(usize, String, String)> = snap
            .as_ref()
            .map(|n| {
                n.arrowlinks
                    .iter()
                    .enumerate()
                    .map(|(idx, a)| {
                        let (title, missing) = match a.target {
                            Some(t) => match self.map.find(t) {
                                Some(tn) => (tn.text.clone(), false),
                                None => (a.destination.clone(), true),
                            },
                            None => (a.destination.clone(), true),
                        };
                        let target_text = if missing {
                            crate::ui_fmt!("{title}（目标缺失，保留 DESTINATION）")
                        } else {
                            title
                        };
                        // T39：摘要显示方向、颜色、形状、控制点与保留的未知扩展属性数量。
                        let mut parts: Vec<String> = Vec::new();
                        if let Some(dir) = ArrowDirection::from_link(a) {
                            parts.push(dir.label().to_string());
                        } else {
                            parts.push(crate::ui_fmt!(
                                "方向自定义（起点={}，终点={}）",
                                a.start_arrow
                                    .as_deref()
                                    .unwrap_or(crate::i18n::trc("（空）")),
                                a.end_arrow.as_deref().unwrap_or(crate::i18n::trc("（空）"))
                            ));
                        }
                        if let Some(c) = &a.color {
                            parts.push(crate::ui_fmt!("颜色 {c}"));
                        }
                        if let Some(sh) = a.shape() {
                            parts.push(crate::ui_fmt!("形状 {sh}"));
                        }
                        if let Some((x, y)) = a.start_inclination() {
                            parts.push(crate::ui_fmt!("起点控制点 {x};{y}"));
                        }
                        if let Some((x, y)) = a.end_inclination() {
                            parts.push(crate::ui_fmt!("终点控制点 {x};{y}"));
                        }
                        let unknown = a
                            .extra_attrs
                            .iter()
                            .filter(|(k, _)| {
                                !["SHAPE", "STARTINCLINATION", "ENDINCLINATION"]
                                    .iter()
                                    .any(|known| k.eq_ignore_ascii_case(known))
                            })
                            .count();
                        if unknown > 0 {
                            parts.push(crate::ui_fmt!("保留扩展属性 {unknown} 项"));
                        }
                        (idx, target_text, parts.join(" · "))
                    })
                    .collect()
            })
            .unwrap_or_default();

        // 暂存本帧面板动作，避免借用冲突
        // T40：属性编辑器动作先收集，面板绘制结束后再修改地图，避免借用冲突。
        let mut attr_action: Option<AttrPanelAction> = None;
        // 切换选区时清理行内编辑草稿，避免把别的节点的行号套到当前节点。
        if self.attr_editor.node != sel {
            self.attr_editor.node = sel;
            self.attr_editor.edit_index = None;
            self.attr_editor.edit_key.clear();
            self.attr_editor.edit_value.clear();
        }
        let selected_ids_snapshot = self.selected_ids();
        let selected_count = selected_ids_snapshot.len();
        // E-01：多选时图标/外观操作批量应用到全部选中节点；统计含图标的节点数用于标签与按钮。
        let selected_icon_nodes = selected_ids_snapshot
            .iter()
            .filter(|id| {
                self.map
                    .find(**id)
                    .map(|n| !n.icons.is_empty())
                    .unwrap_or(false)
            })
            .count();
        // T37：自定义图标从当前地图目录的 icons/ 读取；未保存文档显示内存暂存。
        let icon_base_dir = self.map_base_dir();
        let custom_icon_usages = icons::collect_custom_icons(&self.map, icon_base_dir.as_deref());
        let mut import_custom_icon = false;
        let mut side_action: Option<&'static str> = None;
        let mut icon_click: Option<String> = None;
        let mut icon_clear = false;
        let mut icon_list_action: Option<(u8, usize)> = None;
        // 节点外观修改闭包：同一帧多次点击合并为一条撤销记录
        let mut look_changes: Vec<NodeLookChange> = Vec::new();
        let mut reset_appearance = false;
        // T33：格式刷动作在同一帧内先收集，再在面板闭包外统一执行。
        let mut copy_style = false;
        let mut apply_style = false;
        let mut apply_style_level = false;
        let mut clear_selected_style = false;
        let mut cancel_style_brush = false;
        let brush_info: Option<(String, usize)> = self
            .style_brush
            .as_ref()
            .map(|b| (b.source_label.clone(), b.source_depth + 1));
        let brush_targets = self.style_brush_targets(false).len();
        let brush_level_targets = self.style_brush_targets(true).len();
        let mut start_link = false;
        let mut edit_arrow: Option<usize> = None;
        let mut del_arrow: Option<usize> = None;
        let mut edit_note = false;
        let mut open_link = false;
        let mut manage_links = false;
        let mut detach_clone = false;
        // N-04：属性显示模式/属性管理器动作先收集，面板闭包结束后再修改地图。
        let registry_snap = self.map.attribute_registry.clone();
        let mut open_attr_manager = false;
        let mut attr_view_action: Option<&'static str> = None;

        egui::SidePanel::right("inspector_panel")
            .resizable(true)
            .default_width(264.0)
            .min_width(210.0)
            .max_width(360.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(crate::i18n::trc("节点样式与属性"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text(crate::i18n::trc("关闭样式面板")).clicked() {
                            self.prefs.show_inspector = false;
                            self.prefs.save();
                        }
                    });
                });
                ui.separator();

                let Some(node) = snap.as_ref() else {
                    ui.label(egui::RichText::new(crate::i18n::trc("请先在画布中选中一个节点")).color(muted));
                    return;
                };

                #[allow(unused_mut)]
                let mut inspector_scroll = egui::ScrollArea::vertical();
                // 截图验证辅助（仅 screenshot 构建）：把样式面板滚动到指定偏移，
                // 便于无交互核对云框/连线/图标等下半部分控件。
                #[cfg(feature = "screenshot")]
                if let Some(offset) = std::env::var("FREEMIND_SCREENSHOT_PANEL_SCROLL")
                    .ok()
                    .and_then(|s| s.parse::<f32>().ok())
                {
                    inspector_scroll = inspector_scroll.vertical_scroll_offset(offset);
                }
                inspector_scroll.show(ui, |ui| {
                    let preview = if node.text.trim().is_empty() {
                        crate::i18n::trc("（空节点）").to_string()
                    } else {
                        node.text.lines().next().unwrap_or("").to_string()
                    };
                    ui.label(egui::RichText::new(preview).strong());
                    // T47：只读模式在面板内明确提示（写入拦截由领域方法 ensure_writable 负责）
                    if self.prefs.read_only {
                        ui.label(
                            egui::RichText::new(
                                crate::i18n::trc("只读模式：外观/图标/属性修改会被告知并拒绝；仍可查看与导出"),
                            )
                            .small()
                            .color(Color32::from_rgb(0xd9, 0x77, 0x06)),
                        );
                    }
                    // E-01：明确多选时在面板内提示面板回显主选、操作批量应用到全部选中节点。
                    if selected_count > 1 {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "已选 {} 个节点：外观/图标修改将批量应用到全部选中节点（面板回显主选节点）",
                                selected_count
                            ))
                            .small()
                            .color(theme::SELECTION),
                        );
                    }
                    // T41：显示创建/修改时间（未记录则显示“未记录”，兼容旧时间戳）。
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "创建：{}",
                            node_time_label(node.created.as_deref())
                        ))
                        .small()
                        .color(muted),
                    );
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "修改：{}",
                            node_time_label(node.modified.as_deref())
                        ))
                        .small()
                        .color(muted),
                    );
                    ui.add_space(6.0);

                    // 分支方向（仅一级节点）
                    if is_l1 {
                        ui.label(egui::RichText::new(crate::i18n::trc("分支方向")).small().color(muted));
                        ui.horizontal(|ui| {
                            let is_left = node.position.as_deref() == Some("left");
                            if ui.selectable_label(is_left, crate::i18n::trc("左侧")).clicked() {
                                side_action = Some("left");
                            }
                            if ui.selectable_label(!is_left, crate::i18n::trc("右侧")).clicked() {
                                side_action = Some("right");
                            }
                        });
                        ui.add_space(6.0);
                    }

                    // 图标：已选列表（排序/移除，未知图标原样保留）+ 可检索/排序的图标网格
                    ui.label(egui::RichText::new(crate::i18n::trc("FreeMind 图标")).small().color(muted));
                    if selected_count > 1 {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc(
                                "主选图标列表；排序/移除会同步到其它选中节点中的同名图标",
                            ))
                            .small()
                            .color(muted),
                        );
                    }
                    if let Some(action) =
                        selected_icons_ui(ui, &node.icons, icon_base_dir.as_deref())
                    {
                        icon_list_action = Some(action);
                    }
                    #[allow(unused_mut)]
                    let mut picker_header = egui::CollapsingHeader::new(
                        crate::i18n::trc("图标选择器（内置 + 自定义，检索 / 排序）"),
                    )
                    // T26：图标选择器展开/检索/排序/滚动状态按当前文档 uid 分域，
                    // 分屏切换焦点窗格或标签页不串检索条件。
                    .id_salt(("fm_icon_palette_header", self.current_doc_uid()))
                    .default_open(false);
                    // 截图验证辅助：默认展开图标选择器（仅 screenshot 构建）
                    #[cfg(feature = "screenshot")]
                    if std::env::var_os("FREEMIND_SCREENSHOT_ICON_PALETTE").is_some() {
                        picker_header = picker_header.default_open(true);
                    }
                    picker_header.show(ui, |ui| {
                        if let Some(code) =
                            icon_palette_ui(
                                ui,
                                &node.icons,
                                26.0,
                                icon_base_dir.as_deref(),
                                self.current_doc_uid(),
                            )
                        {
                            icon_click = Some(code);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let import_hover = if selected_count > 1 {
                            crate::ui_fmt!(
                                "导入 PNG/JPG/GIF/WebP/BMP 位图到地图 icons/（未保存时暂存），并添加到当前选中的 {} 个节点；\n拒绝 SVG/脚本与超大/损坏文件；不移动或删除用户原件",
                                selected_count
                            )
                        } else {
                            crate::i18n::trc(
                                "导入 PNG/JPG/GIF/WebP/BMP 位图到地图 icons/（未保存时暂存），并添加到当前节点；\n拒绝 SVG/脚本与超大/损坏文件；不移动或删除用户原件",
                            )
                            .to_string()
                        };
                        if ui
                            .small_button(crate::i18n::trc("导入自定义图标…"))
                            .on_hover_text(import_hover)
                            .clicked()
                        {
                            import_custom_icon = true;
                        }
                        let has_any_icon = !node.icons.is_empty() || selected_icon_nodes > 0;
                        let clear_label = if selected_count > 1 {
                            crate::ui_fmt!("清除全部图标（{} 个选中）", selected_count)
                        } else {
                            crate::i18n::trc("清除全部图标").to_string()
                        };
                        if has_any_icon && ui.small_button(clear_label).clicked() {
                            icon_clear = true;
                        }
                        if selected_count > 1 {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "主选 {} 个图标；{} 个选中节点含图标",
                                    node.icons.len(),
                                    selected_icon_nodes
                                ))
                                .small()
                                .color(muted),
                            );
                        } else if !node.icons.is_empty() {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!("已选 {} 个", node.icons.len()))
                                    .small()
                                    .color(muted),
                            );
                        }
                    });
                    // T37：当前地图引用的自定义图标清单（本地 / 待保存 / 缺失回退）。
                    if !custom_icon_usages.is_empty() {
                        egui::CollapsingHeader::new(crate::ui_fmt!(
                            "自定义图标（{}）",
                            custom_icon_usages.len()
                        ))
                        .id_salt("fm_custom_icon_usage")
                        .default_open(false)
                        .show(ui, |ui| {
                            for usage in &custom_icon_usages {
                                ui.horizontal_wrapped(|ui| {
                                    let (rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                    icons::paint_node_icon(
                                        ui.ctx(),
                                        ui.painter(),
                                        rect.center(),
                                        14.0,
                                        &usage.code,
                                        icon_base_dir.as_deref(),
                                    );
                                    ui.label(
                                        egui::RichText::new(crate::ui_fmt!(
                                            "{}（{} {} 次）",
                                            usage.name,
                                            usage.state.label(),
                                            usage.references
                                        ))
                                        .small(),
                                    );
                                });
                            }
                            if custom_icon_usages
                                .iter()
                                .any(|u| u.state == icons::CustomIconState::Missing)
                            {
                                ui.label(
                                    egui::RichText::new(
                                        crate::i18n::trc("缺失/非法自定义图标以通用图形回退显示；保存时保留原名与顺序，不阻塞打开/保存"),
                                    )
                                    .small()
                                    .color(theme::SEARCH_MATCH),
                                );
                            }
                            ui.label(
                                egui::RichText::new(
                                    crate::i18n::trc("用户图标随地图目录 icons/ 保存，另存/打包时随资源迁移；图标许可由用户自行确认"),
                                )
                                .small()
                                .color(muted),
                            );
                        });
                    }
                    ui.add_space(6.0);

                    // ------------------- 节点外观（T32） -------------------
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(crate::i18n::trc("节点外观")).small().color(muted));
                        let reset_label = if selected_count > 1 {
                            crate::ui_fmt!("一键重置外观（{} 个选中）", selected_count)
                        } else {
                            crate::i18n::trc("一键重置外观").to_string()
                        };
                        if ui
                            .small_button(reset_label)
                            .on_hover_text(
                                crate::i18n::trc("清除字体、文字色、背景、形状、边框、宽度/折行、内边距、云框与连线样式；\n保留文字、链接、备注、属性、图标与箭头"),
                            )
                            .clicked()
                        {
                            reset_appearance = true;
                        }
                    });
                    // T33：格式刷（复制样式 / 套用到明确选区 / 按层级规则 / 批量清除）
                    ui.label(egui::RichText::new(crate::i18n::trc("格式刷（T33）")).small().color(muted));
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .small_button(crate::i18n::trc("复制样式"))
                            .on_hover_text(
                                crate::i18n::trc("复制当前节点的外观（字体、颜色、背景、形状、边框、宽度/折行、内边距、云框、连线）；\n不复制文字、链接、备注、图标、属性与箭头"),
                            )
                            .clicked()
                        {
                            copy_style = true;
                        }
                        if let Some((label, depth)) = &brush_info {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!("来源：{label}（第 {depth} 层）"))
                                    .small()
                                    .color(muted),
                            );
                            if ui.small_button(crate::i18n::trc("取消")).on_hover_text(crate::i18n::trc("取消已复制的样式")).clicked()
                            {
                                cancel_style_brush = true;
                            }
                        }
                    });
                    if brush_info.is_some() {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(
                                    brush_targets > 0,
                                    egui::Button::new(crate::ui_fmt!(
                                        "套用到选中（{brush_targets}）"
                                    )),
                                )
                                .on_hover_text(
                                    crate::i18n::trc("只作用于当前明确选中的节点；一次撤销；不改文字/链接/备注"),
                                )
                                .clicked()
                            {
                                apply_style = true;
                            }
                            if ui
                                .add_enabled(
                                    brush_level_targets > 0,
                                    egui::Button::new(crate::ui_fmt!(
                                        "按层级套用（{brush_level_targets}）"
                                    )),
                                )
                                .on_hover_text(
                                    crate::i18n::trc("只把样式套用到当前明确选区中与来源同层级的节点；不会触及未选中的兄弟/后代或过滤隐藏节点"),
                                )
                                .clicked()
                            {
                                apply_style_level = true;
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                selected_count > 0,
                                egui::Button::new(crate::ui_fmt!(
                                    "批量清除选中外观（{selected_count}）"
                                )),
                            )
                            .on_hover_text(
                                crate::i18n::trc("清除当前明确选区的字体、颜色、背景、形状、边框、宽度/折行、内边距、云框与连线样式；\n保留文字、链接、备注、属性、图标与箭头；一次撤销"),
                            )
                            .clicked()
                        {
                            clear_selected_style = true;
                        }
                    });

                    // 形状：默认 / 气泡 / 叉形；未知 STYLE 原样保留
                    ui.label(egui::RichText::new(crate::i18n::trc("形状 (STYLE)")).small().color(muted));
                    let shape = theme::node_shape(node);
                    ui.horizontal_wrapped(|ui| {
                        for (label, raw) in [
                            (crate::i18n::trc("默认"), None),
                            (crate::i18n::trc("气泡"), Some("bubble")),
                            (crate::i18n::trc("叉形"), Some("fork")),
                        ] {
                            let active = match raw {
                                None => shape == theme::NodeShape::Default,
                                Some("bubble") => shape == theme::NodeShape::Bubble,
                                _ => shape == theme::NodeShape::Fork,
                            };
                            if ui.selectable_label(active, label).clicked() {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.style = raw.map(str::to_string);
                                }));
                            }
                        }
                    });
                    if shape == theme::NodeShape::Unknown {
                        let raw = node.style.clone().unwrap_or_default();
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "未知样式“{raw}”已保留；界面与 SVG 按默认形状显示"
                            ))
                            .small()
                            .color(theme::SEARCH_MATCH),
                        );
                    }

                    // 边框：颜色（色板 + HEX/RGB）、宽度、线型
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("边框 (BORDER_COLOR / BORDER_WIDTH / BORDER_DASH)"))
                            .small()
                            .color(muted),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for (label, hex) in [
                            (crate::i18n::trc("深灰"), "#334155"),
                            (crate::i18n::trc("蓝"), "#2563eb"),
                            (crate::i18n::trc("红"), "#dc2626"),
                            (crate::i18n::trc("绿"), "#16a34a"),
                            (crate::i18n::trc("橙"), "#ea580c"),
                            (crate::i18n::trc("紫"), "#7c3aed"),
                        ] {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                            if ui
                                .add(
                                    egui::Button::new(" ")
                                        .fill(c)
                                        .min_size(Vec2::new(20.0, 18.0)),
                                )
                                .on_hover_text(format!("{label} {hex}"))
                                .clicked()
                            {
                                let hex = hex.to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.border_color = Some(hex.clone());
                                }));
                            }
                        }
                        if ui.small_button(crate::i18n::trc("默认边框")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.border_color = None;
                                n.border_width = None;
                                n.border_dash = None;
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("颜色"));
                        match color_input_row(
                            ui,
                            &mut self.color_inputs.border,
                            &mut self.color_inputs.border_err,
                            "#RRGGBB / rgb(r,g,b)",
                        ) {
                            Some(ColorSubmit::Apply(Some(hex))) => {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.border_color = Some(hex.clone());
                                }));
                            }
                            Some(ColorSubmit::Apply(None)) => {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    n.border_color = None;
                                }));
                            }
                            Some(ColorSubmit::Invalid) | None => {}
                        }
                    });
                    if self.color_inputs.border_err {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("颜色格式无效：请输入 #RRGGBB 或 rgb(r,g,b)"))
                                .small()
                                .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                        );
                    }
                    ui.horizontal(|ui| {
                        let mut width = node.border_width.unwrap_or(1.0);
                        ui.label(crate::i18n::trc("宽度"));
                        if ui
                            .add(
                                egui::Slider::new(&mut width, 0.5..=6.0)
                                    .step_by(0.5)
                                    // E-01：已有值/默认值可能不在步长上（如 14.5 字号），
                                    // 仅在用户编辑时夹取/对齐，避免首帧自动把值写回节点。
                                    .clamping(egui::SliderClamping::Edits),
                            )
                            .changed()
                        {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                n.border_width = Some(width);
                            }));
                        }
                        if node.border_width.is_some() && ui.small_button(crate::i18n::trc("默认")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.border_width = None;
                            }));
                        }
                    });
                    let border_dash = theme::border_dash(node);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(crate::i18n::trc("线型")).small().color(muted));
                        for kind in theme::DASH_OPTIONS {
                            if ui.selectable_label(border_dash == kind, kind.label()).clicked()
                            {
                                let name = kind.freeplane_name().unwrap_or("SOLID").to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.border_dash = Some(name.clone());
                                }));
                            }
                        }
                    });
                    if border_dash == theme::DashKind::Unknown {
                        let raw = node.border_dash.clone().unwrap_or_default();
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "未知边框线型“{raw}”已保留；按实线显示/导出"
                            ))
                            .small()
                            .color(theme::SEARCH_MATCH),
                        );
                    }

                    // 宽度、折行与内边距
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("宽度/折行/内边距 (MAX_WIDTH / FMR_WRAP / SHAPE_*_MARGIN)"))
                            .small()
                            .color(muted),
                    );
                    let wrap_effective = node.wrap.unwrap_or(self.style.max_text_w.is_some());
                    ui.horizontal_wrapped(|ui| {
                        let mut wrap_on = wrap_effective;
                        if ui.checkbox(&mut wrap_on, crate::i18n::trc("自动折行")).changed() {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                n.wrap = Some(wrap_on);
                            }));
                        }
                        if node.wrap.is_some() && ui.small_button(crate::i18n::trc("跟随全局")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.wrap = None;
                            }));
                        }
                        if node.wrap.is_some() {
                            ui.label(egui::RichText::new(crate::i18n::trc("节点显式设置")).small().color(muted));
                        }
                    });
                    ui.horizontal(|ui| {
                        let mut max_w = node.max_width.or(self.style.max_text_w).unwrap_or(280.0);
                        ui.label(crate::i18n::trc("最大宽度"));
                        if ui
                            .add(
                                egui::Slider::new(&mut max_w, 60.0..=800.0)
                                    .step_by(10.0)
                                    .clamping(egui::SliderClamping::Edits)
                                    .suffix(" px"),
                            )
                            .changed()
                        {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                n.max_width = Some(max_w);
                            }));
                        }
                        if node.max_width.is_some() && ui.small_button(crate::i18n::trc("跟随全局")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.max_width = None;
                            }));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let (mut pad_x, mut pad_y) = self.style.node_pad(node);
                        ui.label(crate::i18n::trc("内边距 水平"));
                        if ui
                            .add(
                                egui::Slider::new(&mut pad_x, 0.0..=40.0)
                                    .step_by(1.0)
                                    .clamping(egui::SliderClamping::Edits),
                            )
                            .changed()
                        {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                n.padding_x = Some(pad_x);
                            }));
                        }
                        ui.label(crate::i18n::trc("垂直"));
                        if ui
                            .add(
                                egui::Slider::new(&mut pad_y, 0.0..=24.0)
                                    .step_by(1.0)
                                    .clamping(egui::SliderClamping::Edits),
                            )
                            .changed()
                        {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                n.padding_y = Some(pad_y);
                            }));
                        }
                        if (node.padding_x.is_some() || node.padding_y.is_some())
                            && ui.small_button(crate::i18n::trc("默认")).clicked()
                        {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.padding_x = None;
                                n.padding_y = None;
                            }));
                        }
                    });
                    ui.add_space(4.0);

                    // 背景色（色板 + HEX/RGB）
                    ui.label(egui::RichText::new(crate::i18n::trc("背景色 (BACKGROUND_COLOR)")).small().color(muted));
                    ui.horizontal_wrapped(|ui| {
                        for (label, hex) in theme::PRESET_COLORS {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                            if ui
                                .add(
                                    egui::Button::new(" ")
                                        .fill(c)
                                        .min_size(Vec2::new(22.0, 20.0)),
                                )
                                .on_hover_text(crate::i18n::trc(label))
                                .clicked()
                            {
                                let hex = hex.to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.background = Some(hex.clone());
                                }));
                            }
                        }
                        if ui.small_button(crate::i18n::trc("默认")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.background = None;
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("HEX/RGB");
                        match color_input_row(
                            ui,
                            &mut self.color_inputs.bg,
                            &mut self.color_inputs.bg_err,
                            "#RRGGBB / rgb(r,g,b)",
                        ) {
                            Some(ColorSubmit::Apply(Some(hex))) => {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.background = Some(hex.clone());
                                }));
                            }
                            Some(ColorSubmit::Apply(None)) => {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    n.background = None;
                                }));
                            }
                            Some(ColorSubmit::Invalid) | None => {}
                        }
                    });
                    if self.color_inputs.bg_err {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("颜色格式无效：请输入 #RRGGBB 或 rgb(r,g,b)"))
                                .small()
                                .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                        );
                    }
                    ui.add_space(4.0);

                    // 文字色（色板 + HEX/RGB）
                    ui.label(egui::RichText::new(crate::i18n::trc("文字色 (COLOR)")).small().color(muted));
                    ui.horizontal_wrapped(|ui| {
                        for (label, hex) in [
                            (crate::i18n::trc("深黑"), "#1f2937"),
                            (crate::i18n::trc("纯白"), "#ffffff"),
                            (crate::i18n::trc("海蓝"), "#1d4ed8"),
                            (crate::i18n::trc("红"), "#dc2626"),
                            (crate::i18n::trc("绿"), "#15803d"),
                            (crate::i18n::trc("紫"), "#7c3aed"),
                        ] {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::BLACK);
                            if ui
                                .add(
                                    egui::Button::new(" ")
                                        .fill(c)
                                        .min_size(Vec2::new(22.0, 20.0)),
                                )
                                .on_hover_text(label)
                                .clicked()
                            {
                                let hex = hex.to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.color = Some(hex.clone());
                                }));
                            }
                        }
                        if ui.small_button(crate::i18n::trc("自动")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.color = None;
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("HEX/RGB");
                        match color_input_row(
                            ui,
                            &mut self.color_inputs.fg,
                            &mut self.color_inputs.fg_err,
                            "#RRGGBB / rgb(r,g,b)",
                        ) {
                            Some(ColorSubmit::Apply(Some(hex))) => {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.color = Some(hex.clone());
                                }));
                            }
                            Some(ColorSubmit::Apply(None)) => {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    n.color = None;
                                }));
                            }
                            Some(ColorSubmit::Invalid) | None => {}
                        }
                    });
                    if self.color_inputs.fg_err {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("颜色格式无效：请输入 #RRGGBB 或 rgb(r,g,b)"))
                                .small()
                                .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                        );
                    }
                    ui.add_space(6.0);

                    // 字体：字体名选择、字号、粗体/斜体、重置
                    ui.label(egui::RichText::new(crate::i18n::trc("字体 (<font>)")).small().color(muted));
                    let current_name = node.font.as_ref().and_then(|f| f.name.clone());
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("字体"));
                        egui::ComboBox::from_id_salt("node_font_name")
                            .selected_text(current_name.as_deref().unwrap_or(crate::i18n::trc("默认（系统字体）")))
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for (label, value) in FONT_PRESETS {
                                    let selected = current_name.as_deref() == *value;
                                    if ui
                                        .selectable_label(selected, crate::i18n::trc(label))
                                        .clicked()
                                    {
                                        let chosen = value.map(str::to_string);
                                        look_changes.push(Box::new(move |n: &mut Node| {
                                            let f = n.font.get_or_insert_with(NodeFont::default);
                                            f.name = chosen.clone();
                                            normalize_font(n);
                                        }));
                                    }
                                }
                            });
                    });
                    let mut size = node
                        .font
                        .as_ref()
                        .and_then(|f| f.size)
                        .unwrap_or(default_font_size);
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("字号"));
                        if ui
                            .add(
                                egui::Slider::new(&mut size, 9.0..=32.0)
                                    .step_by(1.0)
                                    .clamping(egui::SliderClamping::Edits),
                            )
                            .changed()
                        {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                let f = n.font.get_or_insert_with(NodeFont::default);
                                f.size = Some(size);
                                normalize_font(n);
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        let bold = node.font.as_ref().map(|f| f.bold).unwrap_or(false);
                        let italic = node.font.as_ref().map(|f| f.italic).unwrap_or(false);
                        if ui.selectable_label(bold, crate::i18n::trc("粗体")).clicked() {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                let f = n.font.get_or_insert_with(NodeFont::default);
                                f.bold = !bold;
                                normalize_font(n);
                            }));
                        }
                        if ui.selectable_label(italic, crate::i18n::trc("斜体")).clicked() {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                let f = n.font.get_or_insert_with(NodeFont::default);
                                f.italic = !italic;
                                normalize_font(n);
                            }));
                        }
                        if ui.small_button(crate::i18n::trc("重置")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.font = None;
                            }));
                        }
                    });
                    ui.add_space(6.0);

                    // 云框：开关、填色（色板 + HEX/RGB）、形状
                    ui.label(egui::RichText::new(crate::i18n::trc("云框 (<cloud>)")).small().color(muted));
                    let has_cloud = node.cloud.is_some();
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .selectable_label(has_cloud, if has_cloud { crate::i18n::trc("已开启") } else { crate::i18n::trc("关闭") })
                            .clicked()
                        {
                            if has_cloud {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    n.cloud = None;
                                    n.cloud_shape = None;
                                }));
                            } else {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    // E-01 混合状态：只为未开启云框的选中节点补默认云框，
                                    // 保留其它节点原有云框颜色/形状，避免意外覆盖。
                                    if n.cloud.is_none() {
                                        n.cloud = Some(String::new());
                                    }
                                }));
                            }
                        }
                        for (label, hex) in [
                            (crate::i18n::trc("灰蓝"), "#94a3b8"),
                            (crate::i18n::trc("淡蓝"), "#60a5fa"),
                            (crate::i18n::trc("淡绿"), "#34d399"),
                            (crate::i18n::trc("暖黄"), "#fbbf24"),
                            (crate::i18n::trc("淡红"), "#f87171"),
                        ] {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                            if ui
                                .add(
                                    egui::Button::new(" ")
                                        .fill(c)
                                        .min_size(Vec2::new(20.0, 18.0)),
                                )
                                .on_hover_text(crate::ui_fmt!("云框填色：{label} {hex}"))
                                .clicked()
                            {
                                let hex = hex.to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.cloud = Some(hex.clone());
                                }));
                            }
                        }
                        if ui.small_button(crate::i18n::trc("默认色")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.cloud = Some(String::new());
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("填色"));
                        match color_input_row(
                            ui,
                            &mut self.color_inputs.cloud,
                            &mut self.color_inputs.cloud_err,
                            "#RRGGBB / rgb(r,g,b)",
                        ) {
                            Some(ColorSubmit::Apply(Some(hex))) => {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.cloud = Some(hex.clone());
                                }));
                            }
                            Some(ColorSubmit::Apply(None)) => {
                                // 清空颜色输入表示恢复默认云框色，而不是关闭云框
                                look_changes.push(Box::new(|n: &mut Node| {
                                    if n.cloud.is_some() {
                                        n.cloud = Some(String::new());
                                    }
                                }));
                            }
                            Some(ColorSubmit::Invalid) | None => {}
                        }
                    });
                    if self.color_inputs.cloud_err {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("颜色格式无效：请输入 #RRGGBB 或 rgb(r,g,b)"))
                                .small()
                                .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                        );
                    }
                    let cshape = theme::cloud_shape(node);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(crate::i18n::trc("形状")).small().color(muted));
                        for (label, raw) in [
                            (crate::i18n::trc("云弧"), "ARC"),
                            (crate::i18n::trc("星形"), "STAR"),
                            (crate::i18n::trc("矩形"), "RECT"),
                            (crate::i18n::trc("圆角矩形"), "ROUND_RECT"),
                        ] {
                            let active = cshape == theme::cloud_shape_from(Some(raw));
                            if ui.selectable_label(active, label).clicked() {
                                let raw = raw.to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    if n.cloud.is_none() {
                                        n.cloud = Some(String::new());
                                    }
                                    n.cloud_shape = Some(raw.clone());
                                }));
                            }
                        }
                    });
                    if cshape == theme::CloudShape::Unknown {
                        let raw = node.cloud_shape.clone().unwrap_or_default();
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "未知云框形状“{raw}”已保留；按云弧显示/导出"
                            ))
                            .small()
                            .color(theme::SEARCH_MATCH),
                        );
                    }
                    ui.add_space(6.0);

                    // 连线样式（T35：形状、线型、线宽、颜色；未知样式保留）
                    if sel != Some(self.map.root.id) {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("连线 (<edge>)")).small().color(muted),
                        );
                        let edge_shape = theme::edge_shape(node);
                        ui.horizontal_wrapped(|ui| {
                            for (label, raw) in [
                                (crate::i18n::trc("曲线"), "bezier"),
                                (crate::i18n::trc("直线"), "linear"),
                                (crate::i18n::trc("折线"), "horizontal"),
                                (crate::i18n::trc("隐藏"), "hide_edge"),
                            ] {
                                let active = matches!(
                                    (edge_shape, raw),
                                    (theme::EdgeShape::Bezier, "bezier")
                                        | (theme::EdgeShape::Straight, "linear")
                                        | (theme::EdgeShape::Elbow, "horizontal")
                                        | (theme::EdgeShape::Hidden, "hide_edge")
                                );
                                if ui.selectable_label(active, label).clicked() {
                                    let raw = raw.to_string();
                                    look_changes.push(Box::new(move |n: &mut Node| {
                                        let e = n.edge.get_or_insert_with(Default::default);
                                        e.style = Some(raw.clone());
                                    }));
                                }
                            }
                            if ui.small_button(crate::i18n::trc("默认")).clicked() {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    n.edge = None;
                                }));
                            }
                        });
                        if edge_shape == theme::EdgeShape::Unknown {
                            let raw = node
                                .edge
                                .as_ref()
                                .and_then(|e| e.style.clone())
                                .unwrap_or_default();
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "未知连线样式“{raw}”已保留；按曲线显示/导出"
                                ))
                                .small()
                                .color(theme::SEARCH_MATCH),
                            );
                        }
                        let edge_dash = theme::edge_dash(node);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(crate::i18n::trc("线型")).small().color(muted));
                            for kind in theme::DASH_OPTIONS {
                                if ui.selectable_label(edge_dash == kind, kind.label()).clicked()
                                {
                                    let name =
                                        kind.freeplane_name().unwrap_or("SOLID").to_string();
                                    look_changes.push(Box::new(move |n: &mut Node| {
                                        let e = n.edge.get_or_insert_with(Default::default);
                                        e.dash = Some(name.clone());
                                    }));
                                }
                            }
                        });
                        if edge_dash == theme::DashKind::Unknown {
                            let raw = node
                                .edge
                                .as_ref()
                                .and_then(|e| e.dash.clone())
                                .unwrap_or_default();
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "未知连线线型“{raw}”已保留；按实线显示/导出"
                                ))
                                .small()
                                .color(theme::SEARCH_MATCH),
                            );
                        }
                        let mut width = theme::edge_width_for(node);
                        ui.horizontal(|ui| {
                            ui.label(crate::i18n::trc("线宽"));
                            if ui
                                .add(
                                    egui::Slider::new(&mut width, 1.0..=6.0)
                                        .step_by(0.5)
                                        .clamping(egui::SliderClamping::Edits),
                                )
                                .changed()
                            {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    let e = n.edge.get_or_insert_with(Default::default);
                                    e.width = Some(width);
                                }));
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            for (label, hex) in [
                                (crate::i18n::trc("蓝"), "#2e86ab"),
                                (crate::i18n::trc("红"), "#d64550"),
                                (crate::i18n::trc("绿"), "#17a398"),
                                (crate::i18n::trc("橙"), "#e4572e"),
                                (crate::i18n::trc("紫"), "#8e5db8"),
                                (crate::i18n::trc("灰"), "#64748b"),
                            ] {
                                let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                                if ui
                                    .add(
                                        egui::Button::new(" ")
                                            .fill(c)
                                            .min_size(Vec2::new(20.0, 18.0)),
                                    )
                                    .on_hover_text(crate::ui_fmt!("连线颜色：{label} {hex}"))
                                    .clicked()
                                {
                                    let hex = hex.to_string();
                                    look_changes.push(Box::new(move |n: &mut Node| {
                                        let e = n.edge.get_or_insert_with(Default::default);
                                        e.color = Some(hex.clone());
                                        normalize_edge(n);
                                    }));
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(crate::i18n::trc("颜色"));
                            match color_input_row(
                                ui,
                                &mut self.color_inputs.edge,
                                &mut self.color_inputs.edge_err,
                                "#RRGGBB / rgb(r,g,b)",
                            ) {
                                Some(ColorSubmit::Apply(Some(hex))) => {
                                    look_changes.push(Box::new(move |n: &mut Node| {
                                        let e = n.edge.get_or_insert_with(Default::default);
                                        e.color = Some(hex.clone());
                                        normalize_edge(n);
                                    }));
                                }
                                Some(ColorSubmit::Apply(None)) => {
                                    look_changes.push(Box::new(|n: &mut Node| {
                                        if let Some(e) = n.edge.as_mut() {
                                            e.color = None;
                                            normalize_edge(n);
                                        }
                                    }));
                                }
                                Some(ColorSubmit::Invalid) | None => {}
                            }
                        });
                        if self.color_inputs.edge_err {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("颜色格式无效：请输入 #RRGGBB 或 rgb(r,g,b)"))
                                    .small()
                                    .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                            );
                        }
                        ui.add_space(6.0);
                    }

                    // 箭头链接
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("跨分支箭头 (<arrowlink>)"))
                            .small()
                            .color(muted),
                    );
                    if ui.button(crate::i18n::trc("＋ 连接到画布节点…")).clicked() {
                        start_link = true;
                    }
                    if arrow_labels.is_empty() {
                        ui.label(egui::RichText::new(crate::i18n::trc("暂无箭头链接")).small().color(muted));
                    }
                    for (idx, target_text, summary) in &arrow_labels {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("→ {target_text}"));
                            if ui
                                .small_button(crate::i18n::trc("改"))
                                .on_hover_text(crate::i18n::trc("编辑方向 / 颜色 / 形状 / 控制点"))
                                .clicked()
                            {
                                edit_arrow = Some(*idx);
                            }
                            if ui.small_button(crate::i18n::trc("删")).clicked() {
                                del_arrow = Some(*idx);
                            }
                        });
                        ui.label(egui::RichText::new(summary).small().color(muted));
                    }
                    ui.add_space(6.0);

                    // 节点属性（<attribute>；T40）：增删改、顺序、重名策略与批量赋值
                    ui.separator();
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("节点属性 (<attribute>)"))
                            .small()
                            .color(muted),
                    );
                    // N-03/N-04：属性表显示模式与属性管理器入口
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("属性表显示"))
                                .small()
                                .color(muted),
                        );
                        let current_mode = crate::attributes::view_mode(&registry_snap);
                        egui::ComboBox::from_id_salt("attr_view_mode")
                            .selected_text(match current_mode {
                                crate::attributes::AttributeViewMode::All => {
                                    crate::i18n::trc("全部属性")
                                }
                                crate::attributes::AttributeViewMode::Selected => {
                                    crate::i18n::trc("仅可见属性")
                                }
                                crate::attributes::AttributeViewMode::Hide => {
                                    crate::i18n::trc("隐藏属性表")
                                }
                            })
                            .show_ui(ui, |ui| {
                                for (mode, label) in [
                                    (crate::attributes::AttributeViewMode::All, "全部属性"),
                                    (crate::attributes::AttributeViewMode::Selected, "仅可见属性"),
                                    (crate::attributes::AttributeViewMode::Hide, "隐藏属性表"),
                                ] {
                                    if ui
                                        .selectable_label(current_mode == mode, crate::i18n::trc(label))
                                        .clicked()
                                    {
                                        attr_view_action = Some(mode.as_str());
                                    }
                                }
                            });
                        if ui
                            .small_button(crate::i18n::trc("属性管理器…"))
                            .on_hover_text(crate::i18n::trc(
                                "管理属性名、可见性、受限值与允许值",
                            ))
                            .clicked()
                        {
                            open_attr_manager = true;
                        }
                    });
                    if node.attributes.is_empty() {
                        ui.label(egui::RichText::new(crate::i18n::trc("暂无自定义属性")).small().color(muted));
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("inspector_attributes")
                            .max_height(180.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (idx, (k, v)) in node.attributes.iter().enumerate() {
                                    if self.attr_editor.edit_index == Some(idx) {
                                        let mut edit_key = self.attr_editor.edit_key.clone();
                                        let mut edit_value = self.attr_editor.edit_value.clone();
                                        ui.horizontal(|ui| {
                                            ui.label(format!("{}.", idx + 1));
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut edit_key,
                                                )
                                                .desired_width(68.0)
                                                .hint_text(crate::i18n::trc("键")),
                                            );
                                            let allowed = registry_snap
                                                .allowed_values(edit_key.trim())
                                                .map(|v| v.to_vec());
                                            if let Some(values) = allowed {
                                                egui::ComboBox::from_id_salt("attr_edit_value_allowed")
                                                    .selected_text(if edit_value.is_empty() {
                                                        crate::i18n::trc("（选择允许值）")
                                                    } else {
                                                        edit_value.as_str()
                                                    })
                                                    .show_ui(ui, |ui| {
                                                        for v in &values {
                                                            if ui
                                                                .selectable_label(edit_value == *v, v)
                                                                .clicked()
                                                            {
                                                                edit_value = v.clone();
                                                            }
                                                        }
                                                    });
                                            } else {
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut edit_value)
                                                        .desired_width(80.0)
                                                        .hint_text(crate::i18n::trc("值")),
                                                );
                                            }
                                        });
                                        self.attr_editor.edit_key = edit_key;
                                        self.attr_editor.edit_value = edit_value;
                                        ui.horizontal(|ui| {
                                            if ui.small_button(crate::i18n::trc("保存")).clicked() {
                                                attr_action = Some(AttrPanelAction::Update {
                                                    index: idx,
                                                    key: self.attr_editor.edit_key.clone(),
                                                    value: self.attr_editor.edit_value.clone(),
                                                });
                                            }
                                            if ui.small_button(crate::i18n::trc("取消")).clicked() {
                                                self.attr_editor.edit_index = None;
                                            }
                                        });
                                    } else {
                                        ui.horizontal(|ui| {
                                            ui.label(format!("{}. {k} = {v}", idx + 1));
                                            if ui
                                                .small_button(crate::i18n::trc("改"))
                                                .on_hover_text(crate::i18n::trc("编辑此行（不合并其它同名项）"))
                                                .clicked()
                                            {
                                                self.attr_editor.edit_index = Some(idx);
                                                self.attr_editor.edit_key = k.clone();
                                                self.attr_editor.edit_value = v.clone();
                                            }
                                            if ui
                                                .small_button("↑")
                                                .on_hover_text(crate::i18n::trc("上移属性行"))
                                                .clicked()
                                            {
                                                attr_action = Some(AttrPanelAction::Move {
                                                    index: idx,
                                                    delta: -1,
                                                });
                                            }
                                            if ui
                                                .small_button("↓")
                                                .on_hover_text(crate::i18n::trc("下移属性行"))
                                                .clicked()
                                            {
                                                attr_action = Some(AttrPanelAction::Move {
                                                    index: idx,
                                                    delta: 1,
                                                });
                                            }
                                            if ui
                                                .small_button(crate::i18n::trc("删"))
                                                .on_hover_text(crate::i18n::trc("删除此行"))
                                                .clicked()
                                            {
                                                attr_action =
                                                    Some(AttrPanelAction::Remove { index: idx });
                                            }
                                        });
                                    }
                                }
                            });
                        // 旧文件可能含重名键：提供一次性删除全部同名项（单行删除仍逐行处理）。
                        let mut dup_keys: Vec<String> = Vec::new();
                        for (i, (k, _)) in node.attributes.iter().enumerate() {
                            if node.attributes[i + 1..].iter().any(|(other, _)| other == k)
                                && !dup_keys.contains(k)
                            {
                                dup_keys.push(k.clone());
                            }
                        }
                        for key in dup_keys {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(crate::ui_fmt!("重名键「{key}」"))
                                        .small()
                                        .color(muted),
                                );
                                if ui.small_button(crate::i18n::trc("删除全部同名")).clicked() {
                                    attr_action =
                                        Some(AttrPanelAction::RemoveKey { key: key.clone() });
                                }
                            });
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("新增/更新："));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.attr_editor.new_key)
                                .desired_width(68.0)
                                .hint_text(crate::i18n::trc("键")),
                        );
                        let allowed = registry_snap
                            .allowed_values(self.attr_editor.new_key.trim())
                            .map(|v| v.to_vec());
                        if let Some(values) = allowed {
                            egui::ComboBox::from_id_salt("attr_new_value_allowed")
                                .selected_text(if self.attr_editor.new_value.is_empty() {
                                    crate::i18n::trc("（选择允许值）")
                                } else {
                                    self.attr_editor.new_value.as_str()
                                })
                                .show_ui(ui, |ui| {
                                    for v in &values {
                                        if ui
                                            .selectable_label(
                                                self.attr_editor.new_value == *v,
                                                v,
                                            )
                                            .clicked()
                                        {
                                            self.attr_editor.new_value = v.clone();
                                        }
                                    }
                                });
                        } else {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.attr_editor.new_value)
                                    .desired_width(84.0)
                                    .hint_text(crate::i18n::trc("值")),
                            );
                        }
                    });
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("attr_policy")
                            .selected_text(match self.attr_editor.policy {
                                AttributeDuplicatePolicy::Overwrite => crate::i18n::trc("同名覆盖"),
                                AttributeDuplicatePolicy::Append => crate::i18n::trc("允许重名追加"),
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.attr_editor.policy,
                                    AttributeDuplicatePolicy::Overwrite,
                                    crate::i18n::trc("同名覆盖"),
                                );
                                ui.selectable_value(
                                    &mut self.attr_editor.policy,
                                    AttributeDuplicatePolicy::Append,
                                    crate::i18n::trc("允许重名追加"),
                                );
                            });
                        if ui.button(crate::i18n::trc("设置属性")).clicked() {
                            attr_action = Some(AttrPanelAction::Set {
                                key: self.attr_editor.new_key.clone(),
                                value: self.attr_editor.new_value.clone(),
                                policy: self.attr_editor.policy,
                            });
                        }
                    });
                    ui.collapsing(
                        crate::ui_fmt!("批量赋值（已选 {selected_count} 个节点）"),
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.label(crate::i18n::trc("键"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.attr_editor.batch_key)
                                        .desired_width(70.0),
                                );
                                ui.label(crate::i18n::trc("值"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.attr_editor.batch_value)
                                        .desired_width(84.0),
                                );
                            });
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("attr_batch_policy")
                                    .selected_text(match self.attr_editor.batch_policy {
                                        AttributeDuplicatePolicy::Overwrite => crate::i18n::trc("同名覆盖"),
                                        AttributeDuplicatePolicy::Append => crate::i18n::trc("允许重名追加"),
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.attr_editor.batch_policy,
                                            AttributeDuplicatePolicy::Overwrite,
                                            crate::i18n::trc("同名覆盖"),
                                        );
                                        ui.selectable_value(
                                            &mut self.attr_editor.batch_policy,
                                            AttributeDuplicatePolicy::Append,
                                            crate::i18n::trc("允许重名追加"),
                                        );
                                    });
                                if ui
                                    .add_enabled(
                                        selected_count > 0,
                                        egui::Button::new(crate::ui_fmt!(
                                            "批量赋值到 {selected_count} 个节点"
                                        )),
                                    )
                                    .clicked()
                                {
                                    attr_action = Some(AttrPanelAction::Batch {
                                        key: self.attr_editor.batch_key.clone(),
                                        value: self.attr_editor.batch_value.clone(),
                                        policy: self.attr_editor.batch_policy,
                                    });
                                }
                            });
                            ui.label(
                                egui::RichText::new(
                                    crate::i18n::trc("只作用于当前选中的节点，一次撤销；重名策略同上。"),
                                )
                                .small()
                                .color(muted),
                            );
                        },
                    );
                    ui.add_space(6.0);

                    // 备注与链接入口
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("编辑备注 / 链接")).clicked() {
                            edit_note = true;
                        }
                        if node.primary_link().is_some() && ui.button(crate::i18n::trc("打开链接")).clicked() {
                            open_link = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .button(crate::i18n::trc("管理链接…"))
                            .on_hover_text(crate::i18n::trc("多链接、目标节点选择、复制节点链接、图内/跨图跳转"))
                            .clicked()
                        {
                            manage_links = true;
                        }
                        if !node.extra_links.is_empty() {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "共 {} 条链接（额外 {} 条）",
                                    node.all_links().len(),
                                    node.extra_links.len()
                                ))
                                .small()
                                .color(muted),
                            );
                        }
                    });
                    if let Some(members) = &sel_clone_members {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "克隆节点：与另外 {} 个成员双向同步子树",
                                members.len().saturating_sub(1)
                            ))
                            .small()
                            .color(theme::LINK_BADGE),
                        );
                        if ui
                            .small_button(crate::i18n::trc("解除克隆（转为独立）"))
                            .on_hover_text(crate::i18n::trc("解除后该节点成为独立副本；其余成员继续同步"))
                            .clicked()
                        {
                            detach_clone = true;
                        }
                        ui.label(
                            egui::RichText::new(
                                crate::i18n::trc("保存时写入 FreeMind 克隆 hook；重开后恢复同步；解除/删除成员会更新 hook"),
                            )
                            .small()
                            .color(muted),
                        );
                    } else if let Some(member) = sel_clone_member_of {
                        ui.separator();
                        let member_title = self
                            .map
                            .find(member)
                            .map(node_title_plain)
                            .unwrap_or_default();
                        let brief: String = member_title.chars().take(18).collect();
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "位于克隆子树内：随成员「{brief}」同步（不能单独解除）"
                            ))
                            .small()
                            .color(theme::LINK_BADGE),
                        );
                    }
                });
            });

        let Some(id) = sel else {
            return;
        };
        if let Some(side) = side_action {
            self.set_branch_side(id, side, ctx);
        }
        if let Some((kind, idx)) = icon_list_action {
            match kind {
                0 => self.move_node_icon(id, idx, -1, ctx),
                1 => self.move_node_icon(id, idx, 1, ctx),
                _ => self.remove_node_icon_at(id, idx, ctx),
            }
        }
        if let Some(code) = icon_click {
            self.toggle_node_icon(id, &code, ctx);
        }
        if icon_clear {
            self.clear_node_icons(id, ctx);
        }
        if import_custom_icon {
            self.import_custom_icon_dialog(ctx);
        }
        if !look_changes.is_empty() {
            self.update_node_look(id, crate::i18n::trc("已更新节点外观"), ctx, |n| {
                for f in &look_changes {
                    f(n);
                }
            });
        }
        if reset_appearance {
            self.reset_node_appearance(id, ctx);
        }
        // T33：执行格式刷动作（每个动作至多一次撤销；无变化不写撤销）。
        if copy_style {
            self.copy_node_style(id, ctx);
        }
        if apply_style {
            self.apply_style_to_selected(ctx, false);
        }
        if apply_style_level {
            self.apply_style_to_selected(ctx, true);
        }
        if clear_selected_style {
            self.clear_selected_appearance(ctx);
        }
        if cancel_style_brush {
            self.clear_style_brush(ctx);
        }
        // T40：应用属性编辑器动作（一次动作一次撤销；与其它样式修改共用撤销栈）。
        if let Some(action) = attr_action {
            match action {
                AttrPanelAction::Set { key, value, policy } => {
                    self.set_node_attribute(id, &key, &value, policy, ctx)
                }
                AttrPanelAction::Update { index, key, value } => {
                    self.edit_node_attribute(id, index, &key, &value, ctx)
                }
                AttrPanelAction::Move { index, delta } => {
                    self.move_node_attribute(id, index, delta, ctx)
                }
                AttrPanelAction::Remove { index } => self.remove_node_attribute(id, index, ctx),
                AttrPanelAction::RemoveKey { key } => {
                    self.remove_node_attributes_by_key(id, &key, ctx)
                }
                AttrPanelAction::Batch { key, value, policy } => {
                    self.assign_attribute_to_selected(&key, &value, policy, ctx)
                }
            }
        }
        if start_link {
            self.linking_from = Some(id);
            self.set_status(
                ctx,
                crate::i18n::trc("请点击目标节点创建箭头链接（Esc 取消）"),
            );
        }
        if let Some(idx) = del_arrow {
            self.remove_arrowlink(id, idx, ctx);
        }
        if let Some(idx) = edit_arrow {
            self.open_arrow_editor(id, idx, ctx);
        }
        if edit_note {
            self.open_note_editor(ctx);
        }
        if open_link {
            self.open_link(ctx);
        }
        if manage_links {
            self.open_link_editor(ctx);
        }
        if open_attr_manager {
            self.open_attribute_manager();
        }
        if let Some(mode) = attr_view_action {
            self.set_attribute_view_mode(mode, ctx);
        }
        if detach_clone {
            self.detach_clone_selected(ctx);
        }
    }

    /// 底部常驻富文本备注面板（T28）：可收起；按节点 ID 保存草稿，
    /// 切换选区时不串写；取消/收起丢弃草稿恢复已保存备注；复杂表格只读显示。
    pub(crate) fn notes_panel(&mut self, ctx: &Context) {
        let muted = self.prefs.theme.text_muted();
        let dark = self.prefs.theme.is_dark();
        let base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let selected = self.selected;
        // T47：全局只读模式仅允许查看/选择/导航，备注面板的编辑、保存与格式插入全部禁用。
        let global_read_only = self.prefs.read_only;

        // 选区变化：仅清理上一节点“未修改”的空草稿；已修改草稿仍按原节点 ID 保留，
        // 这样切换选区不会把旧节点的编辑内容写进新节点。
        if self.note_panel.last_selected != selected {
            if let Some(prev) = self.note_panel.last_selected {
                if self
                    .note_panel
                    .drafts
                    .get(&prev)
                    .map(|d| !d.dirty)
                    .unwrap_or(false)
                {
                    self.note_panel.drafts.remove(&prev);
                }
            }
            self.note_panel.last_selected = selected;
            self.note_panel.status.clear();
        }

        let node = selected.and_then(|id| self.map.find(id).cloned());
        let draft = selected.and_then(|id| self.note_panel.drafts.get(&id).cloned());
        let node_label = node
            .as_ref()
            .map(|n| {
                let text = node_title_plain(n).replace(['\n', '\r'], " ");
                let text = text.trim().to_string();
                if text.chars().count() > 20 {
                    text.chars().take(19).collect::<String>() + "…"
                } else {
                    text
                }
            })
            .unwrap_or_default();
        let mut markup = selected
            .and_then(|id| self.note_panel_markup(id))
            .unwrap_or_default();
        let initial_markup = markup.clone();
        let dirty = draft.as_ref().map(|d| d.dirty).unwrap_or(false);
        let mut link_url = self.note_panel.link_url.clone();
        let mut pending_action: Option<RichToolbarAction> = None;
        let mut pending_view_image: Option<String> = None;
        let mut do_save = false;
        let mut do_cancel = false;
        let mut do_close = false;
        let mut read_only = selected
            .map(|id| self.note_panel_read_only(id))
            .unwrap_or(false);

        egui::TopBottomPanel::bottom("notes_panel")
            .resizable(true)
            .default_height(210.0)
            .min_height(110.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(crate::i18n::trc("备注"));
                    if !node_label.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("· {node_label}"))
                                .color(muted)
                                .small(),
                        );
                    }
                    if dirty {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("（有未保存修改）"))
                                .color(Color32::from_rgb(0xd9, 0x77, 0x06))
                                .small(),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(crate::i18n::trc("收起"))
                            .on_hover_text(crate::i18n::trc("收起面板并丢弃未保存草稿"))
                            .clicked()
                        {
                            do_close = true;
                        }
                        if node.is_some() {
                            if ui
                                .add_enabled(dirty && !read_only, egui::Button::new(crate::i18n::trc("保存")))
                                .clicked()
                            {
                                do_save = true;
                            }
                            if ui.add_enabled(dirty, egui::Button::new(crate::i18n::trc("取消"))).clicked() {
                                do_cancel = true;
                            }
                        }
                    });
                });
                if !self.note_panel.status.is_empty() {
                    ui.label(
                        egui::RichText::new(crate::i18n::tt(&self.note_panel.status))
                            .color(muted)
                            .small(),
                    );
                }
                if node.is_none() {
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("请先选择一个节点查看或编辑备注（原「编辑备注 / 链接」弹窗保留）"),
                        )
                        .color(muted),
                    );
                    return;
                }
                // T28/T47：复杂表格或全局只读模式下仅只读显示预览。
                let complex_table = crate::rich::html_has_complex_table(&markup);
                read_only = global_read_only || complex_table;
                if global_read_only {
                    ui.colored_label(
                        Color32::from_rgb(0xd9, 0x77, 0x06),
                        crate::i18n::trc("只读模式：备注仅可查看；编辑、保存与插入链接/列表/字体等格式均已禁用。"),
                    );
                } else if complex_table {
                    ui.colored_label(
                        Color32::from_rgb(0xd9, 0x77, 0x06),
                        crate::i18n::trc("此备注含复杂表格（合并单元格/嵌套表格等），仅只读显示；不支持在此编辑。"),
                    );
                }
                if let Some(action) = rich_toolbar(ui, &mut link_url, false, !read_only) {
                    pending_action = Some(action);
                }
                let resp = ui.add_enabled(
                    !read_only,
                    egui::TextEdit::multiline(&mut markup)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .hint_text(crate::i18n::trc("在此编辑备注标记，或使用「编辑备注 / 链接」弹窗…")),
                );
                if let Some(action) = pending_action.take() {
                    let status = apply_rich_toolbar_action(ctx, &mut markup, resp.id, action);
                    self.note_panel.status = status;
                    resp.request_focus();
                }
                // 实时富文本预览（含表格与局部字体），与画布共用同一套解析和绘制。
                ui.add_space(4.0);
                ui.label(egui::RichText::new(crate::i18n::trc("预览")).small().color(muted));
                let doc = crate::rich::parse_html(&markup);
                let preview_w = (ui.available_width() - 16.0).max(120.0);
                let content_h = crate::rich::measure_doc(
                    ctx,
                    &doc,
                    13.0,
                    Some(preview_w),
                    base_dir.as_deref(),
                    1.0,
                )
                .y;
                let preview_h = (content_h + 16.0).max(40.0);
                let (bg, text_color) = if dark {
                    (
                        Color32::from_rgb(0x1f, 0x24, 0x30),
                        Color32::from_rgb(0xdd, 0xe3, 0xec),
                    )
                } else {
                    (Color32::WHITE, Color32::from_rgb(0x1f, 0x29, 0x37))
                };
                egui::ScrollArea::vertical()
                    .id_salt("notes_panel_preview")
                    .max_height(180.0)
                    .show(ui, |ui| {
                        let (rect, preview_resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), preview_h),
                            Sense::click(),
                        );
                        let p = ui.painter_at(rect);
                        p.rect_filled(rect, 4.0, bg);
                        p.rect_stroke(
                            rect,
                            4.0,
                            Stroke::new(1.0_f32, ui.visuals().weak_text_color()),
                            StrokeKind::Inside,
                        );
                        let inner = rect.shrink(8.0);
                        crate::rich::paint_doc(
                            ctx,
                            &p,
                            &doc,
                            inner.min,
                            13.0,
                            Some(inner.width()),
                            text_color,
                            base_dir.as_deref(),
                            1.0,
                        );
                        // T30：点击备注预览中的图片打开放大查看窗口。
                        if preview_resp.clicked() {
                            if let Some(pos) = preview_resp.interact_pointer_pos() {
                                let images = crate::rich::layout_images(
                                    ctx,
                                    &doc,
                                    inner.min,
                                    13.0,
                                    Some(inner.width()),
                                    base_dir.as_deref(),
                                    1.0,
                                );
                                if let Some(src) = crate::rich::image_at_point(&images, pos) {
                                    pending_view_image = Some(src.to_string());
                                }
                            }
                        }
                    });
            });

        // 窗口关闭后再写回状态/应用动作，避免与闭包内的只读借用冲突。
        self.note_panel.link_url = link_url;
        if let Some(src) = pending_view_image {
            self.open_image_viewer(&src, selected);
        }
        if let Some(id) = selected {
            if markup != initial_markup && !read_only {
                let _ = self.set_note_panel_draft(id, &markup);
            }
            if do_cancel {
                self.cancel_note_panel_edit(id, ctx);
            } else if do_save {
                // 只保存当前选区的节点；旧节点的草稿仍绑定旧节点 ID，不会串写。
                let _ = self.apply_note_panel_edit(id, &markup, ctx);
            }
        }
        if do_close {
            self.close_notes_panel(ctx);
        }
    }

    // -----------------------------------------------------------------------
    // 底部状态栏
    // -----------------------------------------------------------------------

    pub(crate) fn bottom_bar(&mut self, ctx: &Context) {
        let lang = self.ui_lang();
        // 底部状态栏避开系统栏/手势区；中央画布仍可铺满安全区之外的可视区域。
        let mut frame = egui::Frame::side_top_panel(&ctx.style());
        crate::platform::apply_safe_area(
            &mut frame,
            crate::platform::safe_area_insets(ctx),
            false,
            true,
        );
        egui::TopBottomPanel::bottom("status").frame(frame).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let now = ctx.input(|i| i.time);
                if self.linking_from.is_some() {
                    ui.colored_label(
                        theme::DROP_TARGET,
                        tr_fmt(
                            lang,
                            "连线模式：点击画布中的目标节点创建箭头链接，按 {} 取消",
                            &[&self.primary_key_text(CommandId::Cancel)],
                        ),
                    );
                } else if now < self.status_until && !self.status.is_empty() {
                    ui.colored_label(theme::SELECTION, self.status.as_str());
                } else if let Some(notice) = self.clone_notice.clone() {
                    // T42：克隆同步因冲突/失效被解除时的提示（不伪装同步成功）。
                    ui.colored_label(Color32::from_rgb(0xd9, 0x77, 0x06), notice);
                } else if let Some(warning) = self.map.clone_compat_warning() {
                    // N-02：children-only/嵌套等无法完整支持的 FreeMind 克隆 hook 保护提示。
                    ui.colored_label(Color32::from_rgb(0xd9, 0x77, 0x06), warning);
                } else {
                    // T61：状态栏提示中的快捷键来自命令表当前绑定（平台感知）。
                    let hint = tr_fmt(
                        lang,
                        "双击编辑 · {} 子节点 · {} 兄弟 · {} / {} 排序 · 右键样式 · {} 查找 · {} 替换",
                        &[
                            &self.primary_key_text(CommandId::AddChild),
                            &self.primary_key_text(CommandId::AddSibling),
                            &self.primary_key_text(CommandId::MoveUp),
                            &self.primary_key_text(CommandId::MoveDown),
                            &self.primary_key_text(CommandId::Find),
                            &self.primary_key_text(CommandId::Replace),
                        ],
                    );
                    ui.label(
                        egui::RichText::new(hint)
                        .color(self.prefs.theme.text_muted())
                        .small(),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(crate::ui_fmt!("缩放 {:.0}%", self.view.zoom * 100.0));
                    // 触屏设备在缩放百分比旁提供可点按的缩放/适应按钮；桌面未收到触摸输入时不改变状态栏。
                    if ctx.input(|i| i.has_touch_screen()) {
                        let zoom = self.view.zoom;
                        if ui
                            .add_enabled(
                                zoom < 4.0 - 1e-4,
                                egui::Button::new("+").min_size(egui::vec2(32.0, 26.0)),
                            )
                            .clicked()
                        {
                            self.zoom_by(self.canvas, 1.2);
                        }
                        if ui
                            .add_enabled(
                                zoom > 0.15 + 1e-4,
                                egui::Button::new("-").min_size(egui::vec2(32.0, 26.0)),
                            )
                            .clicked()
                        {
                            self.zoom_by(self.canvas, 1.0 / 1.2);
                        }
                        if ui
                            .add(egui::Button::new(crate::i18n::trc("适应")).min_size(egui::vec2(48.0, 26.0)))
                            .clicked()
                        {
                            self.fit_pending = true;
                        }
                    }
                    ui.separator();
                    ui.label(crate::ui_fmt!(
                        "节点 {} · 可见 {}",
                        self.cached_total_nodes, self.cached_visible_nodes
                    ));
                    ui.separator();
                    let mode_label = match self.style.mode {
                        LayoutMode::MindMap => crate::i18n::trc("导图"),
                        LayoutMode::LogicRight => crate::i18n::trc("逻辑图"),
                    };
                    ui.label(
                        egui::RichText::new(mode_label)
                            .color(self.prefs.theme.text_muted())
                            .small(),
                    );
                    if self.split_enabled() {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {} {}",
                                tr(lang, "分屏"),
                                tr(lang, "焦点"),
                                tr(lang, self.focused_pane().label())
                            ))
                            .color(theme::SELECTION)
                            .small(),
                        );
                    }
                });
            });
        });
    }

    // -----------------------------------------------------------------------
    // 弹窗（帮助 / 关于 / 退出确认 / 备注与链接）
    // -----------------------------------------------------------------------

    /// T55/T56 导出设置窗口：范围、折叠、备注与位图参数；确认后才选择保存路径。
    pub(crate) fn export_dialog_window(&mut self, ctx: &Context) {
        if self.export_dialog.is_none() {
            return;
        }
        let selected = self.selected.filter(|id| self.map.find(*id).is_some());
        let selected_title = selected
            .and_then(|id| self.map.find(id))
            .map(node_title_plain);
        // 导出设置只作用于当前活动标签页；切换/关闭标签页时该窗口会由 app 层重置。
        let active_tab_name = self.tab_display_name(self.tabs.active);
        let mut open = true;
        let mut cancel = false;
        let mut confirm = false;
        egui::Window::new(crate::i18n::trc("导出设置"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let Some(state) = self.export_dialog.as_mut() else {
                    return;
                };
                let kind_label = match state.kind {
                    ExportKind::Svg => crate::i18n::trc("SVG 矢量图"),
                    ExportKind::Pdf => crate::i18n::trc("PDF 文档（矢量）"),
                    ExportKind::Opml => crate::i18n::trc("OPML 大纲"),
                    ExportKind::Markdown => crate::i18n::trc("Markdown 文档"),
                    ExportKind::Html => crate::i18n::trc("离线 HTML 网页"),
                    ExportKind::Png => crate::i18n::trc("PNG 图片"),
                    ExportKind::Jpeg => crate::i18n::trc("JPEG 图片"),
                };
                ui.label(crate::ui_fmt!("格式：{kind_label}"));
                ui.label(crate::ui_fmt!("当前标签页：{active_tab_name}"));
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("导出范围："));
                    ui.radio_value(&mut state.branch_only, false, crate::i18n::trc("全图"));
                    let label = match &selected_title {
                        Some(t) => crate::ui_fmt!("选中分支（{}）", export_short_title(t, 16)),
                        None => crate::i18n::trc("选中分支（未选择节点）").to_string(),
                    };
                    ui.add_enabled(
                        selected.is_some(),
                        egui::RadioButton::new(state.branch_only, label),
                    )
                    .on_disabled_hover_text(crate::i18n::trc("请先在画布或大纲中选中一个节点"));
                });
                if state.branch_only && selected.is_none() {
                    state.branch_only = false;
                }
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("折叠处理："));
                    ui.radio_value(&mut state.current_fold, false, crate::i18n::trc("全部展开"));
                    ui.radio_value(
                        &mut state.current_fold,
                        true,
                        crate::i18n::trc("保持当前折叠"),
                    );
                });
                ui.label(crate::i18n::trc(crate::i18n::trc(
                    "“保持当前折叠”保留折叠节点本身，但不导出其折叠隐藏的后代。",
                )));
                ui.checkbox(
                    &mut state.include_notes,
                    crate::i18n::trc("包含备注（大纲备注、备注徽标与备注附录）"),
                );
                if state.kind == ExportKind::Pdf {
                    // T57：PDF 固定为单页矢量输出，页面随内容自适应；打印分页由 T59 负责。
                    ui.label(crate::i18n::trc(
                        "PDF 为单页矢量输出：边、云框、图标保持矢量，文字可选中复制；页面尺寸随内容自适应。",
                    ));
                }

                if matches!(state.kind, ExportKind::Png | ExportKind::Jpeg) {
                    ui.separator();
                    ui.label(crate::i18n::trc(crate::i18n::trc(
                        "位图尺寸（整图离屏渲染，与窗口大小无关）：",
                    )));
                    // 三选一：倍率 / 指定宽度 / 指定高度；用局部状态避免互斥的 Option 被写坏
                    let mut mode = if state.width_px.is_some() {
                        1
                    } else if state.height_px.is_some() {
                        2
                    } else {
                        0
                    };
                    let mut width_val = state.width_px.unwrap_or(2000).clamp(1, 100_000);
                    let mut height_val = state.height_px.unwrap_or(1200).clamp(1, 100_000);
                    let mut scale = state.scale;
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut mode, 0, crate::i18n::trc("按倍率"));
                        ui.radio_value(&mut mode, 1, crate::i18n::trc("按宽度"));
                        ui.radio_value(&mut mode, 2, crate::i18n::trc("按高度"));
                    });
                    match mode {
                        0 => {
                            ui.horizontal(|ui| {
                                ui.label(crate::i18n::trc("倍率："));
                                ui.add(
                                    egui::DragValue::new(&mut scale)
                                        .range(0.1..=16.0)
                                        .speed(0.1)
                                        .suffix("×"),
                                );
                            });
                        }
                        1 => {
                            ui.horizontal(|ui| {
                                ui.label(crate::i18n::trc("输出宽度："));
                                ui.add(
                                    egui::DragValue::new(&mut width_val)
                                        .range(1..=100_000)
                                        .speed(1)
                                        .suffix(" px"),
                                );
                                ui.label(crate::i18n::trc("高度按比例自动计算"));
                            });
                        }
                        _ => {
                            ui.horizontal(|ui| {
                                ui.label(crate::i18n::trc("输出高度："));
                                ui.add(
                                    egui::DragValue::new(&mut height_val)
                                        .range(1..=100_000)
                                        .speed(1)
                                        .suffix(" px"),
                                );
                                ui.label(crate::i18n::trc("宽度按比例自动计算"));
                            });
                        }
                    }
                    state.scale = if scale.is_finite() && scale > 0.0 {
                        scale
                    } else {
                        2.0
                    };
                    match mode {
                        0 => {
                            state.width_px = None;
                            state.height_px = None;
                        }
                        1 => {
                            state.width_px = Some(width_val);
                            state.height_px = None;
                        }
                        _ => {
                            state.height_px = Some(height_val);
                            state.width_px = None;
                        }
                    }
                    if state.kind == ExportKind::Png {
                        ui.checkbox(
                            &mut state.transparent,
                            crate::i18n::trc("透明背景（PNG 保留透明通道）"),
                        );
                    } else {
                        state.transparent = false;
                        ui.label(crate::i18n::trc("JPEG 不支持透明：透明区域会按白色合成。"));
                    }
                    ui.label(crate::ui_fmt!(
                        "上限：单边 {} px、总计 {} 万像素、倍率 {}；超出时会提示可行尺寸。",
                        crate::export::BITMAP_MAX_SIDE,
                        crate::export::BITMAP_MAX_PIXELS / 10_000,
                        crate::export::BITMAP_MAX_SCALE
                    ));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::trc("导出…")).clicked() {
                        confirm = true;
                    }
                    if ui.button(crate::i18n::trc("取消")).clicked() {
                        cancel = true;
                    }
                    ui.label(crate::i18n::trc("导出只读取当前文档，不修改地图或撤销栈。"));
                });
            });
        if !open || cancel {
            self.close_export_dialog();
        } else if confirm {
            self.confirm_export_dialog(ctx);
        }
    }

    /// T59/T60 打印预览窗口：纸张/方向/边距/分页设置、每页真实缩略图、页码范围、
    /// 输出目标（打印到文件或发送到系统打印机）与取消正在进行的打印任务。
    ///
    /// 窗口、菜单与命令表共用入口；预览与输出使用同一份分页计划，缩略图是每页真实内容的
    /// 离屏渲染结果（不是页数占位）。只读模式下同样可预览与输出，不修改文档。
    pub(crate) fn print_dialog_window(&mut self, ctx: &Context) {
        if self.print_dialog.is_none() {
            return;
        }
        // 预览缓存：文档或设置变化时重建真实页缩略图（与输出相同的分页计划与几何）。
        self.ensure_print_preview(ctx);
        let printing = self.print_job_running();
        let mut open = true;
        let mut close = false;
        let mut confirm = false;
        let mut refresh_printers = false;
        let mut cancel_print = false;
        egui::Window::new(crate::i18n::trc("打印预览"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_size([760.0, 660.0])
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let Some(state) = self.print_dialog.as_mut() else {
                    return;
                };
                // ---- 页面设置：纸张、方向、边距 ----
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("纸张："));
                    for paper in crate::print::PaperSize::ALL {
                        ui.radio_value(&mut state.options.paper, paper, paper.label());
                    }
                    ui.separator();
                    ui.label(crate::i18n::trc("方向："));
                    for orientation in crate::print::PrintOrientation::ALL {
                        ui.radio_value(
                            &mut state.options.orientation,
                            orientation,
                            crate::i18n::trc(orientation.label()),
                        );
                    }
                    ui.separator();
                    ui.label(crate::i18n::trc("边距（毫米）："));
                    ui.add(
                        egui::DragValue::new(&mut state.options.margin_mm)
                            .range(0.0..=crate::print::MAX_MARGIN_MM)
                            .speed(0.5)
                            .suffix(" mm"),
                    );
                });
                // ---- 分页方式：单页适配 / 多页拼接 ----
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("分页："));
                    for fit in crate::print::PrintFit::ALL {
                        ui.radio_value(&mut state.options.fit, fit, crate::i18n::trc(fit.label()));
                    }
                    ui.checkbox(
                        &mut state.options.include_notes,
                        crate::i18n::trc("包含备注"),
                    );
                    if state.options.fit == crate::print::PrintFit::Tile {
                        ui.separator();
                        ui.label(crate::i18n::trc("拼接缩放："));
                        ui.add(
                            egui::DragValue::new(&mut state.options.scale)
                                .range(crate::print::MIN_TILE_SCALE..=crate::print::MAX_TILE_SCALE)
                                .speed(0.05)
                                .suffix("×"),
                        );
                        ui.label(crate::i18n::trc("页间重叠（毫米）："));
                        ui.add(
                            egui::DragValue::new(&mut state.options.overlap_mm)
                                .range(0.0..=crate::print::MAX_OVERLAP_MM)
                                .speed(0.5)
                                .suffix(" mm"),
                        );
                    }
                });
                let plan_page_count = state
                    .preview
                    .as_ref()
                    .and_then(|p| p.plan.as_ref())
                    .map(|p| p.page_count());
                if let Some(count) = plan_page_count {
                    ui.label(crate::ui_fmt!(
                        "共 {} 页 · {} {} · 边距 {:.1} mm · {}",
                        count,
                        state.options.paper.label(),
                        crate::i18n::trc(state.options.orientation.label()),
                        state.options.margin_mm,
                        crate::i18n::trc(state.options.fit.label())
                    ));
                } else if let Some(error) = state.preview.as_ref().and_then(|p| p.error.clone()) {
                    ui.colored_label(
                        egui::Color32::from_rgb(0xB0, 0x30, 0x30),
                        crate::i18n::tt(&error),
                    );
                }
                ui.separator();
                // ---- 每页真实内容缩略图（与输出相同的分页几何渲染的位图） ----
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        let Some(preview) = state.preview.as_ref() else {
                            ui.label(crate::i18n::trc("正在生成预览…"));
                            return;
                        };
                        let Some(plan) = preview.plan.as_ref() else {
                            return;
                        };
                        if preview.textures.is_empty() {
                            ui.label(crate::i18n::trc("没有页面可预览"));
                            return;
                        }
                        // 页码范围之外的页面以深灰显示，提示不会被输出；范围非法时不置灰。
                        let selected: Vec<usize> =
                            crate::print::parse_page_range(&state.range, plan.page_count())
                                .unwrap_or_else(|_| (0..plan.page_count()).collect());
                        ui.horizontal_wrapped(|ui| {
                            for (index, texture) in preview.textures.iter().enumerate() {
                                let page = &plan.pages[index];
                                let show_w = 160.0_f32;
                                let show_h = show_w * page.page_h_pt / page.page_w_pt;
                                let in_range = selected.contains(&index);
                                ui.vertical(|ui| {
                                    let caption = if in_range {
                                        crate::ui_fmt!("第 {} 页", page.number())
                                    } else {
                                        crate::ui_fmt!("第 {} 页（不在页码范围）", page.number())
                                    };
                                    ui.label(caption);
                                    let image = egui::Image::new((
                                        texture.id(),
                                        egui::vec2(show_w, show_h),
                                    ))
                                    .tint(if in_range {
                                        egui::Color32::WHITE
                                    } else {
                                        egui::Color32::from_gray(0x90)
                                    });
                                    ui.add(image);
                                });
                            }
                        });
                    });
                ui.separator();
                // ---- 输出目标与页码范围 ----
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("输出目标："));
                    ui.radio_value(
                        &mut state.to_printer,
                        false,
                        crate::i18n::trc("打印到文件（虚拟打印）"),
                    );
                    ui.radio_value(
                        &mut state.to_printer,
                        true,
                        crate::i18n::trc("发送到系统打印机"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("页码范围："));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.range)
                            .hint_text(crate::i18n::trc("例如 1-3,5（留空表示全部）"))
                            .desired_width(180.0),
                    );
                    match plan_page_count {
                        Some(count) => match crate::print::parse_page_range(&state.range, count) {
                            Ok(pages) => {
                                ui.label(crate::ui_fmt!("已选 {} 页", pages.len()));
                            }
                            Err(e) => {
                                ui.colored_label(
                                    egui::Color32::from_rgb(0xB0, 0x30, 0x30),
                                    crate::i18n::tt(&e),
                                );
                            }
                        },
                        None => {
                            ui.label(crate::i18n::trc("预览生成后才可校验页码范围"));
                        }
                    }
                });
                if state.to_printer {
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("打印机："));
                        if state.printers.is_empty() {
                            // 平台诊断（Unix：未安装 CUPS 命令/无队列/枚举失败）；无诊断时回退通用提示。
                            let issue = state.printer_issue.clone().unwrap_or_else(|| {
                                crate::i18n::trc("未检测到可用的系统打印机").to_string()
                            });
                            ui.colored_label(
                                egui::Color32::from_rgb(0xB0, 0x30, 0x30),
                                crate::i18n::tt(&issue),
                            );
                            ui.label(crate::i18n::trc(
                                "可改用“打印到文件（虚拟打印）”输出多页 PDF。",
                            ));
                        } else {
                            let current = state.printer.clone().unwrap_or_default();
                            egui::ComboBox::from_id_salt("freemind-print-device")
                                .selected_text(if current.is_empty() {
                                    crate::i18n::trc("请选择打印机").to_string()
                                } else {
                                    current
                                })
                                .show_ui(ui, |ui| {
                                    for name in &state.printers {
                                        ui.selectable_value(
                                            &mut state.printer,
                                            Some(name.clone()),
                                            name,
                                        );
                                    }
                                });
                        }
                        if ui.button(crate::i18n::trc("刷新设备")).clicked() {
                            refresh_printers = true;
                        }
                    });
                    // 有设备但无默认队列时显示提示（已自动选择第一个可用设备）；Windows 无此提示。
                    if !state.printers.is_empty() {
                        if let Some(issue) = state.printer_issue.clone() {
                            ui.label(crate::i18n::tt(&issue));
                        }
                    }
                    ui.label(crate::i18n::trc(
                        "设备列表来自系统；发送后由系统打印队列管理，应用无法再取消。",
                    ));
                }
                if printing {
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("正在准备打印…"));
                        if ui.button(crate::i18n::trc("取消打印")).clicked() {
                            cancel_print = true;
                        }
                    });
                }
                if let Some(error) = state.error.clone() {
                    ui.colored_label(
                        egui::Color32::from_rgb(0xB0, 0x30, 0x30),
                        crate::i18n::tt(&error),
                    );
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let confirm_label = if state.to_printer {
                        crate::i18n::trc("打印…")
                    } else {
                        crate::i18n::trc("输出打印文件…")
                    };
                    if ui
                        .add_enabled(!printing, egui::Button::new(confirm_label))
                        .clicked()
                    {
                        confirm = true;
                    }
                    if ui.button(crate::i18n::trc("关闭")).clicked() {
                        close = true;
                    }
                    ui.label(crate::i18n::trc(
                        "打印预览只读取当前文档，不修改地图或撤销栈。",
                    ));
                });
            });
        if refresh_printers {
            self.refresh_print_printers();
        }
        if cancel_print {
            self.cancel_print_job(ctx);
        }
        if !open || close {
            self.close_print_dialog();
        } else if confirm {
            self.confirm_print_dialog(ctx);
        }
    }

    // -----------------------------------------------------------------------
    // 链接、箭头与克隆窗口（T38/T39/T42）
    // -----------------------------------------------------------------------

    /// 外部资源确认、链接提示、链接管理与箭头编辑窗口（T38/T39）。
    ///
    /// 窗口绘制期间只收集动作，绘制结束后再调用 app 层命令，避免借用冲突；
    /// 所有确认/取消/校验失败路径都不修改节点上的链接与箭头数据。
    pub(crate) fn link_windows(&mut self, ctx: &Context) {
        let muted = self.prefs.theme.text_muted();
        let warning = Color32::from_rgb(0xd9, 0x77, 0x06);
        let error = Color32::from_rgb(0xb4, 0x1c, 0x1c);

        // 打开外部资源前的确认（T38）：确认前不启动浏览器/系统程序。
        if let Some(pending) = self.pending_link_open.clone() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new(crate::i18n::trc("确认打开外部资源"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    let heading = if pending.kind == LinkOpenKind::Url {
                        crate::i18n::trc("即将在系统浏览器中打开以下外部链接：")
                    } else {
                        crate::i18n::trc("即将交给系统默认程序打开以下本地文件/目录：")
                    };
                    ui.label(heading);
                    ui.add(
                        egui::Label::new(egui::RichText::new(&pending.target).monospace()).wrap(),
                    );
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!("节点上的链接原文：{}", pending.raw))
                            .small()
                            .color(muted),
                    );
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("仅在你确认后才打开；取消不会修改或删除节点上的链接。外部程序的行为由系统及其关联应用决定。"),
                        )
                        .small()
                        .color(muted),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("打开")).clicked() {
                            confirm = true;
                        }
                        if ui.button(crate::i18n::trc("取消")).clicked() {
                            cancel = true;
                        }
                    });
                });
            if !open || cancel {
                self.cancel_link_open(ctx);
            } else if confirm {
                self.confirm_link_open(ctx);
            }
        }

        // 缺失目标 / 危险链接等提示（T38）：只提示，不改写或删除链接。
        if let Some(msg) = self.link_notice.clone() {
            let mut open = true;
            let mut dismiss = false;
            egui::Window::new(crate::i18n::trc("链接提示"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(msg.as_str());
                    ui.label(
                        egui::RichText::new(crate::i18n::trc(
                            "链接本身未被修改或删除；可在「管理链接…」中修正目标。",
                        ))
                        .small()
                        .color(muted),
                    );
                    if ui.button(crate::i18n::trc("知道了")).clicked() {
                        dismiss = true;
                    }
                });
            if !open || dismiss {
                self.dismiss_link_notice();
            }
        }

        // 链接管理窗口（T38）：多链接、目标选择、复制节点链接、打开指定链接。
        if self.link_editor.is_some() {
            let mut open = true;
            let (id, mut new_link, mut target_filter, status) = match self.link_editor.as_ref() {
                Some(e) => (
                    e.id,
                    e.new_link.clone(),
                    e.target_filter.clone(),
                    e.status.clone(),
                ),
                None => (0, String::new(), String::new(), String::new()),
            };
            let node_present = self.map.find(id).is_some();
            let node_title = self.map.find(id).map(node_title_plain).unwrap_or_default();
            let links: Vec<String> = self
                .map
                .find(id)
                .map(|n| n.all_links().into_iter().map(str::to_string).collect())
                .unwrap_or_default();
            let base_dir = self
                .file_path
                .as_ref()
                .and_then(|p| p.parent())
                .map(std::path::Path::to_path_buf);
            let link_kinds: Vec<&'static str> = links
                .iter()
                .map(|l| link_kind_label(classify_link(l, base_dir.as_deref())))
                .collect();
            let mut candidates: Vec<(NodeId, String)> = Vec::new();
            {
                let filter_lower = target_filter.to_lowercase();
                fn walk(
                    n: &Node,
                    depth: usize,
                    self_id: NodeId,
                    filter: &str,
                    out: &mut Vec<(NodeId, String)>,
                ) {
                    if out.len() >= 120 {
                        return;
                    }
                    // T23/T46/T47：目标候选只列当前视图可见节点（跳过条件过滤隐藏项，
                    // 并使用专注/仅路径投影后的根）。
                    if n.filter_hidden {
                        return;
                    }
                    let title = node_title_plain(n);
                    if n.id != self_id
                        && (filter.is_empty() || title.to_lowercase().contains(filter))
                    {
                        let mut label = "· ".repeat(depth.min(6));
                        if title.trim().is_empty() {
                            label.push_str("（空节点）");
                        } else {
                            label.push_str(&title.chars().take(30).collect::<String>());
                        }
                        out.push((n.id, label));
                    }
                    for c in &n.children {
                        walk(c, depth + 1, self_id, filter, out);
                    }
                }
                walk(
                    &self.display_map().root,
                    0,
                    id,
                    &filter_lower,
                    &mut candidates,
                );
            }
            let mut action: Option<LinkWindowAction> = None;
            egui::Window::new(crate::i18n::trc("链接管理"))
                .open(&mut open)
                .default_size([580.0, 540.0])
                .show(ctx, |ui| {
                    if !node_present {
                        ui.label(crate::i18n::trc("节点已不存在，链接管理窗口已失效。"));
                        return;
                    }
                    let shown_title = if node_title.trim().is_empty() {
                        crate::i18n::trc("（空节点）")
                    } else {
                        node_title.as_str()
                    };
                    ui.label(crate::ui_fmt!("节点：{shown_title}"));
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("主链接写入 FreeMind 的 LINK；额外链接保存在 freemind-rs 扩展 <freemind-rs-links> 中（本程序完整往返，FreeMind 1.0 只读取主链接）。"),
                        )
                        .small()
                        .color(muted),
                    );
                    ui.separator();
                    ui.label(egui::RichText::new(crate::i18n::trc("已有链接")).strong());
                    if links.is_empty() {
                        ui.label(egui::RichText::new(crate::i18n::trc("（无链接）")).color(muted));
                    }
                    for (idx, link) in links.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}. [{}] {}",
                                    idx + 1,
                                    link_kinds[idx],
                                    link
                                ))
                                .monospace(),
                            );
                            if ui.small_button(crate::i18n::trc("打开")).clicked() {
                                action = Some(LinkWindowAction::Open(link.clone()));
                            }
                            if idx > 0 && ui.small_button(crate::i18n::trc("设为主链接")).clicked() {
                                action = Some(LinkWindowAction::Promote(idx));
                            }
                            if ui.small_button(crate::i18n::trc("删除")).clicked() {
                                action = Some(LinkWindowAction::Remove(idx));
                            }
                        });
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("新链接："));
                        ui.add(
                            egui::TextEdit::singleline(&mut new_link)
                                .hint_text(crate::i18n::trc("https://…、#ID、相对路径.mm#ID 或本地文件/目录"))
                                .desired_width(320.0),
                        );
                        if ui.button(crate::i18n::trc("添加")).clicked() {
                            action = Some(LinkWindowAction::Add(new_link.trim().to_string()));
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("复制节点链接（图内 #ID）")).clicked() {
                            action = Some(LinkWindowAction::CopyLocal);
                        }
                        if ui.button(crate::i18n::trc("复制跨图相对链接")).clicked() {
                            action = Some(LinkWindowAction::CopyCross);
                        }
                    });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("选择目标节点（添加图内 #ID 链接；目标缺少 ID 时自动分配唯一 ID）"),
                        )
                        .strong(),
                    );
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("筛选："));
                        ui.add(
                            egui::TextEdit::singleline(&mut target_filter)
                                .hint_text(crate::i18n::trc("按标题包含筛选"))
                                .desired_width(200.0),
                        );
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("link_editor_targets")
                        .max_height(170.0)
                        .show(ui, |ui| {
                            for (cid, label) in &candidates {
                                if ui.selectable_label(false, label).clicked() {
                                    action = Some(LinkWindowAction::LinkTo(*cid));
                                }
                            }
                        });
                    if !status.is_empty() {
                        ui.colored_label(error, status.as_str());
                    }
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("关闭")).clicked() {
                            action = Some(LinkWindowAction::Close);
                        }
                    });
                });
            if !open || matches!(action, Some(LinkWindowAction::Close)) {
                self.close_link_editor();
            } else {
                let mut clear_new = false;
                match action {
                    Some(LinkWindowAction::Add(raw)) => {
                        if self.add_node_link(id, &raw, ctx) {
                            clear_new = true;
                        }
                    }
                    Some(LinkWindowAction::Remove(idx)) => {
                        self.remove_node_link(id, idx, ctx);
                    }
                    Some(LinkWindowAction::Promote(idx)) => {
                        self.promote_node_link(id, idx, ctx);
                    }
                    Some(LinkWindowAction::Open(link)) => {
                        self.open_link_value(&link, ctx);
                    }
                    Some(LinkWindowAction::LinkTo(target)) => {
                        self.add_internal_link_to_node(id, target, ctx);
                    }
                    Some(LinkWindowAction::CopyLocal) => {
                        self.select_only(id);
                        self.copy_node_link_local(ctx);
                    }
                    Some(LinkWindowAction::CopyCross) => {
                        self.select_only(id);
                        self.copy_node_link_cross_map(ctx);
                    }
                    Some(LinkWindowAction::Close) | None => {}
                }
                if let Some(e) = self.link_editor.as_mut() {
                    e.new_link = if clear_new { String::new() } else { new_link };
                    e.target_filter = target_filter;
                    e.status = self.status.clone();
                }
            }
        }

        // 箭头编辑窗口（T39）：方向、颜色、形状、控制点均可编辑并回读。
        if self.arrow_editor.is_some() {
            let mut open = true;
            let mut state = match self.arrow_editor.as_ref() {
                Some(e) => e.clone(),
                None => ArrowEditorState::default(),
            };
            let mut save = false;
            let mut cancel = false;
            let target_info = match self
                .map
                .find(state.from)
                .and_then(|n| n.arrowlinks.get(state.index))
            {
                Some(a) => {
                    let title = a
                        .target
                        .and_then(|t| self.map.find(t))
                        .map(node_title_plain);
                    Some((a.destination.clone(), title, a.target.is_none()))
                }
                None => None,
            };
            egui::Window::new(crate::i18n::trc("编辑箭头链接"))
                .open(&mut open)
                .collapsible(false)
                .default_size([500.0, 470.0])
                .show(ctx, |ui| {
                    let Some((destination, target_title, unresolved)) = target_info.as_ref()
                    else {
                        ui.label(crate::i18n::trc("箭头链接已不存在。"));
                        return;
                    };
                    ui.label(crate::ui_fmt!(
                        "目标：{}（DESTINATION={}）",
                        target_title.as_deref().unwrap_or(crate::i18n::trc("（无法解析）")),
                        destination
                    ));
                    if *unresolved {
                        ui.colored_label(
                            warning,
                            crate::i18n::trc("目标无法解析：保留原 DESTINATION，不静默删除；保存前由保存风险提示（T04）列出。"),
                        );
                    }
                    ui.separator();
                    ui.label(egui::RichText::new(crate::i18n::trc("方向（起点 / 终点箭头）")).strong());
                    let probe = ArrowLink {
                        start_arrow: if state.start_arrow.trim().is_empty() {
                            None
                        } else {
                            Some(state.start_arrow.clone())
                        },
                        end_arrow: if state.end_arrow.trim().is_empty() {
                            None
                        } else {
                            Some(state.end_arrow.clone())
                        },
                        ..Default::default()
                    };
                    let current_dir = ArrowDirection::from_link(&probe);
                    ui.horizontal_wrapped(|ui| {
                        for dir in ArrowDirection::all() {
                            if ui.radio(current_dir == Some(dir), dir.label()).clicked() {
                                state.start_arrow = dir.start_arrow().to_string();
                                state.end_arrow = dir.end_arrow().to_string();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("起点箭头："));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.start_arrow)
                                .desired_width(110.0)
                                .hint_text("None / Default"),
                        );
                        ui.label(crate::i18n::trc("终点箭头："));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.end_arrow)
                                .desired_width(110.0)
                                .hint_text("None / Default"),
                        );
                    });
                    ui.separator();
                    ui.label(egui::RichText::new(crate::i18n::trc("颜色（COLOR）")).strong());
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.color)
                                .desired_width(100.0)
                                .hint_text("#rrggbb"),
                        );
                        for (name, hex) in theme::PRESET_COLORS {
                            if ui
                                .small_button(crate::i18n::trc(name))
                                .on_hover_text(*hex)
                                .clicked()
                            {
                                state.color = (*hex).to_string();
                            }
                        }
                        if ui.small_button(crate::i18n::trc("恢复默认颜色")).clicked() {
                            state.color.clear();
                        }
                    });
                    ui.separator();
                    ui.label(egui::RichText::new(crate::i18n::trc("形状（SHAPE）")).strong());
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.shape)
                                .desired_width(140.0)
                                .hint_text("CUBIC_CURVE / LINE / FLOW"),
                        );
                        for (label, value) in [
                            (crate::i18n::trc("默认曲线"), "CUBIC_CURVE"),
                            (crate::i18n::trc("直线"), "LINE"),
                            (crate::i18n::trc("流动"), "FLOW"),
                        ] {
                            if ui.small_button(label).clicked() {
                                state.shape = value.to_string();
                            }
                        }
                        if ui.small_button(crate::i18n::trc("恢复默认形状")).clicked() {
                            state.shape.clear();
                        }
                    });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("控制点 / 倾斜（STARTINCLINATION、ENDINCLINATION）"))
                            .strong(),
                    );
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("格式 “x;y” 或 “x;y;”（地图坐标偏移；留空使用默认曲线控制点）"),
                        )
                        .small()
                        .color(muted),
                    );
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("起点："));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.start_inclination)
                                .desired_width(110.0)
                                .hint_text("x;y"),
                        );
                        ui.label(crate::i18n::trc("终点："));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.end_inclination)
                                .desired_width(110.0)
                                .hint_text("x;y"),
                        );
                    });
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("DESTINATION、运行期目标与未知扩展属性（如箭头 ID）在编辑时原样保留。"),
                        )
                        .small()
                        .color(muted),
                    );
                    if !state.status.is_empty() {
                        ui.colored_label(error, state.status.as_str());
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("保存")).clicked() {
                            save = true;
                        }
                        if ui.button(crate::i18n::trc("取消")).clicked() {
                            cancel = true;
                        }
                    });
                });
            if !open || cancel {
                self.close_arrow_editor();
            } else {
                // 先把本次输入写回窗口状态，校验失败或未保存时不丢输入。
                if let Some(e) = self.arrow_editor.as_mut() {
                    e.start_arrow = state.start_arrow.clone();
                    e.end_arrow = state.end_arrow.clone();
                    e.color = state.color.clone();
                    e.shape = state.shape.clone();
                    e.start_inclination = state.start_inclination.clone();
                    e.end_inclination = state.end_inclination.clone();
                    e.status = state.status.clone();
                }
                if save {
                    let _ = self.apply_arrow_editor_form(ctx, &state);
                }
            }
        }
    }

    /// 释放当前文本输入焦点（关闭首选项/命令面板后避免继续拦截画布快捷键）。
    fn release_text_focus(ctx: &Context) {
        if let Some(focused) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(focused));
        }
    }

    /// N-04：属性管理器窗口。
    ///
    /// 管理注册表显示模式、字号、全局属性名限制，以及每个属性名的可见性、
    /// 允许值限制、重命名与删除。只读模式下禁用操作；所有修改走应用层方法
    /// （带一次撤销与只读守卫）。
    pub(crate) fn attribute_manager_window(&mut self, ctx: &Context) {
        if !self.attr_editor.manager.open {
            return;
        }
        // 本帧动作先收集，窗口闭包结束后再修改地图，避免借用冲突。
        enum ManagerAction {
            SetViewMode(&'static str),
            SetFontSize(i32),
            SetGlobalRestricted(bool),
            AddEntry(String),
            SetVisible(String, bool),
            SetRestricted(String, bool),
            Rename(String, String),
            Delete(String),
            AddValue(String, String),
            RemoveValue(String, String),
        }
        let registry = self.map.attribute_registry.clone();
        let names = self.attribute_registry_names();
        let muted = self.prefs.theme.text_muted();
        let writable = !self.prefs.read_only;
        let mut open = true;
        let mut close_clicked = false;
        let mut action: Option<ManagerAction> = None;
        let mut new_name = self.attr_editor.manager.new_name.clone();
        let mut selected = self.attr_editor.manager.selected.clone();
        let mut rename_to = self.attr_editor.manager.rename_to.clone();
        let mut new_value = self.attr_editor.manager.new_value.clone();
        let mut global_restricted = registry.restricted;
        let current_mode = crate::attributes::view_mode(&registry);

        egui::Window::new(crate::i18n::trc("属性管理器"))
            .open(&mut open)
            .default_size([600.0, 560.0])
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::trc(
                        "节点下方属性表使用注册表的显示模式与字号；列宽由节点 attribute_layout 控制（默认 75）。",
                    ))
                    .small()
                    .color(muted),
                );
                if !writable {
                    ui.colored_label(muted, crate::i18n::trc("只读模式：可查看注册表，但不能修改"));
                }
                ui.separator();
                ui.add_enabled_ui(writable, |ui| {
                    // 显示模式、字号与全局属性名限制
                    ui.horizontal_wrapped(|ui| {
                        ui.label(crate::i18n::trc("显示模式"));
                        egui::ComboBox::from_id_salt("attr_manager_view_mode")
                            .selected_text(match current_mode {
                                crate::attributes::AttributeViewMode::All => {
                                    crate::i18n::trc("全部属性")
                                }
                                crate::attributes::AttributeViewMode::Selected => {
                                    crate::i18n::trc("仅可见属性")
                                }
                                crate::attributes::AttributeViewMode::Hide => {
                                    crate::i18n::trc("隐藏属性表")
                                }
                            })
                            .show_ui(ui, |ui| {
                                for (mode, label) in [
                                    (crate::attributes::AttributeViewMode::All, "全部属性"),
                                    (crate::attributes::AttributeViewMode::Selected, "仅可见属性"),
                                    (crate::attributes::AttributeViewMode::Hide, "隐藏属性表"),
                                ] {
                                    if ui
                                        .selectable_label(
                                            current_mode == mode,
                                            crate::i18n::trc(label),
                                        )
                                        .clicked()
                                    {
                                        action = Some(ManagerAction::SetViewMode(mode.as_str()));
                                    }
                                }
                            });
                        ui.separator();
                        ui.label(crate::i18n::trc("属性字号"));
                        egui::ComboBox::from_id_salt("attr_manager_font_size")
                            .selected_text(registry.font_size.to_string())
                            .show_ui(ui, |ui| {
                                for size in [6i32, 8, 10, 12, 14, 16, 18, 20, 24] {
                                    if ui
                                        .selectable_label(registry.font_size == size, size.to_string())
                                        .clicked()
                                    {
                                        action = Some(ManagerAction::SetFontSize(size));
                                    }
                                }
                            });
                    });
                    if ui
                        .checkbox(
                            &mut global_restricted,
                            crate::i18n::trc("限制属性名集合（只能使用已登记属性名）"),
                        )
                        .on_hover_text(crate::i18n::trc(
                            "对应 attribute_registry 的 RESTRICTED；开启后设置属性时只能使用已登记或节点上已有的属性名",
                        ))
                        .changed()
                    {
                        action = Some(ManagerAction::SetGlobalRestricted(global_restricted));
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("新属性名："));
                        ui.add(
                            egui::TextEdit::singleline(&mut new_name)
                                .desired_width(180.0)
                                .hint_text(crate::i18n::trc("属性名")),
                        );
                        if ui.button(crate::i18n::trc("添加属性名")).clicked() {
                            action = Some(ManagerAction::AddEntry(new_name.clone()));
                            new_name.clear();
                        }
                    });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("登记属性名"))
                            .strong(),
                    );
                    if names.is_empty() {
                        ui.label(crate::i18n::trc("（尚无属性）"));
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("attr_manager_names")
                        .max_height(180.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for name in &names {
                                let entry = registry.entry(name);
                                let is_visible = entry.map(|e| e.visible).unwrap_or(false);
                                let is_restricted = entry.map(|e| e.restricted).unwrap_or(false);
                                let is_selected = selected.as_deref() == Some(name.as_str());
                                ui.horizontal_wrapped(|ui| {
                                    if ui.selectable_label(is_selected, name.as_str()).clicked() {
                                        selected = Some(name.clone());
                                        rename_to = name.clone();
                                        new_value.clear();
                                    }
                                    let mut vis = is_visible;
                                    if ui
                                        .checkbox(&mut vis, crate::i18n::trc("可见"))
                                        .changed()
                                    {
                                        action = Some(ManagerAction::SetVisible(
                                            name.clone(),
                                            vis,
                                        ));
                                    }
                                    let mut restricted = is_restricted;
                                    if ui
                                        .checkbox(&mut restricted, crate::i18n::trc("限制值"))
                                        .changed()
                                    {
                                        action = Some(ManagerAction::SetRestricted(
                                            name.clone(),
                                            restricted,
                                        ));
                                    }
                                    if is_restricted {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} {}",
                                                crate::i18n::trc("允许值"),
                                                entry.map(|e| e.values.len()).unwrap_or(0)
                                            ))
                                            .small()
                                            .color(muted),
                                        );
                                    }
                                });
                            }
                        });
                    ui.separator();
                    if let Some(sel) = selected.clone() {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}: {sel}",
                                crate::i18n::trc("当前属性名")
                            ))
                            .strong(),
                        );
                        let entry = registry.entry(&sel);
                        if entry.is_none() {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc(
                                    "该属性名来自节点属性，尚未在注册表中登记；勾选「可见」或「限制值」即可登记。",
                                ))
                                .small()
                                .color(muted),
                            );
                        }
                        ui.horizontal(|ui| {
                            ui.label(crate::i18n::trc("新名称："));
                            ui.add(
                                egui::TextEdit::singleline(&mut rename_to)
                                    .desired_width(160.0)
                                    .hint_text(crate::i18n::trc("属性名")),
                            );
                            if ui.button(crate::i18n::trc("重命名")).clicked() {
                                action = Some(ManagerAction::Rename(sel.clone(), rename_to.clone()));
                            }
                            if ui
                                .button(crate::i18n::trc("删除属性名"))
                                .on_hover_text(crate::i18n::trc(
                                    "从注册表删除该属性名，并删除所有节点上的同名属性（一次撤销）",
                                ))
                                .clicked()
                            {
                                action = Some(ManagerAction::Delete(sel.clone()));
                            }
                        });
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("允许值"))
                                .strong(),
                        );
                        let values: Vec<String> = entry
                            .map(|e| e.values.clone())
                            .unwrap_or_default();
                        if values.is_empty() {
                            ui.label(crate::i18n::trc("（暂无允许值）"));
                        }
                        for value in &values {
                            ui.horizontal(|ui| {
                                ui.label(format!("• {value}"));
                                if ui.small_button(crate::i18n::trc("移除")).clicked() {
                                    action = Some(ManagerAction::RemoveValue(
                                        sel.clone(),
                                        value.clone(),
                                    ));
                                }
                            });
                        }
                        ui.horizontal(|ui| {
                            ui.label(crate::i18n::trc("新值："));
                            ui.add(
                                egui::TextEdit::singleline(&mut new_value)
                                    .desired_width(160.0)
                                    .hint_text(crate::i18n::trc("允许值")),
                            );
                            if ui.button(crate::i18n::trc("添加允许值")).clicked() {
                                action = Some(ManagerAction::AddValue(
                                    sel.clone(),
                                    new_value.clone(),
                                ));
                                new_value.clear();
                            }
                        });
                        ui.label(
                            egui::RichText::new(crate::i18n::trc(
                                "仅受限属性需要允许值；未受限的属性可自由填写值。",
                            ))
                            .small()
                            .color(muted),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc(
                                "选择左侧属性名以管理允许值与重命名",
                            ))
                            .small()
                            .color(muted),
                        );
                    }
                    ui.separator();
                    if ui.button(crate::i18n::trc("关闭")).clicked() {
                        close_clicked = true;
                    }
                });
            });
        if close_clicked {
            open = false;
        }

        // 写回窗口输入状态（即使窗口被关闭也保留未提交文本，直到文档切换/重置）。
        self.attr_editor.manager.new_name = new_name;
        self.attr_editor.manager.selected = selected.clone();
        self.attr_editor.manager.rename_to = rename_to.clone();
        self.attr_editor.manager.new_value = new_value;
        if !open {
            self.attr_editor.manager.open = false;
        }
        if let Some(action) = action {
            match action {
                ManagerAction::SetViewMode(mode) => self.set_attribute_view_mode(mode, ctx),
                ManagerAction::SetFontSize(size) => {
                    self.set_attribute_registry_font_size(size, ctx)
                }
                ManagerAction::SetGlobalRestricted(value) => {
                    self.set_attribute_registry_restricted(value, ctx)
                }
                ManagerAction::AddEntry(name) => self.add_attribute_registry_entry(&name, ctx),
                ManagerAction::SetVisible(name, visible) => {
                    self.set_attribute_entry_visible(&name, visible, ctx)
                }
                ManagerAction::SetRestricted(name, restricted) => {
                    self.set_attribute_entry_restricted(&name, restricted, ctx)
                }
                ManagerAction::Rename(old, new) => {
                    self.rename_attribute_registry_entry(&old, &new, ctx);
                    if self.map.attribute_registry.entry(&new).is_some() {
                        self.attr_editor.manager.selected = Some(new.clone());
                        self.attr_editor.manager.rename_to = new;
                    }
                }
                ManagerAction::Delete(name) => {
                    self.remove_attribute_registry_entry(&name, ctx);
                    if self.map.attribute_registry.entry(&name).is_none() {
                        self.attr_editor.manager.selected = None;
                    }
                }
                ManagerAction::AddValue(name, value) => {
                    self.add_attribute_registry_value(&name, &value, ctx)
                }
                ManagerAction::RemoveValue(name, value) => {
                    self.remove_attribute_registry_value(&name, &value, ctx)
                }
            }
        }
    }

    /// T62：命令面板（Ctrl+Shift+P）。
    ///
    /// - 输入即按命令名称、英文键、分类或当前快捷键过滤；
    /// - ↑↓ 选择，Enter 执行，Esc 或关闭按钮退出；
    /// - 禁用命令仍显示在列表中并标注不可用原因，Enter/点击均不执行；
    /// - 打开期间由 `commands_modal_blocked` 屏蔽其它快捷键，输入框独占键盘。
    pub(crate) fn command_palette_window(&mut self, ctx: &Context) {
        let Some(mut state) = self.palette.take() else {
            return;
        };
        let is_mac = commands::is_macos();
        let lang = self.ui_lang();
        let bindings = self.prefs.bindings();
        let mut open = true;
        let mut close = false;
        let mut execute: Option<CommandId> = None;
        let mut notice = std::mem::take(&mut state.notice);
        let mut clicked_command: Option<CommandId> = None;

        // 先消费导航键：单行输入框不处理 ↑↓/Esc，Enter 也不应送进查询文本。
        let filtered_before = commands::search_commands(&state.query, &bindings, is_mac, lang);
        let (esc, up, down, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        // IME 组合期间的 Enter 是候选确认，不执行命令（与 T16 直接键入规则一致）。
        let ime_active = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))));
        if esc {
            close = true;
        }
        if !filtered_before.is_empty() {
            if up {
                state.selected = if state.selected == 0 {
                    filtered_before.len() - 1
                } else {
                    state.selected - 1
                };
            }
            if down {
                state.selected = (state.selected + 1) % filtered_before.len();
            }
            if state.selected >= filtered_before.len() {
                state.selected = filtered_before.len() - 1;
            }
            if enter && !ime_active && !close {
                let id = filtered_before[state.selected];
                if let Some(reason) = self.command_disabled_reason(id) {
                    notice = tr_fmt(lang, "“{}”不可用：{}", &[id.label_lang(lang), &reason]);
                } else {
                    execute = Some(id);
                    close = true;
                }
            }
        } else if enter {
            notice = tr(lang, "没有匹配的命令").to_string();
        }

        let muted = self.prefs.theme.text_muted();
        let warn = Color32::from_rgb(0xC0, 0x39, 0x2B);
        egui::Window::new(tr(lang, "命令面板"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(600.0)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 72.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr(lang, "命令："));
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut state.query)
                            .id(egui::Id::new("command_palette_input"))
                            .desired_width(400.0)
                            .hint_text(tr(
                                lang,
                                "搜索命令名称、英文键或快捷键，例如：保存、首选项、Ctrl+S…",
                            )),
                    );
                    if state.focus_pending {
                        resp.request_focus();
                        state.focus_pending = false;
                    }
                    if resp.changed() {
                        state.selected = 0;
                        notice.clear();
                    }
                });
                ui.label(
                    egui::RichText::new(tr(
                        lang,
                        "↑↓ 选择 · Enter 执行 · Esc 关闭；灰色项表示不可用并显示原因",
                    ))
                    .small()
                    .color(muted),
                );
                ui.separator();
                // 查询可能在本帧刚变化：按最新查询绘制列表。
                let results = commands::search_commands(&state.query, &bindings, is_mac, lang);
                if state.selected >= results.len() {
                    state.selected = results.len().saturating_sub(1);
                }
                if results.is_empty() {
                    ui.label(
                        egui::RichText::new(tr(lang, "没有匹配的命令"))
                            .color(muted)
                            .italics(),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| {
                            for (index, id) in results.iter().enumerate() {
                                let keys = commands::shortcut_label(&bindings, *id, is_mac);
                                let reason = self.command_disabled_reason(*id);
                                let enabled = reason.is_none();
                                let selected = index == state.selected;
                                ui.horizontal(|ui| {
                                    let resp = ui.add_enabled(
                                        enabled,
                                        egui::Button::new(id.label_lang(lang))
                                            .selected(selected)
                                            .min_size(Vec2::new(210.0, 22.0)),
                                    );
                                    if resp.clicked() {
                                        clicked_command = Some(*id);
                                    }
                                    if !keys.is_empty() {
                                        ui.label(egui::RichText::new(keys).color(muted).small());
                                    }
                                    if let Some(reason) = &reason {
                                        ui.label(
                                            egui::RichText::new(tr_fmt(
                                                lang,
                                                "不可用：{}",
                                                &[reason],
                                            ))
                                            .color(warn)
                                            .small(),
                                        );
                                    }
                                });
                            }
                        });
                }
                if !notice.is_empty() {
                    ui.separator();
                    ui.colored_label(warn, &notice);
                }
            });
        if let Some(id) = clicked_command {
            if execute.is_none() {
                execute = Some(id);
            }
            close = true;
        }

        if !open {
            close = true;
        }
        if close {
            Self::release_text_focus(ctx);
            self.palette = None;
        } else {
            state.notice = notice;
            self.palette = Some(state);
        }
        if let Some(id) = execute {
            // 命令面板关闭后再执行命令，避免执行结果窗口被面板遮挡或编辑器抢占焦点。
            self.execute_command(id, ctx);
        }
    }

    /// T62：首选项窗口（Ctrl+,）。
    ///
    /// 配置字体、折行、备份与视图；快捷键可改绑、显示冲突并重置为 FreeMind 方案。
    /// 编辑草稿，仅“应用”才写回并持久化；取消/关闭窗口不修改任何偏好。
    pub(crate) fn preferences_window(&mut self, ctx: &Context) {
        if !self.show_preferences {
            return;
        }
        let mut draft = self.prefs_edit.take().unwrap_or_else(|| self.prefs.clone());
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        let mut reset_all = false;
        let mut reset_keys = false;
        let mut set_binding: Option<(CommandId, commands::Shortcut)> = None;
        let mut msg = std::mem::take(&mut self.prefs_msg);
        let mut shortcut_target = self.prefs_shortcut_target;
        let mut shortcut_input = std::mem::take(&mut self.prefs_shortcut_input);
        let issues = self.prefs_issues.clone();
        let is_mac = commands::is_macos();
        let lang = draft.language.resolve(crate::i18n::system_locale());
        let warn = Color32::from_rgb(0xC0, 0x39, 0x2B);
        egui::Window::new(tr(lang, "首选项"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([620.0, 660.0])
            .show(ctx, |ui| {
                let muted = draft.theme.text_muted();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if !issues.is_empty() {
                        ui.colored_label(
                            warn,
                            tr_fmt(
                                lang,
                                "启动时发现 {} 项无效偏好，已逐项回退默认：",
                                &[&issues.len().to_string()],
                            ),
                        );
                        for issue in &issues {
                            ui.label(format!("  • {issue}"));
                        }
                        ui.separator();
                    }

                    // 字体与折行
                    ui.strong(tr(lang, "字体与折行"));
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "节点字号："));
                        ui.add(
                            egui::DragValue::new(&mut draft.node_font_size)
                                .range(9.0..=28.0)
                                .speed(0.5)
                                .suffix(" px"),
                        );
                        ui.label(tr(lang, "界面字号："));
                        ui.add(
                            egui::DragValue::new(&mut draft.ui_font_size)
                                .range(11.0..=22.0)
                                .speed(0.5)
                                .suffix(" px"),
                        );
                        ui.label(
                            egui::RichText::new(tr(lang, "主节点 +5 / 一级分支 +1.5"))
                                .color(muted)
                                .small(),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut draft.auto_wrap, tr(lang, "长文本自动折行"));
                        ui.add_enabled_ui(draft.auto_wrap, |ui| {
                            ui.label(tr(lang, "最大宽度："));
                            ui.add(
                                egui::DragValue::new(&mut draft.wrap_width)
                                    .range(120.0..=1200.0)
                                    .speed(5.0)
                                    .suffix(" px"),
                            );
                        });
                        ui.label(
                            egui::RichText::new(tr(lang, "界面字号缩放菜单/面板/弹窗文本"))
                                .color(muted)
                                .small(),
                        );
                    });
                    ui.separator();

                    // 备份
                    ui.strong(tr(lang, "备份与历史版本"));
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "草稿静默备份间隔："));
                        ui.add(
                            egui::DragValue::new(&mut draft.autosave_interval_secs)
                                .range(5..=3600)
                                .speed(5)
                                .suffix(tr(lang, " 秒")),
                        );
                        ui.label(tr(lang, "历史快照间隔："));
                        ui.add(
                            egui::DragValue::new(&mut draft.history_interval_secs)
                                .range(1..=86_400)
                                .speed(5)
                                .suffix(tr(lang, " 秒")),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "每个来源保留历史版本："));
                        ui.add(
                            egui::DragValue::new(&mut draft.history_limit)
                                .range(1..=200)
                                .speed(1)
                                .suffix(tr(lang, " 版")),
                        );
                    });
                    ui.separator();

                    // 视图
                    ui.strong(tr(lang, "视图"));
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "主题："));
                        ui.radio_value(&mut draft.theme, ThemeMode::Light, tr(lang, "浅色纸张"));
                        ui.radio_value(&mut draft.theme, ThemeMode::Dark, tr(lang, "深色护眼"));
                        ui.separator();
                        ui.label(tr(lang, "布局："));
                        ui.radio_value(&mut draft.layout_mode, LayoutMode::MindMap, tr(lang, "双向思维导图"));
                        ui.radio_value(
                            &mut draft.layout_mode,
                            LayoutMode::LogicRight,
                            tr(lang, "逻辑结构图"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "界面语言："));
                        for language in Language::ALL {
                            let label = match language {
                                Language::System => tr(lang, "跟随系统"),
                                Language::ZhCn => tr(lang, "简体中文"),
                                Language::En => tr(lang, "English"),
                            };
                            ui.radio_value(&mut draft.language, language, label);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut draft.show_outline, tr(lang, "左侧大纲面板"));
                        ui.checkbox(&mut draft.show_inspector, tr(lang, "右侧样式属性面板"));
                        ui.checkbox(&mut draft.show_minimap, tr(lang, "右下角缩略图"));
                        ui.checkbox(&mut draft.show_notes_panel, tr(lang, "底部常驻备注面板"));
                    });
                    ui.separator();

                    // 快捷键
                    ui.strong(tr_fmt(lang, "快捷键（方案：{}）", &[tr(lang, commands::SCHEME_NAME)]));
                    let draft_bindings = draft.bindings();
                    let conflicts = commands::conflicts(&draft_bindings);
                    if conflicts.is_empty() {
                        ui.label(
                            egui::RichText::new(tr(
                                lang,
                                "当前无快捷键冲突；修改后点击“应用”写入偏好并立即生效。",
                            ))
                            .color(muted)
                            .small(),
                        );
                    } else {
                        ui.colored_label(
                            warn,
                            tr_fmt(
                                lang,
                                "检测到 {} 处快捷键冲突：冲突组合不会执行任何命令，请修改或恢复默认后再应用。",
                                &[&conflicts.len().to_string()],
                            ),
                        );
                        for conflict in &conflicts {
                            let names = conflict
                                .commands
                                .iter()
                                .map(|id| id.label_lang(lang))
                                .collect::<Vec<_>>()
                                .join("、");
                            ui.label(tr_fmt(
                                lang,
                                "  • {} 同时绑定到：{}",
                                &[&conflict.shortcut.display_text(is_mac), &names],
                            ));
                        }
                    }
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("prefs_shortcut_target")
                            .selected_text(format!(
                                "{}（{}）",
                                shortcut_target.label_lang(lang),
                                shortcut_target.spec().category.label_lang(lang)
                            ))
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for spec in commands::commands() {
                                    ui.selectable_value(
                                        &mut shortcut_target,
                                        spec.id,
                                        format!(
                                            "{}（{}）",
                                            spec.id.label_lang(lang),
                                            spec.category.label_lang(lang)
                                        ),
                                    );
                                }
                            });
                        ui.label(tr(lang, "新快捷键："));
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut shortcut_input)
                                .id(egui::Id::new("prefs_shortcut_input"))
                                .desired_width(140.0)
                                .hint_text(tr(lang, "如 Ctrl+Shift+P")),
                        );
                        let enter =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.button(tr(lang, "设置")).clicked() || enter {
                            let text = shortcut_input.trim().to_string();
                            if text.is_empty() {
                                msg = tr(lang, "请输入组合键，例如 Ctrl+Shift+P（留空不修改）").to_string();
                            } else {
                                match commands::Shortcut::parse(&text) {
                                    Err(e) => msg = tr_fmt(lang, "快捷键无效：{}", &[&e]),
                                    Ok(combo) => {
                                        // 先在草稿副本上检测冲突，避免写入冲突绑定。
                                        let mut probe = draft.clone();
                                        probe.key_bindings.insert(shortcut_target, combo);
                                        if let Some(c) =
                                            probe.conflicts().into_iter().find(|c| c.shortcut == combo)
                                        {
                                            let names = c
                                                .commands
                                                .iter()
                                                .map(|id| id.label_lang(lang))
                                                .collect::<Vec<_>>()
                                                .join("、");
                                            msg = tr_fmt(
                                                lang,
                                                "冲突：{} 已绑定到 {}，未修改；请先为其它命令改键或恢复默认",
                                                &[&combo.display_text(is_mac), &names],
                                            );
                                        } else {
                                            set_binding = Some((shortcut_target, combo));
                                            shortcut_input.clear();
                                            msg = tr_fmt(
                                                lang,
                                                "已修改“{}”为 {}（点击“应用”后生效）",
                                                &[
                                                    shortcut_target.label_lang(lang),
                                                    &combo.display_text(is_mac),
                                                ],
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .button(tr_fmt(
                                lang,
                                "恢复默认快捷键（{}）",
                                &[tr(lang, commands::SCHEME_NAME)],
                            ))
                            .clicked()
                        {
                            reset_keys = true;
                        }
                        if shortcut_target.spec().defaults.is_empty() {
                            ui.label(
                                egui::RichText::new(tr(lang, "该命令默认无快捷键；设置后覆盖默认"))
                                    .color(muted)
                                    .small(),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}{}",
                                    tr(lang, "默认："),
                                    commands::shortcut_label(
                                        &commands::default_bindings(),
                                        shortcut_target,
                                        is_mac
                                    )
                                ))
                                .color(muted)
                                .small(),
                            );
                        }
                    });
                    egui::CollapsingHeader::new(tr(lang, "当前快捷键一览"))
                        .default_open(false)
                        .show(ui, |ui| {
                            egui::Grid::new("prefs_bindings_grid")
                                .num_columns(3)
                                .striped(true)
                                .spacing([12.0, 2.0])
                                .show(ui, |ui| {
                                    ui.strong(tr(lang, "命令"));
                                    ui.strong(tr(lang, "快捷键"));
                                    ui.strong(tr(lang, "来源"));
                                    ui.end_row();
                                    for spec in commands::commands() {
                                        let keys = commands::shortcut_label(
                                            &draft_bindings,
                                            spec.id,
                                            is_mac,
                                        );
                                        ui.label(spec.id.label_lang(lang));
                                        ui.label(if keys.is_empty() {
                                            tr(lang, "（未绑定）").to_string()
                                        } else {
                                            keys
                                        });
                                        let custom = draft.key_bindings.contains_key(&spec.id);
                                        ui.label(if custom {
                                            tr(lang, "自定义")
                                        } else if spec.defaults.is_empty() {
                                            "—"
                                        } else {
                                            tr(lang, "默认")
                                        });
                                        ui.end_row();
                                    }
                                });
                        });
                    if !msg.is_empty() {
                        ui.separator();
                        ui.label(msg.as_str());
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(tr(lang, "应用")).clicked() {
                            apply = true;
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                        if ui
                            .button(tr(lang, "恢复默认设置（保留最近/收藏/预设）"))
                            .clicked()
                        {
                            reset_all = true;
                        }
                    });
                });
            });

        // 窗口闭包外统一结算操作，避免与界面借用冲突。
        self.prefs_shortcut_target = shortcut_target;
        self.prefs_shortcut_input = shortcut_input;
        if let Some((id, combo)) = set_binding {
            draft.key_bindings.insert(id, combo);
        }
        if reset_keys {
            draft.key_bindings.clear();
            msg = tr_fmt(
                lang,
                "已恢复默认快捷键（{}），点击“应用”后生效",
                &[tr(lang, commands::SCHEME_NAME)],
            );
        }
        if reset_all {
            draft.reset_configurable();
            msg = "已恢复默认设置（保留最近文件、收藏与过滤预设），点击“应用”后生效".to_string();
        }
        if apply {
            let conflicts = draft.conflicts();
            if !conflicts.is_empty() {
                // 有未解决冲突时拒绝应用，避免把不可执行的配置写入磁盘。
                apply = false;
                let details = conflicts
                    .iter()
                    .map(|c| c.shortcut.display_text(is_mac))
                    .collect::<Vec<_>>()
                    .join("、");
                msg = format!(
                    "存在未解决的快捷键冲突（{details}）：请修改冲突命令的快捷键或恢复默认后再应用"
                );
            }
        }
        if apply {
            self.prefs_msg.clear();
            self.prefs_edit = None;
            self.show_preferences = false;
            self.apply_prefs_draft(ctx, draft);
        } else if cancel || !open {
            Self::release_text_focus(ctx);
            self.prefs_edit = None;
            self.show_preferences = false;
            self.prefs_msg.clear();
        } else {
            self.prefs_msg = msg;
            self.prefs_edit = Some(draft);
        }
    }

    /// FreeMind 风格图标选择小窗：单击图标直接对当前选区增删，保持打开可连续点选多个。
    pub(crate) fn icon_picker_window(&mut self, ctx: &Context) {
        if !self.show_icon_picker {
            return;
        }
        let lang = self.ui_lang();
        let selected = self.selected;
        let selected_ids = self.selected_ids();
        let selected_count = selected_ids.len();
        let selected_icon_nodes = selected_ids
            .iter()
            .filter(|id| {
                self.map
                    .find(**id)
                    .map(|n| !n.icons.is_empty())
                    .unwrap_or(false)
            })
            .count();
        let primary_icons: Vec<String> = selected
            .and_then(|id| self.map.find(id))
            .map(|n| n.icons.clone())
            .unwrap_or_default();
        let primary_label = selected
            .and_then(|id| self.map.find(id))
            .map(|n| {
                let mut text = n.text.replace(['\n', '\r'], " ");
                if text.chars().count() > 32 {
                    text = text.chars().take(32).collect::<String>() + "…";
                }
                text
            })
            .unwrap_or_default();
        let icon_base_dir = self.map_base_dir();
        let muted = self.prefs.theme.text_muted();
        let writable = !self.prefs.read_only;
        let doc_uid = self.current_doc_uid();
        // 小窗与右侧面板的选择器状态分域，避免同帧打开时 egui Id 冲突或串检索词。
        let picker_scope = doc_uid ^ 0x4943_4f4e_5049_434b;
        let import_hover = if selected_count > 1 {
            crate::ui_fmt!(
                "导入 PNG/JPG/GIF/WebP/BMP 位图图标到地图 icons/（未保存时暂存），并添加到当前选中的 {} 个节点；\n拒绝 SVG/脚本与超大/损坏文件；不移动或删除用户原件",
                selected_count
            )
        } else {
            tr(
                lang,
                "导入 PNG/JPG/GIF/WebP/BMP 位图图标到地图 icons/（未保存时暂存），并添加到当前节点",
            )
            .to_string()
        };
        // 先收集动作，窗口闭包结束后再写文档，避免借用冲突。
        enum PickerAction {
            ToggleIcon(String),
            RemoveLast,
            ClearAll,
            ImportCustom,
        }
        let mut action: Option<PickerAction> = None;
        let mut open = self.show_icon_picker;
        let title = format!(
            "{}{}",
            tr(lang, "选择图标"),
            self.key_hint(CommandId::ShowIconPicker)
        );
        let screen = ctx.screen_rect();
        egui::Window::new(title)
            .open(&mut open)
            .default_size([336.0, 440.0])
            .default_pos(egui::pos2(
                (screen.right() - 372.0).max(8.0),
                screen.top() + 64.0,
            ))
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                if !writable {
                    ui.label(
                        egui::RichText::new(tr(lang, "只读模式：图标修改会被拒绝；仍可查看"))
                            .small()
                            .color(muted),
                    );
                }
                if selected.is_none() {
                    ui.label(tr(
                        lang,
                        "未选择节点：请先在画布或大纲中选中一个节点，再点击图标",
                    ));
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(tr(
                            lang,
                            "在画布或大纲选中节点后，这个图标小窗会保持打开，直接点击图标即可添加或移除。",
                        ))
                        .small()
                        .color(muted),
                    );
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(tr(lang, "当前节点："))
                            .small()
                            .color(muted),
                    );
                    ui.label(egui::RichText::new(primary_label.as_str()).strong());
                });
                if selected_count > 1 {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "已选 {} 个节点：点击图标将批量应用到全部选中节点（主选节点图标高亮）",
                            selected_count
                        ))
                        .small()
                        .color(muted),
                    );
                }
                ui.separator();
                if let Some(code) = icon_palette_ui(
                    ui,
                    &primary_icons,
                    28.0,
                    icon_base_dir.as_deref(),
                    picker_scope,
                ) {
                    action = Some(PickerAction::ToggleIcon(code));
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            writable && !primary_icons.is_empty(),
                            egui::Button::new(tr(lang, "移除最后图标")),
                        )
                        .on_hover_text(tr(
                            lang,
                            "移除主选节点的最后一个图标（多选时同步移除各节点中同名图标）",
                        ))
                        .clicked()
                    {
                        action = Some(PickerAction::RemoveLast);
                    }
                    let clear_label = if selected_count > 1 {
                        crate::ui_fmt!("清除全部图标（{} 个选中）", selected_count)
                    } else {
                        tr(lang, "清除全部图标").to_string()
                    };
                    if ui
                        .add_enabled(
                            writable && selected_icon_nodes > 0,
                            egui::Button::new(clear_label),
                        )
                        .clicked()
                    {
                        action = Some(PickerAction::ClearAll);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            writable,
                            egui::Button::new(tr(lang, "导入自定义图标…")),
                        )
                        .on_hover_text(import_hover.as_str())
                        .clicked()
                    {
                        action = Some(PickerAction::ImportCustom);
                    }
                    if selected_count > 1 {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "主选 {} 个图标；{} 个选中节点含图标",
                                primary_icons.len(),
                                selected_icon_nodes
                            ))
                            .small()
                            .color(muted),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!("已选 {} 个", primary_icons.len()))
                                .small()
                                .color(muted),
                        );
                    }
                });
                ui.label(
                    egui::RichText::new(tr(
                        lang,
                        "点击图标直接应用到当前选区；全部选中节点已有该图标时点击会移除；小窗保持打开，可连续点选多个，无需重复打开菜单。",
                    ))
                    .small()
                    .color(muted),
                );
            });
        self.show_icon_picker = open;
        let Some(primary) = selected else {
            return;
        };
        match action {
            Some(PickerAction::ToggleIcon(code)) => self.toggle_node_icon(primary, &code, ctx),
            Some(PickerAction::RemoveLast) => {
                if let Some(index) = primary_icons.len().checked_sub(1) {
                    self.remove_node_icon_at(primary, index, ctx);
                }
            }
            Some(PickerAction::ClearAll) => self.clear_node_icons(primary, ctx),
            Some(PickerAction::ImportCustom) => self.import_custom_icon_dialog(ctx),
            None => {}
        }
    }

    pub(crate) fn show_windows(&mut self, ctx: &Context) {
        self.link_windows(ctx);
        self.attribute_manager_window(ctx);
        // FreeMind 风格图标小窗（常驻，可直接点选图标增删）。
        self.icon_picker_window(ctx);
        self.export_dialog_window(ctx);
        // T59/T60：打印预览与系统打印窗口（预览缓存按文档/设置签名刷新）。
        self.print_dialog_window(ctx);
        // T62：首选项窗口（草稿编辑，应用后才写回）。
        self.preferences_window(ctx);
        // N-01：命名样式模式管理窗口（自由位置窗口；关闭不自动保存草稿）。
        let patterns_path = self.pattern_store_path();
        crate::patterns::patterns_window(&patterns_path, ctx);
        let muted = self.prefs.theme.text_muted();
        let lang = self.ui_lang();

        if self.show_help {
            let mut open = true;
            egui::Window::new(tr(lang, "快捷键与操作"))
                .open(&mut open)
                .resizable(true)
                .default_size([680.0, 640.0])
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let bindings = self.prefs.bindings();
                        let is_mac = commands::is_macos();
                        let conflicts = commands::conflicts(&bindings);
                        ui.strong(tr_fmt(
                            lang,
                            "命令与快捷键（方案：{}）",
                            &[tr(lang, commands::SCHEME_NAME)],
                        ));
                        ui.label(tr(lang, "菜单、快捷键、帮助与命令面板共用同一命令表；快捷键可在 视图 → 首选项 → 快捷键 中修改或重置。"));
                        ui.label(tr(lang, "上下文：“全局”命令在输入框聚焦时仍可用（查找/替换、首选项、命令面板、帮助）；“画布”命令只在没有输入框聚焦、没有编辑/弹窗时触发。"));
                        if is_mac {
                            ui.label(tr(lang, "macOS：主修饰键显示为 Cmd（物理 Ctrl 也可作为主修饰键），Alt 显示为 Option。"));
                        }
                        if !conflicts.is_empty() {
                            ui.colored_label(
                                egui::Color32::from_rgb(0xC0, 0x39, 0x2B),
                                tr_fmt(
                                    lang,
                                    "检测到 {} 处快捷键冲突：冲突组合不会执行任何命令，请到 首选项 → 快捷键 重置或修改。",
                                    &[&conflicts.len().to_string()],
                                ),
                            );
                            for conflict in &conflicts {
                                let names = conflict
                                    .commands
                                    .iter()
                                    .map(|id| id.label_lang(lang))
                                    .collect::<Vec<_>>()
                                    .join("、");
                                ui.label(tr_fmt(
                                    lang,
                                    "  • {}：{}",
                                    &[&conflict.shortcut.display_text(is_mac), &names],
                                ));
                            }
                        }
                        ui.add_space(4.0);
                        egui::Grid::new("help_command_grid")
                            .num_columns(4)
                            .striped(true)
                            .spacing([12.0, 3.0])
                            .show(ui, |ui| {
                                ui.strong(tr(lang, "命令"));
                                ui.strong(tr(lang, "快捷键"));
                                ui.strong(tr(lang, "上下文"));
                                ui.strong(tr(lang, "分类"));
                                ui.end_row();
                                for spec in commands::commands() {
                                    let keys =
                                        commands::shortcut_label(&bindings, spec.id, is_mac);
                                    ui.label(spec.id.label_lang(lang));
                                    if keys.is_empty() {
                                        ui.label(
                                            egui::RichText::new(tr(lang, "未绑定"))
                                                .color(muted)
                                                .small(),
                                        );
                                    } else {
                                        ui.label(keys);
                                    }
                                    ui.label(spec.context.label_lang(lang));
                                    ui.label(spec.category.label_lang(lang));
                                    ui.end_row();
                                }
                            });
                        ui.separator();
                        ui.strong(tr(lang, "操作说明"));
                        ui.label(tr_fmt(
                            lang,
                            "首选项（{}）：配置节点与界面字号、折行与宽度、备份间隔与历史版本、视图与主题；坏配置逐项回退默认并提示。命令面板（{}）：搜索并执行命令，禁用项显示不可用原因；快捷键冲突时提示并禁止执行冲突组合，可一键重置为 {}。",
                            &[
                                &self.primary_key_text(CommandId::OpenPreferences),
                                &self.primary_key_text(CommandId::OpenPalette),
                                tr(lang, commands::SCHEME_NAME),
                            ],
                        ));
                        ui.label(tr(lang, "切换主题、字号、布局或其它界面设置只影响显示，不改写文档内容（节点文字、备注、属性等）。"));
                    ui.strong(tr(lang, "节点编辑"));
                    ui.label(tr(lang, "双击 / F2：编辑文字（Shift+Enter 换行，Enter 确认）；富文本节点会打开富文本编辑器"));
                    ui.label(tr(lang, "菜单「编辑 → 编辑富文本…」：局部字体、颜色、粗斜体、下划线、删除线、链接、列表与图片；双击普通节点重命名"));
                    ui.label(tr(lang, "「备注」按钮：底部可收起的常驻富文本备注面板，实时显示表格；复杂表格只读；取消/收起恢复已保存备注弹窗入口不变"));
                    ui.label(tr(lang, "富文本图片：菜单里插入本地图片，地图已保存时复制到 map 同级的 images/ 目录，SVG 导出会内嵌"));
                    ui.label(tr(lang, "Tab / Insert：添加子节点；Enter：添加下方兄弟；Shift+Enter：上方插入兄弟"));
                    ui.label(tr(lang, "直接键入：编辑选中节点（追加到原文字后）；F5：插入当前 UTC 时间"));
                    ui.label(tr(lang, "拆分：编辑中 Ctrl+Shift+K 按光标拆分；组合字符/emoji 不截断，原节点保留子树、备注与 ID"));
                    ui.label(tr(lang, "合并：编辑/右键菜单；单选并下一个同级，多选连续同级；备注冲突先预览，箭头与 LINK 改指保留节点"));
                    ui.label(tr(lang, "合并限制：富文本节点、多个不同 LINK、冲突扩展属性或非相邻选择会拒绝；视觉样式以第一个节点为准"));
                    ui.label(tr(lang, "Delete：删除节点；空格：折叠 / 展开"));
                    ui.label(tr(lang, "Shift+Delete：删除节点但保留孩子（提升直接孩子；引用受影响时确认，根不可用）"));
                    ui.label(tr(lang, "多选：Ctrl+点击增减，Shift+点击选同父连续兄弟；画布与大纲同步高亮"));
                    ui.label(tr(lang, "批量操作：Delete 批量删除选中（只删最上层，根不删）；编辑菜单/右键可批量改色"));
                    ui.label(tr(lang, "框选：空白处按住 Shift 拖动；普通空白拖动与中键仍平移。Ctrl/Cmd+框选追加到原选区"));
                    ui.label(tr(lang, "范围选择：编辑菜单「选择」含全选 (Ctrl+A)、选同级（全部兄弟）、直接孩子（仅下一层）、整分支（含自身与后代）"));
                    ui.label(tr(lang, "多选移动/复制：拖动任一已选节点整组移动，按住 Ctrl 整组复制；去重祖先并按文档顺序；循环/非法落点整组拒绝"));
                    ui.label(tr(lang, "多选剪贴：Ctrl+C / X / V 批量处理顶层节点（根节点不参与批量操作）；每次操作一次撤销；Ctrl+Shift+C 仍只复制主选纯文字"));
                    ui.label(tr(lang, "共同父节点：编辑/右键菜单「插入共同父节点」按第一个目标的位置归组全部顶层选中节点"));
                    ui.label(tr(lang, "Alt+↑ / Alt+↓：上移 / 下移同级节点顺序"));
                    ui.label(tr(lang, "排序：编辑/右键菜单按文字、自然数或日期稳定排序同级或子节点；缺日期排末尾"));
                    ui.label(tr(lang, "Alt+← / Alt+→：升一级 / 降一级；插入父节点/共同父节点在编辑菜单或右键菜单"));
                    ui.label(tr(lang, "Ctrl+C / X / V：复制 / 剪切 / 粘贴子树；多选时批量处理顶层节点（忽略根、祖先去重、文档顺序；兼容外部多行大纲）"));
                    ui.label(tr(lang, "Ctrl+Shift+C：复制节点纯文字；Ctrl+D：快速复制分支"));
                    ui.label(tr(lang, "拖动节点：三区插入（节点上方/下方为兄弟，中部为子节点，根左/右换侧）；按住 Ctrl 拖动复制；多选时整组移动/复制"));
                    ui.label(tr(lang, "右键节点：弹出样式、图标、云框、箭头链接等快捷菜单"));
                    ui.label(tr(lang, "顶部「图标」小窗或右侧样式面板：点击图标给节点添加/移除（可叠加多个；小窗可连续点选；Alt+I 开关）"));
                    ui.label(tr(lang, "Ctrl+E：编辑选中节点的备注与链接；Ctrl+Enter：安全打开链接"));
                    ui.label(tr(lang, "链接导航：Ctrl+Enter 打开首选链接；支持图内 #ID、跨图 相对路径.mm#ID、相对文件/目录与 url；外部资源打开前先确认"));
                    ui.label(tr(lang, "链接管理：编辑菜单「链接与导航」或右侧面板「管理链接…」可添加/删除/设为主链接（多链接）并选择目标节点；Ctrl+Shift+←/→ 链接后退/前进"));
                    ui.label(tr(lang, "箭头编辑：右侧面板箭头「改」或编辑菜单「编辑箭头链接…」；可编辑方向（起/终点箭头）、颜色、形状与控制点（倾斜），折叠后展开自动恢复显示，无法解析的目标保留 DESTINATION 并交保存风险提示"));
                    ui.label(tr(lang, "克隆节点：Ctrl+Shift+D 创建与普通复制分开的同步副本，双向同步子树；解除后独立，禁止嵌套/循环；无法兼容时只保留各成员原数据并解除关系"));
                    ui.label(tr(lang, "边界：多链接的额外链接保存在 freemind-rs 扩展中，FreeMind 1.0 只读取主 LINK；完整克隆保存时写入 FreeMind 克隆 hook（重开可继续同步）；children-only/嵌套克隆保留原 hook 并提示保护"));
                    ui.separator();
                    ui.strong(tr(lang, "导航与视图"));
                    ui.label(tr(lang, "方向键：按方位跳转（自动滚动跟随）；Ctrl+F：查找节点；Ctrl+H：查找与替换"));
                    ui.label(tr(lang, "查找替换：范围可选标题/备注/两者；显示“当前/节点数 · 命中处数”；替换当前每次只换一处，全部替换一步撤销"));
                    ui.label(tr(lang, "高级查找：范围可选整图/当前分支（含折叠隐藏后代）；可区分大小写或按正则匹配，非法表达式会在搜索栏提示"));
                    ui.label(tr(lang, "结果列表可滚动并点击跳转；关闭搜索或清空条件会恢复搜索前的折叠状态；正则/区分大小写/当前分支启用时替换不可用"));
                    ui.label(tr(lang, "富文本标题或带格式备注的替换会先提示，再次点击确认才转为纯文本；空查询不修改文档"));
                    ui.label(tr(lang, "滚轮：缩放；拖动空白处 / 中键拖动 / 缩略图拖动：平移"));
                    ui.label(tr(lang, "触屏：双指捏合缩放、双指拖动平移；状态栏 + / - / 适应可直接点按"));
                    ui.label(tr(lang, "Ctrl+Shift+F：适应窗口；Ctrl+0 / Ctrl+= / Ctrl+-：100% / 放大 / 缩小"));
                    ui.label(tr(lang, "层级折叠（视图 → 层级折叠）：展开至 1–4 层、递归展开当前分支、折叠其他分支、仅显示当前路径、恢复原状态；隐藏节点仍在文档中"));
                    ui.label(tr(lang, "专注与只读（视图 → 专注与只读 / 顶栏「专注」）：临时根专注、面包屑、上级/全图、Esc 退出；Home 回到根节点；F11 全屏；只读模式禁止修改/撤销/保存，仍可导航、搜索、复制"));
                    ui.label(tr(lang, "独占大纲编辑（顶栏「大纲编辑」）：双击/F2 行内改名，Enter 新增，Tab 降级，Shift+Tab 升级，多行粘贴，拖动行排序，批量备注；与画布共用选择/折叠/撤销栈，退出后画布 Tab 继续添加子节点"));
                    ui.separator();
                    ui.strong(tr(lang, "文件"));
                    ui.label(tr(lang, "Ctrl+N / O / S：新建 / 打开 / 保存；Ctrl+Shift+S：另存为"));
                    ui.label(tr(lang, "标签页：Ctrl+Tab / Ctrl+Shift+Tab 循环切换；Ctrl+W 关闭当前标签页；Ctrl+Shift+T 恢复关闭的标签页"));
                    ui.label(tr(lang, "标签页栏：点击切换，拖动排序，× 关闭，右键固定/取消固定；固定标签页排在最前且不会随 Ctrl+W 关闭"));
                    ui.label(tr(lang, "多标签：每个标签页独立保存文件路径、未保存标记、撤销/重做、选区、搜索、缩放与平移；退出或关闭标签页前会逐个确认未保存修改，可取消"));
                    ui.label(tr(lang, "会话还原：退出时保存标签页顺序、固定状态、活动标签页与各页缩放/平移，下次启动自动还原（文件缺失或损坏会跳过并提示）"));
                    ui.label(tr(lang, "文件 → 收藏夹：收藏/取消收藏当前文件，或打开已收藏文件；文件 → 最近打开：最近使用的文件"));
                    ui.label(tr(lang, "Ctrl+Z / Ctrl+Y：撤销 / 重做；拖入 .mm / .opml / .md 直接打开"));
                    ui.label(tr(lang, "文件 → 恢复草稿…：列出备份草稿；按副本恢复，不覆盖原文件"));
                    ui.label(tr(lang, "文件 → 历史版本…：按 ID 对比历史快照，可恢复单分支；可配置间隔与保留上限"));
                    ui.label(tr(lang, "外部修改或另一实例编辑时：保存前提示冲突，可选重新加载/另存为/取消"));
                    ui.label(tr(lang, "文件 → 导入：Markdown / OPML / JSON / CSV / TXT 缩进 / 结构化 HTML / 目录树（预览）/ XMind（多画布+报告）；导出：SVG / OPML / Markdown / 离线 HTML"));
                    ui.label(tr(lang, "分屏（视图 → 左右分屏）：左右窗格各显示一个标签页文档；点击窗格或按 F6 切换焦点，焦点窗格决定菜单/快捷键/搜索/撤销/保存/关闭作用对象"));
                    ui.label(tr(lang, "分屏与标签页：标签栏切换焦点窗格的文档；点击已显示在另一窗格的标签页会聚焦那一窗格；“◧”标记另一窗格文档；标签页右键可“在另一窗格显示/关闭分屏”"));
                    ui.label(tr(lang, "跨图拖放：把节点拖到另一窗格默认复制整棵子树（源图不变、目标一次撤销）；新节点分配独立 ID，清除文件内 ID 与箭头链接；图片/自定义图标复制到目标图 images//icons/ 且不覆盖同名文件，失败不改源图也不留半套修改"));
                    ui.label(tr(lang, "分屏会话：退出时一并保存分屏状态（另一窗格文档与焦点所在侧），下次启动还原；分屏与标签页的独立焦点状态互不串写"));
                    ui.separator();
                    ui.label(
                        egui::RichText::new(tr(lang, "导出的 .mm 文件可直接用 FreeMind / Freeplane 打开"))
                            .color(muted)
                            .small(),
                    );
                    });
                });
            self.show_help &= open;
        }

        if self.show_about {
            let mut open = true;
            egui::Window::new(crate::i18n::trc("关于"))
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.heading("freemind-rs");
                    ui.label(crate::i18n::trc("用 Rust + egui 编写的 FreeMind 兼容思维导图编辑器。"));
                    ui.label(
                        crate::i18n::trc("支持 .mm 读写、Markdown/OPML 双向导入导出、JSON/CSV/TXT/HTML/目录树/XMind 导入、离线 HTML 导出、大纲视图、缩略图、样式编辑、搜索与深浅色主题。"),
                    );
                    ui.label(crate::i18n::trc("渲染字体来自系统字体，导图数据完全保存在本地。"));
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "界面字体：{}",
                            self.font_loaded.as_deref().unwrap_or(crate::i18n::trc("egui 默认字体"))
                        ))
                        .color(muted)
                        .small(),
                    );
                });
            self.show_about &= open;
        }

        // T13：启动草稿恢复窗口。恢复按副本打开，不删除备份、不覆盖原文件。
        if self.draft_recovery.is_some() {
            let mut open = true;
            let mut restore = false;
            let mut dismiss = false;
            let (entries, mut selected, mut message) = match self.draft_recovery.as_ref() {
                Some(r) => (r.entries.clone(), r.selected, r.message.clone()),
                None => return,
            };
            egui::Window::new(crate::i18n::trc("草稿恢复"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([660.0, 440.0])
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        crate::i18n::trc("检测到以下草稿。可按副本恢复为新的未保存文档，不会覆盖原文件，也不会删除备份。"),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| {
                            for (i, entry) in entries.iter().enumerate() {
                                let mut label = format!(
                                    "{}  ·  {}  ·  {}\n",
                                    entry.file_label(),
                                    entry.modified_label,
                                    entry.source.short_label()
                                );
                                if entry.valid {
                                    label.push_str(&crate::ui_fmt!(
                                        "{} 个节点 · 预览：{}",
                                        entry.nodes, entry.preview
                                    ));
                                } else {
                                    label.push_str(&crate::ui_fmt!("无法恢复：{}", entry.preview));
                                }
                                if ui.selectable_label(selected == i, label).clicked()
                                    && selected != i
                                {
                                    selected = i;
                                    message.clear();
                                }
                            }
                        });
                    if let Some(entry) = entries.get(selected) {
                        ui.separator();
                        ui.label(crate::ui_fmt!("备份文件：{}", entry.path.display()));
                        ui.label(entry.source_label());
                        if entry.valid {
                            ui.label(crate::ui_fmt!(
                                "修改时间：{} · 共 {} 个节点",
                                entry.modified_label, entry.nodes
                            ));
                            ui.label(crate::ui_fmt!("预览：{}", entry.preview));
                        } else {
                            ui.colored_label(
                                Color32::from_rgb(0xb4, 0x1c, 0x1c),
                                crate::ui_fmt!("无法恢复：{}", entry.preview),
                            );
                        }
                    }
                    if !message.is_empty() {
                        ui.colored_label(Color32::from_rgb(0xb4, 0x1c, 0x1c), &message);
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let can_restore =
                            entries.get(selected).map(|e| e.valid).unwrap_or(false);
                        if ui
                            .add_enabled(can_restore, egui::Button::new(crate::i18n::trc("按副本恢复")))
                            .clicked()
                        {
                            restore = true;
                        }
                        if ui.button(crate::i18n::trc("稍后处理")).clicked() {
                            dismiss = true;
                        }
                    });
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("“稍后处理”不会删除任何备份；恢复后请另存为新文件。"))
                            .color(muted)
                            .small(),
                    );
                });
            if !open || dismiss {
                self.dismiss_draft_recovery();
                self.set_status(ctx, crate::i18n::trc("已暂不处理草稿，备份文件保留"));
            } else if restore {
                self.restore_draft(selected, ctx);
            } else if let Some(r) = self.draft_recovery.as_mut() {
                r.selected = selected;
                r.message = message;
            }
        }

        if self.show_close_dialog {
            let mut open = true;
            let dirty_names = self.dirty_tab_names();
            egui::Window::new(crate::i18n::trc("退出确认"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    if dirty_names.len() > 1 {
                        ui.label(crate::ui_fmt!(
                            "有 {} 个标签页存在未保存的修改，退出前要全部保存吗？",
                            dirty_names.len()
                        ));
                        ui.label(
                            egui::RichText::new(dirty_names.join("、"))
                                .color(muted)
                                .small(),
                        );
                    } else {
                        ui.label(crate::i18n::trc("文档有未保存的修改，退出前要保存吗？"));
                    }
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("保存并退出")).clicked()
                            && self.close_after_save(ctx)
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button(crate::i18n::trc("不保存退出")).clicked() {
                            self.discard_and_close();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            self.cancel_close_dialog(ctx);
                        }
                    });
                });
            if !open {
                self.cancel_close_dialog(ctx);
            }
        }

        // T25：关闭标签页前的保存确认（固定标签页不会进入此确认，先取消固定）。
        if self.tabs.pending_close.is_some() {
            if let Some(idx) = self.pending_close_tab_index() {
                let name = self.tab_display_name(idx);
                let mut open = true;
                egui::Window::new(crate::i18n::trc("关闭标签页"))
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        ui.label(crate::ui_fmt!(
                            "标签页“{name}”有未保存的修改，关闭前要保存吗？"
                        ));
                        ui.horizontal(|ui| {
                            if ui.button(crate::i18n::trc("保存并关闭")).clicked() {
                                self.confirm_close_tab_save(ctx);
                            }
                            if ui.button(crate::i18n::trc("不保存并关闭")).clicked() {
                                self.confirm_close_tab_discard(ctx);
                            }
                            if ui.button(tr(lang, "取消")).clicked() {
                                self.cancel_close_tab(ctx);
                            }
                        });
                    });
                if !open {
                    self.cancel_close_tab(ctx);
                }
            } else {
                // 目标标签页已不存在：关闭确认窗口。
                self.tabs.pending_close = None;
            }
        }

        if self.note_editor.is_some() {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            let id = match self.note_editor.as_ref() {
                Some(e) => e.id,
                None => return,
            };
            let mut buf = self
                .note_editor
                .as_ref()
                .map(|e| e.buf.clone())
                .unwrap_or_default();
            let mut link = self
                .note_editor
                .as_ref()
                .map(|e| e.link.clone())
                .unwrap_or_default();
            let confirm_lossy = self
                .note_editor
                .as_ref()
                .map(|e| e.confirm_lossy)
                .unwrap_or(false);
            egui::Window::new(crate::i18n::trc("节点备注与链接"))
                .open(&mut open)
                .default_size([460.0, 320.0])
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("备注会保存为 FreeMind 的 richcontent NOTE"))
                            .color(muted)
                            .small(),
                    );
                    ui.add(
                        egui::TextEdit::multiline(&mut buf)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("链接："));
                        ui.add(
                            egui::TextEdit::singleline(&mut link)
                                .hint_text("https://…")
                                .desired_width(f32::INFINITY),
                        );
                    });
                    if confirm_lossy {
                        ui.colored_label(
                            Color32::from_rgb(0xd9, 0x77, 0x06),
                            crate::i18n::trc("此备注含富文本 / 列表 / 链接 / 图片等格式，继续保存将只保留纯文本，格式会丢失。再次点击保存以确认。"),
                        );
                    }
                    ui.horizontal(|ui| {
                        let save_label = if confirm_lossy {
                            crate::i18n::trc("确认丢失格式并保存")
                        } else {
                            crate::i18n::trc("保存")
                        };
                        if ui.button(save_label).clicked() {
                            save = true;
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                    });
                });
            if !open || cancel {
                self.note_editor = None;
            } else if save {
                // T02：修改备注会丢失富文本格式时先提示一次，用户再次点击保存才真正降级
                let confirmed = self
                    .note_editor
                    .as_ref()
                    .map(|e| e.confirm_lossy)
                    .unwrap_or(false);
                if self.note_edit_loses_formatting(id, &buf) && !confirmed {
                    if let Some(e) = self.note_editor.as_mut() {
                        e.confirm_lossy = true;
                        e.buf = buf;
                        e.link = link;
                    }
                } else {
                    let _ = self.apply_note_edit(id, &buf, &link, true, ctx);
                }
            } else if let Some(e) = self.note_editor.as_mut() {
                e.buf = buf;
                e.link = link;
            }
        }

        // 富文本编辑对话框：标记编辑 + 工具栏 + 实时预览
        if self.rich_editor.is_some() {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            let id = match self.rich_editor.as_ref() {
                Some(e) => e.id,
                None => return,
            };
            let mut html = self
                .rich_editor
                .as_ref()
                .map(|e| e.html.clone())
                .unwrap_or_default();
            let mut status = self
                .rich_editor
                .as_ref()
                .map(|e| e.status.clone())
                .unwrap_or_default();
            let base_dir = self
                .file_path
                .as_ref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf());
            let dark = self.prefs.theme.is_dark();
            let mut link_url = self
                .rich_editor
                .as_ref()
                .map(|e| e.link_url.clone())
                .unwrap_or_default();
            let mut pending_action: Option<RichToolbarAction> = None;
            let mut pending_image = false;
            let mut pending_view_image: Option<String> = None;
            let mut text_edit_id: Option<egui::Id> = None;
            // T29：拖入编辑器窗口的图片文件先排队，在文本框存在后按光标位置插入。
            let mut queued_images: Vec<std::path::PathBuf> = self
                .rich_editor
                .as_mut()
                .map(|e| std::mem::take(&mut e.pending_images))
                .unwrap_or_default();

            egui::Window::new(crate::i18n::trc("编辑富文本"))
                .open(&mut open)
                .default_size([640.0, 620.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("支持 HTML 子集：<b> <i> <u> <s>、<font color face>、<a href>、<br/>、<ul>/<ol>/<li>、<table>、<img src=\"…\"/>。先选中文字再点下方按钮也可套用格式。"),
                        )
                        .color(muted)
                        .small(),
                    );
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("图片：点“插入图片…”选择本地文件，或把图片拖入本窗口/主窗口；Ctrl+V 可粘贴截图（剪贴板有文字时仍粘贴文字）。未保存文档的图片先暂存，保存时写入 images/ 相对路径。"),
                        )
                        .color(muted)
                        .small(),
                    );
                    // T27：共用工具栏（局部字体/颜色/粗斜体/下划线/删除线/链接/列表/图片/纯文本）
                    if let Some(action) = rich_toolbar(ui, &mut link_url, true, true) {
                        if matches!(action, RichToolbarAction::Image) {
                            pending_image = true;
                        } else {
                            pending_action = Some(action);
                        }
                    }
                    ui.separator();
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut html)
                            .font(egui::TextStyle::Monospace)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY),
                    );
                    text_edit_id = Some(resp.id);

                    // 工具栏动作：在文本框之后应用，此时可取得光标/选区
                    if let Some(action) = pending_action.take() {
                        status = apply_rich_toolbar_action(ctx, &mut html, resp.id, action);
                        resp.request_focus();
                    }

                    // 实时预览：与画布共用同一套解析与绘制
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(crate::i18n::trc("预览")).small().color(muted));
                    let doc = crate::rich::parse_html(&html);
                    let preview_w = (ui.available_width() - 16.0).max(120.0);
                    let content_h = crate::rich::measure_doc(
                        ctx,
                        &doc,
                        14.0,
                        Some(preview_w),
                        base_dir.as_deref(),
                        1.0,
                    )
                    .y;
                    let preview_h = (content_h + 16.0).max(48.0);
                    let (bg, text_color) = if dark {
                        (
                            Color32::from_rgb(0x1f, 0x24, 0x30),
                            Color32::from_rgb(0xdd, 0xe3, 0xec),
                        )
                    } else {
                        (Color32::WHITE, Color32::from_rgb(0x1f, 0x29, 0x37))
                    };
                    egui::ScrollArea::vertical()
                        .id_salt("rich_editor_preview")
                        .max_height(220.0)
                        .show(ui, |ui| {
                            let (rect, preview_resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), preview_h),
                                Sense::click(),
                            );
                            let p = ui.painter_at(rect);
                            p.rect_filled(rect, 4.0, bg);
                            p.rect_stroke(
                                rect,
                                4.0,
                                Stroke::new(1.0_f32, ui.visuals().weak_text_color()),
                                StrokeKind::Inside,
                            );
                            let inner = rect.shrink(8.0);
                            crate::rich::paint_doc(
                                ctx,
                                &p,
                                &doc,
                                inner.min,
                                14.0,
                                Some(inner.width()),
                                text_color,
                                base_dir.as_deref(),
                                1.0,
                            );
                            // T30：点击预览中的图片打开放大查看窗口。
                            if preview_resp.clicked() {
                                if let Some(pos) = preview_resp.interact_pointer_pos() {
                                    let images = crate::rich::layout_images(
                                        ctx,
                                        &doc,
                                        inner.min,
                                        14.0,
                                        Some(inner.width()),
                                        base_dir.as_deref(),
                                        1.0,
                                    );
                                    if let Some(src) = crate::rich::image_at_point(&images, pos) {
                                        pending_view_image = Some(src.to_string());
                                    }
                                }
                            }
                        });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("保存")).clicked() {
                            save = true;
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                        if !status.is_empty() {
                            ui.label(
                                egui::RichText::new(crate::i18n::tt(&status))
                                    .color(muted)
                                    .small(),
                            );
                        }
                    });
                });

            if let Some(src) = pending_view_image {
                self.open_image_viewer(&src, Some(id));
            }
            // T29：编辑期间 Ctrl+V 粘贴截图：外部文字粘贴事件优先，有文字时不当作图片。
            let wants_image_paste = ctx.input(|i| {
                i.modifiers.command
                    && i.key_pressed(Key::V)
                    && !i
                        .events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Paste(s) if !s.trim().is_empty()))
            });
            // 插入图片：放在窗口外处理文件对话框、暂存与地图目录复制
            if pending_image {
                if let Some(path) =
                    crate::platform::pick_file(crate::i18n::trc("图片"), crate::media::IMAGE_EXTS)
                {
                    queued_images.push(path);
                }
            }
            let mut markups: Vec<(String, String)> = Vec::new();
            if wants_image_paste {
                if let Some(bytes) = crate::media::clipboard_image_png() {
                    let dims = crate::rich::image_dimensions(&bytes);
                    match self.stage_image_bytes("screenshot.png", bytes) {
                        Ok(src) => {
                            let markup = crate::rich::image_markup_sized(
                                &src,
                                dims.map(|d| d.0),
                                dims.map(|d| d.1),
                            );
                            markups.push((markup, crate::ui_fmt!("已粘贴截图 {src}")));
                        }
                        Err(e) => status = crate::ui_fmt!("粘贴截图失败：{e}"),
                    }
                }
            }
            for path in queued_images {
                match self.rich_image_src(&path) {
                    Ok(src) => {
                        let dims = image::image_dimensions(&path).ok();
                        let markup = crate::rich::image_markup_sized(
                            &src,
                            dims.map(|d| d.0),
                            dims.map(|d| d.1),
                        );
                        markups.push((markup, crate::ui_fmt!("已插入图片 {src}")));
                    }
                    Err(e) => status = crate::ui_fmt!("插入图片失败：{e}"),
                }
            }
            for (markup, msg) in markups {
                let range = text_edit_id
                    .and_then(|tid| egui::text_edit::TextEditState::load(ctx, tid))
                    .and_then(|s| s.cursor.char_range());
                let (start, end) = char_range_bounds(&html, range);
                let (new_html, ns, ne) = crate::rich::replace_selection(&html, start, end, &markup);
                html = new_html;
                if let Some(tid) = text_edit_id {
                    set_text_cursor(ctx, tid, ns, ne);
                }
                status = msg;
            }

            if !open || cancel {
                self.rich_editor = None;
            } else if save {
                self.apply_rich_edit(id, &html, ctx);
            } else if let Some(e) = self.rich_editor.as_mut() {
                e.html = html;
                e.status = status;
                e.link_url = link_url;
            }
        }

        // T04：有损保存风险确认。默认不覆盖；Esc 等同取消。
        if self.pending_save.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.cancel_pending_save(ctx);
            } else {
                let mut open = true;
                let mut do_cancel = false;
                let mut do_overwrite = false;
                let mut do_copy = false;
                let (path, from_save_as, risks) = match self.pending_save.as_ref() {
                    Some(p) => (p.path.clone(), p.from_save_as, p.risks.clone()),
                    None => return,
                };
                let total: usize = risks.iter().map(|r| r.count).sum();
                egui::Window::new(crate::i18n::trc("保存风险提示"))
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "写入 {} 时，有 {} 类内容无法完整保留（共 {} 处）：",
                                path.display(),
                                risks.len(),
                                total
                            ))
                            .strong(),
                        );
                        for r in &risks {
                            ui.label(crate::ui_fmt!("• {}：{} 处", r.what, r.count));
                        }
                        ui.separator();
                        ui.label(crate::i18n::trc(crate::i18n::trc(
                            "在确认前不会修改原文件；取消后文件字节和未保存状态保持不变。",
                        )));
                        if from_save_as {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                                    "这是另存为操作；“仍然保存”将写入刚选择的新路径。",
                                )))
                                .color(muted)
                                .small(),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                                    "推荐“另存为副本…”以保留原文件；原文件将保持不变。",
                                )))
                                .color(muted)
                                .small(),
                            );
                        }
                        ui.horizontal(|ui| {
                            if ui.button(tr(lang, "取消")).clicked() {
                                do_cancel = true;
                            }
                            if !from_save_as && ui.button(crate::i18n::trc("另存为副本…")).clicked()
                            {
                                do_copy = true;
                            }
                            if ui.button(crate::i18n::trc("仍然保存")).clicked() {
                                do_overwrite = true;
                            }
                        });
                    });
                if !open || do_cancel {
                    self.cancel_pending_save(ctx);
                } else if do_overwrite {
                    self.confirm_pending_save(ctx);
                } else if do_copy {
                    let parent = path.parent().map(|p| p.to_path_buf());
                    let suggested = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(|s| crate::ui_fmt!("{s}-副本.mm"))
                        .unwrap_or_else(|| crate::i18n::trc("副本.mm").to_string());
                    if let Some(new_path) = crate::platform::save_file(
                        crate::i18n::trc("FreeMind 思维导图"),
                        &["mm"],
                        &suggested,
                        parent.as_deref(),
                    ) {
                        let new_path = if new_path.extension().is_none() {
                            new_path.with_extension("mm")
                        } else {
                            new_path
                        };
                        self.confirm_pending_save_as(&new_path, ctx);
                    }
                }
            }
        }

        // T12：外部修改 / 删除 / 第二实例编辑冲突。默认不覆盖；仅提供重新加载、另存为、取消。
        if self.pending_conflict.is_some() {
            let mut open = true;
            let mut do_cancel = false;
            let mut do_reload = false;
            let mut do_save_as = false;
            let conflict = match self.pending_conflict.as_ref() {
                Some(c) => c.clone(),
                None => return,
            };
            egui::Window::new(crate::i18n::trc("保存冲突"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "保存 {} 前检测到磁盘文件已变化，尚未写入。",
                            conflict.path.display()
                        ))
                        .strong(),
                    );
                    if conflict.other_instance {
                        ui.label(crate::i18n::trc("• 文件正在另一个 freemind-rs 实例中编辑。"));
                    }
                    if conflict.deleted {
                        ui.label(crate::i18n::trc("• 文件已被外部删除或移走；不会自动重建原文件。"));
                    } else if conflict.changed {
                        ui.label(crate::i18n::trc("• 文件内容已被外部修改。"));
                    }
                    ui.separator();
                    ui.label(crate::i18n::trc("请选择重新加载、另存为或取消；确认前不会覆盖原文件。"));
                    ui.horizontal(|ui| {
                        if ui.button(tr(lang, "取消")).clicked() {
                            do_cancel = true;
                        }
                        if ui.button(crate::i18n::trc("另存为…")).clicked() {
                            do_save_as = true;
                        }
                        if ui
                            .add_enabled(!conflict.deleted, egui::Button::new(crate::i18n::trc("重新加载")))
                            .clicked()
                        {
                            do_reload = true;
                        }
                    });
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("重新加载前会先备份当前未保存修改；另存为会写入新文件，原文件保持不变。"),
                        )
                        .color(muted)
                        .small(),
                    );
                });
            if !open || do_cancel {
                self.cancel_conflict(ctx);
            } else if do_reload {
                self.reload_conflicted_file(ctx);
            } else if do_save_as {
                self.conflict_save_as(ctx);
            }
        }

        // T18：删除但保留孩子时，仅有受影响的引用才先确认。
        if self.pending_keep_delete.is_some() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let pending = match self.pending_keep_delete.as_ref() {
                Some(pending) => pending.clone(),
                None => return,
            };
            egui::Window::new(crate::i18n::trc("删除但保留孩子"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!("节点“{}”存在受影响的引用：", pending.text))
                            .strong(),
                    );
                    if pending.incoming_arrows > 0 {
                        ui.label(crate::ui_fmt!(
                            "• 其它节点指向该节点的箭头链接 {} 条：继续删除会移除这些链接。",
                            pending.incoming_arrows
                        ));
                    }
                    if pending.outgoing_arrows > 0 {
                        ui.label(crate::ui_fmt!(
                            "• 该节点自身的箭头链接 {} 条：将随节点一起移除。",
                            pending.outgoing_arrows
                        ));
                    }
                    if pending.link_refs > 0 {
                        ui.label(crate::ui_fmt!(
                            "• 其它节点的本地链接（LINK=\"#ID\"）指向该节点 {} 处：删除后可能失效，不会自动改写。",
                            pending.link_refs
                        ));
                    }
                    ui.separator();
                    ui.label(crate::i18n::trc("继续会把直接孩子按原顺序提升到该节点的位置；一次撤销可恢复原树与箭头链接。"));
                    ui.horizontal(|ui| {
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                        if ui.button(crate::i18n::trc("删除并保留孩子")).clicked() {
                            confirm = true;
                        }
                    });
                });
            if confirm {
                self.confirm_keep_delete(ctx);
            } else if cancel || !open {
                self.cancel_keep_delete(ctx);
            }
        }

        // T17：多个节点都有备注时，合并前先展示文字/备注预览并确认。
        if self.pending_merge.is_some() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let pending = match self.pending_merge.as_ref() {
                Some(pending) => pending.clone(),
                None => return,
            };
            egui::Window::new(crate::i18n::trc("合并相邻同级节点"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "将把 {} 个相邻同级节点合并到第一个节点。",
                            pending.run.len()
                        ))
                        .strong(),
                    );
                    ui.label(crate::i18n::trc("合并后的文字："));
                    let mut text_preview = pending.text.clone();
                    ui.add(
                        egui::TextEdit::multiline(&mut text_preview)
                            .desired_rows(3)
                            .desired_width(520.0)
                            .interactive(false),
                    );
                    ui.label(crate::ui_fmt!(
                        "备注冲突：{} 个节点都带备注，合并后备注将按顺序拼接为纯文本。",
                        pending.note_sources
                    ));
                    if pending.note_formatting_lost {
                        ui.label(crate::i18n::trc("原备注中的富文本格式在合并后备注中将不保留（转为纯文本）。"));
                    }
                    if let Some(note) = pending.note.as_deref() {
                        ui.label(crate::i18n::trc("合并后的备注："));
                        let mut note_preview = note.to_string();
                        ui.add(
                            egui::TextEdit::multiline(&mut note_preview)
                                .desired_rows(3)
                                .desired_width(520.0)
                                .interactive(false),
                        );
                    }
                    if pending.children_added
                        + pending.arrows_added
                        + pending.attributes_added
                        + pending.extra_attributes_added
                        + pending.extra_xml_added
                        > 0
                    {
                        ui.label(crate::ui_fmt!(
                            "将按原顺序追加子节点 {} 个、箭头 {} 条、属性 {} 项、扩展属性 {} 项、未知元素 {} 个。",
                            pending.children_added,
                            pending.arrows_added,
                            pending.attributes_added,
                            pending.extra_attributes_added,
                            pending.extra_xml_added
                        ));
                    }
                    ui.label(crate::i18n::trc("指向被合并节点的箭头与 LINK=\"#ID\" 会改指向保留节点，避免悬空；图标会合并去重。"));
                    ui.label(crate::i18n::trc("视觉样式以第一个节点为准，其它被合并节点的颜色/字体/云框/连线样式不会复制。"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                        if ui.button(crate::i18n::trc("合并")).clicked() {
                            confirm = true;
                        }
                    });
                });
            if confirm {
                self.confirm_merge(ctx);
            } else if cancel || !open {
                self.cancel_merge(ctx);
            }
        }

        // T14：历史版本窗口。只显示本应用生成且来源匹配的快照；恢复单分支可撤销。
        if self.history_view.is_some() {
            let mut open = true;
            let mut select_version: Option<usize> = None;
            let mut select_change: Option<usize> = None;
            let mut restore_requested = false;
            let mut manual_capture = false;
            let mut settings_changed = false;
            let view = match self.history_view.as_ref() {
                Some(view) => view.clone(),
                None => return,
            };
            let mut interval = self.prefs.history_interval_secs;
            let mut limit = self.prefs.history_limit;
            egui::Window::new(crate::i18n::trc("历史版本"))
                .open(&mut open)
                .default_size([820.0, 600.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    let source_label = view
                        .source
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| crate::i18n::trc("未命名文档").to_string());
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "来源：{source_label}  ·  自动快照间隔 {} 秒  ·  每个来源保留最近 {} 版",
                            self.prefs.history_interval_secs, self.prefs.history_limit
                        ))
                        .color(muted)
                        .small(),
                    );
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("按稳定 ID 对比当前文档与该历史版本；无显式 ID 的节点跨会话身份不稳定。恢复仅处理所选分支（含子树与旧位置），可撤销且不会自动保存到磁盘。"),
                        )
                        .color(muted)
                        .small(),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label(crate::i18n::trc("自动快照间隔（秒）"));
                        if ui
                            .add(egui::DragValue::new(&mut interval).range(1..=86_400).speed(1.0))
                            .changed()
                        {
                            settings_changed = true;
                        }
                        ui.label(crate::i18n::trc("保留版本数"));
                        let mut limit_u64 = limit as u64;
                        if ui
                            .add(egui::DragValue::new(&mut limit_u64).range(1..=200).speed(1.0))
                            .changed()
                        {
                            limit = limit_u64 as usize;
                            settings_changed = true;
                        }
                        if ui
                            .add_enabled(
                                view.source.is_some(),
                                egui::Button::new(crate::i18n::trc("立即记录版本")),
                            )
                            .on_hover_text(crate::i18n::trc("为当前已命名文件写一版全 ID 快照；内容未变时跳过"))
                            .clicked()
                        {
                            manual_capture = true;
                        }
                    });
                    if !view.message.is_empty() {
                        ui.colored_label(theme::SELECTION, &view.message);
                    }
                    ui.separator();
                    ui.label(egui::RichText::new(crate::i18n::trc("历史版本（新 → 旧）")).strong());
                    if view.versions.is_empty() {
                        ui.label(crate::i18n::trc("暂无历史版本：保存文档或点击“立即记录版本”后生成。"));
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("history_versions")
                            .max_height(150.0)
                            .show(ui, |ui| {
                                for (i, version) in view.versions.iter().enumerate() {
                                    let label = if version.valid {
                                        crate::ui_fmt!(
                                            "#{} · {} · {} 个节点",
                                            i + 1,
                                            version.modified_label,
                                            version.nodes
                                        )
                                    } else {
                                        crate::ui_fmt!("#{} · {} · 无法解析", i + 1, version.modified_label)
                                    };
                                    if ui.selectable_label(view.selected == i, label).clicked()
                                        && view.selected != i
                                    {
                                        select_version = Some(i);
                                    }
                                }
                            });
                    }
                    ui.separator();
                    if let Some(version) = view.versions.get(view.selected) {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "当前文档相对该版本的变化（按 ID；{}）",
                                version
                                    .path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default()
                            ))
                            .strong(),
                        );
                        if view.changes.is_empty() {
                            if version.valid {
                                ui.label(crate::i18n::trc("当前文档与该历史版本内容相同。"));
                            } else {
                                ui.label(crate::i18n::trc("该历史版本无法解析，未计算对比。"));
                            }
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("history_changes")
                                .max_height(240.0)
                                .show(ui, |ui| {
                                    for (i, change) in view.changes.iter().enumerate() {
                                        let label = format!(
                                            "[{}] {} · {}",
                                            change.kind.label(),
                                            change.text,
                                            change.detail
                                        );
                                        if ui
                                            .selectable_label(
                                                view.selected_change == Some(i),
                                                label,
                                            )
                                            .on_hover_text(crate::ui_fmt!("稳定 ID：{}", change.id))
                                            .clicked()
                                        {
                                            select_change = Some(i);
                                        }
                                    }
                                });
                        }
                        let can_restore = view
                            .selected_change
                            .and_then(|i| view.changes.get(i))
                            .map(|change| change.restorable)
                            .unwrap_or(false);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(can_restore, egui::Button::new(crate::i18n::trc("恢复所选分支（可撤销）")))
                                .on_hover_text(
                                    crate::i18n::trc("仅恢复该节点及其子树到旧版本的内容与位置；根节点、新增节点及 ID 冲突时会拒绝"),
                                )
                                .clicked()
                            {
                                restore_requested = true;
                            }
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("恢复不会写入磁盘，可用 Ctrl+Z 撤销"))
                                    .color(muted)
                                    .small(),
                            );
                        });
                    } else if view.source.is_none() {
                        ui.label(crate::i18n::trc("保存为已命名文件后才会生成历史版本。"));
                    }
                });

            if settings_changed {
                self.prefs.history_interval_secs = interval.clamp(1, 86_400);
                self.prefs.history_limit = limit.clamp(1, 200);
                self.prefs.save();
                self.prune_current_history();
                let keep = self.history_view.as_ref().and_then(|v| v.diff_for.clone());
                let message = self
                    .history_view
                    .as_ref()
                    .map(|v| v.message.clone())
                    .unwrap_or_default();
                self.reload_history_view(keep.as_deref(), message);
            }
            if let Some(i) = select_version {
                self.select_history_version(i);
            }
            if let Some(i) = select_change {
                if let Some(view) = self.history_view.as_mut() {
                    view.selected_change = Some(i);
                }
            }
            if manual_capture {
                let keep = self.history_view.as_ref().and_then(|v| v.diff_for.clone());
                let message = if self.capture_history_version().is_some() {
                    crate::i18n::trc("已记录新的历史版本").to_string()
                } else {
                    crate::i18n::trc("未新增版本：内容与最新版本相同，或无法写入历史目录")
                        .to_string()
                };
                self.reload_history_view(keep.as_deref(), message);
            }
            if restore_requested {
                let target = self.history_view.as_ref().and_then(|view| {
                    let version = view.versions.get(view.selected)?;
                    let change = view.changes.get(view.selected_change?)?;
                    Some((version.path.clone(), change.id.clone(), change.text.clone()))
                });
                if let Some((path, id, text)) = target {
                    match self.restore_history_branch(&path, &id, ctx) {
                        Ok(()) => {
                            let message =
                                crate::ui_fmt!("已恢复分支“{text}”（可撤销；尚未保存到磁盘）");
                            self.reload_history_view(Some(&path), message);
                        }
                        Err(e) => {
                            if let Some(view) = self.history_view.as_mut() {
                                view.message = e;
                            }
                        }
                    }
                }
            }
            if !open {
                self.history_view = None;
            }
        }

        // T52：目录树导入预览（只读预览；确认前不修改当前导图）
        if let Some(mut dialog) = self.dir_import_dialog(ctx) {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let mut refresh = false;
            let original_options = dialog.options.clone();
            let mut options = dialog.options.clone();
            egui::Window::new(crate::i18n::trc("导入目录树（预览）"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([600.0, 460.0])
                .show(ctx, |ui| {
                    ui.label(crate::ui_fmt!("目录：{}", dialog.path.display()));
                    ui.label(
                        egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                            "只读扫描；源目录不会被修改，确认前当前导图保持不变。",
                        )))
                        .color(muted)
                        .small(),
                    );
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("最大深度："));
                        let mut depth = options.max_depth as u32;
                        ui.add(egui::Slider::new(&mut depth, 0..=16));
                        ui.label(crate::i18n::trc("层（0 = 只保留根目录）"));
                        options.max_depth = depth as usize;
                        ui.checkbox(&mut options.include_files, crate::i18n::trc("包含文件"));
                    });
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("刷新预览")).clicked() {
                            refresh = true;
                        }
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "目录 {} 个（含根）· 文件 {} 个 · 节点 {} 个",
                                dialog.plan.total_directories(),
                                dialog.plan.total_files(),
                                dialog.plan.total_nodes()
                            ))
                            .small(),
                        );
                    });
                    if let Some(err) = &dialog.error {
                        ui.colored_label(Color32::from_rgb(200, 70, 60), err);
                    }
                    for msg in dialog.plan.truncated() {
                        ui.colored_label(
                            Color32::from_rgb(190, 130, 30),
                            crate::ui_fmt!("截断：{msg}"),
                        );
                    }
                    if !dialog.plan.skipped().is_empty() {
                        let skipped = dialog.plan.skipped();
                        ui.label(crate::ui_fmt!(
                            "跳过 {} 项（符号链接/循环目录/不可读等）：",
                            skipped.len()
                        ));
                        egui::ScrollArea::vertical()
                            .id_salt("dir_import_skipped")
                            .max_height(70.0)
                            .show(ui, |ui| {
                                for msg in skipped.iter().take(50) {
                                    ui.label(egui::RichText::new(format!("· {msg}")).small());
                                }
                                if skipped.len() > 50 {
                                    ui.label(
                                        egui::RichText::new(crate::ui_fmt!(
                                            "…还有 {} 项",
                                            skipped.len() - 50
                                        ))
                                        .small(),
                                    );
                                }
                            });
                    }
                    ui.separator();
                    ui.label(
                        egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                            "预览（目录在前、文件在后，按名称排序）",
                        )))
                        .strong(),
                    );
                    let preview_limit = 500usize;
                    let lines = dialog.plan.preview_lines(preview_limit);
                    egui::ScrollArea::vertical()
                        .id_salt("dir_import_preview")
                        .max_height(240.0)
                        .show(ui, |ui| {
                            for line in &lines {
                                ui.monospace(line);
                            }
                        });
                    if dialog.plan.total_nodes() > lines.len() {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "预览仅显示前 {} 行，共 {} 个节点；导入时会导入已扫描的全部节点。",
                                lines.len(),
                                dialog.plan.total_nodes()
                            ))
                            .small(),
                        );
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("导入并替换当前导图")).clicked() {
                            confirm = true;
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                    });
                });
            dialog.options = options;
            let options_changed = dialog.options != original_options;
            if !open || cancel {
                self.cancel_dir_import(ctx);
            } else if refresh || options_changed {
                self.set_dir_import_dialog(ctx, Some(dialog));
                self.refresh_dir_import(ctx);
            } else if confirm {
                self.set_dir_import_dialog(ctx, Some(dialog));
                self.confirm_dir_import(ctx);
            } else {
                self.set_dir_import_dialog(ctx, Some(dialog));
            }
        }

        // T52：文本编码识别失败（可取消；取消或解析失败都不修改当前导图）
        if let Some(pending) = self.pending_text_decode(ctx) {
            let label = match pending.kind {
                TextImportKind::Txt => "TXT",
                TextImportKind::Html => "HTML",
            };
            let mut open = true;
            let mut cancel = false;
            let mut force: Option<crate::import::TextEncoding> = None;
            egui::Window::new(crate::i18n::trc("无法识别文本编码"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(crate::ui_fmt!("{label} 文件：{}", pending.path.display()));
                    ui.label(
                        crate::i18n::trc("既不是有效的 UTF-8，也不是有效的 GB18030/GBK。已停止导入，当前导图未修改。"),
                    );
                    ui.label(
                        egui::RichText::new(&pending.reason)
                            .color(muted)
                            .small(),
                    );
                    ui.separator();
                    ui.label(crate::i18n::trc("强制导入会把无法识别的字节替换为 U+FFFD，可能损坏内容。"));
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("取消（不改动当前导图）")).clicked() {
                            cancel = true;
                        }
                        if ui.button(crate::i18n::trc("按 GB18030 有损导入")).clicked() {
                            force = Some(crate::import::TextEncoding::Gb18030);
                        }
                        if ui.button(crate::i18n::trc("按 UTF-8 有损导入")).clicked() {
                            force = Some(crate::import::TextEncoding::Utf8);
                        }
                    });
                });
            if !open || cancel {
                self.cancel_pending_text_decode(ctx);
            } else if let Some(encoding) = force {
                self.force_pending_text_decode(encoding, ctx);
            }
        }

        // T54：XMind 多画布选择（预览/报告确认前不修改当前导图）
        if let Some(mut dialog) = self.xmind_dialog(ctx) {
            if dialog.preview.is_none() {
                let mut open = true;
                let mut selected = dialog.selected;
                let mut start_preview = false;
                let mut cancel = false;
                egui::Window::new(crate::i18n::trc("导入 XMind（选择画布）"))
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(440.0)
                    .show(ctx, |ui| {
                        ui.label(crate::ui_fmt!("文件：{}", dialog.path.display()));
                        if let Some(first) = dialog.sheets.first() {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!("格式：{}", first.format.label()))
                                    .color(muted)
                                    .small(),
                            );
                        }
                        ui.label(crate::i18n::trc("选择要导入的画布（主题数只统计可导入的 attached 主题）："));
                        egui::ScrollArea::vertical()
                            .id_salt("xmind_sheet_list")
                            .max_height(220.0)
                            .show(ui, |ui| {
                                for sheet in &dialog.sheets {
                                    let label = crate::ui_fmt!(
                                        "画布 {}：{}（{} 个主题）",
                                        sheet.index + 1,
                                        sheet.title,
                                        sheet.topic_count
                                    );
                                    if ui
                                        .selectable_label(selected == sheet.index, label)
                                        .clicked()
                                    {
                                        selected = sheet.index;
                                    }
                                }
                            });
                        if let Some(err) = &dialog.error {
                            ui.colored_label(Color32::from_rgb(200, 70, 60), err);
                        }
                        ui.separator();
                        ui.label(
                            egui::RichText::new(
                                crate::i18n::trc("原文件只读；下一步会先显示只读预览与未支持内容报告，确认后才替换当前导图。"),
                            )
                            .color(muted)
                            .small(),
                        );
                        ui.horizontal(|ui| {
                            if ui.button(crate::i18n::trc("预览并确认导入")).clicked() {
                                start_preview = true;
                            }
                            if ui.button(tr(lang, "取消")).clicked() {
                                cancel = true;
                            }
                        });
                    });
                dialog.selected = selected;
                if !open || cancel {
                    self.cancel_xmind_import(ctx);
                } else if start_preview {
                    self.set_xmind_dialog(ctx, Some(dialog));
                    self.preview_xmind_sheet(ctx);
                } else {
                    self.set_xmind_dialog(ctx, Some(dialog));
                }
            } else {
                let mut open = true;
                let mut confirm = false;
                let mut back = false;
                let mut cancel = false;
                if let Some(preview) = &dialog.preview {
                    let report = &preview.report;
                    egui::Window::new(crate::i18n::trc("XMind 导入预览与报告"))
                        .open(&mut open)
                        .collapsible(false)
                        .resizable(true)
                        .default_size([580.0, 440.0])
                        .show(ctx, |ui| {
                            ui.label(crate::ui_fmt!("文件：{}", dialog.path.display()));
                            ui.label(crate::ui_fmt!(
                                "画布 {}：{}（共 {} 个画布）",
                                dialog.selected + 1,
                                report.sheet_title,
                                report.sheet_count
                            ));
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "格式：{}；可导入主题 {} 个（含根主题）",
                                    report.format.label(),
                                    report.node_count
                                ))
                                .color(muted)
                                .small(),
                            );
                            ui.separator();
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("未支持内容报告（以下内容不会映射到导图）")).strong(),
                            );
                            if report.unsupported.is_empty() {
                                ui.label(report.unsupported_summary());
                            } else {
                                egui::ScrollArea::vertical()
                                    .id_salt("xmind_unsupported")
                                    .max_height(160.0)
                                    .show(ui, |ui| {
                                        for (label, count) in &report.unsupported {
                                            ui.label(format!("· {label}：{count}"));
                                        }
                                    });
                            }
                            for warning in &report.warnings {
                                ui.label(
                                    egui::RichText::new(crate::ui_fmt!("提示：{warning}"))
                                        .color(muted)
                                        .small(),
                                );
                            }
                            ui.separator();
                            ui.label(
                                egui::RichText::new(
                                    crate::i18n::trc("原文件只读；确认前当前导图保持不变。主题样式、浮动主题、概要、标注、标签、标记、图片等不会导入。"),
                                )
                                .color(muted)
                                .small(),
                            );
                            if let Some(err) = &dialog.error {
                                ui.colored_label(Color32::from_rgb(200, 70, 60), err);
                            }
                            ui.horizontal(|ui| {
                                if ui.button(crate::i18n::trc("确认导入并替换当前导图")).clicked() {
                                    confirm = true;
                                }
                                if ui.button(crate::i18n::trc("返回选择画布")).clicked() {
                                    back = true;
                                }
                                if ui.button(tr(lang, "取消")).clicked() {
                                    cancel = true;
                                }
                            });
                        });
                }
                if !open || cancel {
                    self.cancel_xmind_import(ctx);
                } else if confirm {
                    self.set_xmind_dialog(ctx, Some(dialog));
                    self.confirm_xmind_import(ctx);
                } else if back {
                    dialog.preview = None;
                    dialog.error = None;
                    self.set_xmind_dialog(ctx, Some(dialog));
                } else {
                    self.set_xmind_dialog(ctx, Some(dialog));
                }
            }
        }
        // T30：图片放大查看窗口（等比显示、放大/缩小、1:1、适应窗口、缺图占位与重新定位）
        if self.image_viewer.is_some() {
            let mut open = true;
            let mut relocate: Option<String> = None;
            let mut close_viewer = false;
            let Some(viewer) = self.image_viewer.clone() else {
                return;
            };
            let base_dir = self.map_base_dir();
            let preview = crate::rich::preview_texture(ctx, &viewer.src, base_dir.as_deref(), 2048);
            let mut zoom = viewer.zoom;
            let mut fit = viewer.fit;
            egui::Window::new(crate::i18n::trc("图片查看"))
                .open(&mut open)
                .default_size([720.0, 560.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!("图片：{}", viewer.src))
                            .small()
                            .color(muted),
                    );
                    if let Some(nid) = viewer.node {
                        if let Some(node) = self.map.find(nid) {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "来源节点：{}",
                                    if node.text.trim().is_empty() {
                                        crate::i18n::trc("（空节点）")
                                    } else {
                                        node.text.as_str()
                                    }
                                ))
                                .small()
                                .color(muted),
                            );
                        }
                    }
                    if let Some(prev) = &preview {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(crate::i18n::trc("缩小")).clicked() {
                                zoom = (zoom / 1.25).clamp(0.05, 16.0);
                                fit = false;
                            }
                            if ui.button(crate::i18n::trc("放大")).clicked() {
                                zoom = (zoom * 1.25).clamp(0.05, 16.0);
                                fit = false;
                            }
                            if ui.button(crate::i18n::trc("适应窗口")).clicked() {
                                fit = true;
                            }
                            if ui.button("1:1").clicked() {
                                fit = false;
                                zoom = 1.0;
                            }
                            let state = if fit {
                                crate::i18n::trc("适应窗口").to_string()
                            } else {
                                format!("{:.0}%", zoom * 100.0)
                            };
                            ui.label(crate::ui_fmt!(
                                "原始 {}×{} 像素 · {}",
                                prev.width,
                                prev.height,
                                state
                            ));
                        });
                        let avail = ui.available_size().max(Vec2::new(120.0, 120.0));
                        let fit_scale = ((avail.x - 16.0) / prev.width.max(1) as f32)
                            .min((avail.y - 16.0) / prev.height.max(1) as f32)
                            .clamp(0.05, 4.0);
                        let scale = if fit { fit_scale } else { zoom };
                        let size = Vec2::new(
                            (prev.width as f32 * scale).max(1.0),
                            (prev.height as f32 * scale).max(1.0),
                        );
                        egui::ScrollArea::both()
                            .id_salt("image_viewer_scroll")
                            .show(ui, |ui| {
                                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                                ui.painter().image(
                                    prev.handle.id(),
                                    rect,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    Color32::WHITE,
                                );
                            });
                    } else {
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                                "图片缺失或无法加载（已显示缺图占位）",
                            )))
                            .strong(),
                        );
                        if let Some(base) = &base_dir {
                            if let Some(path) =
                                crate::media::resolve_local_src(&viewer.src, Some(base))
                            {
                                ui.label(crate::ui_fmt!("解析路径：{}", path.display()));
                            }
                        }
                        ui.label(crate::ui_fmt!("引用：{}", viewer.src));
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .button(crate::i18n::trc("重新定位…"))
                            .on_hover_text(crate::i18n::trc(crate::i18n::trc(
                                "选择新文件替换该引用；新文件复制进 images/，不移动外部原件",
                            )))
                            .clicked()
                        {
                            relocate = Some(viewer.src.clone());
                        }
                        if ui.button(crate::i18n::trc("关闭")).clicked() {
                            close_viewer = true;
                        }
                    });
                });
            if let Some(old) = relocate {
                self.relocate_image_dialog(&old, ctx);
            }
            if let Some(v) = self.image_viewer.as_mut() {
                v.zoom = zoom;
                v.fit = fit;
            }
            if !open || close_viewer {
                self.image_viewer = None;
            }
        }

        // T31：附件列表窗口
        if self.show_resources {
            let mut open = true;
            let base_dir = self.map_base_dir();
            let entries = crate::media::collect_resources(&self.map, base_dir.as_deref());
            let mut view_src: Option<(String, Option<NodeId>)> = None;
            let mut relocate_src: Option<String> = None;
            let mut goto_node: Option<NodeId> = None;
            let mut request_cleanup = false;
            let mut request_pack = false;
            let mut request_unpack = false;
            egui::Window::new(crate::i18n::trc("图片与附件"))
                .open(&mut open)
                .default_size([760.0, 520.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "共 {} 项图片引用（按地址去重）。相对路径基于地图目录解析；远程图片不联网加载。",
                            entries.len()
                        ))
                        .color(muted)
                        .small(),
                    );
                    if entries.is_empty() {
                        ui.label(crate::i18n::trc("当前地图没有图片引用。"));
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("resource_list")
                        .max_height(360.0)
                        .show(ui, |ui| {
                            for entry in &entries {
                                ui.group(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("[{}]", entry.kind.label()))
                                                .strong(),
                                        );
                                        ui.label(&entry.src);
                                        if let Some(size) = entry.size {
                                            ui.label(crate::ui_fmt!("· {size} 字节"));
                                        }
                                        ui.label(crate::ui_fmt!(
                                            "· {} 处引用 / {} 个节点",
                                            entry.references,
                                            entry.node_ids.len()
                                        ));
                                    });
                                    if let Some(path) = &entry.resolved {
                                        ui.label(
                                            egui::RichText::new(crate::ui_fmt!(
                                                "解析路径：{}",
                                                path.display()
                                            ))
                                            .small()
                                            .color(muted),
                                        );
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        if ui
                                            .add_enabled(
                                                entry.kind.previewable(),
                                                egui::Button::new(crate::i18n::trc("放大查看")),
                                            )
                                            .on_hover_text(crate::i18n::trc("打开图片查看窗口，等比缩放并可重新定位"))
                                            .clicked()
                                        {
                                            view_src = Some((
                                                entry.src.clone(),
                                                entry.node_ids.first().copied(),
                                            ));
                                        }
                                        if ui
                                            .add_enabled(
                                                entry.kind
                                                    != crate::media::ResourceKind::DataUri,
                                                egui::Button::new(crate::i18n::trc("重新定位…")),
                                            )
                                            .on_hover_text(
                                                crate::i18n::trc("把该引用改到另一个本地图片（复制进 images/，不改外部原件）"),
                                            )
                                            .clicked()
                                        {
                                            relocate_src = Some(entry.src.clone());
                                        }
                                        if let Some(nid) = entry.node_ids.first().copied() {
                                            if ui.button(crate::i18n::trc("定位节点")).clicked() {
                                                goto_node = Some(nid);
                                            }
                                        }
                                    });
                                });
                            }
                        });
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(crate::i18n::trc("清理未引用资源…"))
                            .on_hover_text(crate::i18n::trc("先预览 images/ 下未被引用的文件，确认后移入备份目录"))
                            .clicked()
                        {
                            request_cleanup = true;
                        }
                        if ui
                            .button(crate::i18n::trc("打包为 ZIP…"))
                            .on_hover_text(crate::i18n::trc("把当前地图与引用图片（相对路径）打包成 ZIP"))
                            .clicked()
                        {
                            request_pack = true;
                        }
                        if ui
                            .button(crate::i18n::trc("解包 ZIP…"))
                            .on_hover_text(crate::i18n::trc("解压到新目录并打开其中的 .mm 地图"))
                            .clicked()
                        {
                            request_unpack = true;
                        }
                    });
                });
            if let Some((src, node)) = view_src {
                self.open_image_viewer(&src, node);
            }
            if let Some(old) = relocate_src {
                self.relocate_image_dialog(&old, ctx);
            }
            if let Some(nid) = goto_node {
                if self.map.find(nid).is_some() {
                    self.select_only(nid);
                    self.center_node_pending = Some(nid);
                    self.ensure_visible_pending = Some(nid);
                }
            }
            if request_cleanup {
                self.preview_unused_resources(ctx);
            }
            if request_pack {
                self.pack_current_zip(ctx);
            }
            if request_unpack {
                self.unpack_zip_dialog(ctx);
            }
            if !open {
                self.show_resources = false;
            }
        }

        // T31：清理未引用资源的确认前预览窗口
        if let Some(preview) = self.pending_cleanup.clone() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let total: u64 = preview.files.iter().map(|f| f.size).sum();
            egui::Window::new(crate::i18n::trc("清理未引用资源预览"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(crate::ui_fmt!("地图目录：{}", preview.base_dir.display()));
                    ui.label(crate::ui_fmt!(
                        "以下 {} 个文件位于 images/ 且未被任何节点/备注引用（共 {} 字节）：",
                        preview.files.len(),
                        total
                    ));
                    egui::ScrollArea::vertical()
                        .id_salt("cleanup_files")
                        .max_height(200.0)
                        .show(ui, |ui| {
                            for f in &preview.files {
                                ui.label(crate::ui_fmt!("• {}（{} 字节）", f.name, f.size));
                            }
                        });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("确认后仅把这些文件移入应用备份目录（cleaned-images/），不会永久删除，也不会触碰地图目录之外的外部原件或仍被引用的图片。"),
                        )
                        .small()
                        .color(muted),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("移到备份并清理")).clicked() {
                            confirm = true;
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                self.confirm_cleanup_unused(ctx);
            } else if cancel || !open {
                self.pending_cleanup = None;
            }
        }
        // T62：命令面板置于最上层，避免被其它窗口遮挡。
        self.command_palette_window(ctx);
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
