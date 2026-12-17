//! T73 多语言：中英文界面资源、系统语言检测与缺翻译回退。
//!
//! 设计原则：
//! - 界面文本以中文原文为键（`tr(lang, "中文原文")`）；英文资源缺失时直接回退中文原文，
//!   保证任何未翻译的界面仍然可读，而不是显示内部键名或空白；
//! - 语言偏好只影响界面渲染，不进入文档模型，切换语言不会翻译或改写用户内容；
//! - 系统语言检测优先环境变量（`LC_ALL` / `LC_MESSAGES` / `LANG` / `LANGUAGE`），
//!   Windows 环境变量缺失时再读系统界面语言；中文系统 → 简体中文，其它语言 → 英文，
//!   无可用信息 → 默认简体中文。

use crate::i18n_data::{EN_RESOURCES, EN_TEMPLATES};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

/// 用户可选界面语言（持久化到偏好）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Language {
    /// 跟随系统语言
    #[default]
    System,
    /// 简体中文
    ZhCn,
    /// English
    En,
}

impl Language {
    /// 菜单展示顺序。
    pub const ALL: [Language; 3] = [Language::System, Language::ZhCn, Language::En];

    /// 偏好文件与配置解析用的稳定标签。
    pub fn tag(self) -> &'static str {
        match self {
            Language::System => "system",
            Language::ZhCn => "zh",
            Language::En => "en",
        }
    }

    /// 解析偏好值；未知值回退“跟随系统”。
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "zh" | "zh-cn" | "zh_cn" | "zh-hans" | "zh_cn.utf-8" | "chinese" => Language::ZhCn,
            "en" | "en-us" | "en_us" | "en-gb" | "english" => Language::En,
            _ => Language::System,
        }
    }

    /// 解析为实际渲染语言。
    pub fn resolve(self, system: UiLocale) -> UiLocale {
        match self {
            Language::System => system,
            Language::ZhCn => UiLocale::ZhCn,
            Language::En => UiLocale::En,
        }
    }
}

/// 实际渲染的界面语言（仅支持简体中文与英文）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum UiLocale {
    #[default]
    ZhCn,
    En,
}

impl UiLocale {
    /// 语言选项在菜单中的显示名。
    pub fn menu_label(self) -> &'static str {
        match self {
            UiLocale::ZhCn => "简体中文",
            UiLocale::En => "English",
        }
    }
}

/// 解析单个语言标签：`zh*` → 中文；`en*` 或其它非空语言 → 英文（国际回退）；
/// `C` / `POSIX` / 空值视为未设置。
pub fn locale_from_tag(raw: &str) -> Option<UiLocale> {
    let first = raw.trim().split(':').next().unwrap_or("").trim();
    if first.is_empty() {
        return None;
    }
    let lower = first.to_ascii_lowercase();
    if matches!(lower.as_str(), "c" | "posix" | "c.utf-8" | "c.utf8") {
        return None;
    }
    if lower.starts_with("zh") {
        Some(UiLocale::ZhCn)
    } else {
        Some(UiLocale::En)
    }
}

/// 按优先级（`LC_ALL`、`LC_MESSAGES`、`LANG`、`LANGUAGE`）解析环境语言值；
/// 都未提供有效值时尝试操作系统语言；仍无信息则默认简体中文。
pub fn resolve_locale(env_values: &[Option<&str>], os_tag: Option<&str>) -> UiLocale {
    for value in env_values.iter().flatten() {
        if let Some(locale) = locale_from_tag(value) {
            return locale;
        }
    }
    if let Some(tag) = os_tag {
        if let Some(locale) = locale_from_tag(tag) {
            return locale;
        }
    }
    UiLocale::default()
}

/// 读取系统界面语言（进程内缓存）。
pub fn system_locale() -> UiLocale {
    static CACHE: OnceLock<UiLocale> = OnceLock::new();
    *CACHE.get_or_init(|| {
        let env_values: Vec<Option<String>> = ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
            .iter()
            .map(|key| std::env::var(key).ok())
            .collect();
        let env_refs: Vec<Option<&str>> = env_values.iter().map(|v| v.as_deref()).collect();
        let os_tag = os_ui_language_tag();
        resolve_locale(&env_refs, os_tag.as_deref())
    })
}

