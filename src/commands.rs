//! T61/T62：统一命令表、快捷键绑定与命令检索。
//!
//! 菜单、快捷键分发、帮助窗口与命令面板共用本表：
//! - 每个命令声明稳定 ID、中文名称、分类、触发上下文与默认（FreeMind 兼容方案）快捷键；
//! - 用户在首选项中自定义的快捷键保存在 `AppPrefs::key_bindings`，按命令覆盖默认绑定；
//! - `Global` 命令在输入框聚焦时仍可触发（查找/替换、首选项、命令面板、帮助），
//!   `Canvas` 命令只在画布上下文生效，避免抢占输入框的按键；
//! - 显示时 macOS 把主修饰键显示为 `Cmd`、Alt 显示为 `Option`；写入偏好文件的
//!   规范写法始终使用 `Ctrl`，保证跨平台配置可移植；macOS 下物理 Ctrl 也可作为主修饰键；
//! - 多个命令绑定同一组合视为冲突：冲突组合不执行任何命令，并在首选项/状态栏提示。

use crate::i18n::{tr, UiLocale};
use eframe::egui::{Key, Modifiers};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::OnceLock;

/// 默认快捷键方案名称（FreeMind 兼容）。
pub(crate) const SCHEME_NAME: &str = "FreeMind 兼容方案";

/// macOS 平台判断（仅影响快捷键显示与 Ctrl 别名；测试通过参数显式指定）。
pub(crate) fn is_macos() -> bool {
    cfg!(target_os = "macos")
}

/// 命令触发上下文（同时也是快捷键分发的作用域）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommandContext {
    /// 全局：输入框聚焦时也可用（查找/替换、首选项、命令面板、帮助）。
    Global,
    /// 画布：仅在无输入框聚焦、无活动弹窗/编辑时触发。
    Canvas,
}

impl CommandContext {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Global => "全局",
            Self::Canvas => "画布",
        }
    }

    /// T73：当前界面语言下的上下文名称（缺翻译回退中文）。
    pub(crate) fn label_lang(self, lang: UiLocale) -> &'static str {
        tr(lang, self.label())
    }
}

/// 命令分类（帮助与命令面板分组、搜索匹配）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Category {
    File,
    Edit,
    Select,
    View,
    Nav,
    Settings,
}

impl Category {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::File => "文件与标签页",
            Self::Edit => "编辑与节点",
            Self::Select => "选择",
            Self::View => "视图",
            Self::Nav => "导航",
            Self::Settings => "设置与帮助",
        }
    }

    /// T73：当前界面语言下的分类名称（缺翻译回退中文）。
    pub(crate) fn label_lang(self, lang: UiLocale) -> &'static str {
        tr(lang, self.label())
    }
}

/// 命令 ID（与菜单、快捷键分发、命令面板共用；枚举顺序与命令表顺序一致）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum CommandId {
    New,
    Open,
    Save,
    SaveAs,
    Quit,
    CloseTab,
    ReopenTab,
    NextTab,
    PrevTab,
    ExportSvg,
    ExportPdf,
    ExportPng,
    ExportJpeg,
    ExportOpml,
    ExportMarkdown,
    ExportHtml,
    PrintPreview,
    Undo,
    Redo,
    Cut,
    Copy,
    CopyText,
    Paste,
    Duplicate,
    CloneBranch,
    DetachClone,
    SelectAll,
    SelectSiblings,
    SelectChildren,
    SelectBranch,
    Find,
    Replace,
    EditNote,
    OpenLink,
    LinkManager,
    LinkBack,
    LinkForward,
    CopyNodeLinkLocal,
    CopyNodeLinkCrossMap,
    ArrowEditor,
    EditNode,
    EditRich,
    AddChild,
    AddSibling,
    AddSiblingBefore,
    InsertParent,
    MergeSiblings,
    Delete,
    DeleteKeepChildren,
    InsertTime,
    ToggleFold,
    FoldOneLevel,
    UnfoldOneLevel,
    Cancel,
    MoveUp,
    MoveDown,
    Promote,
    Demote,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    FitView,
    ToggleFullscreen,
    ToggleReadOnly,
    ToggleFocus,
    ToggleSplitView,
    SwitchPaneFocus,
    FocusLeftPane,
    FocusRightPane,
    ToggleNotesPanel,
    ToggleOutlineMode,
    ToggleOutline,
    ToggleInspector,
    ToggleMinimap,
    ToggleWrap,
    ThemeLight,
    ThemeDark,
    LayoutMindMap,
    LayoutLogic,
    NavigateUp,
    NavigateDown,
    NavigateLeft,
    NavigateRight,
    GoHome,
    MapThemeClassic,
    MapThemeBusiness,
    MapThemeColorful,
    MapThemePrint,
    MapThemeCustom,
    NewTemplateMeeting,
    NewTemplateProject,
    NewTemplateStudy,
    NewTemplateSwot,
    StyleBrushCopy,
    StyleBrushApply,
    StyleBrushApplyLevel,
    StyleBrushCancel,
    /// N-01：应用第 N 个命名样式模式（1..=18，对应 FreeMind 的 18 个快捷键槽位）
    ApplyPattern(u8),
    ImportCustomIcon,
    /// FreeMind 风格图标选择小窗：打开后单击图标即可增删（默认 Alt+I）
    ShowIconPicker,
    LanguageSystem,
    LanguageZhCn,
    LanguageEn,
    OpenPreferences,
    OpenPalette,
    Help,
    About,
}

/// 单个命令的元数据。
#[derive(Clone, Copy)]
pub(crate) struct CommandSpec {
    pub(crate) id: CommandId,
    /// 稳定的英文键（写入偏好文件与按英文搜索；改动会破坏已有用户配置）。
    pub(crate) key: &'static str,
    /// 菜单/命令面板/帮助中显示的中文名称。
    pub(crate) label: &'static str,
    pub(crate) category: Category,
    pub(crate) context: CommandContext,
    /// 默认（FreeMind 兼容方案）快捷键：首个为主快捷键，其余为别名。
    pub(crate) defaults: &'static [&'static str],
}

