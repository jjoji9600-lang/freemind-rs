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
    ("新建", "New"),
    ("打开…", "Open…"),
    ("保存", "Save"),
    ("另存为…", "Save As…"),
    ("关闭当前标签页", "Close Current Tab"),
    ("关闭标签页", "Close Tab"),
    ("恢复关闭的标签页", "Reopen Closed Tab"),
    ("下一个标签页", "Next Tab"),
    ("上一个标签页", "Previous Tab"),
    ("导出为 SVG 矢量图…", "Export as SVG…"),
    ("导出为 PNG 图片…", "Export as PNG…"),
    ("导出为 JPEG 图片…", "Export as JPEG…"),
    ("导出为 OPML 大纲…", "Export as OPML…"),
    ("导出为 Markdown 文档…", "Export as Markdown…"),
    ("导出为离线 HTML 网页…", "Export as Offline HTML…"),
    ("剪切", "Cut"),
    ("复制子树", "Copy Subtree"),
    ("复制节点纯文字", "Copy Node Text"),
    ("粘贴为子节点", "Paste as Child"),
    ("快速复制分支", "Quick Duplicate Branch"),
    ("全选", "Select All"),
    ("全选节点", "Select All Nodes"),
    ("选择同级（全部兄弟）", "Select Siblings"),
    ("选择直接孩子（仅下一层）", "Select Direct Children"),
    ("选择整分支（含自身及后代）", "Select Branch"),
    ("查找节点", "Find Nodes"),
    ("查找与替换", "Find & Replace"),
    ("编辑备注与链接", "Edit Note & Link"),
    ("打开节点链接", "Open Node Link"),
    ("重命名节点", "Rename Node"),
    ("重命名", "Rename"),
    ("添加子节点", "Add Child"),
    ("添加兄弟节点", "Add Sibling"),
    ("在上方插入兄弟节点", "Insert Sibling Above"),
    ("插入父节点 / 共同父节点", "Insert Parent / Common Parent"),
    ("删除节点", "Delete Node"),
    ("删除节点但保留孩子", "Delete Node, Keep Children"),
    ("插入当前时间 (UTC)", "Insert Current Time (UTC)"),
    ("插入当前时间（UTC）", "Insert Current Time (UTC)"),
    ("折叠 / 展开", "Fold / Unfold"),
    ("折叠/展开", "Fold / Unfold"),
    ("取消连线 / 关闭搜索 / 清除选择", "Cancel Linking / Close Search / Clear Selection"),
    ("上移同级顺序", "Move Sibling Up"),
    ("下移同级顺序", "Move Sibling Down"),
    ("升一级", "Promote"),
    ("降一级", "Demote"),
    ("放大", "Zoom In"),
    ("缩小", "Zoom Out"),
    ("实际大小", "Actual Size"),
    ("实际大小（100%）", "Actual Size (100%)"),
    ("切换全屏", "Toggle Fullscreen"),
    ("显示 / 隐藏左侧大纲面板", "Show / Hide Outline Panel"),
    ("显示 / 隐藏右侧样式属性面板", "Show / Hide Style Inspector"),
    ("显示 / 隐藏右下角缩略图", "Show / Hide Minimap"),
    ("切换长文本自动折行", "Toggle Text Wrapping"),
    ("浅色主题", "Light Theme"),
    ("深色主题", "Dark Theme"),
    ("双向思维导图布局", "Mind Map Layout"),
    ("向右逻辑结构图布局", "Right Logic Layout"),
    ("向上导航", "Navigate Up"),
    ("向下导航", "Navigate Down"),
    ("向左导航", "Navigate Left"),
    ("向右导航", "Navigate Right"),
    ("回到根节点", "Go to Root"),
    ("首选项…", "Preferences…"),
    ("命令面板…", "Command Palette…"),
    ("文件与标签页", "File & Tabs"),
    ("编辑与节点", "Edit & Nodes"),
    ("导航", "Navigate"),
    ("设置与帮助", "Settings & Help"),
    ("全局", "Global"),
    ("画布", "Canvas"),
    ("FreeMind 兼容方案", "FreeMind-compatible scheme"),
    ("命令面板", "Command Palette"),
    ("首选项", "Preferences"),
    ("命令：", "Commands:"),
    ("搜索命令名称、英文键或快捷键，例如：保存、首选项、Ctrl+S…", "Search commands by name, key or shortcut, e.g. Save, Preferences, Ctrl+S…"),
    ("↑↓ 选择 · Enter 执行 · Esc 关闭；灰色项表示不可用并显示原因", "Up/Down select · Enter run · Esc close; grey items are unavailable with the reason shown"),
    ("没有匹配的命令", "No matching commands"),
    ("不可用：{}", "Unavailable: {}"),
    ("“{}”不可用：{}", "“{}” unavailable: {}"),
    ("命令", "Command"),
    ("快捷键", "Shortcuts"),
    ("来源", "Source"),
    ("自定义", "Custom"),
    ("默认", "Default"),
    ("（未绑定）", "Unbound"),
    ("未绑定", "Unbound"),
    ("上下文", "Context"),
    ("分类", "Category"),
    ("操作说明", "Behavior Notes"),
    ("当前快捷键一览", "Current Shortcuts"),
    ("快捷键（方案：{}）", "Shortcuts (scheme: {})"),
    ("命令与快捷键（方案：{}）", "Commands & Shortcuts (scheme: {})"),
    ("菜单、快捷键、帮助与命令面板共用同一命令表；快捷键可在 视图 → 首选项 → 快捷键 中修改或重置。", "Menus, shortcuts, help and the command palette share one command table; edit or reset shortcuts in View → Preferences → Shortcuts."),
    ("字体与折行", "Font & Wrapping"),
    ("节点字号：", "Node font size:"),
    ("界面字号：", "UI font size:"),
    ("主节点 +5 / 一级分支 +1.5", "Root +5 / level-1 +1.5"),
    ("最大宽度：", "Max width:"),
    ("界面字号缩放菜单/面板/弹窗文本", "UI font size scales menus/panels/dialogs"),
    ("备份与历史版本", "Backup & History"),
    ("草稿静默备份间隔：", "Autosave interval:"),
    ("历史快照间隔：", "History interval:"),
    (" 秒", " s"),
    ("每个来源保留历史版本：", "History versions per source:"),
    (" 版", " versions"),
    ("主题：", "Theme:"),
    ("布局：", "Layout:"),
    ("双向思维导图", "Mind Map"),
    ("逻辑结构图", "Logic Right"),
    ("界面语言：", "Language:"),
    ("跟随系统", "Follow system"),
    ("右下角缩略图", "Bottom-right minimap"),
    ("底部常驻备注面板", "Bottom notes panel"),
    ("新快捷键：", "New shortcut:"),
    ("如 Ctrl+Shift+P", "e.g. Ctrl+Shift+P"),
    ("设置", "Set"),
    ("应用", "Apply"),
    ("取消", "Cancel"),
    ("恢复默认设置（保留最近/收藏/预设）", "Restore defaults (keep recent/favorites/presets)"),
    ("恢复默认快捷键（{}）", "Reset shortcuts ({})"),
    ("当前无快捷键冲突；修改后点击“应用”写入偏好并立即生效。", "No shortcut conflicts; click Apply to save and take effect immediately."),
    ("检测到 {} 处快捷键冲突：冲突组合不会执行任何命令，请修改或恢复默认后再应用。", "{} shortcut conflicts detected: conflicting shortcuts do nothing; fix them or reset before applying."),
    ("  • {} 同时绑定到：{}", "  • {} is bound to: {}"),
    ("该命令默认无快捷键；设置后覆盖默认", "This command has no default shortcut; setting one overrides the default"),
    ("默认：", "Default: "),
    ("启动时发现 {} 项无效偏好，已逐项回退默认：", "{} invalid preference items found at startup and fell back to defaults:"),
    ("请输入组合键，例如 Ctrl+Shift+P（留空不修改）", "Enter a key combo such as Ctrl+Shift+P (empty leaves unchanged)"),
    ("快捷键无效：{}", "Invalid shortcut: {}"),
    ("冲突：{} 已绑定到 {}，未修改；请先为其它命令改键或恢复默认", "Conflict: {} is already bound to {}; unchanged. Rebind the other command or reset first"),
    ("已修改“{}”为 {}（点击“应用”后生效）", "Changed “{}” to {} (click Apply to save)"),
    ("已恢复默认快捷键（{}），点击“应用”后生效", "Reset shortcuts to {}; click Apply to save"),
    ("首选项已保存并应用", "Preferences saved and applied"),
    ("只读模式：已禁止修改、撤销重做与保存（可在 视图 → 专注与只读 关闭）", "Read-only: editing, undo/redo and saving are disabled (turn off in View → Focus & Read-only)"),
    ("没有可撤销的操作", "Nothing to undo"),
    ("没有可重做的操作", "Nothing to redo"),
    ("没有可恢复的关闭标签页", "No closed tabs to reopen"),
    ("只有一个标签页", "Only one tab is open"),
    ("未选择节点", "No node selected"),
    ("根节点不能快速复制分支", "Root node cannot be quick-duplicated"),
    ("剪贴板为空（外部文本请直接用系统粘贴）", "Clipboard is empty (use system paste for external text)"),
    ("根节点没有同级兄弟", "Root node has no siblings"),
    ("当前节点没有链接（可用“编辑备注与链接”添加）", "Current node has no link (add one via Edit Note & Link)"),
    ("根节点不可删除", "Root node cannot be deleted"),
    ("根节点不能移动", "Root node cannot be moved"),
    ("当前节点无法升级（已是根的子节点）", "This node cannot be promoted (already a child of root)"),
    ("当前节点无法降级（前面没有同级节点可作父节点）", "This node cannot be demoted (no previous sibling to be its parent)"),
    ("没有可归组的选中节点", "No selected nodes to group"),
    ("请先结束节点编辑或关闭确认窗口", "Finish node editing or close dialogs first"),
    ("{} 查找；{} 查找替换", "{} Find; {} Find & Replace"),
    ("已固定：不会随 {} 关闭，排在最前", "Pinned: stays first and will not close with {}"),
    ("固定标签页排在最前，且不会被 {} 直接关闭", "Pinned tabs stay first and are not closed directly by {}"),
    ("新建标签页", "New tab"),
    ("快捷键冲突：{} 同时绑定到 {}，未执行任何命令；请在 首选项 → 快捷键 中修改或重置", "Shortcut conflict: {} is bound to {}; no command was run. Change or reset it in Preferences → Shortcuts"),
    ("已取消创建箭头链接", "Cancelled link creation"),
    ("已显示左侧大纲面板", "Outline panel shown"),
    ("已隐藏左侧大纲面板", "Outline panel hidden"),
    ("已显示右侧样式属性面板", "Style inspector shown"),
    ("已隐藏右侧样式属性面板", "Style inspector hidden"),
    ("已显示右下角缩略图", "Minimap shown"),
    ("已隐藏右下角缩略图", "Minimap hidden"),
    ("双击编辑 · {} 子节点 · {} 兄弟 · {} / {} 排序 · 右键样式 · {} 查找 · {} 替换", "Double-click to edit · {} child · {} sibling · {} / {} move · right-click style · {} find · {} replace"),
    ("连线模式：点击画布中的目标节点创建箭头链接，按 {} 取消", "Linking: click a target node on the canvas to create an arrow link, press {} to cancel"),
    ("macOS：主修饰键显示为 Cmd（物理 Ctrl 也可作为主修饰键），Alt 显示为 Option。", "macOS: the primary modifier is shown as Cmd (physical Ctrl also works), Alt is shown as Option."),
    ("跟随系统（当前：{}）", "Follow system (current: {})"),
    ("切换只读模式", "Toggle Read-only Mode"),
    ("进入 / 退出专注模式", "Enter / Exit Focus Mode"),
    ("显示 / 隐藏底部备注面板", "Show / Hide Bottom Notes Panel"),
    ("切换独占大纲编辑", "Toggle Outline Editor"),
    ("导图主题：经典", "Map Theme: Classic"),
    ("导图主题：商务", "Map Theme: Business"),
    ("导图主题：彩色", "Map Theme: Colorful"),
    ("导图主题：打印", "Map Theme: Print"),
    ("导图主题：自定义", "Map Theme: Custom"),
    ("从模板新建：会议纪要", "New from Template: Meeting Notes"),
    ("从模板新建：项目计划", "New from Template: Project Plan"),
    ("从模板新建：学习计划", "New from Template: Study Plan"),
    ("从模板新建：SWOT 分析", "New from Template: SWOT Analysis"),
    ("格式刷：复制选中节点样式", "Style Brush: Copy Selected Node Style"),
    ("格式刷：套用到选中", "Style Brush: Apply to Selection"),
    ("格式刷：按层级套用到选中", "Style Brush: Apply by Level to Selection"),
    ("取消格式刷", "Cancel Style Brush"),
    ("导入自定义图标…", "Import Custom Icons…"),
    ("界面语言：跟随系统", "UI Language: Follow System"),
    ("界面语言：简体中文", "UI Language: Simplified Chinese"),
    ("界面语言：English", "UI Language: English"),
    ("从模板新建", "New from Template"),
    ("基于内置模板创建一份新副本，不会修改模板", "Create a new copy from a built-in template without modifying the template"),
    ("会议纪要", "Meeting Notes"),
    ("项目计划", "Project Plan"),
    ("学习计划", "Study Plan"),
    ("SWOT 分析", "SWOT Analysis"),
    ("尚未复制节点样式（请先使用“格式刷：复制选中节点样式”）", "No copied style yet (use “Style Brush: Copy Selected Node Style” first)"),
    ("当前选区没有可套用的目标节点", "Selection has no target nodes to apply the style to"),
    ("当前选区没有与来源同层级的节点", "Selection has no nodes at the same level as the source"),
    ("当前没有活动的格式刷", "No active style brush"),
    ("克隆节点（保留同步关系）", "Clone Node (keep sync)"),
    ("解除克隆关系", "Detach Clone"),
    ("链接后退", "Link Back"),
    ("链接前进", "Link Forward"),
    ("复制节点链接（当前地图）", "Copy Node Link (current map)"),
    ("复制节点链接（跨地图）", "Copy Node Link (cross-map)"),
    ("编辑节点箭头…", "Edit Node Arrow…"),
    ("无法创建克隆节点：{}", "Cannot create clone: {}"),
    ("当前节点不是克隆成员", "Current node is not a clone member"),
    ("没有可后退的链接导航", "No link navigation to go back to"),
    ("没有可前进的链接导航", "No link navigation to go forward to"),
    ("只读模式：目标节点尚未分配链接 ID，无法复制节点链接", "Read-only: the target node has no link ID yet; cannot copy its link"),
    ("当前文档尚未保存，无法生成跨图相对链接", "The document is not saved; cannot build a cross-map link"),
    ("当前节点没有可编辑的箭头", "Current node has no arrow to edit"),
    // T26 分屏视图与跨窗格操作
    ("左右分屏（双窗格对比）", "Split View (Side by Side)"),
    (
        "左右两个窗格各自显示一个标签页文档；焦点窗格决定菜单/快捷键/搜索/撤销/保存作用对象",
        "Each pane shows one tab document; the focused pane receives menus, shortcuts, search, undo, and save",
    ),
    (
        "在左右窗格之间切换焦点；也可直接点击另一窗格",
        "Switch focus between the left and right panes; you can also click the other pane directly",
    ),
    ("左侧", "Left"),
    ("右侧", "Right"),
    ("当前焦点", "Focus"),
    ("切换焦点窗格 (F6)", "Switch Focus Pane (F6)"),
    ("关闭分屏", "Close Split View"),
    ("在另一窗格显示", "Show in Other Pane"),
    ("在另一窗格打开（分屏）", "Open in Other Pane (Split)"),
    ("开启左右分屏", "Open Split View"),
    ("显示在另一窗格", "shown in the other pane"),
    ("分屏", "Split"),
    ("焦点", "Focus"),
    ("焦点窗格", "Focused Pane"),
    ("焦点切到左窗格", "Focus Left Pane"),
    ("焦点切到右窗格", "Focus Right Pane"),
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

/// 按当前界面语言取文本并依次填充 `{}` 占位符（缺翻译回退中文原文）。
pub fn tr_fmt(lang: UiLocale, zh: &'static str, args: &[&str]) -> String {
    let mut out = tr(lang, zh).to_string();
    for arg in args {
        if let Some(pos) = out.find("{}") {
            out.replace_range(pos..pos + 2, arg);
        }
    }
    out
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