/// Windows 系统界面语言标签（仅用于环境变量缺失时的回退）。
#[cfg(windows)]
fn os_ui_language_tag() -> Option<String> {
    // GetUserDefaultUILanguage 返回 LANGID：低 10 位为主语言 ID，0x04 表示中文。
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    if lang_id == 0 {
        return None;
    }
    if lang_id & 0x03ff == 0x04 {
        Some("zh-CN".to_string())
    } else {
        Some("en-US".to_string())
    }
}

/// 非 Windows 平台没有额外系统界面语言探测，返回 None 由环境变量/默认值决定。
#[cfg(not(windows))]
fn os_ui_language_tag() -> Option<String> {
    None
}

/// 静态英文资源查找表（首次使用时由 `EN_RESOURCES` 构建，O(1) 查询）。
static RESOURCE_MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();

fn resource_map() -> &'static HashMap<&'static str, &'static str> {
    RESOURCE_MAP.get_or_init(|| EN_RESOURCES.iter().copied().collect())
}

fn lookup_static(zh: &str) -> Option<&'static str> {
    resource_map().get(zh).copied()
}

thread_local! {
    /// 当前线程渲染界面所用语言（由 `FreemindApp::ui_lang` / `update` 写入）。
    static CURRENT_LOCALE: Cell<UiLocale> = const { Cell::new(UiLocale::ZhCn) };
}

/// 设置当前线程的界面渲染语言。
pub fn set_current(locale: UiLocale) {
    CURRENT_LOCALE.with(|cell| cell.set(locale));
}

/// 读取当前线程的界面渲染语言（默认简体中文）。
pub fn current_locale() -> UiLocale {
    CURRENT_LOCALE.with(|cell| cell.get())
}

/// 按指定语言取静态文本。英文缺翻译时回退中文原文，保证可读。
pub fn tr(lang: UiLocale, zh: &'static str) -> &'static str {
    if lang == UiLocale::ZhCn {
        return zh;
    }
    lookup_static(zh).unwrap_or(zh)
}

/// 按指定界面语言取文本并依次填充 `{}` 占位符（缺翻译回退中文原文；T61/T62 命令表接口）。
pub fn tr_fmt(lang: UiLocale, zh: &'static str, args: &[&str]) -> String {
    let mut out = tr(lang, zh).to_string();
    for arg in args {
        if let Some(pos) = out.find("{}") {
            out.replace_range(pos..pos + 2, arg);
        }
    }
    out
}

/// 按当前线程语言取静态文本（供界面静态字面量直接使用）。
pub fn trc(zh: &'static str) -> &'static str {
    tr(current_locale(), zh)
}

/// 预编译后的动态翻译模板，避免英文模式下每次调用 `translate` 都重复切分 469 条模板并堆分配。
struct CompiledTemplate {
    parts: Vec<&'static str>,
    english: &'static str,
}

/// 动态英文模板预编译表（首次使用时构建一次，运行时匹配零模板解析开销）。
static COMPILED_TEMPLATES: OnceLock<Vec<CompiledTemplate>> = OnceLock::new();

fn compiled_templates() -> &'static [CompiledTemplate] {
    COMPILED_TEMPLATES
        .get_or_init(|| {
            EN_TEMPLATES
                .iter()
                .map(|&(pattern, english)| CompiledTemplate {
                    parts: template_parts(pattern),
                    english,
                })
                .collect()
        })
        .as_slice()
}

/// 把模板按 `{...}` / `{}` 拆成字面量片段；占位符个数为片段数减一。
fn template_parts(pattern: &'static str) -> Vec<&'static str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < pattern.len() {
        let ch = pattern[i..].chars().next().unwrap_or(' ');
        if ch == '{' {
            if let Some(rel) = pattern[i + 1..].find('}') {
                parts.push(&pattern[start..i]);
                i = i + 1 + rel + 1;
                start = i;
                continue;
            }
        }
        i += ch.len_utf8();
    }
    parts.push(&pattern[start..]);
    parts
}

/// 用预编译的中文模板片段匹配最终文本，返回借用自 `text` 的按顺序捕获片段。
///
/// 先用首尾固定字面量做 O(1) 剪枝，绝大多数不匹配模板直接跳过，不产生堆分配。
fn match_compiled<'a>(parts: &[&str], text: &'a str) -> Option<Vec<&'a str>> {
    if parts.len() < 2 {
        return None;
    }
    let first = parts[0];
    if !text.starts_with(first) {
        return None;
    }
    let last = parts[parts.len() - 1];
    let rest_after_first = text.get(first.len()..)?;
    if !rest_after_first.ends_with(last) {
        return None;
    }
    let mut pos = first.len();
    let tail_end = text.len() - last.len();
    let mut captures = Vec::with_capacity(parts.len() - 1);
    for literal in &parts[1..parts.len() - 1] {
        if literal.is_empty() {
            captures.push("");
            continue;
        }
        let idx = text.get(pos..tail_end)?.find(literal)? + pos;
        captures.push(text.get(pos..idx)?);
        pos = idx + literal.len();
    }
    captures.push(text.get(pos..tail_end)?);
    Some(captures)
}