/// 统一命令表。命令 ID 必须唯一且每个 `CommandId` 恰好出现一次（由测试保证）。
static COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: CommandId::New,
        key: "file.new",
        label: "新建",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+N"],
    },
    CommandSpec {
        id: CommandId::Open,
        key: "file.open",
        label: "打开…",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+O"],
    },
    CommandSpec {
        id: CommandId::Save,
        key: "file.save",
        label: "保存",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+S"],
    },
    CommandSpec {
        id: CommandId::SaveAs,
        key: "file.save_as",
        label: "另存为…",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Shift+S"],
    },
    CommandSpec {
        id: CommandId::Quit,
        key: "file.quit",
        label: "退出",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Q"],
    },
    CommandSpec {
        id: CommandId::CloseTab,
        key: "tab.close",
        label: "关闭当前标签页",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+W"],
    },
    CommandSpec {
        id: CommandId::ReopenTab,
        key: "tab.reopen",
        label: "恢复关闭的标签页",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Shift+T"],
    },
    CommandSpec {
        id: CommandId::NextTab,
        key: "tab.next",
        label: "下一个标签页",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Tab"],
    },
    CommandSpec {
        id: CommandId::PrevTab,
        key: "tab.prev",
        label: "上一个标签页",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Shift+Tab"],
    },
    CommandSpec {
        id: CommandId::ExportSvg,
        key: "export.svg",
        label: "导出为 SVG 矢量图…",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ExportPdf,
        key: "export.pdf",
        label: "导出为 PDF 文档…",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ExportPng,
        key: "export.png",
        label: "导出为 PNG 图片…",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ExportJpeg,
        key: "export.jpeg",
        label: "导出为 JPEG 图片…",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ExportOpml,
        key: "export.opml",
        label: "导出为 OPML 大纲…",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ExportMarkdown,
        key: "export.markdown",
        label: "导出为 Markdown 文档…",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ExportHtml,
        key: "export.html",
        label: "导出为离线 HTML 网页…",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::PrintPreview,
        key: "file.print_preview",
        label: "打印预览…",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+P"],
    },
    CommandSpec {
        id: CommandId::Undo,
        key: "edit.undo",
        label: "撤销",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Z"],
    },
    CommandSpec {
        id: CommandId::Redo,
        key: "edit.redo",
        label: "重做",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Y", "Ctrl+Shift+Z"],
    },
    CommandSpec {
        id: CommandId::Cut,
        key: "edit.cut",
        label: "剪切",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+X"],
    },
    CommandSpec {
        id: CommandId::Copy,
        key: "edit.copy",
        label: "复制子树",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+C"],
    },
    CommandSpec {
        id: CommandId::CopyText,
        key: "edit.copy_text",
        label: "复制节点纯文字",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Shift+C"],
    },
    CommandSpec {
        id: CommandId::Paste,
        key: "edit.paste",
        label: "粘贴为子节点",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+V"],
    },
    CommandSpec {
        id: CommandId::Duplicate,
        key: "edit.duplicate",
        label: "快速复制分支",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+D"],
    },
    CommandSpec {
        id: CommandId::CloneBranch,
        key: "edit.clone_branch",
        label: "克隆节点（保留同步关系）",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Shift+D"],
    },
    CommandSpec {
        id: CommandId::DetachClone,
        key: "edit.detach_clone",
        label: "解除克隆关系",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::SelectAll,
        key: "edit.select_all",
        label: "全选节点",
        category: Category::Select,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+A"],
    },
    CommandSpec {
        id: CommandId::SelectSiblings,
        key: "select.siblings",
        label: "选择同级（全部兄弟）",
        category: Category::Select,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::SelectChildren,
        key: "select.children",
        label: "选择直接孩子（仅下一层）",
        category: Category::Select,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::SelectBranch,
        key: "select.branch",
        label: "选择整分支（含自身及后代）",
        category: Category::Select,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::Find,
        key: "edit.find",
        label: "查找节点",
        category: Category::Edit,
        context: CommandContext::Global,
        defaults: &["Ctrl+F"],
    },
    CommandSpec {
        id: CommandId::Replace,
        key: "edit.replace",
        label: "查找与替换",
        category: Category::Edit,
        context: CommandContext::Global,
        defaults: &["Ctrl+H"],
    },
    CommandSpec {
        id: CommandId::EditNote,
        key: "edit.note",
        label: "编辑备注与链接",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+E"],
    },
    CommandSpec {
        id: CommandId::OpenLink,
        key: "edit.link",
        label: "打开节点链接",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Enter"],
    },
    CommandSpec {
        id: CommandId::LinkManager,
        key: "link.manager",
        label: "链接管理…",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::LinkBack,
        key: "link.back",
        label: "链接后退",
        category: Category::Nav,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Shift+Left"],
    },
    CommandSpec {
        id: CommandId::LinkForward,
        key: "link.forward",
        label: "链接前进",
        category: Category::Nav,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Shift+Right"],
    },
    CommandSpec {
        id: CommandId::CopyNodeLinkLocal,
        key: "link.copy_local",
        label: "复制节点链接（当前地图）",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::CopyNodeLinkCrossMap,
        key: "link.copy_cross_map",
        label: "复制节点链接（跨地图）",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ArrowEditor,
        key: "arrow.edit_first",
        label: "编辑节点箭头…",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::EditNode,
        key: "edit.rename",
        label: "重命名节点",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["F2"],
    },
    CommandSpec {
        id: CommandId::EditRich,
        key: "edit.rich",
        label: "编辑富文本…",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::AddChild,
        key: "edit.add_child",
        label: "添加子节点",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Tab", "Insert"],
    },
    CommandSpec {
        id: CommandId::AddSibling,
        key: "edit.add_sibling",
        label: "添加兄弟节点",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Enter"],
    },
    CommandSpec {
        id: CommandId::AddSiblingBefore,
        key: "edit.add_sibling_before",
        label: "在上方插入兄弟节点",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Shift+Enter"],
    },
    CommandSpec {
        id: CommandId::InsertParent,
        key: "edit.insert_parent",
        label: "插入父节点 / 共同父节点",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::MergeSiblings,
        key: "edit.merge",
        label: "合并相邻同级节点",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::Delete,
        key: "edit.delete",
        label: "删除节点",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Delete"],
    },
    CommandSpec {
        id: CommandId::DeleteKeepChildren,
        key: "edit.delete_keep_children",
        label: "删除节点但保留孩子",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Shift+Delete"],
    },
    CommandSpec {
        id: CommandId::InsertTime,
        key: "edit.insert_time",
        label: "插入当前时间（UTC）",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["F5"],
    },
    CommandSpec {
        id: CommandId::ToggleFold,
        key: "edit.toggle_fold",
        label: "折叠 / 展开",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Space"],
    },
    CommandSpec {
        id: CommandId::FoldOneLevel,
        key: "edit.fold_one_level",
        label: "逐层收起",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::UnfoldOneLevel,
        key: "edit.unfold_one_level",
        label: "逐层展开",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::Cancel,
        key: "edit.cancel",
        label: "取消连线 / 关闭搜索 / 清除选择",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Escape"],
    },
    CommandSpec {
        id: CommandId::MoveUp,
        key: "edit.move_up",
        label: "上移同级顺序",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Alt+ArrowUp"],
    },
    CommandSpec {
        id: CommandId::MoveDown,
        key: "edit.move_down",
        label: "下移同级顺序",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Alt+ArrowDown"],
    },
    CommandSpec {
        id: CommandId::Promote,
        key: "edit.promote",
        label: "升一级",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Alt+ArrowLeft"],
    },
    CommandSpec {
        id: CommandId::Demote,
        key: "edit.demote",
        label: "降一级",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Alt+ArrowRight"],
    },
    CommandSpec {
        id: CommandId::ZoomIn,
        key: "view.zoom_in",
        label: "放大",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+=", "Ctrl+Plus", "Ctrl+Shift+=", "Ctrl+Shift+Plus"],
    },
    CommandSpec {
        id: CommandId::ZoomOut,
        key: "view.zoom_out",
        label: "缩小",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+-"],
    },
    CommandSpec {
        id: CommandId::ZoomReset,
        key: "view.zoom_reset",
        label: "实际大小（100%）",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+0"],
    },
    CommandSpec {
        id: CommandId::FitView,
        key: "view.fit",
        label: "适应窗口",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &["Ctrl+Shift+F"],
    },
    CommandSpec {
        id: CommandId::ToggleFullscreen,
        key: "view.fullscreen",
        label: "切换全屏",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &["F11"],
    },
    CommandSpec {
        id: CommandId::ToggleReadOnly,
        key: "view.read_only",
        label: "切换只读模式",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ToggleFocus,
        key: "view.focus",
        label: "进入 / 退出专注模式",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ToggleSplitView,
        key: "view.toggle_split",
        label: "左右分屏（双窗格对比）",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::SwitchPaneFocus,
        key: "view.switch_pane_focus",
        label: "切换焦点窗格 (F6)",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &["F6"],
    },
    CommandSpec {
        id: CommandId::FocusLeftPane,
        key: "view.focus_left_pane",
        label: "焦点切到左窗格",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::FocusRightPane,
        key: "view.focus_right_pane",
        label: "焦点切到右窗格",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ToggleNotesPanel,
        key: "view.notes_panel",
        label: "显示 / 隐藏底部备注面板",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ToggleOutlineMode,
        key: "view.outline_mode",
        label: "切换独占大纲编辑",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ToggleOutline,
        key: "view.outline",
        label: "显示 / 隐藏左侧大纲面板",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ToggleInspector,
        key: "view.inspector",
        label: "显示 / 隐藏右侧样式属性面板",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ToggleMinimap,
        key: "view.minimap",
        label: "显示 / 隐藏右下角缩略图",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ToggleWrap,
        key: "view.wrap",
        label: "切换长文本自动折行",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ThemeLight,
        key: "view.theme_light",
        label: "浅色主题",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ThemeDark,
        key: "view.theme_dark",
        label: "深色主题",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::LayoutMindMap,
        key: "view.layout_mindmap",
        label: "双向思维导图布局",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::LayoutLogic,
        key: "view.layout_logic",
        label: "向右逻辑结构图布局",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::NavigateUp,
        key: "nav.up",
        label: "向上导航",
        category: Category::Nav,
        context: CommandContext::Canvas,
        defaults: &["ArrowUp"],
    },
    CommandSpec {
        id: CommandId::NavigateDown,
        key: "nav.down",
        label: "向下导航",
        category: Category::Nav,
        context: CommandContext::Canvas,
        defaults: &["ArrowDown"],
    },
    CommandSpec {
        id: CommandId::NavigateLeft,
        key: "nav.left",
        label: "向左导航",
        category: Category::Nav,
        context: CommandContext::Canvas,
        defaults: &["ArrowLeft"],
    },
    CommandSpec {
        id: CommandId::NavigateRight,
        key: "nav.right",
        label: "向右导航",
        category: Category::Nav,
        context: CommandContext::Canvas,
        defaults: &["ArrowRight"],
    },
    CommandSpec {
        id: CommandId::GoHome,
        key: "nav.home",
        label: "回到根节点",
        category: Category::Nav,
        context: CommandContext::Canvas,
        defaults: &["Home"],
    },
    CommandSpec {
        id: CommandId::MapThemeClassic,
        key: "view.map_theme_classic",
        label: "导图主题：经典",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::MapThemeBusiness,
        key: "view.map_theme_business",
        label: "导图主题：商务",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::MapThemeColorful,
        key: "view.map_theme_colorful",
        label: "导图主题：彩色",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::MapThemePrint,
        key: "view.map_theme_print",
        label: "导图主题：打印",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::MapThemeCustom,
        key: "view.map_theme_custom",
        label: "导图主题：自定义",
        category: Category::View,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::NewTemplateMeeting,
        key: "file.template_meeting",
        label: "从模板新建：会议纪要",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::NewTemplateProject,
        key: "file.template_project",
        label: "从模板新建：项目计划",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::NewTemplateStudy,
        key: "file.template_study",
        label: "从模板新建：学习计划",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::NewTemplateSwot,
        key: "file.template_swot",
        label: "从模板新建：SWOT 分析",
        category: Category::File,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::StyleBrushCopy,
        key: "style.brush_copy",
        label: "格式刷：复制选中节点样式",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::StyleBrushApply,
        key: "style.brush_apply",
        label: "格式刷：套用到选中",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::StyleBrushApplyLevel,
        key: "style.brush_apply_level",
        label: "格式刷：按层级套用到选中",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::StyleBrushCancel,
        key: "style.brush_cancel",
        label: "取消格式刷",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ImportCustomIcon,
        key: "icons.import_custom",
        label: "导入自定义图标…",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::ShowIconPicker,
        key: "icons.picker",
        label: "选择图标…",
        category: Category::Edit,
        context: CommandContext::Canvas,
        defaults: &["Alt+I"],
    },
    CommandSpec {
        id: CommandId::LanguageSystem,
        key: "i18n.system",
        label: "界面语言：跟随系统",
        category: Category::Settings,
        context: CommandContext::Global,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::LanguageZhCn,
        key: "i18n.zh_cn",
        label: "界面语言：简体中文",
        category: Category::Settings,
        context: CommandContext::Global,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::LanguageEn,
        key: "i18n.en",
        label: "界面语言：English",
        category: Category::Settings,
        context: CommandContext::Global,
        defaults: &[],
    },
    CommandSpec {
        id: CommandId::OpenPreferences,
        key: "app.preferences",
        label: "首选项…",
        category: Category::Settings,
        context: CommandContext::Global,
        defaults: &["Ctrl+,"],
    },
    CommandSpec {
        id: CommandId::OpenPalette,
        key: "app.palette",
        label: "命令面板…",
        category: Category::Settings,
        context: CommandContext::Global,
        defaults: &["Ctrl+Shift+P"],
    },
    CommandSpec {
        id: CommandId::Help,
        key: "help.shortcuts",
        label: "快捷键与操作",
        category: Category::Settings,
        context: CommandContext::Global,
        defaults: &["F1"],
    },
    CommandSpec {
        id: CommandId::About,
        key: "help.about",
        label: "关于",
        category: Category::Settings,
        context: CommandContext::Global,
        defaults: &[],
    },
];

