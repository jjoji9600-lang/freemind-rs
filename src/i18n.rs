//! T73 多语言：中英文界面资源、系统语言检测与缺翻译回退。
//!
//! 设计原则：
//! - 界面文本以中文原文为键（`tr(lang, "中文原文")`）；英文资源缺失时直接回退中文原文，
//!   保证任何未翻译的界面仍然可读，而不是显示内部键名或空白；
//! - 语言偏好只影响界面渲染，不进入文档模型，切换语言不会翻译或改写用户内容；
//! - 系统语言检测优先环境变量（`LC_ALL` / `LC_MESSAGES` / `LANG` / `LANGUAGE`），
//!   Windows 环境变量缺失时再读系统界面语言；中文系统 → 简体中文，其它语言 → 英文，
//!   无可用信息 → 默认简体中文。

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

/// 英文本地化资源：(中文原文, English)。未列出的文本回退中文原文。
const EN_RESOURCES: &[(&str, &str)] = &[
    // 顶栏、工具栏与标签页
    ("文件", "File"),
    ("编辑", "Edit"),
    ("视图", "View"),
    ("帮助", "Help"),
    ("快捷键与操作", "Keyboard Shortcuts"),
    ("关于", "About"),
    ("＋ 子节点", "+ Child"),
    ("＋ 兄弟", "+ Sibling"),
    ("删除", "Delete"),
    ("撤销", "Undo"),
    ("重做", "Redo"),
    ("适应窗口", "Fit to Window"),
    ("🔍 搜索", "🔍 Search"),
    ("Ctrl+F 查找；Ctrl+H 查找替换", "Ctrl+F find; Ctrl+H find & replace"),
    ("筛选", "Filter"),
    (
        "条件过滤：图标 / 颜色 / 时间 / 属性（AND/OR）",
        "Conditional filter: icon / color / time / attributes (AND/OR)",
    ),
    ("大纲", "Outline"),
    ("显示/隐藏左侧大纲树", "Show/hide left outline tree"),
    ("大纲编辑", "Outline Edit"),
    (
        "独占大纲编辑（T48）：行内改名、Enter 新增、Tab/Shift+Tab 降/升级、多行粘贴与拖动排序",
        "Exclusive outline editing: inline rename, Enter adds, Tab/Shift+Tab demote/promote, multi-line paste, drag to reorder",
    ),
    ("专注", "Focus"),
    (
        "以主选节点为临时根专注查看；不改原树，Esc 退出还原视图",
        "Focus on the primary selection as a temporary root without changing the tree; Esc restores the view",
    ),
    ("样式", "Style"),
    (
        "显示/隐藏右侧节点属性与样式面板",
        "Show/hide right node attributes & style panel",
    ),
    ("图标", "Icons"),
    ("请先选择一个节点", "Select a node first"),
    ("清除全部图标", "Clear All Icons"),
    ("只读", "Read-only"),
    (
        "只读模式：禁止修改、撤销重做与保存；在「视图」菜单关闭",
        "Read-only: editing, undo/redo and saving disabled; turn off in View menu",
    ),
    ("全屏", "Fullscreen"),
    ("未命名", "Untitled"),
    ("取消固定标签页", "Unpin Tab"),
    ("固定标签页", "Pin Tab"),
    ("关闭标签页 (Ctrl+W)", "Close Tab (Ctrl+W)"),
    (
        "已固定：不会随 Ctrl+W 关闭，排在最前",
        "Pinned: not closed by Ctrl+W and kept first",
    ),
    ("新建标签页 (Ctrl+N)", "New Tab (Ctrl+N)"),
    (
        "恢复关闭的标签页 (Ctrl+Shift+T)",
        "Reopen Closed Tab (Ctrl+Shift+T)",
    ),
    (
        "关闭当前标签页；有未保存修改时先确认，固定标签页需先取消固定",
        "Close the current tab; unsaved changes are confirmed first, pinned tabs must be unpinned first",
    ),
    // 文件菜单
    ("新建 (Ctrl+N)", "New (Ctrl+N)"),
    ("打开… (Ctrl+O)", "Open… (Ctrl+O)"),
    (
        "重新打开最近关闭的标签页",
        "Reopen the most recently closed tab",
    ),
    ("取消固定当前标签页", "Unpin Current Tab"),
    ("固定当前标签页", "Pin Current Tab"),
    (
        "固定标签页排在最前，且不会被 Ctrl+W 直接关闭",
        "Pinned tabs stay first and are not closed directly by Ctrl+W",
    ),
    ("最近打开", "Recent Files"),
    ("（暂无记录）", "(No recent files)"),
    ("清空最近记录", "Clear Recent Files"),
    ("收藏夹", "Favorites"),
    (
        "（暂无收藏；可在下方收藏当前文件）",
        "(No favorites yet; add the current file below)",
    ),
    ("清空收藏", "Clear Favorites"),
    ("取消收藏当前文件", "Remove Current File from Favorites"),
    ("收藏当前文件", "Favorite Current File"),
    ("恢复草稿…", "Recover Drafts…"),
    ("没有发现可恢复的草稿", "No recoverable drafts found"),
    ("历史版本…", "Version History…"),
    ("保存 (Ctrl+S)", "Save (Ctrl+S)"),
    ("另存为… (Ctrl+Shift+S)", "Save As… (Ctrl+Shift+S)"),
    ("导入", "Import"),
    ("Markdown 大纲 (.md)…", "Markdown Outline (.md)…"),
    ("OPML 2.0 大纲 (.opml)…", "OPML 2.0 Outline (.opml)…"),
    ("JSON 数据 (.json)…", "JSON Data (.json)…"),
    ("CSV 表格数据 (.csv)…", "CSV Table (.csv)…"),
    ("TXT 缩进大纲 (.txt)…", "Indented TXT Outline (.txt)…"),
    ("结构化 HTML (.html)…", "Structured HTML (.html)…"),
    (
        "目录树（预览后导入）…",
        "Directory Tree (preview before import)…",
    ),
    ("XMind 文件 (.xmind)…", "XMind File (.xmind)…"),
    ("导出", "Export"),
    ("PNG 图片…", "PNG Image…"),
    ("JPEG 图片…", "JPEG Image…"),
    ("SVG 矢量图…", "SVG Vector Graphic…"),
    ("OPML 大纲…", "OPML Outline…"),
    ("Markdown 文档…", "Markdown Document…"),
    ("离线 HTML 网页…", "Offline HTML Page…"),
    ("分支另存为 .mm…", "Save Branch as .mm…"),
    (
        "把当前选中分支保存为独立 .mm 文件；不改当前文档",
        "Save the selected branch as a separate .mm file without changing the current document",
    ),
    ("插入导图（.mm）…", "Insert Map (.mm)…"),
    (
        "把另一个 .mm 文件作为子树插入当前选中节点下；可一步撤销",
        "Insert another .mm file as a subtree under the selection; undoable in one step",
    ),
    ("图片与附件…", "Images & Attachments…"),
    (
        "列出节点与备注引用的图片资源；可放大、重新定位、清理未引用文件、打包或解包 ZIP",
        "List image resources referenced by nodes/notes; preview, relocate, clean unused files, pack or unpack ZIP",
    ),
    ("打包为 ZIP…", "Pack as ZIP…"),
    (
        "把当前地图与引用的图片资源（相对路径）打包为一个 ZIP",
        "Pack the current map and referenced image resources (relative paths) into one ZIP",
    ),
    ("解包 ZIP…", "Unpack ZIP…"),
    (
        "把 ZIP 解压到新目录并打开其中的 .mm 地图",
        "Extract a ZIP to a new directory and open the .mm map inside",
    ),
    ("退出", "Quit"),
    // 编辑菜单
    ("查找与替换 (Ctrl+H)", "Find & Replace (Ctrl+H)"),
    ("撤销 (Ctrl+Z)", "Undo (Ctrl+Z)"),
    ("重做 (Ctrl+Y)", "Redo (Ctrl+Y)"),
    ("复制节点纯文字 (Ctrl+Shift+C)", "Copy Node as Plain Text (Ctrl+Shift+C)"),
    ("快速复制分支 (Ctrl+D)", "Duplicate Branch (Ctrl+D)"),
    ("选择", "Select"),
    ("全选 (Ctrl+A)", "Select All (Ctrl+A)"),
    ("选同级（全部兄弟）", "Siblings"),
    ("直接孩子（仅下一层）", "Direct Children (one level)"),
    ("整分支（含自身及全部后代）", "Whole Branch (self and descendants)"),
    ("添加子节点 (Tab / Insert)", "Add Child (Tab / Insert)"),
    ("添加兄弟节点 (Enter)", "Add Sibling (Enter)"),
    (
        "在上方插入兄弟节点 (Shift+Enter)",
        "Insert Sibling Above (Shift+Enter)",
    ),
    ("升一级 (Alt+←)", "Promote (Alt+←)"),
    ("降一级 (Alt+→)", "Demote (Alt+→)"),
    ("重命名 (F2)", "Rename (F2)"),
    ("编辑富文本…", "Edit Rich Text…"),
    ("插入图片…", "Insert Image…"),
    (
        "把本地图片插入当前选中节点的富文本（未保存时暂存，保存生成 images/ 相对路径）",
        "Insert a local image into the selected node's rich text (staged until saved; stored as a relative images/ path on save)",
    ),
    ("插入图片", "Insert Image"),
    ("插入当前时间 (UTC) (F5)", "Insert Current Time (UTC) (F5)"),
    ("上移同级顺序 (Alt+↑)", "Move Up Among Siblings (Alt+↑)"),
    ("下移同级顺序 (Alt+↓)", "Move Down Among Siblings (Alt+↓)"),
    ("排序同级节点", "Sort Siblings"),
    ("排序子节点", "Sort Children"),
    ("合并相邻同级节点", "Merge Adjacent Siblings"),
    (
        "单选时与下一个同级合并；多选时合并连续的同级节点；备注冲突先预览",
        "Single selection merges with next sibling; multi-selection merges consecutive siblings; note conflicts are previewed first",
    ),
    (
        "删除节点但保留孩子 (Shift+Delete)",
        "Delete Node but Keep Children (Shift+Delete)",
    ),
    (
        "把直接孩子按原顺序提升到该节点位置；仅作用于主选节点，根节点不可用",
        "Promote direct children in order to the node's position; applies only to the primary selection, not the root",
    ),
    ("恢复默认背景", "Restore Default Background"),
    ("查找节点 (Ctrl+F)", "Find Nodes (Ctrl+F)"),
    ("折叠/展开 (空格)", "Fold/Unfold (Space)"),
    ("编辑备注与链接 (Ctrl+E)", "Edit Note & Link (Ctrl+E)"),
    ("打开节点链接 (Ctrl+Enter)", "Open Node Link (Ctrl+Enter)"),
    ("删除节点 (Delete)", "Delete Node (Delete)"),
    // 视图菜单
    ("适应窗口 (Ctrl+Shift+F)", "Fit to Window (Ctrl+Shift+F)"),
    ("放大 (Ctrl+=)", "Zoom In (Ctrl+=)"),
    ("缩小 (Ctrl+-)", "Zoom Out (Ctrl+-)"),
    ("实际大小 (Ctrl+0)", "Actual Size (Ctrl+0)"),
    ("布局模式", "Layout Mode"),
    ("双向思维导图（左右）", "Mind Map (both sides)"),
    ("逻辑结构图（全向右）", "Logic Chart (all right)"),
    ("主题外观", "Theme"),
    ("浅色纸张", "Light Paper"),
    ("深色护眼", "Dark Comfort"),
    ("长文本自动折行", "Wrap Long Text"),
    ("左侧大纲面板", "Left Outline Panel"),
    ("右侧样式属性面板", "Right Style & Attributes Panel"),
    ("右下角缩略图 (Minimap)", "Minimap (bottom-right)"),
    ("折叠全部", "Fold All"),
    ("展开全部", "Expand All"),
    ("左右均衡分配", "Balance Both Sides"),
    ("层级折叠 (T46)", "Fold Levels"),
    ("展开至 1 层", "Expand to Level 1"),
    ("展开至 2 层", "Expand to Level 2"),
    ("展开至 3 层", "Expand to Level 3"),
    ("展开至 4 层", "Expand to Level 4"),
    ("递归展开当前分支", "Expand Current Branch Recursively"),
    ("折叠其他分支", "Fold Other Branches"),
    ("仅显示当前路径", "Show Current Path Only"),
    ("恢复原状态", "Restore Previous State"),
    ("专注与只读 (T47)", "Focus & Read-only"),
    ("专注当前节点（临时根）", "Focus Current Node (temporary root)"),
    ("上级（临时根上移）", "Parent (move temporary root up)"),
    ("全图 / 退出专注 (Esc)", "Whole Map / Exit Focus (Esc)"),
    ("回到根节点 (Home)", "Go to Root (Home)"),
    ("全屏 (F11)", "Fullscreen (F11)"),
    ("只读模式（禁止修改/撤销/保存）", "Read-only (no editing/undo/saving)"),
    ("独占大纲编辑 (T48)", "Exclusive Outline Editing"),
    (
        "行内改名、Enter 新增、Tab/Shift+Tab 降/升级、多行粘贴、拖动排序与批量备注",
        "Inline rename, Enter adds, Tab/Shift+Tab demote/promote, multi-line paste, drag reorder and batch notes",
    ),
    ("界面语言", "Interface Language"),
    ("简体中文", "Simplified Chinese"),
    ("English", "English"),
    // 搜索条
    ("查找：", "Find:"),
    ("搜索标题或备注…", "Search titles or notes…"),
    ("标题+备注", "Title+Note"),
    ("仅标题", "Title only"),
    ("仅备注", "Note only"),
    ("整图", "Whole map"),
    ("当前分支", "Current branch"),
    ("表达式错误", "Invalid pattern"),
    ("无匹配", "No matches"),
    ("隐藏结果", "Hide Results"),
    ("区分大小写", "Case sensitive"),
    ("正则", "Regex"),
    ("拼音", "Pinyin"),
    ("简繁", "Simp/Trad"),
    ("自然排序", "Natural sort"),
    (
        "字面量与正则均按大小写精确匹配",
        "Match case exactly in literal and regex modes",
    ),
    (
        "全拼与首字母均可匹配：如 xmgl 可找到“项目管理”；仅字面量模式生效",
        "Both full pinyin and initials match: e.g. xmgl finds “项目管理”; literal mode only",
    ),
    (
        "简繁匹配：查询与文本统一按简体比较，不修改原文",
        "Simplified/Traditional: compare both sides in Simplified Chinese without changing the original text",
    ),
    (
        "结果按标题自然排序（拼音序，数字段按数值）",
        "Sort results naturally by title (pinyin order, numbers by value)",
    ),
    ("替换：", "Replace:"),
    ("替换为…", "Replace with…"),
    ("替换当前", "Replace Current"),
    ("确认替换当前", "Confirm Replace Current"),
    ("全部替换", "Replace All"),
    ("确认全部替换", "Confirm Replace All"),
    (
        "只替换当前命中节点中的第一处",
        "Replace only the first occurrence in the current matching node",
    ),
    (
        "替换当前范围内的全部出现，一步撤销",
        "Replace all occurrences in the current scope, undoable in one step",
    ),
    (
        "显示/隐藏匹配结果列表；点击条目可跳转",
        "Show/hide the result list; click an item to jump",
    ),
    ("关闭 (Esc)", "Close (Esc)"),
    ("上一个 (Shift+Enter)", "Previous (Shift+Enter)"),
    ("下一个 (Enter)", "Next (Enter)"),
    ("（无标题）", "(Untitled)"),
    // T38/T39/T42：链接导航、箭头编辑与克隆节点菜单（窗口/提示保持中文可读回退）
    ("链接与导航", "Links & Navigation"),
    ("链接管理…", "Manage Links…"),
    ("复制节点链接（图内 #ID）", "Copy Node Link (in-map #ID)"),
    (
        "复制跨图相对链接（文件名.mm#ID）",
        "Copy Cross-map Relative Link (file.mm#ID)",
    ),
    ("链接后退 (Ctrl+Shift+←)", "Link Back (Ctrl+Shift+←)"),
    ("链接前进 (Ctrl+Shift+→)", "Link Forward (Ctrl+Shift+→)"),
    ("编辑箭头链接…", "Edit Arrow Link…"),
    (
        "编辑首条箭头的方向、颜色、形状与倾斜控制点",
        "Edit direction, color, shape and inclination control points of the first arrow",
    ),
    (
        "创建克隆节点（双向同步） (Ctrl+Shift+D)",
        "Create Clone Node (two-way sync) (Ctrl+Shift+D)",
    ),
    (
        "与普通复制分开：克隆与源节点双向同步子树；关系仅当前会话有效",
        "Separate from normal copy: the clone and source sync subtrees both ways; the link lasts only for this session",
    ),
    (
        "解除克隆（转为独立节点）",
        "Detach Clone (make independent)",
    ),
];

/// 按当前界面语言取文本。英文缺翻译时回退中文原文，保证可读。
pub fn tr(lang: UiLocale, zh: &'static str) -> &'static str {
    if lang == UiLocale::ZhCn {
        return zh;
    }
    EN_RESOURCES
        .iter()
        .find_map(|(source, english)| (*source == zh).then_some(*english))
        .unwrap_or(zh)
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
    }
}