/// 用捕获值顺序填充英文模板中的 `{}`。
fn render_template(english: &str, captures: &[&str]) -> String {
    let mut out = String::with_capacity(english.len() + 16);
    let mut rest = english;
    let mut index = 0usize;
    while let Some(pos) = rest.find("{}") {
        out.push_str(&rest[..pos]);
        if let Some(capture) = captures.get(index) {
            out.push_str(capture);
        } else {
            out.push_str("{}");
        }
        index += 1;
        rest = &rest[pos + 2..];
    }
    out.push_str(rest);
    out
}

/// 翻译静态或动态文本（动态文本按预编译模板捕获后重排为英文）。
///
/// 英文资源缺失时回退中文原文，保证任何未翻译内容仍可读；中文模式始终原样返回。
pub fn translate(lang: UiLocale, zh: &str) -> String {
    if lang == UiLocale::ZhCn {
        return zh.to_string();
    }
    if let Some(english) = lookup_static(zh) {
        return english.to_string();
    }
    for tpl in compiled_templates() {
        if let Some(captures) = match_compiled(&tpl.parts, zh) {
            return render_template(tpl.english, &captures);
        }
    }
    zh.to_string()
}

/// 按当前线程语言翻译静态或动态文本。
pub fn tt(zh: &str) -> String {
    translate(current_locale(), zh)
}

/// 供 `ui_fmt!` 宏在格式化完成后按当前线程语言翻译动态界面文本。
pub(crate) fn fmt_ui(text: String) -> String {
    translate(current_locale(), &text)
}