/// 返回完整命令表。
pub(crate) fn commands() -> &'static [CommandSpec] {
    // N-01：样式模式应用槽位（1..=18）由命令表统一生成，支持改绑/冲突检测/命令面板；
    // FreeMind 默认的 F1..F9 / Ctrl+F1..F9 与本应用既有快捷键（帮助/编辑/插入时间等）冲突，
    // 因此默认改为 Ctrl+Alt+1..9 与 Ctrl+Shift+Alt+1..9，避开默认冲突。
    static ALL: OnceLock<Vec<CommandSpec>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = COMMANDS.to_vec();
        for n in 1..=18u8 {
            let key: &'static str = Box::leak(format!("patterns.apply_{n}").into_boxed_str());
            let label: &'static str = Box::leak(format!("应用样式模式 {n}").into_boxed_str());
            let default_text = if n <= 9 {
                format!("Ctrl+Alt+{n}")
            } else {
                format!("Ctrl+Shift+Alt+{}", n - 9)
            };
            let shortcut: &'static str = Box::leak(default_text.into_boxed_str());
            let defaults: &'static [&'static str] = Box::leak(Box::new([shortcut]));
            all.push(CommandSpec {
                id: CommandId::ApplyPattern(n),
                key,
                label,
                category: Category::Edit,
                context: CommandContext::Canvas,
                defaults,
            });
        }
        all
    })
}

/// T47：该命令是否会修改文档（只读模式下禁用并在命令面板显示原因）。
///
/// 视图/选择/导航/查找/导出/标签页仍可用；撤销重做与保存也属于禁止项。
pub(crate) fn is_mutating(id: CommandId) -> bool {
    matches!(
        id,
        CommandId::Save
            | CommandId::SaveAs
            | CommandId::Undo
            | CommandId::Redo
            | CommandId::Cut
            | CommandId::Paste
            | CommandId::Duplicate
            | CommandId::Replace
            | CommandId::EditNote
            | CommandId::EditNode
            | CommandId::EditRich
            | CommandId::AddChild
            | CommandId::AddSibling
            | CommandId::AddSiblingBefore
            | CommandId::InsertParent
            | CommandId::MergeSiblings
            | CommandId::Delete
            | CommandId::DeleteKeepChildren
            | CommandId::InsertTime
            | CommandId::ToggleFold
            | CommandId::FoldOneLevel
            | CommandId::UnfoldOneLevel
            | CommandId::MoveUp
            | CommandId::MoveDown
            | CommandId::Promote
            | CommandId::Demote
            | CommandId::StyleBrushApply
            | CommandId::StyleBrushApplyLevel
            | CommandId::ApplyPattern(_)
            | CommandId::CloneBranch
            | CommandId::DetachClone
            | CommandId::LinkManager
            | CommandId::ArrowEditor
    )
}

impl CommandId {
    /// 本命令在命令表中的元数据。
    pub(crate) fn spec(self) -> &'static CommandSpec {
        commands()
            .iter()
            .find(|spec| spec.id == self)
            .expect("命令表缺少该 CommandId")
    }

    /// 稳定的英文键。
    pub(crate) fn key(self) -> &'static str {
        self.spec().key
    }

    /// 中文显示名称。
    pub(crate) fn label(self) -> &'static str {
        self.spec().label
    }

    /// T73：当前界面语言下的显示名称（缺翻译回退中文）；命令调用仍按 ID 解析。
    pub(crate) fn label_lang(self, lang: UiLocale) -> &'static str {
        tr(lang, self.label())
    }

    /// 按偏好文件中的英文键反查命令。
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        commands()
            .iter()
            .find(|spec| spec.key == key)
            .map(|spec| spec.id)
    }
}

impl fmt::Display for CommandId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

/// 一个快捷键组合：主修饰键（Ctrl/Cmd）+ Shift + Alt/Option + 按键。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Shortcut {
    /// 主修饰键：Windows/Linux 为 Ctrl，macOS 为 Cmd（偏好文件统一写作 Ctrl）。
    pub(crate) command: bool,
    pub(crate) shift: bool,
    /// Alt（macOS 为 Option）。
    pub(crate) alt: bool,
    pub(crate) key: Key,
}

/// 按键名称（显示用；字母/功能键使用 egui 的 Debug 名）。
fn key_name(key: Key) -> String {
    match key {
        Key::Tab => "Tab".to_string(),
        Key::Enter => "Enter".to_string(),
        Key::Escape => "Esc".to_string(),
        Key::Space => "Space".to_string(),
        Key::Insert => "Insert".to_string(),
        Key::Delete => "Delete".to_string(),
        Key::ArrowUp => "↑".to_string(),
        Key::ArrowDown => "↓".to_string(),
        Key::ArrowLeft => "←".to_string(),
        Key::ArrowRight => "→".to_string(),
        Key::Comma => ",".to_string(),
        Key::Equals => "=".to_string(),
        Key::Plus => "+".to_string(),
        Key::Minus => "-".to_string(),
        Key::Period => ".".to_string(),
        Key::Slash => "/".to_string(),
        Key::Semicolon => ";".to_string(),
        Key::Num0 => "0".to_string(),
        Key::Num1 => "1".to_string(),
        Key::Num2 => "2".to_string(),
        Key::Num3 => "3".to_string(),
        Key::Num4 => "4".to_string(),
        Key::Num5 => "5".to_string(),
        Key::Num6 => "6".to_string(),
        Key::Num7 => "7".to_string(),
        Key::Num8 => "8".to_string(),
        Key::Num9 => "9".to_string(),
        // 字母 F1..F12 等的 Debug 名即 "A" / "F2" / "F5"。
        other => format!("{other:?}"),
    }
}

/// 按键名称 → egui Key（仅接受本应用使用的可绑定按键）。
fn parse_key(name: &str) -> Result<Key, String> {
    let normalized = name.trim().to_ascii_uppercase();
    let key = match normalized.as_str() {
        "TAB" => Key::Tab,
        "ENTER" | "RETURN" => Key::Enter,
        "ESC" | "ESCAPE" => Key::Escape,
        "SPACE" | "空格" => Key::Space,
        "INSERT" | "INS" => Key::Insert,
        "DELETE" | "DEL" => Key::Delete,
        "UP" | "ARROWUP" | "↑" => Key::ArrowUp,
        "DOWN" | "ARROWDOWN" | "↓" => Key::ArrowDown,
        "LEFT" | "ARROWLEFT" | "←" => Key::ArrowLeft,
        "RIGHT" | "ARROWRIGHT" | "→" => Key::ArrowRight,
        "COMMA" | "," => Key::Comma,
        "EQUALS" | "=" => Key::Equals,
        "PLUS" | "+" => Key::Plus,
        "MINUS" | "-" => Key::Minus,
        "PERIOD" | "." => Key::Period,
        "SLASH" | "/" => Key::Slash,
        "SEMICOLON" | ";" => Key::Semicolon,
        "0" => Key::Num0,
        "1" => Key::Num1,
        "2" => Key::Num2,
        "3" => Key::Num3,
        "4" => Key::Num4,
        "5" => Key::Num5,
        "6" => Key::Num6,
        "7" => Key::Num7,
        "8" => Key::Num8,
        "9" => Key::Num9,
        "A" => Key::A,
        "B" => Key::B,
        "C" => Key::C,
        "D" => Key::D,
        "E" => Key::E,
        "F" => Key::F,
        "G" => Key::G,
        "H" => Key::H,
        "I" => Key::I,
        "J" => Key::J,
        "K" => Key::K,
        "L" => Key::L,
        "M" => Key::M,
        "N" => Key::N,
        "O" => Key::O,
        "P" => Key::P,
        "Q" => Key::Q,
        "R" => Key::R,
        "S" => Key::S,
        "T" => Key::T,
        "U" => Key::U,
        "V" => Key::V,
        "W" => Key::W,
        "X" => Key::X,
        "Y" => Key::Y,
        "Z" => Key::Z,
        "F1" => Key::F1,
        "F2" => Key::F2,
        "F3" => Key::F3,
        "F4" => Key::F4,
        "F5" => Key::F5,
        "F6" => Key::F6,
        "F7" => Key::F7,
        "F8" => Key::F8,
        "F9" => Key::F9,
        "F10" => Key::F10,
        "F11" => Key::F11,
        "F12" => Key::F12,
        "HOME" => Key::Home,
        _ => return Err(crate::ui_fmt!("无法识别的按键：{name}")),
    };
    Ok(key)
}

impl Shortcut {
    pub(crate) fn new(command: bool, shift: bool, alt: bool, key: Key) -> Self {
        Self {
            command,
            shift,
            alt,
            key,
        }
    }