/// 格式化并按当前界面语言翻译动态提示（等价于 `format!` + 模板英文资源）。
#[macro_export]
macro_rules! ui_fmt {
    ($($arg:tt)*) => {
        $crate::i18n::fmt_ui(format!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T73：语言偏好解析与系统语言检测/回退规则。
    #[test]
    fn t73_系统语言检测与回退() {
        assert_eq!(locale_from_tag("zh_CN.UTF-8"), Some(UiLocale::ZhCn));
        assert_eq!(locale_from_tag("zh-TW"), Some(UiLocale::ZhCn));
        assert_eq!(locale_from_tag("en_US.UTF-8"), Some(UiLocale::En));
        assert_eq!(
            locale_from_tag("fr_FR"),
            Some(UiLocale::En),
            "未支持语言回退英文"
        );
        assert_eq!(locale_from_tag("C"), None);
        assert_eq!(locale_from_tag("POSIX"), None);
        assert_eq!(locale_from_tag(""), None);
        // 环境变量按优先级生效，第一个有效值覆盖后续
        assert_eq!(
            resolve_locale(&[Some("zh_CN.UTF-8"), Some("en_US.UTF-8")], Some("en-US")),
            UiLocale::ZhCn
        );
        assert_eq!(
            resolve_locale(&[Some("C"), Some("en_GB.UTF-8")], None),
            UiLocale::En
        );
        // 环境变量无有效值时读取系统语言；仍无则默认简体中文
        assert_eq!(
            resolve_locale(&[None, None, None, None], Some("zh-CN")),
            UiLocale::ZhCn
        );
        assert_eq!(
            resolve_locale(&[None, None, None, None], Some("en-US")),
            UiLocale::En
        );
        assert_eq!(resolve_locale(&[], None), UiLocale::ZhCn);
        // 偏好解析与解析后的渲染语言
        assert_eq!(Language::parse("zh"), Language::ZhCn);
        assert_eq!(Language::parse(" EN "), Language::En);
        assert_eq!(Language::parse("unknown"), Language::System);
        assert_eq!(Language::System.resolve(UiLocale::En), UiLocale::En);
        assert_eq!(Language::ZhCn.resolve(UiLocale::En), UiLocale::ZhCn);
        assert_eq!(Language::En.resolve(UiLocale::ZhCn), UiLocale::En);
    }

    /// T73：中英文资源、缺翻译可读回退；资源表无重复源文本、英文非空。
    #[test]
    fn t73_界面资源与缺翻译回退() {
        assert_eq!(tr(UiLocale::ZhCn, "文件"), "文件");
        assert_eq!(tr(UiLocale::En, "文件"), "File");
        // 缺英文翻译时返回中文原文而不是空串/键名
        assert_eq!(tr(UiLocale::En, "尚未翻译的界面文本"), "尚未翻译的界面文本");
        let mut seen = std::collections::HashSet::new();
        for (zh, en) in EN_RESOURCES {
            assert!(seen.insert(*zh), "资源表源文本重复：{zh}");
            assert!(!zh.is_empty() && !en.is_empty(), "资源表存在空文本");
            assert_eq!(tr(UiLocale::En, zh), *en);
            assert_eq!(tr(UiLocale::ZhCn, zh), *zh);
        }
        // 动态模板同样无重复、英文非空、不与静态键冲突，且英文占位符数不超过中文模板捕获数。
        let mut patterns = std::collections::HashSet::new();
        for (zh, en) in EN_TEMPLATES {
            assert!(patterns.insert(*zh), "模板源文本重复：{zh}");
            assert!(!zh.is_empty() && !en.is_empty(), "模板存在空文本");
            assert!(
                !seen.contains(*zh),
                "同一中文文本不应同时出现在静态与模板资源：{zh}"
            );
            let zh_slots = template_parts(zh).len().saturating_sub(1);
            let en_slots = en.matches("{}").count();
            assert!(zh_slots >= 1, "动态模板必须至少含 1 个占位符：{zh}");
            assert!(
                en_slots <= zh_slots,
                "英文模板占位符数({en_slots})超过中文捕获数({zh_slots})：{zh} => {en}"
            );
        }
    }

    /// T73：动态提示模板按占位符捕获重排；缺资源仍回退中文；中文模式不翻译。
    #[test]
    fn t73_动态模板翻译与回退() {
        assert_eq!(
            translate(UiLocale::ZhCn, "已替换 3 处（2 个节点）"),
            "已替换 3 处（2 个节点）"
        );
        assert_eq!(
            translate(UiLocale::En, "已替换 3 处（2 个节点）"),
            "Replaced 3 occurrences (2 nodes)"
        );
        assert_eq!(translate(UiLocale::En, "缩放 125%"), "Zoom 125%");
        assert_eq!(
            translate(UiLocale::En, "已为 4 个节点设置备注"),
            "Set notes for 4 nodes"
        );
        // 参数值本身含中文/数字时按通配捕获，不修改捕获内容
        assert_eq!(
            translate(UiLocale::En, "来源：未知（旧备份，无来源信息）"),
            "Source: unknown (old backup, no source info)"
        );
        assert_eq!(
            translate(UiLocale::En, "未登记的动态提示 12"),
            "未登记的动态提示 12"
        );
        // 线程本地语言：trc / tt 跟随 set_current
        set_current(UiLocale::En);
        assert_eq!(trc("文件"), "File");
        assert_eq!(tt("已打开 demo.mm"), "Opened demo.mm");
        set_current(UiLocale::ZhCn);
        assert_eq!(trc("文件"), "文件");
        assert_eq!(tt("已打开 demo.mm"), "已打开 demo.mm");
        // T73 扩展：T33/T34/T37/T38–T42 与全界面新资源的静态/动态翻译
        assert_eq!(tr(UiLocale::En, "管理链接…"), "Manage Links…");
        assert_eq!(tr(UiLocale::En, "格式刷"), "Format Painter");
        assert_eq!(tr(UiLocale::En, "界面深浅"), "UI Theme");
        assert_eq!(tr(UiLocale::En, "商务"), "Business");
        assert_eq!(
            tr(UiLocale::En, "自定义图标（缺失）"),
            "Custom icon (missing)"
        );
        assert_eq!(tr(UiLocale::En, "导入自定义图标…"), "Import Custom Icons…");
        assert_eq!(
            translate(UiLocale::En, "已打开 foo.mm 但未找到节点 ID「ID_x」"),
            "Opened foo.mm but node ID “ID_x” was not found"
        );
        assert_eq!(
            translate(UiLocale::En, "已将样式套用到 3 个节点（可撤销）"),
            "Applied style to 3 nodes (undoable)"
        );
        assert_eq!(
            translate(
                UiLocale::En,
                "已复制跨图相对链接 demo.mm#ID（已为目标节点分配 ID）"
            ),
            "Copied cross-map relative link demo.mm#ID (assigned an ID to the target node)"
        );
        // T61/T62：命令与偏好配置诊断模板
        assert_eq!(
            tr(UiLocale::En, "快捷键不能为空"),
            "Shortcut cannot be empty"
        );
        assert_eq!(
            translate(
                UiLocale::En,
                "主题配置无效：bogus（应为 light/dark，已回退浅色）"
            ),
            "Invalid theme config: bogus (expected light/dark; fell back to light)"
        );
        // T26：分屏/窗格资源与状态模板
        assert_eq!(tr(UiLocale::En, "当前焦点"), "Focus");
        assert_eq!(tr(UiLocale::En, "焦点切到左窗格"), "Focus Left Pane");
        assert_eq!(
            translate(UiLocale::En, "焦点已切换到Left窗格：demo.mm"),
            "Focus moved to the Left pane: demo.mm"
        );
        // 中文模式不翻译新增静态/动态文本
        assert_eq!(
            translate(UiLocale::ZhCn, "已打开 foo.mm 但未找到节点 ID「ID_x」"),
            "已打开 foo.mm 但未找到节点 ID「ID_x」"
        );
    }

    /// E-01：多选批量编辑静态资源与动态模板英文翻译生效，不重复/不空（资源表全量由 t73_界面资源校验）。
    #[test]
    fn t73_e01多选批量编辑英文资源与动态模板() {
        assert_eq!(
            tr(
                UiLocale::En,
                "主选图标列表；排序/移除会同步到其它选中节点中的同名图标"
            ),
            "Icon list of the primary node; reordering/removing also affects matching icons on the other selected nodes"
        );
        assert_eq!(
            tr(UiLocale::En, "所选节点没有可移动的图标"),
            "No movable icon on the selected nodes"
        );
        assert_eq!(
            tr(UiLocale::En, "选中的节点均无图标"),
            "No icons on the selected nodes"
        );
        let samples = [
            ("已将 2 个节点移到左侧分支", "Moved 2 nodes to the left branch"),
            ("已将 2 个节点移到右侧分支", "Moved 2 nodes to the right branch"),
            ("已为 2 个节点移除图标", "Removed icon from 2 nodes"),
            ("已为 2 个节点添加图标", "Added icon to 2 nodes"),
            ("已从 2 个节点移除图标", "Removed the icon from 2 nodes"),
            ("已清除 2 个节点图标", "Cleared icons on 2 nodes"),
            ("已调整 2 个节点的图标顺序", "Reordered icons on 2 nodes"),
            (
                "已导入自定义图标：badge.png（ok）并添加到 2 个选中节点（可撤销）",
                "Imported custom icon: badge.png (ok) and added it to 2 selected nodes (undoable)",
            ),
            (
                "已导入自定义图标：badge.png（ok；选中节点均已有此图标）",
                "Imported custom icon: badge.png (ok; all selected nodes already have this icon)",
            ),
            ("已更新 2 个节点文字色", "Updated text color of 2 nodes"),
            ("已更新 2 个节点云框", "Updated cloud of 2 nodes"),
            ("已更新 2 个节点的字体", "Updated font of 2 nodes"),
            ("已清除 2 个节点的字体", "Cleared font of 2 nodes"),
            ("已更新 2 个节点的连线样式", "Updated edge style of 2 nodes"),
            ("已清除 2 个节点的连线样式", "Cleared edge style of 2 nodes"),
            ("已更新 2 个节点外观", "Updated appearance of 2 nodes"),
            ("已重置 2 个节点外观", "Reset appearance of 2 nodes"),
            (
                "已选 2 个节点：外观/图标修改将批量应用到全部选中节点（面板回显主选节点）",
                "2 nodes selected: appearance/icon changes apply to all selected nodes (panel shows the primary node)",
            ),
            ("清除全部图标（2 个选中）", "Clear All Icons (2 selected)"),
            (
                "主选 2 个图标；2 个选中节点含图标",
                "Primary node has 2 icons; 2 selected nodes have icons",
            ),
            ("一键重置外观（2 个选中）", "Reset Appearance (2 selected)"),
            (
                "已选 2 个节点：点击图标将批量应用到全部选中节点（主选节点图标高亮）",
                "2 nodes selected: clicking an icon applies it to all selected nodes (palette highlights the primary node's icons)",
            ),
            (
                "导入 PNG/JPG/GIF/WebP/BMP 位图图标到地图 icons/（未保存时暂存），并添加到当前选中的 2 个节点",
                "Import a PNG/JPG/GIF/WebP/BMP bitmap icon into the map's icons/ (staged until saved) and add it to the 2 selected nodes",
            ),
            ("批量应用到 2 个选中节点", "Apply to 2 selected nodes"),
            ("清除节点图标（2 个选中）", "Clear Node Icons (2 selected)"),
            ("移除云框（2 个选中）", "Remove Cloud (2 selected)"),
            ("添加云框（2 个选中）", "Add Cloud (2 selected)"),
        ];
        for (zh, en) in samples {
            assert_eq!(
                translate(UiLocale::En, zh),
                en,
                "E-01 动态模板翻译不匹配：{zh}"
            );
            assert_eq!(translate(UiLocale::ZhCn, zh), zh, "中文模式不应翻译");
        }
        // 面板导入图标长悬停文本（带换行）也按完整模板翻译
        let hover_zh = "导入 PNG/JPG/GIF/WebP/BMP 位图到地图 icons/（未保存时暂存），并添加到当前选中的 2 个节点；\n拒绝 SVG/脚本与超大/损坏文件；不移动或删除用户原件";
        assert_eq!(
            translate(UiLocale::En, hover_zh),
            "Import a PNG/JPG/GIF/WebP/BMP bitmap icon into the map's icons/ (staged until saved) and add it to the 2 selected nodes;\nSVG/scripts and oversized/corrupt files are rejected; user files are not moved or deleted"
        );
    }

    /// N-02：FreeMind 克隆持久化保护提示与保存风险的英文资源。
    #[test]
    fn n02_克隆持久化提示英文资源() {
        assert_eq!(
            tr(
                UiLocale::En,
                "源节点位于或包含不支持的 FreeMind 克隆组（children-only/嵌套），无法创建新克隆"
            ),
            "The source node is inside or contains an unsupported FreeMind clone group (children-only/nested); cannot create a new clone"
        );
        assert_eq!(
            tr(
                UiLocale::En,
                "该节点属于不支持的 FreeMind 克隆组（children-only/嵌套），无法在 freemind-rs 中解除；请保留原样或在 FreeMind 中处理"
            ),
            "This node belongs to an unsupported FreeMind clone group (children-only/nested) and cannot be detached in freemind-rs; keep it as-is or use FreeMind"
        );
        assert_eq!(
            translate(
                UiLocale::En,
                "文件包含 1 个无法完整支持的 FreeMind 克隆组（children-only 仅同步子节点）：已原样保留克隆 hook，本应用不会维持其同步；修改后保存将再次提示风险"
            ),
            "This file contains 1 FreeMind clone groups that cannot be fully supported (children-only, nested, or invalid): their clone hooks are preserved as-is and this app does not keep them in sync; saving after edits warns again"
        );
        assert_eq!(
            translate(
                UiLocale::En,
                "文件含 1 个无法完整支持的 FreeMind 克隆 hook（children-only/嵌套/无效）：原样保留但不会同步；编辑后保存可能影响 FreeMind 克隆关系"
            ),
            "1 FreeMind clone hooks cannot be fully supported (children-only, nested, or invalid): preserved as-is but not synchronized; saving after edits may affect FreeMind clone relationships"
        );
    }
}