    /// 解析组合键，例如 `Ctrl+Shift+P`、`Alt+ArrowLeft`、`F2`、`Ctrl+,`。
    ///
    /// 接受 `Ctrl`/`Control`/`Cmd`/`Command`/`Meta` 作为主修饰键，
    /// `Alt`/`Option` 作为 Alt 修饰键（便于跨平台手动编辑偏好文件）。
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(crate::i18n::trc("快捷键不能为空").to_string());
        }
        // `+` 本身作为按键写作末尾的 `+`（如 `Ctrl++`），需与分隔符区分。
        let (modifiers_text, key_token) = if trimmed == "+" {
            ("", "+")
        } else if let Some(prefix) = trimmed.strip_suffix("++") {
            (prefix, "+")
        } else if let Some((prefix, key)) = trimmed.rsplit_once('+') {
            (prefix, key.trim())
        } else {
            ("", trimmed)
        };
        if key_token.is_empty() {
            return Err(crate::ui_fmt!(
                "快捷键格式无效：{text}（示例：Ctrl+Shift+P）"
            ));
        }
        let modifier_tokens: Vec<&str> = if modifiers_text.is_empty() {
            Vec::new()
        } else {
            modifiers_text.split('+').map(str::trim).collect()
        };
        if modifier_tokens.iter().any(|t| t.is_empty()) {
            return Err(crate::ui_fmt!(
                "快捷键格式无效：{text}（示例：Ctrl+Shift+P）"
            ));
        }
        let mut command = false;
        let mut shift = false;
        let mut alt = false;
        for token in modifier_tokens {
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "cmd" | "command" | "meta" | "⌘" => command = true,
                "shift" | "⇧" => shift = true,
                "alt" | "option" | "opt" | "⌥" => alt = true,
                other => {
                    return Err(crate::ui_fmt!(
                        "无法识别的修饰键：{other}（可用 Ctrl / Shift / Alt）"
                    ))
                }
            }
        }
        let key = parse_key(key_token)?;
        Ok(Self::new(command, shift, alt, key))
    }

    /// 规范化显示文本；`is_mac` 为 true 时主修饰键显示 `Cmd`、Alt 显示 `Option`。
    ///
    /// 偏好文件始终使用 `is_mac = false` 的写法保存，读取时两种写法都接受。
    pub(crate) fn display_text(&self, is_mac: bool) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.command {
            parts.push(if is_mac { "Cmd" } else { "Ctrl" }.to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.alt {
            parts.push(if is_mac { "Option" } else { "Alt" }.to_string());
        }
        parts.push(key_name(self.key));
        parts.join("+")
    }

    /// 写入偏好文件的规范文本（跨平台统一 `Ctrl`/`Alt`）。
    pub(crate) fn config_text(&self) -> String {
        self.display_text(false)
    }
}

/// 从当前输入状态构建组合键。
///
/// - 主修饰键：Windows/Linux 取 `modifiers.command`（等价于 Ctrl）；
///   macOS 取 `command`（Cmd），并兼容用户按物理 Ctrl；
/// - `shift` / `alt`（macOS 为 Option）原样映射。
pub(crate) fn combo_from_modifiers(modifiers: &Modifiers, key: Key, is_mac: bool) -> Shortcut {
    let command = modifiers.command || (is_mac && modifiers.ctrl);
    Shortcut::new(command, modifiers.shift, modifiers.alt, key)
}

/// 一条实际生效的快捷键绑定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    pub(crate) command: CommandId,
    pub(crate) shortcut: Shortcut,
    /// true 表示来自用户覆盖，false 表示默认 FreeMind 兼容方案。
    pub(crate) custom: bool,
}

/// 默认方案的全部绑定（按命令表顺序、别名按声明顺序）。
pub(crate) fn default_bindings() -> Vec<Binding> {
    let mut out = Vec::new();
    for spec in commands() {
        for text in spec.defaults {
            let shortcut = Shortcut::parse(text).expect("内置默认快捷键必须可解析");
            out.push(Binding {
                command: spec.id,
                shortcut,
                custom: false,
            });
        }
    }
    out
}

/// 根据用户覆盖（命令 → 单一快捷键）计算实际生效绑定；覆盖会替换该命令的全部默认别名。
pub(crate) fn effective_bindings(overrides: &BTreeMap<CommandId, Shortcut>) -> Vec<Binding> {
    let mut out = Vec::new();
    for spec in commands() {
        if let Some(shortcut) = overrides.get(&spec.id) {
            out.push(Binding {
                command: spec.id,
                shortcut: *shortcut,
                custom: true,
            });
        } else {
            for text in spec.defaults {
                let shortcut = Shortcut::parse(text).expect("内置默认快捷键必须可解析");
                out.push(Binding {
                    command: spec.id,
                    shortcut,
                    custom: false,
                });
            }
        }
    }
    out
}

/// 命令的默认绑定列表。
#[cfg(test)]
pub(crate) fn default_shortcuts(id: CommandId) -> Vec<Shortcut> {
    effective_bindings(&BTreeMap::new())
        .into_iter()
        .filter(|b| b.command == id)
        .map(|b| b.shortcut)
        .collect()
}

/// 冲突：同一组合被多个不同命令占用。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Conflict {
    pub(crate) shortcut: Shortcut,
    /// 占用该组合的命令（按命令表顺序去重）。
    pub(crate) commands: Vec<CommandId>,
}

/// 检测绑定冲突（同一命令的多个别名占用同一组合不算冲突）。
pub(crate) fn conflicts(bindings: &[Binding]) -> Vec<Conflict> {
    let mut out: Vec<Conflict> = Vec::new();
    for binding in bindings {
        if out.iter().any(|c| c.shortcut == binding.shortcut) {
            continue;
        }
        let mut ids: Vec<CommandId> = Vec::new();
        for other in bindings {
            if other.shortcut == binding.shortcut && !ids.contains(&other.command) {
                ids.push(other.command);
            }
        }
        if ids.len() > 1 {
            out.push(Conflict {
                shortcut: binding.shortcut,
                commands: ids,
            });
        }
    }
    out
}

/// 单次快捷键解析结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Resolve {
    /// 当前作用域没有命令使用该组合。
    None,
    /// 唯一命令。
    One(CommandId),
    /// 冲突：组合被多个命令占用（含跨上下文），不执行任何命令。
    Conflict(Vec<CommandId>),
}

/// 在当前作用域解析按键组合。
///
/// 约定：
/// - 若组合被两个及以上命令占用（即使其中一个是 `Global`、另一个是 `Canvas`），
///   返回 `Conflict`；全局命令会遮蔽画布命令，因此也必须阻止执行；
/// - 仅返回与 `scope` 上下文匹配的命令；
/// - 同一命令的多个别名命中同一组合时仍视为唯一命令。
pub(crate) fn resolve(bindings: &[Binding], combo: Shortcut, scope: CommandContext) -> Resolve {
    let mut all: Vec<CommandId> = Vec::new();
    for binding in bindings {
        if binding.shortcut == combo && !all.contains(&binding.command) {
            all.push(binding.command);
        }
    }
    if all.is_empty() {
        return Resolve::None;
    }
    let in_scope: Vec<CommandId> = all
        .iter()
        .copied()
        .filter(|id| id.spec().context == scope)
        .collect();
    if in_scope.is_empty() {
        return Resolve::None;
    }
    if all.len() > 1 {
        return Resolve::Conflict(all);
    }
    Resolve::One(all[0])
}

/// 指定命令当前生效的快捷键文本（多个别名用 ` / ` 连接；无绑定返回空串）。
pub(crate) fn shortcut_label(bindings: &[Binding], id: CommandId, is_mac: bool) -> String {
    let texts: Vec<String> = bindings
        .iter()
        .filter(|b| b.command == id)
        .map(|b| b.shortcut.display_text(is_mac))
        .collect();
    texts.join(" / ")
}

/// 指定命令的主快捷键文本（首个生效绑定；无绑定返回空串）。
pub(crate) fn primary_shortcut_label(bindings: &[Binding], id: CommandId, is_mac: bool) -> String {
    bindings
        .iter()
        .find(|b| b.command == id)
        .map(|b| b.shortcut.display_text(is_mac))
        .unwrap_or_default()
}

/// 命令面板搜索：查询为空时按命令表顺序返回全部命令。
///
/// 多个词以空格分隔，需全部命中（名称、英文键、分类、当前快捷键文本）。
/// 排序：名称前缀 > 名称包含 > 全部词命中名称 > 仅英文键/分类/快捷键命中，
/// 同分按命令表顺序，保证结果稳定可测。
pub(crate) fn search_commands(
    query: &str,
    bindings: &[Binding],
    is_mac: bool,
    lang: UiLocale,
) -> Vec<CommandId> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return commands().iter().map(|spec| spec.id).collect();
    }
    let tokens: Vec<&str> = query.split_whitespace().collect();
    if tokens.is_empty() {
        return commands().iter().map(|spec| spec.id).collect();
    }
    let mut scored: Vec<(u8, usize, CommandId)> = Vec::new();
    for (index, spec) in commands().iter().enumerate() {
        // T73：同时用当前界面语言与中文原文匹配，切换语言不会改变命令解析。
        let label = tr(lang, spec.label).to_lowercase();
        let shortcut = shortcut_label(bindings, spec.id, is_mac).to_lowercase();
        let haystack = format!(
            "{} {} {} {} {}",
            label,
            spec.label.to_lowercase(),
            spec.key.to_lowercase(),
            spec.category.label_lang(lang).to_lowercase(),
            shortcut
        );
        if !tokens.iter().all(|token| haystack.contains(token)) {
            continue;
        }
        let score = if label.starts_with(&query) {
            0
        } else if label.contains(&query) {
            1
        } else if tokens.iter().all(|token| label.contains(token)) {
            2
        } else {
            3
        };
        scored.push((score, index, spec.id));
    }
    scored.sort_by_key(|(score, index, _)| (*score, *index));
    scored.into_iter().map(|(_, _, id)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overrides(pairs: &[(CommandId, &str)]) -> BTreeMap<CommandId, Shortcut> {
        pairs
            .iter()
            .map(|(id, text)| (*id, Shortcut::parse(text).unwrap()))
            .collect()
    }

    /// 默认绑定中某命令是否包含给定组合。
    fn has_default(id: CommandId, text: &str) -> bool {
        let wanted = Shortcut::parse(text).unwrap();
        default_shortcuts(id).contains(&wanted)
    }

    #[test]
    fn t61_命令表唯一且默认绑定无冲突() {
        let specs = commands();
        assert!(
            specs.len() >= 60,
            "命令表应覆盖主要操作，实际 {}",
            specs.len()
        );
        let mut keys = std::collections::BTreeSet::new();
        let mut labels = std::collections::BTreeSet::new();
        for spec in specs {
            assert!(keys.insert(spec.key), "英文键重复：{}", spec.key);
            assert!(labels.insert(spec.label), "显示名称重复：{}", spec.label);
            assert!(!spec.label.is_empty());
            for text in spec.defaults {
                let shortcut =
                    Shortcut::parse(text).unwrap_or_else(|e| panic!("{}: {e}", spec.key));
                // 解析成功即可保证按键属于可绑定集合；规范化文本再次解析必须幂等。
                assert_eq!(
                    Shortcut::parse(&shortcut.config_text()).unwrap(),
                    shortcut,
                    "{} 的默认快捷键规范化后应可往返",
                    spec.key
                );
            }
            assert_eq!(spec.id.spec().key, spec.key);
            assert_eq!(CommandId::from_key(spec.key), Some(spec.id));
        }
        // 每个命令 ID 恰好出现一次（按表逐一核对枚举顺序覆盖）。
        let mut seen = std::collections::BTreeSet::new();
        for spec in specs {
            assert!(seen.insert(spec.id), "命令重复：{:?}", spec.id);
        }
        assert_eq!(seen.len(), specs.len());
        // 默认方案必须无冲突。
        let bindings = default_bindings();
        assert_eq!(
            conflicts(&bindings),
            Vec::new(),
            "默认 FreeMind 兼容方案不应有快捷键冲突"
        );
    }

    #[test]
    fn t61_默认方案保留freemind与现有快捷键() {
        // FreeMind 常用方案与 T24/T25/T52/T55/T56/T06/T16/T17 既有快捷键。
        for (id, text) in [
            (CommandId::New, "Ctrl+N"),
            (CommandId::Open, "Ctrl+O"),
            (CommandId::Save, "Ctrl+S"),
            (CommandId::SaveAs, "Ctrl+Shift+S"),
            (CommandId::CloseTab, "Ctrl+W"),
            (CommandId::ReopenTab, "Ctrl+Shift+T"),
            (CommandId::NextTab, "Ctrl+Tab"),
            (CommandId::PrevTab, "Ctrl+Shift+Tab"),
            (CommandId::Undo, "Ctrl+Z"),
            (CommandId::Redo, "Ctrl+Y"),
            (CommandId::Redo, "Ctrl+Shift+Z"),
            (CommandId::Cut, "Ctrl+X"),
            (CommandId::Copy, "Ctrl+C"),
            (CommandId::CopyText, "Ctrl+Shift+C"),
            (CommandId::Paste, "Ctrl+V"),
            (CommandId::Duplicate, "Ctrl+D"),
            (CommandId::SelectAll, "Ctrl+A"),
            (CommandId::Find, "Ctrl+F"),
            (CommandId::Replace, "Ctrl+H"),
            (CommandId::EditNote, "Ctrl+E"),
            (CommandId::OpenLink, "Ctrl+Enter"),
            (CommandId::EditNode, "F2"),
            (CommandId::AddChild, "Tab"),
            (CommandId::AddChild, "Insert"),
            (CommandId::AddSibling, "Enter"),
            (CommandId::AddSiblingBefore, "Shift+Enter"),
            (CommandId::Delete, "Delete"),
            (CommandId::DeleteKeepChildren, "Shift+Delete"),
            (CommandId::InsertTime, "F5"),
            (CommandId::ToggleFold, "Space"),
            (CommandId::Cancel, "Escape"),
            (CommandId::MoveUp, "Alt+ArrowUp"),
            (CommandId::MoveDown, "Alt+ArrowDown"),
            (CommandId::Promote, "Alt+ArrowLeft"),
            (CommandId::Demote, "Alt+ArrowRight"),
            (CommandId::ZoomIn, "Ctrl+="),
            (CommandId::ZoomIn, "Ctrl+Plus"),
            (CommandId::ZoomOut, "Ctrl+-"),
            (CommandId::ZoomReset, "Ctrl+0"),
            (CommandId::FitView, "Ctrl+Shift+F"),
            (CommandId::NavigateUp, "ArrowUp"),
            (CommandId::NavigateDown, "ArrowDown"),
            (CommandId::NavigateLeft, "ArrowLeft"),
            (CommandId::NavigateRight, "ArrowRight"),
            (CommandId::ToggleFullscreen, "F11"),
            (CommandId::GoHome, "Home"),
            (CommandId::OpenPreferences, "Ctrl+,"),
            (CommandId::OpenPalette, "Ctrl+Shift+P"),
            (CommandId::Help, "F1"),
        ] {
            assert!(has_default(id, text), "{:?} 应默认绑定 {text}", id);
        }
        assert_eq!(
            CommandId::OpenPreferences.spec().context,
            CommandContext::Global
        );
        assert_eq!(
            CommandId::OpenPalette.spec().context,
            CommandContext::Global
        );
        assert_eq!(CommandId::Find.spec().context, CommandContext::Global);
        assert_eq!(CommandId::Replace.spec().context, CommandContext::Global);
        assert_eq!(CommandId::Save.spec().context, CommandContext::Canvas);
        assert_eq!(CommandId::Delete.spec().context, CommandContext::Canvas);
    }

    #[test]
    fn t61_快捷键解析与平台显示() {
        let sc = Shortcut::parse("Ctrl+Shift+P").unwrap();
        assert_eq!(sc, Shortcut::new(true, true, false, Key::P));
        assert_eq!(sc.display_text(false), "Ctrl+Shift+P");
        assert_eq!(sc.display_text(true), "Cmd+Shift+P");
        assert_eq!(sc.config_text(), "Ctrl+Shift+P");

        // Cmd/Option 写法可读入并统一保存为 Ctrl/Alt。
        let mac_written = Shortcut::parse("Cmd+Option+ArrowLeft").unwrap();
        assert_eq!(mac_written.config_text(), "Ctrl+Alt+←");
        assert_eq!(mac_written.display_text(true), "Cmd+Option+←");
        assert_eq!(Shortcut::parse("ctrl+,").unwrap().config_text(), "Ctrl+,");
        assert_eq!(Shortcut::parse("F2").unwrap().config_text(), "F2");
        assert_eq!(
            Shortcut::parse("Shift+Enter").unwrap().config_text(),
            "Shift+Enter"
        );
        assert_eq!(Shortcut::parse("Ctrl+=").unwrap().config_text(), "Ctrl+=");

        // 非法输入给出中文错误。
        assert!(Shortcut::parse("").unwrap_err().contains("不能为空"));
        assert!(Shortcut::parse("Ctrl+").unwrap_err().contains("格式无效"));
        assert!(Shortcut::parse("Ctrl+Foo")
            .unwrap_err()
            .contains("无法识别的按键"));
        assert!(Shortcut::parse("Hyper+S")
            .unwrap_err()
            .contains("无法识别的修饰键"));

        // macOS 下物理 Ctrl 也可作为主修饰键；其他平台不把 ctrl 字段当主修饰键。
        let ctrl_mods = Modifiers {
            ctrl: true,
            ..Default::default()
        };
        assert!(
            combo_from_modifiers(&ctrl_mods, Key::S, true).command,
            "macOS 上 Ctrl+S 应兼容为 Cmd+S"
        );
        assert!(
            !combo_from_modifiers(&ctrl_mods, Key::S, false).command,
            "Windows/Linux 上测试构造需用 command 字段"
        );
        let cmd_mods = Modifiers {
            command: true,
            shift: true,
            alt: true,
            ..Default::default()
        };
        let combo = combo_from_modifiers(&cmd_mods, Key::P, true);
        assert_eq!(combo, Shortcut::new(true, true, true, Key::P));
    }

    #[test]
    fn t61_冲突检测与跨上下文阻止执行() {
        // 默认方案解析结果：Ctrl+S -> Canvas Save。
        let default = default_bindings();
        assert_eq!(
            resolve(
                &default,
                Shortcut::parse("Ctrl+S").unwrap(),
                CommandContext::Canvas
            ),
            Resolve::One(CommandId::Save)
        );
        assert_eq!(
            resolve(
                &default,
                Shortcut::parse("Ctrl+S").unwrap(),
                CommandContext::Global
            ),
            Resolve::None
        );
        assert_eq!(
            resolve(
                &default,
                Shortcut::parse("Ctrl+F").unwrap(),
                CommandContext::Global
            ),
            Resolve::One(CommandId::Find)
        );
        assert_eq!(
            resolve(
                &default,
                Shortcut::parse("Ctrl+Tab").unwrap(),
                CommandContext::Canvas
            ),
            Resolve::One(CommandId::NextTab)
        );
        assert_eq!(
            resolve(
                &default,
                Shortcut::parse("Ctrl+Z").unwrap(),
                CommandContext::Canvas
            ),
            Resolve::One(CommandId::Undo)
        );

        // 覆盖“另存为”为 Ctrl+S：与“保存”冲突，Canvas 下不执行任何命令。
        let map = overrides(&[(CommandId::SaveAs, "Ctrl+S")]);
        let bindings = effective_bindings(&map);
        let found = conflicts(&bindings);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].shortcut, Shortcut::parse("Ctrl+S").unwrap());
        assert_eq!(found[0].commands, vec![CommandId::Save, CommandId::SaveAs]);
        assert_eq!(
            resolve(
                &bindings,
                Shortcut::parse("Ctrl+S").unwrap(),
                CommandContext::Canvas
            ),
            Resolve::Conflict(vec![CommandId::Save, CommandId::SaveAs])
        );
        // 覆盖后该命令的别名被替换：Ctrl+Shift+S 不再命中别的命令（无绑定）。
        assert_eq!(
            resolve(
                &bindings,
                Shortcut::parse("Ctrl+Shift+S").unwrap(),
                CommandContext::Canvas
            ),
            Resolve::None
        );
        // 重置（清空覆盖）后恢复默认、无冲突。
        let reset = effective_bindings(&BTreeMap::new());
        assert_eq!(conflicts(&reset), Vec::new());
        assert_eq!(
            resolve(
                &reset,
                Shortcut::parse("Ctrl+S").unwrap(),
                CommandContext::Canvas
            ),
            Resolve::One(CommandId::Save)
        );

        // 跨上下文冲突：把全局“查找”改为 Ctrl+S，与画布“保存”冲突；两个作用域都拒绝。
        let cross = effective_bindings(&overrides(&[(CommandId::Find, "Ctrl+S")]));
        assert_eq!(
            conflicts(&cross)
                .iter()
                .map(|c| c.commands.clone())
                .collect::<Vec<_>>(),
            vec![vec![CommandId::Save, CommandId::Find]]
        );
        assert_eq!(
            resolve(
                &cross,
                Shortcut::parse("Ctrl+S").unwrap(),
                CommandContext::Global
            ),
            Resolve::Conflict(vec![CommandId::Save, CommandId::Find])
        );
        assert_eq!(
            resolve(
                &cross,
                Shortcut::parse("Ctrl+S").unwrap(),
                CommandContext::Canvas
            ),
            Resolve::Conflict(vec![CommandId::Save, CommandId::Find])
        );
    }

    #[test]
    fn t61_命令搜索按标签快捷键与稳定排序() {
        let bindings = default_bindings();
        // 空查询返回全部命令且保持表顺序。
        let all = search_commands("", &bindings, false, UiLocale::ZhCn);
        assert_eq!(all.len(), commands().len());
        assert_eq!(all[0], CommandId::New);

        // 名称前缀优先于名称包含。
        let found = search_commands("查找", &bindings, false, UiLocale::ZhCn);
        assert_eq!(found[0], CommandId::Find);
        assert!(found.contains(&CommandId::Replace));
        let found = search_commands("保存", &bindings, false, UiLocale::ZhCn);
        assert_eq!(found, vec![CommandId::Save]);

        // 快捷键文本可搜（按平台显示）。
        assert_eq!(
            search_commands("ctrl+shift+p", &bindings, false, UiLocale::ZhCn),
            vec![CommandId::OpenPalette]
        );
        assert_eq!(
            search_commands("cmd+shift+p", &bindings, true, UiLocale::ZhCn),
            vec![CommandId::OpenPalette]
        );
        assert!(
            search_commands("cmd+shift+p", &bindings, false, UiLocale::ZhCn).is_empty(),
            "非 macOS 显示 Ctrl，不应命中 Cmd 文本"
        );

        // 英文键/分类也可搜；多词需全部命中。
        assert!(
            search_commands("app.preferences", &bindings, false, UiLocale::ZhCn)
                .contains(&CommandId::OpenPreferences)
        );
        let found = search_commands("文件 保存", &bindings, false, UiLocale::ZhCn);
        assert_eq!(found, vec![CommandId::Save]);
        assert!(search_commands("不存在的命令zzz", &bindings, false, UiLocale::ZhCn).is_empty());
    }

    #[test]
    fn t73_命令表多语言名称与检索不改变快捷键解析() {
        let bindings = default_bindings();
        // 名称随界面语言变化；中文资源始终作为源文本，缺失翻译回退中文。
        assert_eq!(CommandId::Save.label_lang(UiLocale::ZhCn), "保存");
        assert_eq!(CommandId::Save.label_lang(UiLocale::En), "Save");
        assert_eq!(
            CommandId::OpenPalette.label_lang(UiLocale::En),
            "Command Palette…"
        );
        assert_eq!(Category::File.label_lang(UiLocale::En), "File & Tabs");
        assert_eq!(CommandContext::Global.label_lang(UiLocale::En), "Global");
        assert_eq!(tr(UiLocale::En, "尚未翻译的命令提示"), "尚未翻译的命令提示");
        // 英文名称与中文原文都可命中同一命令，返回稳定 CommandId。
        assert_eq!(
            search_commands("save", &bindings, false, UiLocale::En)
                .first()
                .copied(),
            Some(CommandId::Save)
        );
        assert_eq!(
            search_commands("保存", &bindings, false, UiLocale::En)
                .first()
                .copied(),
            Some(CommandId::Save)
        );
        assert!(
            search_commands("preferences", &bindings, false, UiLocale::En)
                .contains(&CommandId::OpenPreferences)
        );
        // 语言切换不改动快捷键解析：Ctrl+S 仍是 Save、Ctrl+Shift+P 仍是命令面板。
        assert_eq!(
            resolve(
                &bindings,
                Shortcut::parse("Ctrl+S").unwrap(),
                CommandContext::Canvas
            ),
            Resolve::One(CommandId::Save)
        );
        assert_eq!(
            resolve(
                &bindings,
                Shortcut::parse("Ctrl+Shift+P").unwrap(),
                CommandContext::Global
            ),
            Resolve::One(CommandId::OpenPalette)
        );
        assert_eq!(
            resolve(
                &bindings,
                Shortcut::parse("Ctrl+Shift+J").unwrap(),
                CommandContext::Canvas
            ),
            Resolve::None
        );
    }

    /// T57：PDF 导出接入命令表（无默认快捷键、只读可用、中英文名称可检索）。
    #[test]
    fn t57_pdf导出命令接入命令表与只读可用() {
        let bindings = default_bindings();
        let spec = CommandId::ExportPdf.spec();
        assert_eq!(spec.key, "export.pdf");
        assert_eq!(spec.label, "导出为 PDF 文档…");
        assert_eq!(spec.category, Category::File);
        assert!(spec.defaults.is_empty(), "PDF 导出不占用默认快捷键");
        // 只读模式只是禁止写文档；导出属于只读操作
        assert!(!is_mutating(CommandId::ExportPdf));
        assert!(!is_mutating(CommandId::ExportSvg));
        // 中文名、英文名与搜索均可命中
        assert_eq!(
            CommandId::ExportPdf.label_lang(UiLocale::En),
            "Export as PDF…"
        );
        assert_eq!(
            CommandId::ExportPdf.label_lang(UiLocale::ZhCn),
            "导出为 PDF 文档…"
        );
        assert!(search_commands("PDF", &bindings, false, UiLocale::ZhCn)
            .contains(&CommandId::ExportPdf));
        assert!(
            search_commands("pdf", &bindings, false, UiLocale::En).contains(&CommandId::ExportPdf)
        );
        // 新菜单/对话框/默认文件名资源已登记（英文界面不显示中文）
        assert_eq!(tr(UiLocale::En, "PDF 文档…"), "PDF Document…");
        assert_eq!(
            tr(UiLocale::En, "PDF 文档（矢量）"),
            "PDF Document (Vector)"
        );
        assert_eq!(tr(UiLocale::En, "思维导图.pdf"), "mindmap.pdf");
    }

    /// T59/T60：打印预览命令接入命令表（Ctrl+P、只读可用、中英文可检索）与新增文案翻译。
    #[test]
    fn t59_打印预览命令接入命令表与只读可用() {
        let bindings = default_bindings();
        let spec = CommandId::PrintPreview.spec();
        assert_eq!(spec.key, "file.print_preview");
        assert_eq!(spec.label, "打印预览…");
        assert_eq!(spec.category, Category::File);
        assert_eq!(
            spec.defaults,
            &["Ctrl+P"],
            "打印预览使用 FreeMind 习惯的 Ctrl+P"
        );
        // 打印预览只读文档；只读模式仍然可用
        assert!(!is_mutating(CommandId::PrintPreview));
        assert_eq!(
            CommandId::PrintPreview.label_lang(UiLocale::En),
            "Print Preview…"
        );
        assert_eq!(
            CommandId::PrintPreview.label_lang(UiLocale::ZhCn),
            "打印预览…"
        );
        assert!(
            search_commands("打印预览", &bindings, false, UiLocale::ZhCn)
                .contains(&CommandId::PrintPreview)
        );
        assert!(
            search_commands("print preview", &bindings, false, UiLocale::En)
                .contains(&CommandId::PrintPreview)
        );
        // Ctrl+P 解析到打印预览；默认绑定表无冲突
        assert_eq!(
            resolve(
                &bindings,
                Shortcut::parse("Ctrl+P").unwrap(),
                CommandContext::Canvas
            ),
            Resolve::One(CommandId::PrintPreview)
        );
        assert!(conflicts(&bindings).is_empty(), "默认绑定不应有冲突");
        // 新增界面文案已登记英文；中文模式原样返回
        assert_eq!(tr(UiLocale::En, "打印预览"), "Print Preview");
        assert_eq!(tr(UiLocale::En, "打印预览…"), "Print Preview…");
        assert_eq!(tr(UiLocale::En, "单页适配"), "Fit to one page");
        assert_eq!(tr(UiLocale::En, "多页拼接"), "Tile across pages");
        assert_eq!(tr(UiLocale::En, "纵向"), "Portrait");
        assert_eq!(tr(UiLocale::En, "横向"), "Landscape");
        assert_eq!(tr(UiLocale::En, "正在准备打印…"), "Preparing to print…");
        assert_eq!(
            tr(UiLocale::En, "打印到文件（虚拟打印）"),
            "Print to file (virtual printer)"
        );
        assert_eq!(
            tr(UiLocale::En, "未检测到可用的系统打印机"),
            "No system printer detected"
        );
        assert_eq!(tr(UiLocale::ZhCn, "打印预览…"), "打印预览…");
        // 动态文案模板：页数、页码范围与打印结果
        // 界面先把方向/分页标签翻译后再拼接，整体模板按占位符捕获重排（捕获值不改写）。
        assert_eq!(
            crate::i18n::translate(
                UiLocale::En,
                "共 3 页 · A4 Portrait · 边距 10.0 mm · Tile across pages"
            ),
            "3 pages · A4 Portrait · margin 10.0 mm · Tile across pages"
        );
        assert_eq!(crate::i18n::translate(UiLocale::En, "第 2 页"), "Page 2");
        assert_eq!(
            crate::i18n::translate(UiLocale::En, "页码超出范围：6（共 5 页）"),
            "Page 6 is out of range (5 pages total)"
        );
        assert_eq!(
            crate::i18n::translate(UiLocale::En, "打印文件已写出：out.pdf（2 页）"),
            "Print file written: out.pdf (2 pages)"
        );
        // 缺翻译仍回退中文原文
        assert_eq!(
            crate::i18n::translate(UiLocale::En, "尚未翻译的打印提示"),
            "尚未翻译的打印提示"
        );
    }
}
