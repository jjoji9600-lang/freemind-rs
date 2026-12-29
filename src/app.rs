//! 应用核心状态、构造与跨领域辅助函数；领域方法拆分在 `app/` 子模块中。
//!
//! 界面拆分结构：
//! - `app.rs`：核心状态类型、构造、状态/撤销/主题/布局、窗口入口与跨领域辅助函数
//! - `app/`：按领域拆分的 `impl FreemindApp`（view/files/imports/edit/attributes/relations/search/drag/input/tabs/panes）与测试（tests.rs + tests/）
//! - `canvas.rs`：画布渲染、三区拖拽、右键菜单、内联编辑、箭头连线拾取与缩略图
//! - `ui.rs`：菜单栏、工具栏、搜索条、左侧大纲面板、右侧样式面板、状态栏与弹窗

use crate::async_task::{AsyncTasks, FinishedJob, JobKind};
use crate::commands::{self, Binding, CommandContext, CommandId, Conflict, Resolve, Shortcut};
use crate::export;
use crate::export::{
    BitmapFormat, BitmapOptions, BitmapSize, ExportFold, ExportOptions, ExportScope,
};
use crate::i18n::{self, tr, Language, UiLocale};
use crate::import;
use crate::layout::{Layout, LayoutCache, LayoutMode, LayoutStyle};
use crate::mm;
use crate::model::{
    apply_attribute_move, apply_attribute_remove_at, apply_attribute_remove_key,
    apply_attribute_set, apply_attribute_update_at, ci_match_ranges, format_inclination,
    node_title_plain, parse_inclination, parse_node_timestamp, ArrowLink, ArrowLinkEdit,
    AttributeDuplicatePolicy, ChildSort, EdgeStyle, ExtraXml, FilterCondition, FilterLogic,
    FilterPreset, MindMap, Node, NodeFont, NodeId, SaveRisk, SearchOptions, SearchRange,
    SearchScope,
};
use crate::print::{PrintJobKind, PrintOptions, PrintPlan};
use crate::templates::{self, TemplateKind};
use crate::text;
use crate::theme::{self, CustomMapTheme, MapTheme, NodeAppearance, ThemeMode};
use crate::undo::UndoStack;
use eframe::egui::{self, Color32, Context, Key, Pos2, Rect, Vec2};
pub(crate) use input::ClipboardPasteDetector;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

// 领域子模块（按功能拆分的 impl FreemindApp；子模块通过 use super::* 复用核心状态与辅助函数）。
mod attributes;
mod drag;
mod edit;
mod files;
mod imports;
mod input;
mod panes;
mod relations;
mod search;
mod tabs;
mod view;

/// 视口平滑过渡动画状态：用于适应窗口、缩放按钮及大纲/搜索居中定位等操作。
#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewAnim {
    pub(crate) from_pan: Vec2,
    pub(crate) from_zoom: f32,
    pub(crate) to_pan: Vec2,
    pub(crate) to_zoom: f32,
    pub(crate) start_time: f64,
    pub(crate) duration: f32,
}

/// 视图变换：屏幕坐标 = 画布中心 + pan + 世界坐标 * zoom
#[derive(Clone, Copy, Debug)]
pub(crate) struct View {
    pub(crate) pan: Vec2,
    pub(crate) zoom: f32,
}

impl View {
    pub(crate) fn to_screen(self, canvas: Rect, p: Pos2) -> Pos2 {
        canvas.center() + self.pan + p.to_vec2() * self.zoom
    }

    pub(crate) fn to_world(self, canvas: Rect, p: Pos2) -> Pos2 {
        ((p - canvas.center() - self.pan) / self.zoom).to_pos2()
    }

    pub(crate) fn rect_to_screen(self, canvas: Rect, r: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(canvas, r.min), self.to_screen(canvas, r.max))
    }
}

/// 正在编辑的节点。
pub(crate) struct Editing {
    pub(crate) id: NodeId,
    pub(crate) buf: String,
    /// 是否为刚创建的新节点（取消或留空时回滚新建）
    pub(crate) is_new: bool,
    /// 新建前的文档脏标记（取消新建时还原）
    pub(crate) prev_dirty: bool,
    /// 是否为刚进入编辑（跳过第一帧的失焦判断）
    pub(crate) just_opened: bool,
    /// 进入编辑时是否全选原文字（F2 / 双击重命名；直接键入与新建节点保持光标在末尾）
    pub(crate) select_all_on_open: bool,
}

/// 轻量 toast 提示类型（保存 / 导出 / 打印等操作反馈）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToastKind {
    Success,
    Info,
    Error,
}

/// 一条待显示的 toast 提示（应用级，不随标签页切换）。
#[derive(Clone, Debug)]
pub(crate) struct Toast {
    pub(crate) kind: ToastKind,
    pub(crate) message: String,
    pub(crate) expires_at: f64,
}

/// 首次启动 / 帮助菜单打开的 3 步新手引导状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NewbieGuide {
    pub(crate) step: usize,
}

/// 新手引导总步数。
pub(crate) const NEWBIE_GUIDE_STEPS: usize = 3;

/// 缩略图悬停展开 / 移开收起的计时状态（瞬态，不持久化）。
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MinimapHover {
    pub(crate) since: Option<f64>,
    pub(crate) leave_at: Option<f64>,
}

/// 专注模式进入前的视图快照（T47）：退出专注时恢复原平移与缩放，不改原树。
pub(crate) struct FocusBackupView {
    pub(crate) view: View,
}

/// 层级折叠命令前的折叠/路径过滤/视图快照（T46）：供“恢复原状态”还原。
pub(crate) struct FoldBackup {
    pub(crate) folds: Vec<(NodeId, bool)>,
    pub(crate) path_only: Option<NodeId>,
    pub(crate) view: View,
    pub(crate) focus_root: Option<NodeId>,
    pub(crate) focus_view: Option<View>,
}

/// 拖拽中的节点。
pub(crate) struct Dragging {
    pub(crate) id: NodeId,
    pub(crate) pointer: Pos2,
    /// 按住 Ctrl/Cmd 拖动时复制而不是移动（T19）
    pub(crate) copy: bool,
}

/// 空白画布上的框选矩形（屏幕坐标；T20）。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Marquee {
    pub(crate) start: Pos2,
    pub(crate) current: Pos2,
}

/// 拖拽落点区域类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropZone {
    /// 插入为目标节点的前一个兄弟
    Before,
    /// 挂到目标节点下成为子节点
    Into,
    /// 插入为目标节点的后一个兄弟
    After,
    /// 挂到根节点左侧
    RootLeft,
    /// 挂到根节点右侧
    RootRight,
}

/// 拖拽落点信息。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DropTarget {
    pub(crate) node_id: NodeId,
    pub(crate) zone: DropZone,
}

/// 备注编辑窗口。
pub(crate) struct NoteEditor {
    pub(crate) id: NodeId,
    pub(crate) buf: String,
    pub(crate) link: String,
    /// 已提示过“保存会丢失备注富文本格式”，等待用户确认
    pub(crate) confirm_lossy: bool,
}

/// 富文本编辑对话框状态（编辑 `<body>` 内部的 HTML 标记）。
pub(crate) struct RichEditor {
    pub(crate) id: NodeId,
    /// 编辑中的 HTML 片段
    pub(crate) html: String,
    /// 对话框内的操作提示
    pub(crate) status: String,
    /// 拖入编辑器窗口等待按光标插入的图片文件（T29）
    pub(crate) pending_images: Vec<PathBuf>,
    /// 工具栏链接地址输入框内容（T27）
    pub(crate) link_url: String,
}

/// 图片放大查看窗口状态（T30）。
#[derive(Clone, Debug)]
pub(crate) struct ImageViewer {
    pub(crate) src: String,
    /// 从哪个节点打开（便于重新定位后同步编辑）
    pub(crate) node: Option<NodeId>,
    /// 放大倍率（1.0 为原始像素）
    pub(crate) zoom: f32,
    /// 是否按窗口大小自适应显示
    pub(crate) fit: bool,
}

/// 清理未引用资源的预览状态（T31）：确认前不移动/删除任何文件。
#[derive(Clone, Debug)]
pub(crate) struct CleanupPreview {
    pub(crate) base_dir: PathBuf,
    pub(crate) files: Vec<crate::media::UnusedFile>,
}

/// 常驻备注面板中单个节点的未保存草稿（T28）。
///
/// 草稿以节点 ID 绑定而不是跟随“当前选区”，因此切换选区时不会把
/// 一个节点的编辑内容写进另一个节点；取消或收起面板即丢弃草稿，恢复原备注。
#[derive(Clone, Debug)]
pub(crate) struct NotePanelDraft {
    /// 编辑中的 `<body>` 内部标记（纯文本节点的初始值为转义文本）
    pub(crate) html: String,
    /// 是否与当前节点已保存的备注不同
    pub(crate) dirty: bool,
}

/// 常驻备注面板状态（T28），随文档保存/恢复，标签页之间互不串用。
#[derive(Clone, Debug, Default)]
pub(crate) struct NotePanelState {
    /// 各节点的未保存草稿
    pub(crate) drafts: std::collections::HashMap<NodeId, NotePanelDraft>,
    /// 上帧的选区（仅用于清理未修改的空草稿）
    pub(crate) last_selected: Option<NodeId>,
    /// 面板内操作提示
    pub(crate) status: String,
    /// 富文本链接输入框内容（面板工具栏）
    pub(crate) link_url: String,
}

impl NotePanelState {
    /// 仅统计当前地图中仍存在的节点草稿：已删除节点的旧草稿不应永久阻塞搜索替换。
    pub(crate) fn has_dirty_for(&self, map: &MindMap) -> bool {
        self.drafts
            .iter()
            .any(|(id, d)| d.dirty && map.find(*id).is_some())
    }
}

/// 链接导航位置（T38）：记录文档路径、节点文件内 ID/运行期 ID 与标题，用于前进/后退。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkLocation {
    pub(crate) path: Option<PathBuf>,
    pub(crate) file_id: Option<String>,
    pub(crate) runtime_id: NodeId,
    pub(crate) title: String,
}

/// 链接导航历史（T38）：跨标签页共享（跨图跳转后可后退回原图），不写入文档/会话。
#[derive(Clone, Debug, Default)]
pub(crate) struct LinkHistory {
    pub(crate) back: Vec<LinkLocation>,
    pub(crate) forward: Vec<LinkLocation>,
}

/// 链接解析结果（T38）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LinkTarget {
    /// 当前导图内的节点（`#ID`）
    LocalNode { file_id: String },
    /// 跨图节点（`相对或绝对.mm#ID`）
    CrossMapNode { path: PathBuf, file_id: String },
    /// 另一个 `.mm` 导图文件（无 `#ID` 时在应用内打开）
    MapFile { path: PathBuf },
    /// 外部 URL（仅 http/https/mailto）
    Url(String),
    /// 本地文件或目录（需用户确认后交给系统打开）
    LocalPath { path: PathBuf },
    /// 相对路径但当前文档尚未保存，缺少解析基准目录
    RelativeWithoutBase { raw: String },
    /// 不支持的协议或危险链接（保留原文，不打开）
    Unsafe { raw: String },
    /// 空链接/含控制字符等非法值
    Invalid { detail: String },
}

/// 外部资源打开类型（T38 确认窗口显示用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkOpenKind {
    Url,
    LocalPath,
}

/// 打开外部资源前的确认状态（T38）：确认前不启动浏览器/系统程序。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingLinkOpen {
    pub(crate) kind: LinkOpenKind,
    /// 节点上记录的原始链接文本
    pub(crate) raw: String,
    /// 将打开的目标（URL 或解析后的绝对路径，显示用）
    pub(crate) target: String,
    /// 本地资源路径（URL 为 None）
    pub(crate) path: Option<PathBuf>,
}

/// 节点链接管理窗口状态（T38）。
#[derive(Clone, Debug, Default)]
pub(crate) struct LinkEditorState {
    pub(crate) id: NodeId,
    pub(crate) new_link: String,
    pub(crate) target_filter: String,
    pub(crate) status: String,
}

/// 箭头编辑窗口状态（T39）：表单文本与目标信息。
#[derive(Clone, Debug, Default)]
pub(crate) struct ArrowEditorState {
    pub(crate) from: NodeId,
    pub(crate) index: usize,
    pub(crate) start_arrow: String,
    pub(crate) end_arrow: String,
    pub(crate) color: String,
    pub(crate) shape: String,
    pub(crate) start_inclination: String,
    pub(crate) end_inclination: String,
    pub(crate) status: String,
}

/// 属性编辑器界面状态（T40）：新增/更新属性、行内编辑与批量赋值输入。
#[derive(Default)]
pub(crate) struct AttributeEditor {
    /// 当前行内编辑输入对应的节点；切换选区时清理行内编辑草稿
    pub(crate) node: Option<NodeId>,
    /// 新增/更新属性行的输入
    pub(crate) new_key: String,
    pub(crate) new_value: String,
    pub(crate) policy: AttributeDuplicatePolicy,
    /// 正在行内编辑的属性行下标与草稿
    pub(crate) edit_index: Option<usize>,
    pub(crate) edit_key: String,
    pub(crate) edit_value: String,
    /// 批量赋值输入（应用到当前选区节点）
    pub(crate) batch_key: String,
    pub(crate) batch_value: String,
    pub(crate) batch_policy: AttributeDuplicatePolicy,
    /// N-04：属性管理器窗口状态（随文档保存/重置）
    pub(crate) manager: AttributeManagerState,
}

/// 属性管理器窗口状态（N-04）：新增/选中属性名、重命名与新增允许值输入。
#[derive(Clone, Debug, Default)]
pub(crate) struct AttributeManagerState {
    /// 窗口是否打开
    pub(crate) open: bool,
    /// 新增属性名输入
    pub(crate) new_name: String,
    /// 当前选中的属性名（用于重命名与编辑允许值）
    pub(crate) selected: Option<String>,
    /// 选中属性名的新名称输入
    pub(crate) rename_to: String,
    /// 新增允许值输入
    pub(crate) new_value: String,
}

/// 条件过滤面板与当前生效状态（T23）。
#[derive(Default)]
pub(crate) struct FilterState {
    /// 过滤窗口是否打开
    pub(crate) open: bool,
    /// 是否已应用过滤（仅显示匹配项及祖先）
    pub(crate) active: bool,
    /// 条件组合逻辑（AND / OR）
    pub(crate) logic: FilterLogic,
    /// 待应用/已应用的条件列表
    pub(crate) conditions: Vec<FilterCondition>,
    /// 最近一次应用的匹配节点（先序文档顺序）
    pub(crate) matches: Vec<NodeId>,
    /// 预设名称输入框
    pub(crate) preset_name: String,
    /// 整体取反（NOT 整个 AND/OR 结果；V-01）
    pub(crate) negate: bool,
    /// 同时显示匹配节点的后代（V-01，FreeMind Show Descendants）
    pub(crate) show_descendants: bool,
    /// 过滤视图临时展开过滤祖先/过滤节点（V-01；仅视图，不改文档折叠）
    pub(crate) unfold_ancestors: bool,
    /// 最近一次应用过滤时的选区快照（供“当前选区/选中节点”条件使用；V-01）
    pub(crate) selection: Vec<NodeId>,
}

/// 有损保存待确认状态：保存前展示风险，默认不覆盖原文件。
#[derive(Clone)]
pub(crate) struct PendingSave {
    /// 本次请求写入的目标路径（保存或另存为）
    pub(crate) path: PathBuf,
    /// 汇总后的风险列表（说明类 + 数量）
    pub(crate) risks: Vec<SaveRisk>,
    /// 是否由显式“另存为”触发（是则不再提供“另存为副本”按钮）
    pub(crate) from_save_as: bool,
}

/// “删除但保留孩子”待确认状态（T18）：仅当删除会影响引用时弹出。
#[derive(Clone, Debug)]
pub(crate) struct PendingKeepDelete {
    pub(crate) id: NodeId,
    pub(crate) text: String,
    /// 其它节点指向该节点的箭头链接数（删除时移除）
    pub(crate) incoming_arrows: usize,
    /// 该节点自身的箭头链接数（随节点移除）
    pub(crate) outgoing_arrows: usize,
    /// 其它节点 `LINK="#ID"` 指向该节点的数量（不会自动改写）
    pub(crate) link_refs: usize,
}

/// 合并相邻同级节点的预览/执行计划（T17）。
///
/// 当多个节点都带备注时先展示 `note`/文本等预览，确认后再执行；
/// 无备注冲突时直接按计划合并。
#[derive(Clone, Debug)]
pub(crate) struct MergePlan {
    pub(crate) run: Vec<NodeId>,
    pub(crate) survivor: NodeId,
    pub(crate) text: String,
    pub(crate) note: Option<String>,
    pub(crate) note_html: Option<String>,
    pub(crate) note_sources: usize,
    pub(crate) note_formatting_lost: bool,
    pub(crate) children_added: usize,
    pub(crate) arrows_added: usize,
    pub(crate) attributes_added: usize,
    pub(crate) extra_attributes_added: usize,
    pub(crate) extra_xml_added: usize,
    /// 合并后保留的唯一 LINK；多个不同链接在规划阶段拒绝
    pub(crate) unique_link: Option<String>,
}

/// 当前文件在磁盘上的已知内容指纹（T12）。
#[derive(Clone, Debug)]
pub(crate) struct DiskState {
    pub(crate) path: PathBuf,
    pub(crate) hash: u64,
}

/// 保存前发现的外部冲突，等待用户选择重新加载/另存为/取消（T12）。
#[derive(Clone, Debug, Default)]
pub(crate) struct PendingConflict {
    pub(crate) path: PathBuf,
    /// 文件内容被外部改写
    pub(crate) changed: bool,
    /// 文件被外部删除或移走
    pub(crate) deleted: bool,
    /// 另一 freemind-rs 实例正在编辑该文件
    pub(crate) other_instance: bool,
}

/// 草稿来源（T13）：用于区分已命名文件、未命名文档与旧版无来源备份。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DraftSource {
    Named(PathBuf),
    Unnamed,
    Unknown,
}

impl DraftSource {
    /// 列表中显示的短标签（文件名/未命名/来源未知）。
    pub(crate) fn short_label(&self) -> String {
        match self {
            DraftSource::Named(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| crate::i18n::trc("已命名文件").to_string()),
            DraftSource::Unnamed => crate::i18n::trc("未命名文档").to_string(),
            DraftSource::Unknown => crate::i18n::trc("来源未知").to_string(),
        }
    }

    /// 详情中的完整来源说明。
    pub(crate) fn detail_label(&self) -> String {
        match self {
            DraftSource::Named(p) => crate::ui_fmt!("来源：{}", p.display()),
            DraftSource::Unnamed => crate::i18n::trc("来源：未命名文档").to_string(),
            DraftSource::Unknown => {
                crate::i18n::trc("来源：未知（旧备份，无来源信息）").to_string()
            }
        }
    }
}

/// 一个可恢复的备份/草稿文件（T13）。
#[derive(Clone, Debug)]
pub(crate) struct DraftEntry {
    pub(crate) path: PathBuf,
    pub(crate) source: DraftSource,
    pub(crate) modified: SystemTime,
    pub(crate) modified_label: String,
    /// 根节点起前几个非空节点文字的预览；无效文件为错误说明。
    pub(crate) preview: String,
    pub(crate) nodes: usize,
    pub(crate) valid: bool,
    /// 草稿内容哈希（用于“忽略/稍后处理”后跨启动不再重复提醒）。
    pub(crate) hash: u64,
}

impl DraftEntry {
    /// 备份文件名（用于列表展示）。
    pub(crate) fn file_label(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.display().to_string())
    }

    /// 来源完整说明（用于详情展示）。
    pub(crate) fn source_label(&self) -> String {
        self.source.detail_label()
    }
}

/// 启动时草稿恢复窗口的状态（T13）。
#[derive(Clone, Debug)]
pub(crate) struct DraftRecovery {
    pub(crate) entries: Vec<DraftEntry>,
    pub(crate) selected: usize,
    pub(crate) message: String,
}

/// 启动时非模态的草稿提醒（不打断进入画布；点击“查看”才打开恢复窗口）。
#[derive(Clone, Debug)]
pub(crate) struct DraftNotice {
    pub(crate) entries: Vec<DraftEntry>,
}

/// 历史版本对比出的变更类型（T14）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HistoryKind {
    Added,
    Deleted,
    Modified,
    Moved,
}

impl HistoryKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            HistoryKind::Added => crate::i18n::trc("新增"),
            HistoryKind::Deleted => crate::i18n::trc("删除"),
            HistoryKind::Modified => crate::i18n::trc("修改"),
            HistoryKind::Moved => crate::i18n::trc("移动"),
        }
    }
}

/// 历史版本对比中的一项变更（按稳定 ID 对比；T14）。
#[derive(Clone, Debug)]
pub(crate) struct HistoryChange {
    pub(crate) kind: HistoryKind,
    pub(crate) id: String,
    pub(crate) text: String,
    pub(crate) detail: String,
    /// 是否可恢复；新增节点与根节点不可恢复
    pub(crate) restorable: bool,
}

/// 一个由本应用生成的历史版本文件（带 `kind=history` 元数据；T14）。
#[derive(Clone, Debug)]
pub(crate) struct HistoryVersion {
    pub(crate) path: PathBuf,
    pub(crate) modified_label: String,
    pub(crate) nodes: usize,
    pub(crate) valid: bool,
}

/// 历史版本窗口状态（T14）。
#[derive(Clone, Debug)]
pub(crate) struct HistoryView {
    pub(crate) source: Option<PathBuf>,
    pub(crate) versions: Vec<HistoryVersion>,
    pub(crate) selected: usize,
    pub(crate) changes: Vec<HistoryChange>,
    pub(crate) diff_for: Option<PathBuf>,
    pub(crate) selected_change: Option<usize>,
    pub(crate) message: String,
    /// 计算变更列表时的 `map_rev`，窗口打开期间文档变化后据此刷新
    pub(crate) diff_map_rev: u64,
}

/// 查找条件指纹（T22）：任一字段变化都需要恢复临时折叠并重新搜索。
#[derive(Clone, PartialEq, Eq)]
struct SearchKey {
    /// 去掉首尾空白后的查询文本
    query: String,
    scope: SearchScope,
    range: SearchRange,
    case_sensitive: bool,
    regex: bool,
    /// T72：拼音匹配开关
    pinyin: bool,
    /// T72：简繁匹配开关
    traditional: bool,
    /// T72：结果自然排序开关
    natural_sort: bool,
    /// 实际生效的分支根（仅当前分支范围有效）
    branch_root: Option<NodeId>,
}

/// 搜索/替换栏状态（`Ctrl+F` 查找、`Ctrl+H` 查找替换；T06/T22）。
pub(crate) struct SearchState {
    pub(crate) open: bool,
    pub(crate) query: String,
    pub(crate) matches: Vec<NodeId>,
    pub(crate) current: usize,
    pub(crate) focus_input: bool,
    /// 替换为文本（T06）
    pub(crate) replace: String,
    /// 是否展开替换行（`Ctrl+H` 打开，T06）
    pub(crate) replace_open: bool,
    /// 查找/替换范围（T06）
    pub(crate) scope: SearchScope,
    /// 当前替换命中富文本标题/备注，等待用户再次确认降级（T02/T06）
    pub(crate) confirm_lossy: bool,
    /// 当前范围下的总命中次数（同一节点多处分别计数，T06）
    pub(crate) occurrences: usize,
    /// 查找范围：整图或当前分支（T22）
    pub(crate) range: SearchRange,
    /// 是否区分大小写（T22）
    pub(crate) case_sensitive: bool,
    /// 是否按正则表达式匹配（T22）
    pub(crate) regex: bool,
    /// T72：是否启用拼音（全拼 + 首字母）匹配；默认开启
    pub(crate) pinyin: bool,
    /// T72：是否启用可选简繁匹配；默认关闭
    pub(crate) traditional: bool,
    /// T72：是否按标题自然排序结果；默认关闭（保持文档顺序）
    pub(crate) natural_sort: bool,
    /// 当前结果对应的分支根（仅当前分支范围有效；T22）
    pub(crate) branch_root: Option<NodeId>,
    /// 非法正则等查找错误提示（T22）
    pub(crate) error: Option<String>,
    /// 是否展开结果列表（T22）
    pub(crate) show_results: bool,
    /// 结果列表标签（标题 + 祖先路径；与 matches 等长；T22）
    pub(crate) labels: Vec<String>,
    /// 与 matches 等长：该节点是否仅备注命中（T22）
    pub(crate) note_only: Vec<bool>,
    /// 搜索临时展开的折叠祖先（节点 id, 搜索前是否折叠；T22），用于恢复
    pub(crate) fold_backup: Vec<(NodeId, bool)>,
    /// 下一次绘制结果列表时滚动到当前项（T22）
    pub(crate) scroll_to_current: bool,
    /// 上次刷新时的主选，用于识别用户主选变化并更新分支范围（T22）
    pub(crate) last_primary: Option<NodeId>,
    /// 上次搜索实际采用的条件指纹（T22）
    applied: Option<SearchKey>,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            matches: Vec::new(),
            current: 0,
            focus_input: false,
            replace: String::new(),
            replace_open: false,
            scope: SearchScope::default(),
            confirm_lossy: false,
            occurrences: 0,
            range: SearchRange::default(),
            case_sensitive: false,
            regex: false,
            pinyin: true,
            traditional: false,
            natural_sort: false,
            branch_root: None,
            error: None,
            show_results: true,
            labels: Vec::new(),
            note_only: Vec::new(),
            fold_backup: Vec::new(),
            scroll_to_current: false,
            last_primary: None,
            applied: None,
        }
    }
}

/// 方向键导航方向。
#[derive(Clone, Copy, Debug)]
pub(crate) enum NavDir {
    Up,
    Down,
    Left,
    Right,
}

/// 导出类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExportKind {
    Png,
    Jpeg,
    Svg,
    Pdf,
    Opml,
    Markdown,
    Html,
}

/// 导出类型对应的保存对话框标题、扩展名与默认文件名（T55/T56）。
fn export_kind_meta(kind: ExportKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        ExportKind::Svg => (
            crate::i18n::trc("SVG 矢量图"),
            "svg",
            crate::i18n::trc("思维导图.svg"),
        ),
        ExportKind::Pdf => (
            crate::i18n::trc("PDF 文档（矢量）"),
            "pdf",
            crate::i18n::trc("思维导图.pdf"),
        ),
        ExportKind::Opml => (
            crate::i18n::trc("OPML 大纲"),
            "opml",
            crate::i18n::trc("思维导图.opml"),
        ),
        ExportKind::Markdown => (
            crate::i18n::trc("Markdown 文档"),
            "md",
            crate::i18n::trc("思维导图.md"),
        ),
        ExportKind::Png => (
            crate::i18n::trc("PNG 图片"),
            "png",
            crate::i18n::trc("思维导图.png"),
        ),
        ExportKind::Jpeg => (
            crate::i18n::trc("JPEG 图片"),
            "jpg",
            crate::i18n::trc("思维导图.jpg"),
        ),
        ExportKind::Html => (
            crate::i18n::trc("离线 HTML 网页"),
            "html",
            crate::i18n::trc("思维导图.html"),
        ),
    }
}

/// 导出设置窗口状态（T55/T56）：在真正选择保存路径之前统一收集范围、折叠、备注与位图参数。
#[derive(Clone, Debug)]
pub(crate) struct ExportDialogState {
    /// 导出格式
    pub(crate) kind: ExportKind,
    /// 仅导出当前选中分支（导出时按主选节点解析）
    pub(crate) branch_only: bool,
    /// 保持当前折叠（true）或全部展开（false，默认）
    pub(crate) current_fold: bool,
    /// 是否包含备注（大纲备注、备注徽标与 SVG/位图备注附录）
    pub(crate) include_notes: bool,
    /// 位图：按倍率导出时使用（默认 2 倍）
    pub(crate) scale: f32,
    /// 位图：指定输出宽度（像素）；与 height_px 互斥，优先于 scale
    pub(crate) width_px: Option<u32>,
    /// 位图：指定输出高度（像素）；优先于 scale
    pub(crate) height_px: Option<u32>,
    /// 位图：透明背景（仅 PNG 生效；JPEG 以白色合成）
    pub(crate) transparent: bool,
}

impl ExportDialogState {
    /// 默认：全图、全部展开、包含备注；位图按 2 倍、不透明。
    pub(crate) fn new(kind: ExportKind) -> Self {
        Self {
            kind,
            branch_only: false,
            current_fold: false,
            include_notes: true,
            scale: 2.0,
            width_px: None,
            height_px: None,
            transparent: false,
        }
    }
}

/// T59 打印预览缓存：分页计划 + 每页真实缩略图纹理。
///
/// 仅当文档修订号、布局修订号或打印设置变化时重建；预览页数与输出页数来自同一份分页计划。
pub(crate) struct PrintPreviewCache {
    /// 生成缓存时的签名（文档/布局修订号 + 打印设置 + 主题）。
    pub(crate) signature: u64,
    /// 分页计划；生成失败时为 None。
    pub(crate) plan: Option<PrintPlan>,
    /// 每页缩略图纹理（与分页计划页序一一对应）。
    pub(crate) textures: Vec<egui::TextureHandle>,
    /// 预览生成失败时的说明（例如页数过多、边距过大）。
    pub(crate) error: Option<String>,
}

/// T59/T60 打印预览与系统打印窗口状态（保存在 [`FreemindApp`]）。
pub(crate) struct PrintDialogState {
    /// 纸张、方向、边距与分页设置。
    pub(crate) options: PrintOptions,
    /// 页码范围文本（空 = 全部；支持 `1-3,5`）。
    pub(crate) range: String,
    /// 输出目标：false = 打印到文件（虚拟打印），true = 发送到系统打印机。
    pub(crate) to_printer: bool,
    /// 已枚举到的系统打印设备（Windows 来自 winspool；Linux/macOS 来自 CUPS `lpstat`）。
    pub(crate) printers: Vec<String>,
    /// 当前选中的打印设备。
    pub(crate) printer: Option<String>,
    /// 设备枚举的可读诊断（T60 Unix：无 CUPS 命令、无队列、无默认队列等；Windows 为 None）。
    pub(crate) printer_issue: Option<String>,
    /// 预览缓存。
    pub(crate) preview: Option<PrintPreviewCache>,
    /// 最近一次校验/执行失败的原因（中文，显示时按界面语言翻译）。
    pub(crate) error: Option<String>,
}

impl PrintDialogState {
    /// 应用一次系统打印设备枚举报告（T60）。
    ///
    /// 选择规则：保留仍然存在的当前选择；否则采用报告中的默认设备（且确实在列表中）；
    /// 再否则采用第一个可用设备；没有设备时清空选择。诊断文字同步更新，供“刷新设备”后显示。
    pub(crate) fn apply_printer_report(&mut self, report: crate::print::PrinterReport) {
        let keep = self
            .printer
            .as_ref()
            .filter(|p| report.printers.iter().any(|name| name == *p))
            .cloned();
        let default = report
            .default
            .as_ref()
            .filter(|d| report.printers.iter().any(|name| name == *d))
            .cloned();
        self.printer = keep
            .or(default)
            .or_else(|| report.printers.first().cloned());
        self.printers = report.printers;
        self.printer_issue = report.issue;
    }
}

/// 导入类型。
#[derive(Clone, Copy, Debug)]
pub(crate) enum ImportKind {
    Markdown,
    Opml,
    Json,
    Csv,
    Txt,
    Html,
    Directory,
    Xmind,
}

/// T52：目录树导入预览对话框状态（存放在 egui 临时存储中，避免改动 FreemindApp
/// 字段布局及画布测试的构造辅助函数）。
#[derive(Clone, Debug)]
pub(crate) struct DirImportDialog {
    pub(crate) path: PathBuf,
    pub(crate) options: import::DirImportOptions,
    pub(crate) plan: import::DirectoryPlan,
    pub(crate) error: Option<String>,
}

/// T52：文本/HTML 导入种类（编码失败重试时需要知道解析器）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextImportKind {
    Txt,
    Html,
}

/// T52：编码识别失败后等待用户“取消”或“强制有损导入”的状态。
#[derive(Clone, Debug)]
pub(crate) struct PendingTextDecode {
    pub(crate) path: PathBuf,
    pub(crate) bytes: Vec<u8>,
    pub(crate) kind: TextImportKind,
    pub(crate) reason: String,
}

/// T54：XMind 多画布选择与导入预览/报告状态（同样存放在 egui 临时存储中）。
#[derive(Clone, Debug)]
pub(crate) struct XmindDialog {
    pub(crate) path: PathBuf,
    pub(crate) bytes: Vec<u8>,
    pub(crate) sheets: Vec<import::XmindSheetInfo>,
    pub(crate) selected: usize,
    /// 已解析好、等待用户确认的导图与报告；None 表示仍在选择画布。
    pub(crate) preview: Option<import::XmindImport>,
    pub(crate) error: Option<String>,
}

const DIR_IMPORT_DIALOG_KEY: &str = "freemind-rs.import.dir-dialog";
const TEXT_DECODE_DIALOG_KEY: &str = "freemind-rs.import.text-decode-dialog";
const XMIND_DIALOG_KEY: &str = "freemind-rs.import.xmind-dialog";

/// 读取 egui 临时存储中的导入对话框状态（按 Context 隔离）。
fn import_ctx_get<T: Clone + Send + Sync + 'static>(ctx: &Context, key: &str) -> Option<T> {
    ctx.data_mut(|d| d.get_temp::<Option<T>>(egui::Id::new(key)))
        .flatten()
}

/// 写入/清空 egui 临时存储中的导入对话框状态。
fn import_ctx_set<T: Clone + Send + Sync + 'static>(ctx: &Context, key: &str, value: Option<T>) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(key), value));
}

/// 取出并清空导入对话框状态。
fn import_ctx_take<T: Clone + Send + Sync + 'static>(ctx: &Context, key: &str) -> Option<T> {
    let value = import_ctx_get::<T>(ctx, key);
    import_ctx_set::<T>(ctx, key, None);
    value
}

/// T52：选择目录树导入的根目录。Android 暂无目录选择器，返回 None（不弹错误框）。
fn pick_directory_dialog() -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new().pick_folder()
    }
    #[cfg(target_os = "android")]
    {
        None
    }
}

/// 持久化偏好与最近打开的文件列表（零额外依赖的轻量纯文本存储）。
#[derive(Clone, Debug)]
pub(crate) struct AppPrefs {
    /// 界面深浅（T34 与导图主题分离；只影响编辑器界面）
    pub(crate) theme: ThemeMode,
    /// 导图主题（T34）：影响画布/导出的节点与连线配色，不影响界面深浅
    pub(crate) map_theme: MapTheme,
    /// 自定义导图主题颜色（T34）
    pub(crate) custom_map_theme: CustomMapTheme,
    pub(crate) layout_mode: LayoutMode,
    pub(crate) auto_wrap: bool,
    pub(crate) show_outline: bool,
    pub(crate) show_inspector: bool,
    pub(crate) show_minimap: bool,
    /// 画布点阵背景开关：开启后在画布绘制低对比世界坐标点阵，增强平移/缩放空间感。
    pub(crate) show_dot_grid: bool,
    /// 滚轮操作习惯：false = 滚轮缩放（默认）；true = 滚轮平移、Ctrl/Cmd + 滚轮缩放。
    pub(crate) wheel_pan: bool,
    /// 滚轮缩放灵敏度（每单位滚动的指数系数，默认 0.0010；越大越快）。
    pub(crate) wheel_zoom_sensitivity: f32,
    /// 已忽略的草稿内容哈希（忽略/稍后处理后，后续启动不再弹出提醒）。
    pub(crate) ignored_drafts: Vec<u64>,
    /// 上次窗口位置与尺寸（逻辑点）；None 表示没有保存过。
    pub(crate) window_x: Option<f32>,
    pub(crate) window_y: Option<f32>,
    pub(crate) window_w: Option<f32>,
    pub(crate) window_h: Option<f32>,
    pub(crate) window_maximized: bool,
    /// 缩略图智能显隐：导图完整落在当前视口内时自动收起为右下角小按钮，超出视口时自动展开。
    pub(crate) minimap_auto_hide: bool,
    /// 缩略图是否被用户手动收起为右下角小胶囊（持久化；默认收起，悬停可临时展开）。
    pub(crate) minimap_collapsed: bool,
    /// 缩略图相对默认右下角位置的偏移（向右上方向拖动时增大；持久化）。
    pub(crate) minimap_dx: f32,
    pub(crate) minimap_dy: f32,
    /// 是否已完成首次启动引导展示（首次启动显示教学节点，之后新建默认给干净的中心主题）。
    pub(crate) welcome_shown: bool,
    /// 常驻富文本备注面板是否展开（T28；可随时收起）
    pub(crate) show_notes_panel: bool,
    /// 历史快照自动记录间隔（秒；T14）
    pub(crate) history_interval_secs: u64,
    /// 每个来源文件保留的历史版本上限（T14）
    pub(crate) history_limit: usize,
    pub(crate) recent_files: Vec<PathBuf>,
    /// 收藏的文件路径（T25：收藏最近文件）。与最近列表分开保存，不受最近记录清理影响。
    pub(crate) favorite_files: Vec<PathBuf>,
    /// 保存的条件过滤预设（T23）
    pub(crate) filter_presets: Vec<FilterPreset>,
    /// 只读模式（T47）：开启后禁止修改文档、撤销重做与保存，视图/搜索/导航仍可用。
    pub(crate) read_only: bool,
    /// 界面语言（T73）：跟随系统 / 简体中文 / English；只影响界面文本，不进入文档。
    pub(crate) language: Language,
    /// T61：用户自定义快捷键覆盖（命令 → 单一组合；覆盖替换该命令全部默认别名）。
    /// 读取时校验命令键与组合语法，非法项忽略并回退该命令默认绑定。
    pub(crate) key_bindings: BTreeMap<CommandId, Shortcut>,
    /// T62：节点默认字号（主节点/一级分支/其余节点按固定差值推导，见 `layout_style`）。
    pub(crate) node_font_size: f32,
    /// T62：界面（菜单/面板/弹窗）正文基准字号。
    pub(crate) ui_font_size: f32,
    /// T62：长文本自动折行的最大像素宽度（`auto_wrap` 开启时生效）。
    pub(crate) wrap_width: f32,
    /// T62：未保存修改的静默草稿备份间隔（秒）。
    pub(crate) autosave_interval_secs: u64,
    /// 偏好保存路径覆盖（测试/便携场景；不写入偏好文件本身）。
    pub(crate) config_path_override: Option<PathBuf>,
}

impl Default for AppPrefs {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Light,
            map_theme: MapTheme::Classic,
            custom_map_theme: CustomMapTheme::default(),
            layout_mode: LayoutMode::MindMap,
            auto_wrap: true,
            show_outline: false,
            show_inspector: false,
            show_minimap: true,
            show_dot_grid: true,
            wheel_pan: false,
            wheel_zoom_sensitivity: 0.0010,
            ignored_drafts: Vec::new(),
            window_x: None,
            window_y: None,
            window_w: None,
            window_h: None,
            window_maximized: false,
            minimap_auto_hide: true,
            minimap_collapsed: true,
            minimap_dx: 0.0,
            minimap_dy: 0.0,
            welcome_shown: false,
            show_notes_panel: false,
            history_interval_secs: 300,
            history_limit: 30,
            recent_files: Vec::new(),
            favorite_files: Vec::new(),
            filter_presets: Vec::new(),
            read_only: false,
            language: Language::System,
            key_bindings: BTreeMap::new(),
            node_font_size: 13.0,
            ui_font_size: 14.0,
            wrap_width: 280.0,
            autosave_interval_secs: 120,
            config_path_override: None,
        }
    }
}

/// 启动前从偏好文件读取的窗口几何（位置、尺寸为逻辑点；不写盘、不修改偏好）。
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SavedWindowGeometry {
    pub(crate) pos: Option<[f32; 2]>,
    pub(crate) size: Option<[f32; 2]>,
    pub(crate) maximized: bool,
}

/// 读取上次保存的窗口几何（窗口尚未创建时由桌面入口调用）。
pub(crate) fn saved_window_geometry() -> SavedWindowGeometry {
    let mut out = SavedWindowGeometry::default();
    let Some(path) = AppPrefs::config_path() else {
        return out;
    };
    let Ok(content) = std::fs::read_to_string(path) else {
        return out;
    };
    let (prefs, _) = AppPrefs::from_text_report(&content);
    if let (Some(x), Some(y)) = (prefs.window_x, prefs.window_y) {
        out.pos = Some([x, y]);
    }
    if let (Some(w), Some(h)) = (prefs.window_w, prefs.window_h) {
        out.size = Some([w, h]);
    }
    out.maximized = prefs.window_maximized;
    out
}

impl AppPrefs {
    /// 配置目录：Windows 为 `%APPDATA%\freemind-rs`，其它平台为 `$XDG_CONFIG_HOME` 或 `~/.config`。
    pub(crate) fn config_dir() -> Option<PathBuf> {
        #[cfg(windows)]
        let base = std::env::var_os("APPDATA").map(PathBuf::from);
        #[cfg(not(windows))]
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
        base.map(|b| b.join("freemind-rs"))
    }

    fn config_path() -> Option<PathBuf> {
        Self::config_dir().map(|d| d.join("prefs.txt"))
    }

    /// 会话文件路径（T25）：记录标签页顺序、固定状态、活动标签页与各页视图。
    fn session_path() -> Option<PathBuf> {
        Self::config_dir().map(|d| d.join("session.json"))
    }

    /// 读取偏好并返回坏配置问题列表（T62）。
    ///
    /// - 缺失文件：静默使用默认值；
    /// - 无法读取（权限/编码损坏）：回退默认值并报告问题；
    /// - 单项无效：该项回退默认值并记录问题，其余有效项照常生效。
    pub(crate) fn load_with_issues() -> (Self, Vec<String>) {
        match Self::config_path() {
            Some(path) => Self::load_from(&path),
            None => (Self::default(), Vec::new()),
        }
    }

    /// T73：预读偏好中的界面语言，使配置问题提示在首次解析时就使用目标语言。
    fn peek_language(content: &str) -> Language {
        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(value) = trimmed.strip_prefix("language=") {
                return Language::parse(value.trim());
            }
        }
        Language::System
    }

    /// 从指定路径读取偏好（测试与 `load_with_issues` 共用）。
    fn load_from(path: &Path) -> (Self, Vec<String>) {
        match std::fs::read_to_string(path) {
            Ok(content) => {
                // T73：先按偏好语言初始化翻译上下文，再生成坏配置问题列表。
                let lang = Self::peek_language(&content);
                crate::i18n::set_current(lang.resolve(crate::i18n::system_locale()));
                Self::from_text_report(&content)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Self::default(), Vec::new()),
            Err(e) => (
                Self::default(),
                vec![crate::ui_fmt!(
                    "无法读取偏好文件 {}：{e}（已回退默认值）",
                    path.display()
                )],
            ),
        }
    }

    /// 从偏好文本解析；未知键忽略，越界的历史配置钳制到允许范围（T14）。
    #[cfg(test)]
    fn from_text(content: &str) -> Self {
        Self::from_text_report(content).0
    }

    /// 从偏好文本解析并报告坏配置（T62）：无效项回退默认值，其余项保留。
    ///
    /// - 未知键（如未来版本新增的键）静默忽略，保持前向兼容；
    /// - 布尔/枚举/数值/快捷键语法无效：记录问题并保留默认；
    /// - 越界数值：钳制到允许范围（不视为坏配置）；
    /// - 快捷键覆盖与其它命令冲突：仍记录覆盖但报告冲突，冲突组合不会执行。
    fn from_text_report(content: &str) -> (Self, Vec<String>) {
        let mut prefs = Self::default();
        let mut issues: Vec<String> = Vec::new();
        for line in content.lines() {
            let line_trimmed = line.trim();
            if line_trimmed.is_empty() || line_trimmed.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                issues.push(crate::ui_fmt!("无法解析的配置行：{line_trimmed}（已忽略）"));
                continue;
            };
            let value = v.trim();
            // 布尔值只接受 true/false，避免拼写错误被当作 true。
            let parse_bool = |value: &str| -> Option<bool> {
                match value {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                }
            };
            match k.trim() {
                "map_theme" => match MapTheme::from_id(value) {
                    Some(theme) => prefs.map_theme = theme,
                    None => issues.push(crate::ui_fmt!(
                        "导图主题配置无效：{value}（已回退默认主题）"
                    )),
                },
                "map_custom_bg" => match theme::normalize_color_input(value) {
                    Some(hex) => prefs.custom_map_theme.background = hex,
                    None => issues.push(crate::ui_fmt!("自定义背景色无效：{value}（已回退默认）")),
                },
                "map_custom_root" => match theme::normalize_color_input(value) {
                    Some(hex) => prefs.custom_map_theme.root_fill = hex,
                    None => {
                        issues.push(crate::ui_fmt!("自定义根节点色无效：{value}（已回退默认）"))
                    }
                },
                "map_custom_accent" => match theme::normalize_color_input(value) {
                    Some(hex) => prefs.custom_map_theme.accent = hex,
                    None => issues.push(crate::ui_fmt!("自定义强调色无效：{value}（已回退默认）")),
                },
                "theme" => match value {
                    "dark" => prefs.theme = ThemeMode::Dark,
                    "light" => prefs.theme = ThemeMode::Light,
                    other => issues.push(crate::ui_fmt!(
                        "主题配置无效：{other}（应为 light/dark，已回退浅色）"
                    )),
                },
                "layout" => match value {
                    "logic" => prefs.layout_mode = LayoutMode::LogicRight,
                    "mindmap" => prefs.layout_mode = LayoutMode::MindMap,
                    other => issues.push(crate::ui_fmt!(
                        "布局配置无效：{other}（应为 mindmap/logic，已回退双向思维导图）"
                    )),
                },
                "auto_wrap" => match parse_bool(value) {
                    Some(b) => prefs.auto_wrap = b,
                    None => issues.push(crate::ui_fmt!("自动折行配置无效：{value}（已回退默认）")),
                },
                "show_outline" => match parse_bool(value) {
                    Some(b) => prefs.show_outline = b,
                    None => issues.push(crate::ui_fmt!("大纲面板配置无效：{value}（已回退默认）")),
                },
                "show_inspector" => match parse_bool(value) {
                    Some(b) => prefs.show_inspector = b,
                    None => issues.push(crate::ui_fmt!("属性面板配置无效：{value}（已回退默认）")),
                },
                "show_minimap" => match parse_bool(value) {
                    Some(b) => prefs.show_minimap = b,
                    None => issues.push(crate::ui_fmt!("缩略图配置无效：{value}（已回退默认）")),
                },
                "show_dot_grid" => match parse_bool(value) {
                    Some(b) => prefs.show_dot_grid = b,
                    None => issues.push(crate::ui_fmt!("画布点阵配置无效：{value}（已回退默认）")),
                },
                "wheel_pan" => match parse_bool(value) {
                    Some(b) => prefs.wheel_pan = b,
                    None => issues.push(crate::ui_fmt!("滚轮模式配置无效：{value}（已回退默认）")),
                },
                "wheel_zoom_sensitivity" => match value.parse::<f32>() {
                    Ok(v) if v.is_finite() => {
                        prefs.wheel_zoom_sensitivity = v.clamp(0.0003, 0.0035);
                    }
                    _ => issues.push(crate::ui_fmt!("滚轮缩放灵敏度无效：{value}（已回退默认）")),
                },
                "ignored_draft" => {
                    if let Ok(hash) = value.parse::<u64>() {
                        if !prefs.ignored_drafts.contains(&hash) {
                            prefs.ignored_drafts.push(hash);
                        }
                    }
                }
                "window_x" => {
                    if let Ok(v) = value.parse::<f32>() {
                        if v.is_finite() {
                            prefs.window_x = Some(v.clamp(-100_000.0, 100_000.0));
                        }
                    }
                }
                "window_y" => {
                    if let Ok(v) = value.parse::<f32>() {
                        if v.is_finite() {
                            prefs.window_y = Some(v.clamp(-100_000.0, 100_000.0));
                        }
                    }
                }
                "window_w" => {
                    if let Ok(v) = value.parse::<f32>() {
                        if v.is_finite() {
                            prefs.window_w = Some(v.clamp(720.0, 10_000.0));
                        }
                    }
                }
                "window_h" => {
                    if let Ok(v) = value.parse::<f32>() {
                        if v.is_finite() {
                            prefs.window_h = Some(v.clamp(480.0, 10_000.0));
                        }
                    }
                }
                "window_maximized" => {
                    if let Some(b) = parse_bool(value) {
                        prefs.window_maximized = b;
                    }
                }
                "minimap_auto_hide" => match parse_bool(value) {
                    Some(b) => prefs.minimap_auto_hide = b,
                    None => issues.push(crate::ui_fmt!(
                        "缩略图自动收起配置无效：{value}（已回退默认）"
                    )),
                },
                "minimap_collapsed" => match parse_bool(value) {
                    Some(b) => prefs.minimap_collapsed = b,
                    None => issues.push(crate::ui_fmt!(
                        "缩略图收起状态配置无效：{value}（已回退默认）"
                    )),
                },
                "minimap_dx" => {
                    if let Ok(v) = value.parse::<f32>() {
                        if v.is_finite() {
                            prefs.minimap_dx = v.clamp(0.0, 4000.0);
                        }
                    }
                }
                "minimap_dy" => {
                    if let Ok(v) = value.parse::<f32>() {
                        if v.is_finite() {
                            prefs.minimap_dy = v.clamp(0.0, 4000.0);
                        }
                    }
                }
                "welcome_shown" => {
                    if let Some(b) = parse_bool(value) {
                        prefs.welcome_shown = b;
                    }
                }
                "read_only" => match parse_bool(value) {
                    Some(b) => prefs.read_only = b,
                    None => issues.push(crate::ui_fmt!("只读模式配置无效：{value}（已回退默认）")),
                },
                "show_notes_panel" => match parse_bool(value) {
                    Some(b) => prefs.show_notes_panel = b,
                    None => issues.push(crate::ui_fmt!("备注面板配置无效：{value}（已回退默认）")),
                },
                // T73：界面语言解析（未知值回退跟随系统，不阻断其它偏好）。
                "language" => prefs.language = Language::parse(value),
                "history_interval_secs" => {
                    if let Ok(secs) = value.parse::<u64>() {
                        prefs.history_interval_secs = secs.clamp(1, 86_400);
                    } else {
                        issues.push(crate::ui_fmt!("历史快照间隔无效：{value}（已回退默认）"));
                    }
                }
                "history_limit" => {
                    if let Ok(limit) = value.parse::<usize>() {
                        prefs.history_limit = limit.clamp(1, 200);
                    } else {
                        issues.push(crate::ui_fmt!("历史版本上限无效：{value}（已回退默认）"));
                    }
                }
                "recent" => {
                    let p = PathBuf::from(value);
                    if !value.is_empty() && !prefs.recent_files.contains(&p) {
                        prefs.recent_files.push(p);
                    }
                }
                "favorite" => {
                    let p = PathBuf::from(value);
                    if !value.is_empty() && !prefs.favorite_files.contains(&p) {
                        prefs.favorite_files.push(p);
                    }
                }
                "filter_preset" => {
                    // T23：单行 JSON 预设；损坏/旧格式行忽略，不影响其它偏好。
                    if let Some(preset) = FilterPreset::from_json(value) {
                        if let Some(existing) = prefs
                            .filter_presets
                            .iter_mut()
                            .find(|p| p.name == preset.name)
                        {
                            *existing = preset;
                        } else {
                            prefs.filter_presets.push(preset);
                        }
                    } else {
                        issues.push(crate::i18n::trc("过滤预设损坏（已忽略该条）").to_string());
                    }
                }
                // T62：字体、折行、备份等可配置项。
                "node_font_size" => match value.parse::<f32>() {
                    Ok(size) if size.is_finite() => {
                        prefs.node_font_size = size.clamp(9.0, 28.0);
                    }
                    _ => issues.push(crate::ui_fmt!("节点字号无效：{value}（已回退默认 13）")),
                },
                "ui_font_size" => match value.parse::<f32>() {
                    Ok(size) if size.is_finite() => {
                        prefs.ui_font_size = size.clamp(11.0, 22.0);
                    }
                    _ => issues.push(crate::ui_fmt!("界面字号无效：{value}（已回退默认 14）")),
                },
                "wrap_width" => match value.parse::<f32>() {
                    Ok(width) if width.is_finite() => {
                        prefs.wrap_width = width.clamp(120.0, 1200.0);
                    }
                    _ => issues.push(crate::ui_fmt!("折行宽度无效：{value}（已回退默认 280）")),
                },
                "autosave_interval_secs" => match value.parse::<u64>() {
                    Ok(secs) => prefs.autosave_interval_secs = secs.clamp(5, 3600),
                    Err(_) => {
                        issues.push(crate::ui_fmt!("自动备份间隔无效：{value}（已回退默认）"))
                    }
                },
                other => {
                    // T61：`keybind.<命令键>=<组合键>`；未知命令与非法组合回退默认。
                    if let Some(command_key) = other.strip_prefix("keybind.") {
                        match CommandId::from_key(command_key) {
                            Some(id) => match Shortcut::parse(value) {
                                Ok(shortcut) => {
                                    prefs.key_bindings.insert(id, shortcut);
                                }
                                Err(e) => issues.push(crate::ui_fmt!(
                                    "快捷键配置无效（{}）：{e}（已回退默认）",
                                    command_key
                                )),
                            },
                            None => issues.push(crate::ui_fmt!(
                                "未知命令的快捷键配置：{command_key}（已忽略）"
                            )),
                        }
                    }
                    // 其余未知键静默忽略（前向兼容）。
                }
            }
        }
        prefs.recent_files.truncate(10);
        prefs.favorite_files.truncate(20);
        if prefs.ignored_drafts.len() > 128 {
            let drop_n = prefs.ignored_drafts.len() - 128;
            prefs.ignored_drafts.drain(0..drop_n);
        }
        // 快捷键冲突也作为坏配置提示；冲突组合由分发层拒绝执行。
        for conflict in prefs.conflicts() {
            let names = conflict
                .commands
                .iter()
                .map(|id| format!("“{}”", id.label()))
                .collect::<Vec<_>>()
                .join("、");
            issues.push(crate::ui_fmt!(
                "快捷键冲突：{} 同时绑定到 {names}（冲突组合不执行；可在首选项重置或修改）",
                conflict.shortcut.config_text()
            ));
        }
        (prefs, issues)
    }

    pub(crate) fn save(&self) {
        let Some(path) = self.config_path_override.clone().or_else(Self::config_path) else {
            return;
        };
        self.save_to(&path);
    }

    /// 原子写入指定偏好文件路径（测试与持久化共用）。
    fn save_to(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = write_file_atomic(path, self.to_text().as_bytes());
    }

    /// 序列化偏好文本（保存与 T14 往返测试共用）。
    fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "theme={}\n",
            if self.theme.is_dark() {
                "dark"
            } else {
                "light"
            }
        ));
        // T34：导图主题与界面深浅分开持久化；自定义颜色规范化保存。
        out.push_str(&format!("map_theme={}\n", self.map_theme.id()));
        out.push_str(&format!(
            "map_custom_bg={}\n",
            theme::normalize_color_input(&self.custom_map_theme.background)
                .unwrap_or_else(|| theme::to_hex(theme::CANVAS_BG))
        ));
        out.push_str(&format!(
            "map_custom_root={}\n",
            theme::normalize_color_input(&self.custom_map_theme.root_fill)
                .unwrap_or_else(|| theme::to_hex(theme::ROOT_FILL))
        ));
        out.push_str(&format!(
            "map_custom_accent={}\n",
            theme::normalize_color_input(&self.custom_map_theme.accent)
                .unwrap_or_else(|| theme::to_hex(theme::BRANCH_COLORS[0]))
        ));
        out.push_str(&format!(
            "layout={}\n",
            match self.layout_mode {
                LayoutMode::MindMap => "mindmap",
                LayoutMode::LogicRight => "logic",
            }
        ));
        out.push_str(&format!("auto_wrap={}\n", self.auto_wrap));
        out.push_str(&format!("show_outline={}\n", self.show_outline));
        out.push_str(&format!("show_inspector={}\n", self.show_inspector));
        out.push_str(&format!("show_minimap={}\n", self.show_minimap));
        out.push_str(&format!("show_dot_grid={}\n", self.show_dot_grid));
        out.push_str(&format!("wheel_pan={}\n", self.wheel_pan));
        out.push_str(&format!(
            "wheel_zoom_sensitivity={}\n",
            self.wheel_zoom_sensitivity
        ));
        for hash in self.ignored_drafts.iter().take(128) {
            out.push_str(&format!("ignored_draft={hash}\n"));
        }
        if let Some(x) = self.window_x {
            out.push_str(&format!("window_x={x}\n"));
        }
        if let Some(y) = self.window_y {
            out.push_str(&format!("window_y={y}\n"));
        }
        if let Some(w) = self.window_w {
            out.push_str(&format!("window_w={w}\n"));
        }
        if let Some(h) = self.window_h {
            out.push_str(&format!("window_h={h}\n"));
        }
        out.push_str(&format!("window_maximized={}\n", self.window_maximized));
        out.push_str(&format!("minimap_auto_hide={}\n", self.minimap_auto_hide));
        out.push_str(&format!("minimap_collapsed={}\n", self.minimap_collapsed));
        out.push_str(&format!("minimap_dx={}\n", self.minimap_dx));
        out.push_str(&format!("minimap_dy={}\n", self.minimap_dy));
        out.push_str(&format!("welcome_shown={}\n", self.welcome_shown));
        out.push_str(&format!("read_only={}\n", self.read_only));
        out.push_str(&format!("show_notes_panel={}\n", self.show_notes_panel));
        out.push_str(&format!("language={}\n", self.language.tag()));
        out.push_str(&format!(
            "history_interval_secs={}\n",
            self.history_interval_secs
        ));
        out.push_str(&format!("history_limit={}\n", self.history_limit));
        for p in self.recent_files.iter().take(10) {
            out.push_str(&format!("recent={}\n", p.display()));
        }
        for p in self.favorite_files.iter().take(20) {
            out.push_str(&format!("favorite={}\n", p.display()));
        }
        // T23：过滤预设按保存顺序写入，单行 JSON 避免破坏键值文本格式。
        for preset in &self.filter_presets {
            out.push_str(&format!("filter_preset={}\n", preset.to_json()));
        }
        // T62：字体、折行与备份配置。
        out.push_str(&format!("node_font_size={}\n", self.node_font_size));
        out.push_str(&format!("ui_font_size={}\n", self.ui_font_size));
        out.push_str(&format!("wrap_width={}\n", self.wrap_width));
        out.push_str(&format!(
            "autosave_interval_secs={}\n",
            self.autosave_interval_secs
        ));
        // T61：快捷键覆盖按命令表声明顺序写出，值使用跨平台规范写法（Ctrl/Alt）。
        for spec in commands::commands() {
            if let Some(shortcut) = self.key_bindings.get(&spec.id) {
                out.push_str(&format!(
                    "keybind.{}={}\n",
                    spec.key,
                    shortcut.config_text()
                ));
            }
        }
        out
    }

    /// T62：由偏好推导布局样式（节点字号与折行宽度）。
    ///
    /// 主节点字号 = 节点基准 + 5，一级分支 = 节点基准 + 1.5，其余 = 节点基准；
    /// 默认 13 时恰好为 18 / 14.5 / 13，与既有 `LayoutStyle::default` 一致。
    pub(crate) fn layout_style(&self) -> LayoutStyle {
        LayoutStyle {
            mode: self.layout_mode,
            map_theme: self.map_theme,
            custom_map_theme: self.custom_map_theme.clone(),
            root_font: self.node_font_size + 5.0,
            level1_font: self.node_font_size + 1.5,
            node_font: self.node_font_size,
            max_text_w: if self.auto_wrap {
                Some(self.wrap_width)
            } else {
                None
            },
            ..Default::default()
        }
    }

    /// T61：当前生效的全部快捷键绑定（覆盖替换对应命令的默认别名）。
    pub(crate) fn bindings(&self) -> Vec<Binding> {
        commands::effective_bindings(&self.key_bindings)
    }

    /// T61：当前快捷键冲突列表（同一组合被多个命令占用）。
    pub(crate) fn conflicts(&self) -> Vec<Conflict> {
        commands::conflicts(&self.bindings())
    }

    /// T61：命令当前生效的快捷键文本（多个别名用 ` / ` 连接，按平台显示）。
    pub(crate) fn shortcut_text(&self, id: CommandId) -> String {
        commands::shortcut_label(&self.bindings(), id, commands::is_macos())
    }

    /// T61：命令当前主快捷键文本（首个生效绑定，按平台显示）。
    pub(crate) fn primary_shortcut_text(&self, id: CommandId) -> String {
        commands::primary_shortcut_label(&self.bindings(), id, commands::is_macos())
    }

    /// T62：恢复可配置项为默认值（保留最近文件、收藏与过滤预设等用户数据）。
    pub(crate) fn reset_configurable(&mut self) {
        let recent = std::mem::take(&mut self.recent_files);
        let favorites = std::mem::take(&mut self.favorite_files);
        let presets = std::mem::take(&mut self.filter_presets);
        let path_override = self.config_path_override.take();
        *self = Self {
            recent_files: recent,
            favorite_files: favorites,
            filter_presets: presets,
            config_path_override: path_override,
            ..Self::default()
        };
    }

    pub(crate) fn record_recent(&mut self, path: &Path) {
        let pb = path.to_path_buf();
        self.recent_files.retain(|p| p != &pb);
        self.recent_files.insert(0, pb);
        self.recent_files.truncate(10);
        self.save();
    }

    /// 文件是否已收藏（T25：按路径比较，Windows 下忽略大小写与分隔符差异）。
    pub(crate) fn is_favorite(&self, path: &Path) -> bool {
        self.favorite_files.iter().any(|p| paths_same(p, path))
    }

    /// 切换收藏状态（纯内存操作，调用方负责 `save()`）；返回切换后是否为已收藏（T25）。
    pub(crate) fn toggle_favorite(&mut self, path: &Path) -> bool {
        if self.is_favorite(path) {
            self.favorite_files.retain(|p| !paths_same(p, path));
            false
        } else {
            self.favorite_files.insert(0, path.to_path_buf());
            self.favorite_files.truncate(20);
            true
        }
    }

    /// 新增或按名称覆盖过滤预设（T23）；返回是否覆盖已有同名预设。
    pub(crate) fn upsert_filter_preset(&mut self, preset: FilterPreset) -> bool {
        if let Some(existing) = self
            .filter_presets
            .iter_mut()
            .find(|p| p.name == preset.name)
        {
            *existing = preset;
            true
        } else {
            self.filter_presets.push(preset);
            false
        }
    }
}

/// 单个文档（标签页）独立持有的全部状态（T24）。
///
/// 活动标签页的状态保存在 [`FreemindApp`] 的扁平字段中（保持既有单文档代码与测试不变），
/// 切换标签页时通过 `stow_active_doc` / `load_active_doc` 整体移入/移出本结构，
/// 因此路径、脏标记、撤销栈、选区、搜索、属性编辑器草稿、过滤条件/隐藏视图、
/// 编辑时间基线、草稿时间戳、缩放与平移都不会在标签页之间串用。
pub(crate) struct Document {
    pub(crate) map: MindMap,
    pub(crate) layout: Layout,
    /// T69 增量布局缓存（T24/T25：随文档暂存/载入，每标签页独立，不跨文档复用）。
    pub(crate) layout_cache: LayoutCache,
    pub(crate) layout_rev: u64,
    pub(crate) map_rev: u64,
    pub(crate) layout_editing: Option<NodeId>,
    /// T69+T71：本次布局所用字体定义/回退链版本（字体变化后重排并失效缩略图）。
    pub(crate) layout_font_epoch: u64,
    /// T69 缩略图节点色块跨帧缓存（属于本文档布局；随文档暂停/恢复）。
    pub(crate) minimap_cache: Option<crate::canvas::MinimapCache>,
    /// T69 大纲虚拟化行缓存（按本文档 map_rev 构建；随文档暂停/恢复）。
    pub(crate) outline_cache: Option<crate::ui::OutlineCache>,
    pub(crate) view: View,
    pub(crate) selected: Option<NodeId>,
    pub(crate) multi_selected: Vec<NodeId>,
    pub(crate) selection_anchor: Option<NodeId>,
    pub(crate) editing: Option<Editing>,
    /// T70：增量撤销历史（结构共享快照栈，接口与旧 `Vec<MindMap>` 的 len/is_empty/clear/pop 兼容）
    pub(crate) undo: UndoStack,
    pub(crate) redo: UndoStack,
    pub(crate) file_path: Option<PathBuf>,
    pub(crate) dirty: bool,
    pub(crate) note_editor: Option<NoteEditor>,
    pub(crate) rich_editor: Option<RichEditor>,
    /// 图片放大查看窗口（T30；按文档隔离，切换标签页不串用）
    pub(crate) image_viewer: Option<ImageViewer>,
    /// “图片与附件”窗口是否打开（T31；按文档隔离）
    pub(crate) show_resources: bool,
    /// 未引用资源清理预览（T31；按文档隔离，确认前只属于当前文档）
    pub(crate) pending_cleanup: Option<CleanupPreview>,
    /// 常驻备注面板草稿（T28；标签页切换时随文档保存/恢复）
    pub(crate) note_panel: NotePanelState,
    pub(crate) pending_save: Option<PendingSave>,
    pub(crate) disk_state: Option<DiskState>,
    pub(crate) doc_lock: Option<(PathBuf, std::fs::File)>,
    pub(crate) other_instance: bool,
    pub(crate) pending_conflict: Option<PendingConflict>,
    pub(crate) pending_keep_delete: Option<PendingKeepDelete>,
    pub(crate) pending_merge: Option<MergePlan>,
    pub(crate) history_view: Option<HistoryView>,
    pub(crate) search: SearchState,
    /// 属性编辑器界面状态（T40；按文档隔离，避免编辑草稿串到其它标签页）
    pub(crate) attr_editor: AttributeEditor,
    /// 编辑时间基线（T41；按文档隔离，切换标签页不拿其它文档的基线比较时间）
    pub(crate) time_baseline: MindMap,
    /// 条件过滤面板与生效状态（T23；按文档隔离，条件/匹配/窗口/隐藏视图随文档切换）
    pub(crate) filter: FilterState,
    /// 样式面板颜色输入缓冲与外观编辑草稿（T32/T26；按文档隔离，避免未提交的
    /// HEX/RGB 文本或错误标记串到另一标签页/窗格）。
    pub(crate) color_inputs: StyleColorInputs,
    /// 节点链接管理窗口（T38；按文档隔离，切焦/换入换出保存恢复各自编辑态）
    pub(crate) link_editor: Option<LinkEditorState>,
    /// 打开外部资源前的确认状态（T38；按文档隔离）
    pub(crate) pending_link_open: Option<PendingLinkOpen>,
    /// 链接/导航提示（T38；按文档隔离，避免提示串到另一窗格文档）
    pub(crate) link_notice: Option<String>,
    /// 箭头编辑窗口（T39；按文档隔离）
    pub(crate) arrow_editor: Option<ArrowEditorState>,
    /// 克隆同步解除/冲突提示（T42；按文档隔离）
    pub(crate) clone_notice: Option<String>,
    pub(crate) fit_pending: bool,
    pub(crate) ensure_visible_pending: Option<NodeId>,
    pub(crate) center_node_pending: Option<NodeId>,
    pub(crate) cached_total_nodes: usize,
    pub(crate) cached_visible_nodes: usize,
    pub(crate) last_autosave_time: f64,
    pub(crate) last_autosave_rev: u64,
    pub(crate) last_history_time: f64,
    pub(crate) last_history_rev: u64,
}

impl Document {
    /// 新建一个干净的空白未命名文档（日常新建标签页使用，仅含中心主题）。
    fn fresh() -> Self {
        let map = MindMap::blank();
        let root = map.root.id;
        let time_baseline = map.clone();
        Self {
            cached_total_nodes: map.total_nodes(),
            cached_visible_nodes: map.visible_nodes(),
            map,
            layout: Layout::default(),
            layout_cache: LayoutCache::default(),
            layout_rev: 0,
            map_rev: 1,
            layout_editing: None,
            layout_font_epoch: 0,
            minimap_cache: None,
            outline_cache: None,
            view: View {
                pan: Vec2::ZERO,
                zoom: 1.0,
            },
            selected: Some(root),
            multi_selected: vec![root],
            selection_anchor: Some(root),
            editing: None,
            undo: UndoStack::new(),
            redo: UndoStack::new(),
            file_path: None,
            dirty: false,
            note_editor: None,
            rich_editor: None,
            image_viewer: None,
            show_resources: false,
            pending_cleanup: None,
            note_panel: NotePanelState::default(),
            pending_save: None,
            disk_state: None,
            doc_lock: None,
            other_instance: false,
            pending_conflict: None,
            pending_keep_delete: None,
            pending_merge: None,
            history_view: None,
            search: SearchState::default(),
            attr_editor: AttributeEditor::default(),
            time_baseline,
            filter: FilterState::default(),
            color_inputs: StyleColorInputs::default(),
            link_editor: None,
            pending_link_open: None,
            link_notice: None,
            arrow_editor: None,
            clone_notice: None,
            fit_pending: true,
            ensure_visible_pending: None,
            center_node_pending: None,
            last_autosave_time: 0.0,
            last_autosave_rev: 1,
            last_history_time: 0.0,
            last_history_rev: 1,
        }
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::fresh()
    }
}

/// 标签页条目：稳定 id（用于关闭确认等跨帧引用）、固定标记与文档快照（T25）。
pub(crate) struct TabEntry {
    pub(crate) uid: u64,
    pub(crate) pinned: bool,
    pub(crate) doc: Document,
}

/// 已关闭标签页的恢复快照（T25）：保留内容与视图，重新打开时无需重新输入。
pub(crate) struct ClosedTab {
    pub(crate) doc: Document,
}

/// 分屏窗格标识（T26）：左窗格或右窗格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaneSide {
    Left,
    Right,
}

impl PaneSide {
    pub(crate) fn opposite(self) -> Self {
        match self {
            PaneSide::Left => PaneSide::Right,
            PaneSide::Right => PaneSide::Left,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            PaneSide::Left => crate::i18n::trc("左侧"),
            PaneSide::Right => crate::i18n::trc("右侧"),
        }
    }
}

/// 分屏状态（T26）：两个窗格各自显示一个标签页文档。
///
/// 设计（与 T24/T25 标签页相容）：
/// - 焦点窗格的文档始终保存在 `FreemindApp` 的扁平字段中，其标签页索引为 `Tabs.active`；
/// - 另一窗格的文档保存在 `Tabs.entries[other_uid 对应条目].doc`（实时快照，可被跨图拖放、
///   在另一窗格内的点击/拖动/缩放直接修改）；
/// - 两个窗格始终显示**不同**的标签页；标签栏切换的是焦点窗格的文档，点击当前显示在另一窗格的
///   标签页会切换焦点到那一窗格（不复制文档）；
/// - `focus_right` 只决定焦点窗格画在左边还是右边；交换焦点不改变两侧显示的文档。
pub(crate) struct SplitView {
    /// 非焦点窗格显示的标签页 uid
    pub(crate) other_uid: u64,
    /// 焦点窗格是否位于右侧（false 表示焦点在左侧）
    pub(crate) focus_right: bool,
}

/// T46/T47/T48 视图模式瞬态快照（专注根、仅路径、折叠恢复、大纲与投影缓存）。
///
/// 这些状态是“焦点文档级”的界面视图状态，保存在扁平字段中；分屏临时换入另一窗格
/// 渲染时必须先让出（置空，按完整地图渲染），渲染结束换回焦点文档后原样恢复，
/// 避免焦点窗格的专注/仅路径/大纲状态套到另一窗格文档上（T26）。
pub(crate) struct ViewModeSnapshot {
    pub(crate) focus_root: Option<NodeId>,
    pub(crate) focus_view_backup: Option<FocusBackupView>,
    pub(crate) path_only: Option<NodeId>,
    pub(crate) fold_restore: Option<FoldBackup>,
    pub(crate) view_projection: Option<MindMap>,
    pub(crate) view_projection_key: Option<(Option<NodeId>, Option<NodeId>, u64)>,
    pub(crate) outline_mode: bool,
    pub(crate) outline_pending_focus: Option<NodeId>,
    pub(crate) outline_batch_note_open: bool,
    pub(crate) outline_batch_note: String,
    /// T33：格式刷是应用级瞬时状态，仅在焦点文档内有效；临时渲染另一窗格时让出，
    /// 避免把焦点文档的格式刷状态误用于另一窗格/文档。
    pub(crate) style_brush: Option<StyleBrush>,
}

/// 标签页容器与会话状态（T25）。
///
/// 不变量：`active` 指向当前标签页；活动标签页的实时状态在 [`FreemindApp`] 扁平字段中，
/// `entries[active].doc` 只是切换时暂存处，只有在调用 `stow_active_doc` 后才保证是最新快照。
/// 固定标签页始终排在非固定标签页之前（`entries` 按“固定组 + 普通组”排序）。
pub(crate) struct Tabs {
    pub(crate) entries: Vec<TabEntry>,
    pub(crate) active: usize,
    pub(crate) closed: Vec<ClosedTab>,
    /// 等待确认关闭的标签页 uid（脏标签页关闭确认窗口）
    pub(crate) pending_close: Option<u64>,
    pub(crate) next_uid: u64,
    pub(crate) session_dirty: bool,
    pub(crate) last_session_sig: String,
    /// 启动后是否还需要尝试还原上次会话
    pub(crate) restore_pending: bool,
    /// 测试用会话文件路径覆盖（None 时使用用户配置目录）
    pub(crate) session_path_override: Option<PathBuf>,
    /// 分屏状态（T26）；None 表示单窗格，保持旧行为
    pub(crate) split: Option<SplitView>,
    /// 拖拽源文档 uid（T26）：Some 时表示该拖拽属于哪个标签页文档；None 视为当前文档
    pub(crate) drag_source_uid: Option<u64>,
    /// 拖拽启动时源窗格所处的专注根/仅路径目标（T26 与 T46/T47 联动）。
    /// 跨图复制时源节点必须位于该投影/过滤可见视图内，不能复制隐藏或投影之外的节点。
    pub(crate) drag_source_focus_root: Option<NodeId>,
    pub(crate) drag_source_path_only: Option<NodeId>,
    /// 非焦点窗格在帧内请求切换焦点（T26，帧末统一应用）
    pub(crate) pending_pane_focus: Option<PaneSide>,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            entries: vec![TabEntry {
                uid: 1,
                pinned: false,
                doc: Document::fresh(),
            }],
            active: 0,
            closed: Vec::new(),
            pending_close: None,
            next_uid: 2,
            session_dirty: false,
            last_session_sig: String::new(),
            restore_pending: false,
            session_path_override: None,
            split: None,
            drag_source_uid: None,
            drag_source_focus_root: None,
            drag_source_path_only: None,
            pending_pane_focus: None,
        }
    }
}

impl Tabs {
    /// 真实启动使用的标签页容器：首帧会尝试还原上次会话。
    fn for_startup() -> Self {
        Self {
            restore_pending: true,
            ..Self::default()
        }
    }

    fn alloc_uid(&mut self) -> u64 {
        let uid = self.next_uid;
        self.next_uid += 1;
        uid
    }
}

/// 命令面板状态（T62）：输入框查询、选中行与首次聚焦标记。
#[derive(Clone, Debug)]
pub(crate) struct PaletteState {
    pub(crate) query: String,
    /// 当前高亮行在过滤结果中的下标。
    pub(crate) selected: usize,
    /// 打开后首帧请求输入框聚焦。
    pub(crate) focus_pending: bool,
    /// 最近一次操作提示（如选中禁用命令的原因、无匹配）。
    pub(crate) notice: String,
}

impl Default for PaletteState {
    fn default() -> Self {
        Self {
            query: String::new(),
            selected: 0,
            focus_pending: true,
            notice: String::new(),
        }
    }
}

/// T70：后台任务产物。每个后台任务只返回自包含的数据，绝不直接接触应用状态；
/// 由 UI 线程在 `poll_async_tasks` 中校验标签页身份与内容版本后再决定是否应用。
pub(crate) enum JobOutput {
    /// 打开（读取 + 解析 `.mm`）：成功时给出导图与文件内容指纹，失败时为中文错误说明
    Open(Result<OpenedPayload, String>),
    /// 保存：成功时给出实际写入内容的内容指纹，失败时为中文错误说明
    Save(Result<SavedPayload, String>),
    /// 导出（设置窗口导出 / 分支另存到独立文件）：成功或失败说明；目标路径见任务种类
    Export(Result<(), String>),
    /// T60 打印（虚拟打印写多页 PDF / 发送到系统打印机）：成功时给出页数与目标，失败为说明
    Print(Result<crate::print::PrintJobOutcome, String>),
}

/// 打开任务成功后的产物：解析好的导图与原始文件字节的内容指纹（用于 T12 外部修改检测）。
pub(crate) struct OpenedPayload {
    /// 解析好的导图（装箱以避免任务结果枚举过大；MindMap 的根节点体积较大）
    pub(crate) map: Box<MindMap>,
    pub(crate) hash: u64,
}

/// 保存任务成功后的产物：写入内容的内容指纹。
pub(crate) struct SavedPayload {
    pub(crate) hash: u64,
}

/// 应用状态。
/// 样式面板 HEX/RGB 颜色输入缓冲（T32）。
///
/// 面板每帧从节点同步一次（仅当选中节点变化时重置），用户输入未提交前保留原文，
/// 提交成功后写回规范化 `#rrggbb`；非法输入只置错误标记，不改节点数据。
#[derive(Default)]
pub(crate) struct StyleColorInputs {
    pub(crate) node: Option<NodeId>,
    pub(crate) bg: String,
    pub(crate) fg: String,
    pub(crate) cloud: String,
    pub(crate) border: String,
    pub(crate) edge: String,
    pub(crate) bg_err: bool,
    pub(crate) fg_err: bool,
    pub(crate) cloud_err: bool,
    pub(crate) border_err: bool,
    pub(crate) edge_err: bool,
    /// 上次同步时节点上的原始值；节点值因色板/撤销等变化时据此刷新输入框
    bg_src: String,
    fg_src: String,
    cloud_src: String,
    border_src: String,
    edge_src: String,
}

/// 格式刷状态（T33）：记录来源节点、来源层级与复制下来的外观快照。
///
/// 快照只包含 T32/T35 外观字段；来源节点被删除后仍可把已复制的样式套用到其它
/// 明确选中的节点。格式刷属于当前文档的临时交互状态，切换/新建文档时清除。
#[derive(Clone, Debug)]
pub(crate) struct StyleBrush {
    pub(crate) source_label: String,
    /// 来源节点在整图中的深度（用于“按层级套用”筛选同层级目标）
    pub(crate) source_depth: usize,
    pub(crate) appearance: NodeAppearance,
}

impl StyleColorInputs {
    /// 选中节点变化时用节点当前值初始化输入框；同一节点值发生变化（如点击色板、
    /// 撤销、重做）时同步刷新输入框，正在输入但尚未提交的文本不会被覆盖。
    pub(crate) fn sync(&mut self, node: &Node) {
        let bg = node.background.clone().unwrap_or_default();
        let fg = node.color.clone().unwrap_or_default();
        let cloud = node.cloud.clone().unwrap_or_default();
        let border = node.border_color.clone().unwrap_or_default();
        let edge = node
            .edge
            .as_ref()
            .and_then(|e| e.color.clone())
            .unwrap_or_default();
        if self.node != Some(node.id) {
            self.node = Some(node.id);
            self.bg = bg.clone();
            self.bg_src = bg;
            self.fg = fg.clone();
            self.fg_src = fg;
            self.cloud = cloud.clone();
            self.cloud_src = cloud;
            self.border = border.clone();
            self.border_src = border;
            self.edge = edge.clone();
            self.edge_src = edge;
            self.bg_err = false;
            self.fg_err = false;
            self.cloud_err = false;
            self.border_err = false;
            self.edge_err = false;
            return;
        }
        if bg != self.bg_src {
            self.bg_src = bg.clone();
            self.bg = bg;
            self.bg_err = false;
        }
        if fg != self.fg_src {
            self.fg_src = fg.clone();
            self.fg = fg;
            self.fg_err = false;
        }
        if cloud != self.cloud_src {
            self.cloud_src = cloud.clone();
            self.cloud = cloud;
            self.cloud_err = false;
        }
        if border != self.border_src {
            self.border_src = border.clone();
            self.border = border;
            self.border_err = false;
        }
        if edge != self.edge_src {
            self.edge_src = edge.clone();
            self.edge = edge;
            self.edge_err = false;
        }
    }
}

pub struct FreemindApp {
    pub(crate) map: MindMap,
    pub(crate) style: LayoutStyle,
    pub(crate) layout: Layout,
    /// T69 增量布局缓存：节点测量指纹 → 盒子尺寸 + 前序工作区，跨编辑/帧复用。
    /// 只按内容键复用，不持有地图数据，不写盘；超过条目上限自动清空。
    /// T24/T25：属于活动标签页的文档状态，切页时随 `Document` 暂存/载入，不跨文档复用。
    pub(crate) layout_cache: LayoutCache,
    /// T69 缩略图节点色块跨帧缓存：布局/地图/区域/主题不变时复用上一帧构建的形状。
    /// T24/T25：随活动文档移入/移出，每个标签页持有自己的缩略图缓存。
    pub(crate) minimap_cache: Option<crate::canvas::MinimapCache>,
    /// T69 大纲虚拟化行缓存：仅在 map_rev/根节点变化时重建展开行，每帧只渲染可见行。
    /// T24/T25：随活动文档移入/移出，每个标签页持有自己的大纲行缓存。
    pub(crate) outline_cache: Option<crate::ui::OutlineCache>,
    /// 布局对应的地图版本号
    pub(crate) layout_rev: u64,
    /// 地图内容版本号（每次修改 +1，用于触发重新布局）
    pub(crate) map_rev: u64,
    /// 布局时正在编辑的节点
    pub(crate) layout_editing: Option<NodeId>,
    /// T69+T71：布局尺寸缓存所依据的字体定义/回退链版本（随文档隔离）。
    pub(crate) layout_font_epoch: u64,
    pub(crate) view: View,
    pub(crate) selected: Option<NodeId>,
    /// 多选集合（始终包含主选区；普通单选时只有一项；T08）
    pub(crate) multi_selected: Vec<NodeId>,
    /// Shift 连续选择的锚点（同一父节点下；T08）
    pub(crate) selection_anchor: Option<NodeId>,
    pub(crate) editing: Option<Editing>,
    pub(crate) drag: Option<Dragging>,
    /// 空白画布 Shift 拖动形成的框选矩形；松开时结算选区（T20）
    pub(crate) marquee: Option<Marquee>,
    /// 双指缩放/平移手势期间及抬手前抑制单指画布交互，避免首个触点被当作鼠标指针误拖或误点。
    pub(crate) touch_gesture_suppress: bool,
    /// 拖拽时的三区落点目标
    pub(crate) drop_target: Option<DropTarget>,
    /// 正在创建跨分支箭头链接的源节点
    pub(crate) linking_from: Option<NodeId>,
    /// 内部节点剪贴板（保留完整元数据与子树；批量时按文档顺序保存多个顶层子树；T21）
    pub(crate) clipboard: Vec<Node>,
    /// 上次复制时写入系统剪贴板的文本（用于区分内部无损粘贴还是外部文本粘贴）
    pub(crate) clipboard_text: Option<String>,
    /// 无文本粘贴快捷键状态机（绕过 egui-winit 0.31 吞掉无文本 Ctrl+V 按下事件的问题）
    pub(crate) paste_detector: ClipboardPasteDetector,
    pub(crate) undo: UndoStack,
    pub(crate) redo: UndoStack,
    pub(crate) file_path: Option<PathBuf>,
    pub(crate) dirty: bool,
    pub(crate) status: String,
    pub(crate) status_until: f64,
    pub(crate) show_help: bool,
    pub(crate) show_about: bool,
    pub(crate) show_close_dialog: bool,
    /// FreeMind 风格图标选择小窗是否打开（应用级；改选节点后小窗保持打开可继续点选）
    pub(crate) show_icon_picker: bool,
    pub(crate) allow_close: bool,
    /// 导出设置窗口状态（T55/T56）；None 表示未打开。替换旧版直接弹出保存框的流程。
    pub(crate) export_dialog: Option<ExportDialogState>,
    /// T59/T60 打印预览与系统打印窗口状态；None 表示未打开。
    pub(crate) print_dialog: Option<PrintDialogState>,
    /// 等待保存的 PNG 路径
    pub(crate) pending_png: Option<PathBuf>,
    /// 下一帧画布渲染完成后请求截图（同时在该帧隐藏悬浮覆盖层保证画面纯净）
    pub(crate) png_need_frame: bool,
    pub(crate) note_editor: Option<NoteEditor>,
    /// 富文本编辑器（与备注编辑器互斥使用）
    pub(crate) rich_editor: Option<RichEditor>,
    /// 属性编辑器界面状态（T40）
    pub(crate) attr_editor: AttributeEditor,
    /// 上次编辑同步后的内容基线：用于只更新真正受影响节点的时间戳（T41）
    pub(crate) time_baseline: MindMap,
    /// 图片放大查看窗口（T30）
    pub(crate) image_viewer: Option<ImageViewer>,
    /// 是否显示“图片与附件”窗口（T31）
    pub(crate) show_resources: bool,
    /// 未引用资源清理预览（T31）
    pub(crate) pending_cleanup: Option<CleanupPreview>,
    /// 常驻备注面板草稿（T28；标签页切换时随文档保存/恢复）
    pub(crate) note_panel: NotePanelState,
    /// 有损保存待确认（T04）
    pub(crate) pending_save: Option<PendingSave>,
    /// 当前文件在磁盘上的已知内容指纹（T12）
    pub(crate) disk_state: Option<DiskState>,
    /// 当前文件的跨实例编辑锁（T12）：(文件路径, 锁文件句柄)
    pub(crate) doc_lock: Option<(PathBuf, std::fs::File)>,
    /// 是否检测到另一实例正在编辑当前文件（T12）
    pub(crate) other_instance: bool,
    /// 保存冲突待确认（T12）
    pub(crate) pending_conflict: Option<PendingConflict>,
    /// “删除但保留孩子”的引用确认窗口状态（T18）
    pub(crate) pending_keep_delete: Option<PendingKeepDelete>,
    /// 合并相邻同级节点的备注冲突预览（T17）
    pub(crate) pending_merge: Option<MergePlan>,
    /// 备份/草稿根目录覆盖（测试使用；T13/T15）。None 时使用系统临时目录。
    pub(crate) backup_root: Option<PathBuf>,
    /// 启动时发现的可恢复草稿窗口状态（T13）
    pub(crate) draft_recovery: Option<DraftRecovery>,
    /// 历史版本窗口状态（T14）
    pub(crate) history_view: Option<HistoryView>,
    /// 本进程是否已完成启动草稿扫描（避免关闭窗口后再次弹出）
    pub(crate) drafts_scanned: bool,
    pub(crate) search: SearchState,
    /// 条件过滤面板与生效状态（T23）
    pub(crate) filter: FilterState,
    /// 链接导航历史（T38；跨标签页共享，不写入文档/会话）
    pub(crate) link_history: LinkHistory,
    /// 节点链接管理窗口（T38）
    pub(crate) link_editor: Option<LinkEditorState>,
    /// 打开外部资源前的确认状态（T38）
    pub(crate) pending_link_open: Option<PendingLinkOpen>,
    /// 链接/导航提示（T38；缺失目标、危险链接等）
    pub(crate) link_notice: Option<String>,
    /// 箭头编辑窗口（T39）
    pub(crate) arrow_editor: Option<ArrowEditorState>,
    /// 克隆同步因冲突/失效而解除时的提示（T42；由 touch 写入）
    pub(crate) clone_notice: Option<String>,
    pub(crate) prefs: AppPrefs,
    /// 样式面板颜色输入缓冲（T32）
    pub(crate) color_inputs: StyleColorInputs,
    /// 格式刷状态（T33）：复制的节点外观快照；None 表示尚未复制
    pub(crate) style_brush: Option<StyleBrush>,
    /// T62：首选项窗口是否打开（打开期间屏蔽画布/全局快捷键）。
    pub(crate) show_preferences: bool,
    /// T62：首选项窗口草稿；仅点击“应用”才写回 `prefs`，取消不修改。
    pub(crate) prefs_edit: Option<AppPrefs>,
    /// T62：启动加载偏好时发现的坏配置问题（回退默认值说明，可在首选项查看）。
    pub(crate) prefs_issues: Vec<String>,
    /// T62：首选项窗口内的校验/操作提示。
    pub(crate) prefs_msg: String,
    /// T62：首选项快捷键页当前选中的命令。
    pub(crate) prefs_shortcut_target: CommandId,
    /// T62：首选项快捷键输入框草稿。
    pub(crate) prefs_shortcut_input: String,
    /// T62：命令面板状态（Some 表示打开）。
    pub(crate) palette: Option<PaletteState>,
    pub(crate) canvas: Rect,
    pub(crate) fit_pending: bool,
    /// 本次待执行的 `fit_pending` 是否启用平滑视口过渡（用户主动点击/快捷键适应时为 true；首帧/导出为 false）。
    pub(crate) fit_animate: bool,
    /// 当前进行中的视口平滑过渡动画（适应窗口、按钮缩放、居中定位等）。
    pub(crate) view_anim: Option<ViewAnim>,
    /// 当 `minimap_auto_hide` 生效或用户点击小胶囊时，强制展开缩略图。
    pub(crate) minimap_force_open: bool,
    /// 悬停小胶囊时临时展开缩略图（移开后自动收回）。
    pub(crate) minimap_peek_open: bool,
    /// 缩略图悬停展开/移开收回的计时状态。
    pub(crate) minimap_hover: MinimapHover,
    /// 节点悬停快捷 `+` 按钮的跟踪节点（防止指针从节点移向右侧 `+` 按钮间隙时闪烁）。
    pub(crate) hover_quick_add_node: Option<NodeId>,
    /// 悬停目标与开始时间（稳定悬停一小段时间后才浮现快捷 `+`，避免扫过节点时按钮乱跳）。
    pub(crate) quick_add_hover: Option<(NodeId, f64)>,
    /// 最近保存/导出/打印等操作反馈（toast，应用级）。
    pub(crate) toasts: Vec<Toast>,
    /// 新手引导当前步骤（None 表示未显示）。
    pub(crate) newbie_guide: Option<NewbieGuide>,
    /// 启动时发现的未忽略草稿提醒（非模态；查看后转入 `draft_recovery` 窗口）。
    pub(crate) draft_notice: Option<DraftNotice>,
    /// 上次保存窗口几何的时间（用于合并写偏好，避免每帧写盘）。
    pub(crate) last_window_save: f64,
    /// 下帧布局后需自动滚动使该节点可见
    pub(crate) ensure_visible_pending: Option<NodeId>,
    /// 下帧布局后需将该节点居中（用于搜索/大纲跳转）
    pub(crate) center_node_pending: Option<NodeId>,
    pub(crate) font_loaded: Option<String>,
    pub(crate) cached_title: String,
    /// 缓存节点总数与可见节点数（仅在 map_rev 变化时更新，避免每帧遍历整棵树）
    pub(crate) cached_total_nodes: usize,
    pub(crate) cached_visible_nodes: usize,
    /// 上一次定时草稿自动备份的时间戳（egui 秒）
    pub(crate) last_autosave_time: f64,
    /// 上一次定时备份时的 map_rev
    pub(crate) last_autosave_rev: u64,
    /// 上一次定时历史快照的时间戳（egui 秒；T14）
    pub(crate) last_history_time: f64,
    /// 上一次定时历史快照时的 map_rev（T14）
    pub(crate) last_history_rev: u64,
    /// 标签页与会话状态（T24/T25）；活动标签页的实时状态仍保存在本结构上方字段中
    pub(crate) tabs: Tabs,
    /// T70：后台异步任务（打开 / 保存 / 导出）与取消状态；不随标签页切换或分屏焦点切换移动。
    pub(crate) async_tasks: AsyncTasks<JobOutput>,
    /// 启动时命令行传入的文件
    pub(crate) initial_path: Option<PathBuf>,
    /// 专注模式临时根（T47）：只改变画布/侧栏展示，不修改原树与折叠状态。
    pub(crate) focus_root: Option<NodeId>,
    /// 进入专注前的视图快照（T47 退出还原）。
    pub(crate) focus_view_backup: Option<FocusBackupView>,
    /// “仅显示路径”过滤目标（T46，视图状态；隐藏节点仍保留在原树）。
    pub(crate) path_only: Option<NodeId>,
    /// 最近一次层级折叠命令前的折叠/视图快照（T46 恢复原状态）。
    pub(crate) fold_restore: Option<FoldBackup>,
    /// 窗口全屏状态（T47；F11/视图菜单切换）。
    pub(crate) fullscreen: bool,
    /// 视图投影缓存（专注/仅路径时生成只读副本，避免每帧克隆整树）。
    pub(crate) view_projection: Option<MindMap>,
    /// 投影缓存键：专注根、仅路径目标与地图版本号。
    pub(crate) view_projection_key: Option<(Option<NodeId>, Option<NodeId>, u64)>,
    /// 独占大纲编辑模式（T48）：主区域显示可编辑大纲列表。
    pub(crate) outline_mode: bool,
    /// 大纲编辑下一帧需要聚焦的行节点（T48）。
    pub(crate) outline_pending_focus: Option<NodeId>,
    /// 大纲批量备注面板是否展开（T49）。
    pub(crate) outline_batch_note_open: bool,
    /// 大纲批量备注输入缓冲（T49）。
    pub(crate) outline_batch_note: String,
}

/// E-01：批量外观修改的差异收集（不写地图、不克隆子树）。
///
/// 对每个目标节点取外观快照，在轻量副本上应用闭包，只保留外观确实变化的节点
/// （按目标顺序）。不触碰文字、链接、备注、属性、图标、箭头与 CREATED/MODIFIED。
fn collect_appearance_updates(
    map: &MindMap,
    targets: &[NodeId],
    mut f: impl FnMut(&mut Node),
) -> Vec<(NodeId, NodeAppearance)> {
    let mut updates = Vec::new();
    let mut seen: Vec<NodeId> = Vec::new();
    for &id in targets {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let Some(current) = map.find(id) else {
            continue;
        };
        let before = NodeAppearance::capture(current);
        let mut preview = Node::new(current.id, current.text.clone());
        before.apply_to(&mut preview);
        f(&mut preview);
        let after = NodeAppearance::capture(&preview);
        if after != before {
            updates.push((id, after));
        }
    }
    updates
}

impl FreemindApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_path: Option<PathBuf>) -> Self {
        let (mut prefs, prefs_issues) = AppPrefs::load_with_issues();
        // T73：首帧前即按偏好的界面语言初始化翻译上下文（初始状态提示也按该语言生成）。
        i18n::set_current(prefs.language.resolve(i18n::system_locale()));
        apply_visuals(&cc.egui_ctx, prefs.theme);
        // T62：应用界面字号偏好（默认 14 与 egui 默认一致）。
        apply_ui_font(&cc.egui_ctx, prefs.ui_font_size);
        let font_loaded = text::install_fonts(&cc.egui_ctx);
        let now = cc.egui_ctx.input(|i| i.time);
        let (mut status, mut status_until) = if font_loaded.is_none() {
            (
                crate::i18n::trc("警告：未找到系统中文字体，中文可能显示为方块").to_string(),
                now + 12.0,
            )
        } else {
            (String::new(), 0.0)
        };
        if !prefs_issues.is_empty() {
            let notice = crate::ui_fmt!(
                "偏好配置有 {} 项无效，已回退默认值；可在 视图 → 首选项… 查看",
                prefs_issues.len()
            );
            status = if status.is_empty() {
                notice
            } else {
                format!("{status}；{notice}")
            };
            status_until = now + 12.0;
        }
        // 首次启动且无命令行文件时展示带新手引导节点的导图，之后日常启动默认给干净的中心主题；
        // 无头截图验证时保持引导图且不落盘修改用户偏好。
        let first_run = !prefs.welcome_shown && initial_path.is_none();
        let is_screenshot = std::env::var_os("EFRAME_SCREENSHOT_TO").is_some();
        let force_guide_shot = std::env::var_os("FREEMIND_SCREENSHOT_GUIDE").is_some();
        let show_welcome = first_run || (is_screenshot && initial_path.is_none());
        let map = if show_welcome {
            if !is_screenshot && !prefs.welcome_shown {
                prefs.welcome_shown = true;
                prefs.save();
            }
            MindMap::new()
        } else {
            MindMap::blank()
        };
        let cached_total_nodes = map.total_nodes();
        let cached_visible_nodes = map.visible_nodes();
        let time_baseline = map.clone();
        let style = prefs.layout_style();
        Self {
            map,
            style,
            layout: Layout::default(),
            layout_cache: LayoutCache::default(),
            minimap_cache: None,
            outline_cache: None,
            layout_rev: 0,
            map_rev: 1,
            layout_editing: None,
            layout_font_epoch: 0,
            view: View {
                pan: Vec2::ZERO,
                zoom: 1.0,
            },
            selected: Some(1),
            multi_selected: vec![1],
            selection_anchor: Some(1),
            editing: None,
            drag: None,
            marquee: None,
            touch_gesture_suppress: false,
            drop_target: None,
            linking_from: None,
            clipboard: Vec::new(),
            clipboard_text: None,
            paste_detector: ClipboardPasteDetector::default(),
            undo: UndoStack::new(),
            redo: UndoStack::new(),
            file_path: None,
            dirty: false,
            status,
            status_until,
            show_help: false,
            show_about: false,
            show_close_dialog: false,
            show_icon_picker: false,
            allow_close: false,
            export_dialog: None,
            print_dialog: None,
            pending_png: None,
            png_need_frame: false,
            note_editor: None,
            rich_editor: None,
            attr_editor: AttributeEditor::default(),
            time_baseline,
            image_viewer: None,
            show_resources: false,
            pending_cleanup: None,
            note_panel: NotePanelState::default(),
            pending_save: None,
            backup_root: None,
            draft_recovery: None,
            history_view: None,
            drafts_scanned: false,
            disk_state: None,
            doc_lock: None,
            other_instance: false,
            pending_conflict: None,
            pending_keep_delete: None,
            pending_merge: None,
            search: SearchState::default(),
            filter: FilterState::default(),
            link_history: LinkHistory::default(),
            link_editor: None,
            pending_link_open: None,
            link_notice: None,
            arrow_editor: None,
            clone_notice: None,
            prefs,
            color_inputs: StyleColorInputs::default(),
            style_brush: None,
            show_preferences: false,
            prefs_edit: None,
            prefs_issues,
            prefs_msg: String::new(),
            prefs_shortcut_target: CommandId::OpenPreferences,
            prefs_shortcut_input: String::new(),
            palette: None,
            canvas: Rect::NOTHING,
            fit_pending: true,
            fit_animate: false,
            view_anim: None,
            minimap_force_open: false,
            minimap_peek_open: false,
            minimap_hover: MinimapHover::default(),
            hover_quick_add_node: None,
            quick_add_hover: None,
            toasts: Vec::new(),
            newbie_guide: if (first_run && !is_screenshot) || force_guide_shot {
                Some(NewbieGuide { step: 0 })
            } else {
                None
            },
            draft_notice: None,
            last_window_save: 0.0,
            ensure_visible_pending: None,
            center_node_pending: None,
            font_loaded,
            cached_title: String::new(),
            cached_total_nodes,
            cached_visible_nodes,
            last_autosave_time: now,
            last_autosave_rev: 1,
            last_history_time: now,
            last_history_rev: 1,
            tabs: Tabs::for_startup(),
            async_tasks: AsyncTasks::new(),
            initial_path,
            focus_root: None,
            focus_view_backup: None,
            path_only: None,
            fold_restore: None,
            fullscreen: false,
            view_projection: None,
            view_projection_key: None,
            outline_mode: false,
            outline_pending_focus: None,
            outline_batch_note_open: false,
            outline_batch_note: String::new(),
        }
    }

    // -----------------------------------------------------------------------
    // 状态、撤销与主题/布局切换
    // -----------------------------------------------------------------------

    /// T73：当前界面实际渲染语言（用户偏好优先，否则跟随系统语言并回退）。
    pub(crate) fn ui_lang(&self) -> UiLocale {
        let lang = self.prefs.language.resolve(i18n::system_locale());
        // T73：界面静态/动态文本通过线程本地语言即时翻译，不额外传参。
        i18n::set_current(lang);
        lang
    }

    /// T73：切换界面语言：只更新偏好字段（由调用方决定何时落盘），
    /// 不修改文档、选区、撤销栈或脏标记。
    pub(crate) fn set_ui_language(&mut self, language: Language) {
        if self.prefs.language != language {
            self.prefs.language = language;
        }
    }

    pub(crate) fn set_status(&mut self, ctx: &Context, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_until = ctx.input(|i| i.time) + 6.0;
    }

    /// 推入一条 toast 提示（保存/导出/打印等操作反馈；最多同时保留 3 条）。
    pub(crate) fn toast(&mut self, ctx: &Context, kind: ToastKind, msg: impl Into<String>) {
        let now = ctx.input(|i| i.time);
        let ttl = match kind {
            ToastKind::Success => 2.8,
            ToastKind::Info => 4.0,
            ToastKind::Error => 8.0,
        };
        self.toasts.push(Toast {
            kind,
            message: msg.into(),
            expires_at: now + ttl,
        });
        if self.toasts.len() > 3 {
            let extra = self.toasts.len() - 3;
            self.toasts.drain(0..extra);
        }
    }

    /// 从任意入口（帮助菜单 / 首次启动）打开 3 步新手引导。
    pub(crate) fn open_newbie_guide(&mut self) {
        self.newbie_guide = Some(NewbieGuide { step: 0 });
    }

    /// N-02：加载到含不支持的 FreeMind 克隆 hook 的文件时，把持久化保护警告附到状态提示。
    fn with_clone_compat_warning(&self, mut msg: String) -> String {
        if let Some(warning) = self.map.clone_compat_warning() {
            let sep = if self.ui_lang() == i18n::UiLocale::En {
                "; "
            } else {
                "；"
            };
            msg.push_str(sep);
            msg.push_str(&warning);
        }
        msg
    }

    pub(crate) fn push_undo(&mut self) {
        // T22：撤销快照不应包含搜索临时展开的折叠状态，否则关闭搜索后再撤销
        // 会把临时展开永久带回文档；过滤临时隐藏同理不进入历史。
        // T70：增量历史直接引用当前地图，只保存与上一快照不同的节点/子节点块，
        // 不再为每一步复制整棵地图；`search.fold_backup` 作为折叠覆盖值传入，
        // 超过 120 条时由 `UndoStack::push_from` 淘汰最旧快照并归还存储。
        self.undo.push_from(&self.map, &self.search.fold_backup);
        self.redo.clear();
    }

    /// 返回当前地图副本，并把搜索临时展开的节点还原为搜索前的折叠状态（T22）。
    fn map_snapshot_without_search_folds(&self) -> MindMap {
        let mut snapshot = self.map.clone();
        self.restore_search_folds_in_map(&mut snapshot);
        // T23：过滤视图的临时隐藏标记不进入撤销/备份/历史快照。
        let _ = snapshot.clear_filter_visibility();
        snapshot
    }

    /// 在一个地图副本上还原搜索临时展开的折叠状态（T22）。
    fn restore_search_folds_in_map(&self, map: &mut MindMap) {
        for (id, was_folded) in &self.search.fold_backup {
            if let Some(node) = map.find_mut(*id) {
                node.folded = *was_folded;
            }
        }
    }

    /// 撤销/重做恢复地图后，重新应用当前搜索的临时展开（T22）。
    fn reapply_search_folds(&mut self) {
        if self.search.fold_backup.is_empty() {
            return;
        }
        let ids: Vec<NodeId> = self.search.fold_backup.iter().map(|(id, _)| *id).collect();
        let mut changed = false;
        for id in ids {
            if let Some(node) = self.map.find_mut(id) {
                if node.folded {
                    node.folded = false;
                    changed = true;
                }
            }
        }
        if changed {
            self.map_rev += 1;
        }
    }

    /// 计算当前 UTC 毫秒时间戳（写入 `CREATED`/`MODIFIED`；T41）。
    fn current_utc_millis() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    /// 比较 `time_baseline` 与当前地图，只更新真正受影响节点的时间戳（T41）。
    ///
    /// - 节点自身内容变化、被移动（父节点变化）或直接孩子增删/重排：更新该节点 `MODIFIED`；
    /// - 新增节点（按运行期 id 判断）：仅在缺少时间戳时补 `CREATED`/`MODIFIED`，已有时间戳保留
    ///   （复制/历史恢复/导入旧时间戳不覆盖）；
    /// - 单纯折叠、展开、选择、浏览不计为内容编辑；子节点文字变化不波及父节点。
    fn update_node_timestamps_after_edit(&mut self) {
        let now_raw = Self::current_utc_millis().to_string();
        let mut base_nodes: HashMap<NodeId, &Node> = HashMap::new();
        let mut base_parents: HashMap<NodeId, Option<NodeId>> = HashMap::new();
        fn collect_base<'a>(
            node: &'a Node,
            parent: Option<NodeId>,
            nodes: &mut HashMap<NodeId, &'a Node>,
            parents: &mut HashMap<NodeId, Option<NodeId>>,
        ) {
            nodes.insert(node.id, node);
            parents.insert(node.id, parent);
            for child in &node.children {
                collect_base(child, Some(node.id), nodes, parents);
            }
        }
        collect_base(
            &self.time_baseline.root,
            None,
            &mut base_nodes,
            &mut base_parents,
        );

        let mut changed: Vec<NodeId> = Vec::new();
        let mut new_nodes: Vec<NodeId> = Vec::new();
        fn walk(
            node: &Node,
            parent: Option<NodeId>,
            base_nodes: &HashMap<NodeId, &Node>,
            base_parents: &HashMap<NodeId, Option<NodeId>>,
            changed: &mut Vec<NodeId>,
            new_nodes: &mut Vec<NodeId>,
        ) {
            match base_nodes.get(&node.id) {
                None => new_nodes.push(node.id),
                Some(base) => {
                    let moved = base_parents.get(&node.id).copied().flatten() != parent;
                    let children_changed = base.children.len() != node.children.len()
                        || base
                            .children
                            .iter()
                            .zip(&node.children)
                            .any(|(old, new)| old.id != new.id);
                    if !node.same_own_content(base) || moved || children_changed {
                        changed.push(node.id);
                    }
                }
            }
            for child in &node.children {
                walk(
                    child,
                    Some(node.id),
                    base_nodes,
                    base_parents,
                    changed,
                    new_nodes,
                );
            }
        }
        walk(
            &self.map.root,
            None,
            &base_nodes,
            &base_parents,
            &mut changed,
            &mut new_nodes,
        );
        for id in changed {
            if let Some(node) = self.map.find_mut(id) {
                node.modified = Some(now_raw.clone());
            }
        }
        for id in new_nodes {
            if let Some(node) = self.map.find_mut(id) {
                if node.created.is_none() {
                    node.created = Some(now_raw.clone());
                }
                if node.modified.is_none() {
                    node.modified = Some(now_raw.clone());
                }
            }
        }
    }

    /// 编辑后统一收尾：更新时间戳、刷新布局/搜索并同步时间基线（T41）。
    pub(crate) fn touch(&mut self) {
        // T42：先按克隆关系同步子树（失败/冲突时解除关系并保留各成员当前数据），
        // 再更新时间戳与其余状态。撤销/重做走 touch_without_time_sync，不触发同步。
        let notices = self.map.sync_clones();
        self.clone_notice = if notices.is_empty() {
            None
        } else {
            Some(notices.join("；"))
        };
        self.update_node_timestamps_after_edit();
        self.finish_tree_change();
    }

    /// 不更新时间戳的收尾：撤销/重做恢复快照时使用（T41）。
    fn touch_without_time_sync(&mut self) {
        self.finish_tree_change();
    }

    fn finish_tree_change(&mut self) {
        self.map_rev += 1;
        self.dirty = true;
        // T23：地图内容变化后刷新过滤匹配与可见性（仅视图状态）。
        self.reapply_filter_visibility();
        if self.filter.active {
            self.prune_hidden_selection();
        }
        // T23/T46/T47：过滤隐藏变化后校正专注/仅路径投影与选区，避免投影读取失效目标。
        self.reconcile_view_filters_with_filter();
        if self.search.open {
            self.refresh_search(false);
        }
        // 同步内容基线：下一次编辑只比较本次之后发生的变化（含已写入的时间戳）。
        self.time_baseline = self.map.clone();
    }

    // -----------------------------------------------------------------------
    // 窗口事件
    // -----------------------------------------------------------------------

    fn handle_screenshot_events(&mut self, ctx: &Context) {
        if self.pending_png.is_none() {
            return;
        }
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let path = match self.pending_png.take() {
                Some(p) => p,
                None => return,
            };
            let crop = Some((self.canvas, ctx.pixels_per_point()));
            match export::save_color_image(img.as_ref(), crop, &path) {
                Ok(_) => {
                    let msg = crate::ui_fmt!("已导出 PNG：{}", path.display());
                    self.set_status(ctx, msg.clone());
                    self.toast(ctx, ToastKind::Success, msg);
                }
                Err(e) => {
                    let msg = crate::ui_fmt!("导出 PNG 失败：{e}");
                    self.set_status(ctx, msg.clone());
                    self.toast(ctx, ToastKind::Error, msg);
                }
            }
        }
    }

    /// 退出确认中点击“取消”或关闭确认窗口：保持当前未保存修改与窗口打开（T15）。
    pub(crate) fn cancel_close_dialog(&mut self, ctx: &Context) {
        if self.show_close_dialog {
            self.show_close_dialog = false;
            self.set_status(ctx, crate::i18n::trc("已取消退出，未保存修改仍在"));
        }
    }

    /// 退出确认中点击“保存并退出”：逐个保存所有未保存标签页，全部成功才允许关闭窗口（T15/T25）。
    ///
    /// 任一标签页保存失败（路径不可写、另存为取消、保存风险待确认等）都会中止退出，
    /// 保留确认窗口与各文档脏状态，并把活动标签页停在保存失败的那一页方便处理。
    /// 用户随后可再次点击“保存并退出”继续，或点“取消”保留未保存修改。
    pub(crate) fn close_after_save(&mut self, ctx: &Context) -> bool {
        let n = self.tabs.entries.len();
        for i in 0..n {
            if !self.tab_dirty(i) {
                continue;
            }
            // 切到该标签页，使保存对话框/风险与冲突提示对应正确文档。
            if i != self.tabs.active {
                // T26：若该标签页在另一窗格，交换焦点而不是重复载入；焦点窗格不变量保持成立。
                self.focus_tab_index(i, ctx);
            }
            if !self.save_document(ctx) {
                return false;
            }
        }
        // 全部保存成功：退出前落盘会话（顺序与视图）。
        self.save_session();
        self.allow_close = true;
        self.show_close_dialog = false;
        true
    }

    fn handle_close_request(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) {
            let any_dirty = (0..self.tabs.entries.len()).any(|i| self.tab_dirty(i));
            if !self.allow_close && any_dirty {
                // 任意标签页有未保存修改：取消本次关闭并弹出确认窗口（可取消，不丢数据）。
                self.show_close_dialog = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else {
                // 干净退出或用户已确认：保存窗口几何、会话（标签页顺序、固定与视图）。
                self.capture_window_geometry(ctx, true);
                self.save_session();
                // 正常退出时清空草稿备份；只有崩溃/强退才会在下次启动出现草稿提醒。
                // 测试/自定义备份根不自动清理，避免影响临时目录中的测试夹具。
                if self.backup_root.is_none() {
                    self.clear_all_drafts();
                }
            }
        }
    }

    /// T26：左右分屏画布。焦点窗格走常规交互（含全局快捷键）；另一窗格临时把其文档换入
    /// 扁平字段后渲染与交互（不运行全局快捷键），非焦点窗格上的选择/拖动/缩放/右键命令
    /// 随交换写回其文档条目；在其内部按下指针会登记焦点切换请求，帧末统一交换焦点。
    fn split_canvas_ui(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let full = ui.available_rect_before_wrap();
        let gap = 6.0_f32;
        let mid = full.center().x;
        let left_rect = Rect::from_min_max(full.min, egui::pos2(mid - gap * 0.5, full.max.y));
        let right_rect = Rect::from_min_max(egui::pos2(mid + gap * 0.5, full.min.y), full.max);
        let initial_focus_right = self
            .tabs
            .split
            .as_ref()
            .map(|s| s.focus_right)
            .unwrap_or(false);
        let (focused_rect, focused_key, focused_side) = if initial_focus_right {
            (right_rect, "pane-right", PaneSide::Right)
        } else {
            (left_rect, "pane-left", PaneSide::Left)
        };
        let (other_rect, other_key, other_side) = if initial_focus_right {
            (left_rect, "pane-left", PaneSide::Left)
        } else {
            (right_rect, "pane-right", PaneSide::Right)
        };

        // A. 焦点窗格：完整交互（含全局快捷键）。
        ui.scope_builder(egui::UiBuilder::new().max_rect(focused_rect), |ui| {
            ui.set_clip_rect(focused_rect);
            self.canvas_pane_ui(ui, ctx, focused_key, focused_side, true);
        });
        self.canvas = focused_rect;
        let still_same = self.split_enabled()
            && self
                .tabs
                .split
                .as_ref()
                .map(|s| s.focus_right)
                .unwrap_or(false)
                == initial_focus_right;
        if !still_same {
            // 帧内快捷键改变了焦点、分屏或标签页（如 F6 / Ctrl+Tab / Ctrl+W）：本帧不再画另一窗格，
            // 下一帧按新状态绘制，避免两个窗格的交互 id 与实际文档错位。
            let painter = ui.painter_at(full);
            painter.rect_filled(full, 0.0, self.prefs.theme.canvas_bg());
            if self.split_enabled() {
                self.paint_split_divider(&painter, full, mid, gap);
            }
            ctx.request_repaint();
            return;
        }

        // B. 非焦点窗格：临时交换焦点让该文档进入扁平字段；保存/恢复只属于应用级/焦点文档级的
        // 状态：导出对话框、标题缓存，以及 T46–T48 专注/仅路径/折叠恢复/大纲视图模式与投影缓存。
        // 让出视图模式后另一窗格按其自身文档完整地图（含自身 T23 过滤隐藏与媒体窗口）渲染，
        // 绝不复用焦点窗格的专注根/仅路径投影或大纲模式。
        let view_modes = self.take_view_modes_snapshot();
        let export_backup = self.export_dialog.take();
        let title_backup = std::mem::take(&mut self.cached_title);
        self.swap_focus_raw(false, false);
        ui.scope_builder(egui::UiBuilder::new().max_rect(other_rect), |ui| {
            ui.set_clip_rect(other_rect);
            self.canvas_pane_ui(ui, ctx, other_key, other_side, false);
        });
        // 换回原焦点：另一窗格上的选择/拖动/缩放/右键命令已写回其文档条目。
        self.swap_focus_raw(false, false);
        self.restore_view_modes_snapshot(view_modes);
        self.export_dialog = export_backup;
        self.cached_title = title_backup;
        self.canvas = focused_rect;

        // C. 分隔线、焦点描边与窗格标签；跨窗格拖拽幽灵需整幅画布绘制（不被源窗格裁剪）。
        let painter = ui.painter_at(full);
        self.paint_split_divider(&painter, full, mid, gap);
        let accent = crate::theme::SELECTION;
        painter.rect_stroke(
            focused_rect.shrink(1.5),
            2.0,
            egui::Stroke::new(2.0_f32, accent),
            egui::StrokeKind::Inside,
        );
        let lang = self.ui_lang();
        let focused_label = format!(
            "{}（{}）· {}",
            i18n::tr(lang, "焦点窗格"),
            i18n::tr(lang, focused_side.label()),
            self.tab_display_name(self.tabs.active)
        );
        let other_name = self
            .split_other_idx()
            .map(|i| self.tab_display_name(i))
            .unwrap_or_default();
        let other_label = format!("{} · {}", i18n::tr(lang, other_side.label()), other_name);
        self.paint_pane_tag(&painter, focused_rect, &focused_label, accent);
        let muted = crate::theme::with_alpha(self.prefs.theme.text_muted(), 200);
        self.paint_pane_tag(&painter, other_rect, &other_label, muted);
        if self.drag.is_some() {
            self.paint_drag_ghost(&painter);
        }
    }

    /// 分屏分隔线（T26）：中间留出细缝并画出分隔条与细线。
    fn paint_split_divider(&self, painter: &egui::Painter, full: Rect, mid: f32, gap: f32) {
        let divider = Rect::from_min_max(
            egui::pos2(mid - gap * 0.5, full.top()),
            egui::pos2(mid + gap * 0.5, full.bottom()),
        );
        let bar = crate::theme::with_alpha(
            crate::theme::TEXT_MUTED,
            if self.prefs.theme.is_dark() { 110 } else { 70 },
        );
        painter.rect_filled(divider, 0.0, bar);
        painter.line_segment(
            [egui::pos2(mid, full.top()), egui::pos2(mid, full.bottom())],
            egui::Stroke::new(1.0_f32, crate::theme::SELECTION),
        );
    }

    /// 窗格左上角的半透明标签（T26，仅提示焦点与文档名，不阻挡点击）。
    fn paint_pane_tag(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        text: &str,
        color: egui::Color32,
    ) {
        let font = egui::FontId::proportional(12.0);
        let galley = painter.layout_no_wrap(text.to_string(), font, color);
        let pad = egui::vec2(6.0, 3.0);
        let size = galley.size() + pad * 2.0;
        let pos = egui::pos2(rect.left() + 10.0, rect.top() + 8.0);
        let bg = Rect::from_min_size(pos, size);
        let fill = if self.prefs.theme.is_dark() {
            egui::Color32::from_rgba_unmultiplied(0x1E, 0x24, 0x33, 215)
        } else {
            egui::Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 225)
        };
        painter.rect_filled(bg, 4.0, fill);
        painter.rect_stroke(
            bg,
            4.0,
            egui::Stroke::new(1.0_f32, crate::theme::with_alpha(color, 140)),
            egui::StrokeKind::Inside,
        );
        painter.galley(pos + pad, galley, color);
    }

    fn update_title(&mut self, ctx: &Context) {
        let name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| crate::i18n::trc("未命名").to_string());
        let title = crate::ui_fmt!("{}{} - 思维导图", name, if self.dirty { " *" } else { "" });
        if title != self.cached_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.cached_title = title;
        }
    }
}

impl FreemindApp {
    /// 把当前窗口位置/尺寸/最大化状态写回偏好（节流合并写盘；窗口未变化不写）。
    fn capture_window_geometry(&mut self, ctx: &Context, force: bool) {
        if cfg!(test) || std::env::var_os("EFRAME_SCREENSHOT_TO").is_some() {
            return;
        }
        let now = ctx.input(|i| i.time);
        if !force && now - self.last_window_save < 0.35 {
            return;
        }
        self.last_window_save = now;
        let (maximized, minimized, inner_rect) = ctx.input(|i| {
            let vp = i.viewport();
            (
                vp.maximized.unwrap_or(false),
                vp.minimized.unwrap_or(false),
                vp.inner_rect,
            )
        });
        if minimized {
            return;
        }
        let mut changed = false;
        if maximized {
            if !self.prefs.window_maximized {
                self.prefs.window_maximized = true;
                changed = true;
            }
        } else {
            if self.prefs.window_maximized {
                self.prefs.window_maximized = false;
                changed = true;
            }
            if let Some(rect) = inner_rect {
                let (w, h) = (rect.width(), rect.height());
                if !w.is_finite() || !h.is_finite() || w < 100.0 || h < 100.0 {
                    return;
                }
                let near =
                    |a: Option<f32>, b: f32| a.map(|v| (v - b).abs() < 0.75).unwrap_or(false);
                if !near(self.prefs.window_x, rect.left())
                    || !near(self.prefs.window_y, rect.top())
                    || !near(self.prefs.window_w, w)
                    || !near(self.prefs.window_h, h)
                {
                    self.prefs.window_x = Some(rect.left());
                    self.prefs.window_y = Some(rect.top());
                    self.prefs.window_w = Some(w);
                    self.prefs.window_h = Some(h);
                    changed = true;
                }
            }
        }
        if changed {
            self.prefs.save();
        }
    }
}

impl eframe::App for FreemindApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // T73：每帧开始时按当前偏好/系统语言刷新界面渲染语言；切换语言只影响后续绘制。
        let _ = self.ui_lang();
        if std::env::var_os("EFRAME_SCREENSHOT_TO").is_some() {
            ctx.request_repaint();
        }
        // T70：先取回已完成的后台任务（打开/保存/导出），按文档身份与内容版本决定应用或丢弃。
        self.poll_async_tasks(ctx);
        // T25：启动时优先打开命令行指定的文件；没有时尝试还原上次会话的标签页顺序、固定与视图。
        if self.tabs.restore_pending {
            self.tabs.restore_pending = false;
            if let Some(path) = self.initial_path.take() {
                self.open_path_with_backup(&path, ctx);
            } else if std::env::var_os("EFRAME_SCREENSHOT_TO").is_none() {
                self.restore_session(ctx);
            }
        }
        if let Some(path) = self.initial_path.take() {
            // 兜底：未置位 restore_pending 的构造（例如测试）仍按原逻辑打开命令行文件。
            self.open_path_with_backup(&path, ctx);
        }
        // 截图验证辅助：标签页栏（T25）。设置 FREEMIND_SCREENSHOT_EXTRA_TAB=第二个文件路径，
        // 在首个文件打开后再开第二个标签页；可选 FREEMIND_SCREENSHOT_PIN_FIRST 固定首个标签页。
        #[cfg(feature = "screenshot")]
        if let Some(extra) = std::env::var_os("FREEMIND_SCREENSHOT_EXTRA_TAB") {
            if self.tabs.entries.len() == 1 && self.file_path.is_some() {
                let p = PathBuf::from(extra);
                self.open_path_with_backup(&p, ctx);
                if std::env::var_os("FREEMIND_SCREENSHOT_PIN_FIRST").is_some() {
                    self.set_tab_pinned(0, true, ctx);
                }
            }
        }
        // 截图验证辅助：分屏视图（T26）。设置 FREEMIND_SCREENSHOT_SPLIT=1 时自动开启左右分屏
        // （已有第二个标签页则显示它，否则新开空白页）；可选 FREEMIND_SCREENSHOT_SPLIT_FOCUS_RIGHT 把焦点切到右侧。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_SPLIT").is_some() {
            if !self.split_enabled() {
                self.set_split_enabled(true, ctx);
            }
            if std::env::var_os("FREEMIND_SCREENSHOT_SPLIT_FOCUS_RIGHT").is_some()
                && self.focused_pane() == PaneSide::Left
            {
                self.toggle_focus_pane(ctx);
            }
        }
        // 截图验证辅助：指定草稿目录并触发启动扫描（仅 screenshot feature 构建）
        #[cfg(feature = "screenshot")]
        if let Some(dir) = std::env::var_os("FREEMIND_SCREENSHOT_DRAFTS_DIR") {
            if self.backup_root.is_none() {
                self.backup_root = Some(PathBuf::from(dir));
            }
        }
        // T13：启动时扫描一次备份目录，列出可恢复草稿
        self.check_startup_drafts();
        // 截图验证辅助：保存冲突窗口
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_CONFLICT").is_some()
            && self.pending_conflict.is_none()
        {
            let path = self
                .file_path
                .clone()
                .unwrap_or_else(|| PathBuf::from(crate::i18n::trc("外部修改.mm")));
            self.pending_conflict = Some(PendingConflict {
                path,
                changed: true,
                deleted: false,
                other_instance: true,
            });
        }
        // 截图验证辅助：历史版本窗口（T14）。先记录加载状态，再制造一处修改/新增，
        // 打开窗口并选中首个可恢复变更，便于核对版本列表、ID 对比与恢复按钮状态。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_HISTORY").is_some()
            && self.history_view.is_none()
            && self.file_path.is_some()
        {
            if self.backup_root.is_none() {
                self.backup_root = std::env::current_dir()
                    .ok()
                    .map(|dir| dir.join("target").join("history-shot-backup"));
            }
            let _ = self.capture_history_version();
            let root = self.map.root.id;
            if let Some(first) = self.map.root.children.first().map(|child| child.id) {
                if let Some(node) = self.map.find_mut(first) {
                    node.text.push_str("（截图改动）");
                }
            }
            let _ = self
                .map
                .add_child(root, crate::i18n::trc("截图新增节点"), None);
            self.touch();
            self.open_history_view(ctx);
            if let Some(view) = self.history_view.as_mut() {
                view.selected_change = view.changes.iter().position(|change| change.restorable);
            }
        }
        // 截图验证辅助：删除但保留孩子的引用确认窗口（T18）。在复杂样本中选择
        // 有入边箭头且带孩子的“右侧分支 A”，弹出确认但不执行删除。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_KEEP_DELETE").is_some()
            && self.pending_keep_delete.is_none()
        {
            let mut target = None;
            self.map.for_each(|node| {
                if target.is_none() && node.file_id.as_deref() == Some("ID_a") {
                    target = Some(node.id);
                }
            });
            if let Some(id) = target {
                self.select_only(id);
                self.delete_selected_keep_children(ctx);
            }
        }
        // 截图验证辅助：多选高亮（选根节点下前两个子节点并展开大纲；T08）
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_MULTISELECT").is_some()
            && self.selected_ids().len() <= 1
        {
            let ids: Vec<NodeId> = self
                .map
                .root
                .children
                .iter()
                .take(2)
                .map(|c| c.id)
                .collect();
            if let Some(first) = ids.first().copied() {
                self.select_only(first);
                for id in ids.iter().skip(1) {
                    self.toggle_select_node(*id);
                }
                self.prefs.show_outline = true;
            }
        }
        // 截图验证辅助：仅 `screenshot` feature 构建，打开选中富文本节点的编辑框
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_RICH_EDITOR").is_some()
            && self.rich_editor.is_none()
        {
            // 优先用当前选中的富文本节点；打开文件后尚无选区时退回到富文本根节点。
            let target = self
                .selected
                .filter(|id| {
                    self.map
                        .find(*id)
                        .map(|n| n.rich_html.is_some())
                        .unwrap_or(false)
                })
                .or_else(|| {
                    self.map
                        .find(self.map.root.id)
                        .map(|n| n.rich_html.is_some())
                        .unwrap_or(false)
                        .then_some(self.map.root.id)
                });
            if let Some(id) = target {
                self.select_only(id);
                self.open_rich_editor(id, ctx);
            }
        }
        // 截图验证辅助：附件列表窗口与图片放大窗口（T30/T31）
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_RESOURCES").is_some() {
            self.show_resources = true;
        }
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_IMAGE_VIEWER").is_some()
            && self.image_viewer.is_none()
        {
            let base = self.map_base_dir();
            if let Some(entry) = crate::media::collect_resources(&self.map, base.as_deref())
                .into_iter()
                .find(|e| e.kind.previewable())
            {
                self.open_image_viewer(&entry.src, entry.node_ids.first().copied());
            }
        }
        // 截图验证辅助：选中带富文本备注的节点并展开底部常驻备注面板（T28）。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_NOTES_PANEL").is_some()
            && !self.prefs.show_notes_panel
        {
            let mut target: Option<NodeId> = None;
            self.map.for_each(|n| {
                if target.is_none()
                    && n.note_html
                        .as_deref()
                        .map(|h| h.contains("<table"))
                        .unwrap_or(false)
                {
                    target = Some(n.id);
                }
            });
            if let Some(id) = target.or(self.selected) {
                self.select_only(id);
            }
            self.prefs.show_notes_panel = true;
        }
        // 截图验证辅助：保存风险弹窗
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_PENDING_SAVE").is_some()
            && self.pending_save.is_none()
            && self.file_path.is_some()
        {
            let _ = self.save_document(ctx);
        }
        // 截图验证辅助：富文本备注降级确认提示
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_NOTE_CONFIRM").is_some()
            && self.note_editor.is_none()
        {
            let mut target = None;
            self.map.for_each(|n| {
                if target.is_none()
                    && n.note_html
                        .as_deref()
                        .map(crate::rich::html_body_has_formatting)
                        .unwrap_or(false)
                {
                    target = Some(n.id);
                }
            });
            if let Some(id) = target {
                self.select_only(id);
                self.open_note_editor(ctx);
                if let Some(e) = self.note_editor.as_mut() {
                    e.buf.push_str("（修改）");
                    e.confirm_lossy = true;
                }
            }
        }
        // 截图验证辅助：合并相邻同级节点的备注冲突预览（T17）。仅在 screenshot 构建生效；
        // 取根节点下前两个子节点并确保它们都带备注，随后触发预览窗口而不执行合并。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_MERGE_PREVIEW").is_some()
            && self.pending_merge.is_none()
            && self.editing.is_none()
        {
            let ids: Vec<NodeId> = self
                .map
                .root
                .children
                .iter()
                .take(2)
                .map(|child| child.id)
                .collect();
            if ids.len() == 2 {
                for (index, id) in ids.iter().enumerate() {
                    if let Some(node) = self.map.find_mut(*id) {
                        if node
                            .note
                            .as_deref()
                            .map(|s| s.trim().is_empty())
                            .unwrap_or(true)
                        {
                            node.note = Some(crate::ui_fmt!("合并备注 {}", index + 1));
                        }
                    }
                }
                self.select_only(ids[0]);
                self.toggle_select_node(ids[1]);
                self.merge_selected_siblings(ctx);
            }
        }
        // 截图验证辅助：独占大纲编辑（T48，可用 FREEMIND_SCREENSHOT_OUTLINE=1 验证界面）。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_OUTLINE").is_some()
            && !self.outline_mode
            && !self.png_need_frame
        {
            let target = self
                .map
                .root
                .children
                .first()
                .map(|c| c.id)
                .unwrap_or(self.map.root.id);
            self.select_only(target);
            self.set_outline_mode(true, ctx);
            if self.map.find(target).is_some() {
                self.outline_begin_edit(target, ctx);
            }
        }
        // 截图验证辅助：专注临时根与面包屑（T47）。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_FOCUS").is_some()
            && self.focus_root.is_none()
            && !self.png_need_frame
        {
            let target = self
                .map
                .root
                .children
                .first()
                .and_then(|c| c.children.first().map(|g| g.id).or(Some(c.id)))
                .unwrap_or(self.map.root.id);
            self.select_only(target);
            self.enter_focus(ctx);
        }
        // 截图验证辅助：仅显示路径过滤（T46）。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_PATHONLY").is_some()
            && self.path_only.is_none()
            && !self.png_need_frame
            && self.focus_root.is_none()
        {
            let target = self
                .map
                .root
                .children
                .first()
                .and_then(|c| c.children.first().map(|g| g.id).or(Some(c.id)))
                .unwrap_or(self.map.root.id);
            self.select_only(target);
            self.show_only_path_cmd(ctx);
        }
        // 截图验证辅助：链接管理窗口（T38）。选中首个带链接的非根节点并打开窗口。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_LINK_EDITOR").is_some()
            && self.link_editor.is_none()
            && self.file_path.is_some()
        {
            let mut target = None;
            self.map.for_each(|n| {
                if target.is_none() && n.id != self.map.root.id && n.primary_link().is_some() {
                    target = Some(n.id);
                }
            });
            if let Some(id) = target {
                self.select_only(id);
                self.open_link_editor(ctx);
            }
        }
        // 截图验证辅助：箭头编辑窗口（T39）。选中首条可解析目标箭头的源节点并打开编辑。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_ARROW_EDITOR").is_some()
            && self.arrow_editor.is_none()
            && self.file_path.is_some()
        {
            let mut target = None;
            self.map.for_each(|n| {
                if target.is_none() {
                    if let Some(index) = n.arrowlinks.iter().position(|a| a.target.is_some()) {
                        target = Some((n.id, index));
                    }
                }
            });
            if let Some((id, index)) = target {
                self.select_only(id);
                self.open_arrow_editor(id, index, ctx);
            }
        }
        // 截图验证辅助：外部资源打开确认窗口（T38）。选中首个 http/https 链接并触发打开。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_LINK_CONFIRM").is_some()
            && self.pending_link_open.is_none()
            && self.file_path.is_some()
        {
            let mut target = None;
            self.map.for_each(|n| {
                if target.is_none() {
                    if let Some(link) = n.primary_link() {
                        if is_safe_link(link) {
                            target = Some(n.id);
                        }
                    }
                }
            });
            if let Some(id) = target {
                self.select_only(id);
                self.open_link(ctx);
            }
        }
        // 把 .mm / .opml / .md 文件拖进窗口即可打开（覆盖前自动备份）；
        // T29：拖入图片文件则插入富文本编辑器光标处或当前选中节点。
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            let mut open_candidate: Option<PathBuf> = None;
            for path in dropped {
                if !path.is_file() {
                    continue;
                }
                if crate::media::is_image_path(&path) {
                    if let Some(editor) = self.rich_editor.as_mut() {
                        editor.pending_images.push(path);
                    } else {
                        self.insert_image_file_into_selected(&path, ctx);
                    }
                } else if open_candidate.is_none() {
                    open_candidate = Some(path);
                }
            }
            if let Some(path) = open_candidate {
                // 截图验证辅助：T62 首选项窗口与命令面板（仅 screenshot feature 构建）。
                #[cfg(feature = "screenshot")]
                if std::env::var_os("FREEMIND_SCREENSHOT_PREFS").is_some() && !self.show_preferences
                {
                    self.open_preferences();
                }
                #[cfg(feature = "screenshot")]
                if std::env::var_os("FREEMIND_SCREENSHOT_PALETTE").is_some()
                    && self.palette.is_none()
                {
                    self.open_command_palette();
                    if let Some(state) = self.palette.as_mut() {
                        state.query = "重做".to_string();
                        state.focus_pending = false;
                    }
                }
                // T70：拖入 .mm 同样走后台加载；OPML/Markdown 在异步入口内回退同步导入路径。
                self.open_path_async(&path, ctx);
            }
        }
        // 截图验证辅助：右侧样式面板与指定节点（T32/T35/T36）。
        // 设置 FREEMIND_SCREENSHOT_STYLE=1 打开样式面板；可选 FREEMIND_SCREENSHOT_SELECT_TEXT
        // 按文字片段选中首个匹配节点，便于截图核对面板与画布/导出是否一致。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_STYLE").is_some() && !self.prefs.show_inspector {
            self.prefs.show_inspector = true;
        }
        // 截图验证辅助：FreeMind 风格图标小窗（仅 screenshot feature 构建）。
        // 设置 FREEMIND_SCREENSHOT_ICON_PICKER=1 时自动打开图标小窗（不改变文档）。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_ICON_PICKER").is_some() && !self.show_icon_picker {
            self.show_icon_picker = true;
        }
        // 截图验证辅助：T59/T60 打印预览窗口（仅 screenshot feature 构建）。
        // 设置 FREEMIND_SCREENSHOT_PRINT=1 自动打开打印预览；可选 FREEMIND_SCREENSHOT_PRINT_TILE=1
        // 切换到“多页拼接”，用于截图核对每页真实缩略图与设置界面。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_PRINT").is_some() && self.print_dialog.is_none() {
            self.open_print_preview();
            if std::env::var_os("FREEMIND_SCREENSHOT_PRINT_TILE").is_some() {
                if let Some(dialog) = self.print_dialog.as_mut() {
                    dialog.options.fit = crate::print::PrintFit::Tile;
                }
            }
        }
        #[cfg(feature = "screenshot")]
        if let Some(needle) = std::env::var_os("FREEMIND_SCREENSHOT_SELECT_TEXT") {
            let needle = needle.to_string_lossy().to_string();
            if !needle.is_empty() && self.editing.is_none() {
                let mut target = None;
                self.map.for_each(|n| {
                    if target.is_none() && n.text.contains(&needle) {
                        target = Some(n.id);
                    }
                });
                if let Some(id) = target {
                    if self.selected != Some(id) {
                        self.select_only(id);
                    }
                }
            }
        }
        self.tick_autosave(ctx);
        self.tick_history(ctx);
        self.paste_detector.sync_frame(ctx);
        self.handle_screenshot_events(ctx);
        self.handle_close_request(ctx);
        self.update_title(ctx);
        // T46/T47：在绘制各面板前刷新专注/仅路径视图投影，保证侧栏与画布一致。
        self.refresh_view_projection();
        self.top_bar(ctx);
        self.focus_bar(ctx);
        // 顶栏可能切换专注/大纲模式或打开过滤窗口，面板绘制前再校正一次投影缓存。
        self.refresh_view_projection();
        self.bottom_bar(ctx);
        // T28：底部常驻富文本备注面板（可收起；截图导出时隐藏浮层）
        if self.prefs.show_notes_panel && !self.png_need_frame {
            self.notes_panel(ctx);
        }
        if self.prefs.show_outline && !self.png_need_frame && !self.outline_mode {
            self.outline_panel(ctx);
        }
        if self.prefs.show_inspector && !self.png_need_frame {
            self.inspector_panel(ctx);
        }
        // T34：中央区域背景跟随导图主题（与界面深浅分离）。
        let bg = self.style.map_palette().canvas_bg;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(bg))
            .show(ctx, |ui| {
                if self.split_enabled() {
                    self.split_canvas_ui(ui, ctx);
                } else if self.outline_mode {
                    self.outline_editor_ui(ui, ctx);
                } else {
                    self.canvas_ui(ui, ctx);
                }
            });
        // T26：应用非焦点窗格内点击产生的焦点切换请求（帧末统一交换，保证本帧两窗格绘制一致）；
        // 并取消在两窗格之外（分隔缝/面板外）释放的拖拽。
        self.apply_pending_pane_focus(ctx);
        if self.drag.is_some() && ctx.input(|i| i.pointer.any_released()) {
            self.drag = None;
            self.drop_target = None;
            self.clear_drag_source_tracking();
        }
        // T22：画布/大纲在本次交互中可能改变主选；在绘制搜索栏前同步“当前分支”结果。
        self.sync_search_selection();
        if self.search.open && !self.png_need_frame {
            self.search_bar(ctx);
        }
        // T23：条件过滤窗口（视图状态；不写入文档）。
        if self.filter.open && !self.png_need_frame {
            self.filter_window(ctx);
        }
        self.refresh_history_diff_if_stale();
        self.show_windows(ctx);
        // 底部选中节点快捷操作条 / 顶部新手引导 / 操作反馈 toast（均在普通窗口之上、截图帧隐藏）。
        if !self.png_need_frame {
            self.selection_toolbar_ui(ctx);
            self.newbie_guide_ui(ctx);
            self.draft_notice_ui(ctx);
            self.toast_ui(ctx);
        }
        // T25：视图/标签页布局变化且指针空闲时把会话落盘；截图/无头验证不覆盖用户真实会话。
        self.capture_window_geometry(ctx, false);
        self.maybe_save_session(ctx);
    }
}

/// 单字段替换计划：只有实际变化时才保存新文本（T06）。
#[derive(Default)]
struct ReplaceFieldPlan {
    title: Option<String>,
    note: Option<String>,
    title_lossy: bool,
    note_lossy: bool,
    occurrences: usize,
}

/// 全部替换计划及富文本降级计数（T06）。
#[derive(Default)]
struct ReplaceAllPlan {
    changes: Vec<(NodeId, ReplaceFieldPlan)>,
    occurrences: usize,
    lossy_titles: usize,
    lossy_notes: usize,
}

/// 不区分大小写地将 `haystack` 中的 `needle` 字面量替换为 `replacement`。
/// `limit` 为 `Some(n)` 时最多替换 n 处；返回新文本与实际替换处数（T06）。
fn replace_ci_literal(
    haystack: &str,
    needle: &str,
    replacement: &str,
    limit: Option<usize>,
) -> (String, usize) {
    let ranges = ci_match_ranges(haystack, needle);
    if ranges.is_empty() {
        return (haystack.to_string(), 0);
    }
    let mut out = String::with_capacity(haystack.len());
    let mut last = 0usize;
    let mut count = 0usize;
    let max = limit.unwrap_or(usize::MAX);
    for (start, end) in ranges.into_iter().take(max) {
        out.push_str(&haystack[last..start]);
        out.push_str(replacement);
        last = end;
        count += 1;
    }
    out.push_str(&haystack[last..]);
    (out, count)
}

/// 将标题纯文本写回节点：有富文本原文时保留其 `<head>`/外框，正文按纯文本
/// 重建（T02/T06）；调用方已就格式降级取得确认。
fn apply_title_replacement(node: &mut Node, new_title: String) {
    node.text = new_title.clone();
    if let Some(raw) = node.rich_html.take() {
        node.rich_html = Some(crate::rich::rebuild_html(
            Some(&raw),
            &crate::rich::plain_to_note_body(&new_title),
        ));
    }
}

/// 将备注纯文本写回节点：备注清空时移除 NOTE；有原文时保留外框并重建正文。
/// 标题的 `rich_html` 不会被触碰（T02/T06）。
fn apply_note_replacement(node: &mut Node, new_note: String) {
    if new_note.trim().is_empty() {
        node.note = None;
        node.note_html = None;
        return;
    }
    if let Some(raw) = node.note_html.take() {
        node.note_html = Some(crate::rich::rebuild_html(
            Some(&raw),
            &crate::rich::plain_to_note_body(&new_note),
        ));
    }
    node.note = Some(new_note);
}

/// 应用定制后的现代浅色/深色界面视觉主题（柔和面板底色、克制分割线、统一圆角与悬停反馈）。
fn apply_visuals(ctx: &Context, mode: ThemeMode) {
    use egui::Stroke;
    let mut visuals = match mode {
        ThemeMode::Light => {
            let mut v = egui::Visuals::light();
            v.panel_fill = Color32::from_rgb(0xFA, 0xFB, 0xFC);
            v.window_fill = Color32::from_rgb(0xFF, 0xFF, 0xFF);
            v.extreme_bg_color = Color32::from_rgb(0xF3, 0xF5, 0xF8);
            v.faint_bg_color = Color32::from_rgb(0xF4, 0xF6, 0xF9);
            v.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xE2, 0xE8, 0xF0));
            v.selection.bg_fill = Color32::from_rgb(0xDB, 0xEA, 0xFE);
            v.selection.stroke = Stroke::new(1.0_f32, theme::SELECTION);
            v.widgets.noninteractive.bg_fill = Color32::from_rgb(0xFA, 0xFB, 0xFC);
            v.widgets.noninteractive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(0xE5, 0xE9, 0xF0));
            v.widgets.noninteractive.fg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(0x33, 0x41, 0x55));
            v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            v.widgets.inactive.bg_fill = Color32::from_rgb(0xF1, 0xF5, 0xF9);
            v.widgets.inactive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(0xE2, 0xE8, 0xF0));
            v.widgets.inactive.fg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(0x1E, 0x29, 0x3B));
            v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xEA, 0xF0, 0xF7);
            v.widgets.hovered.bg_fill = Color32::from_rgb(0xE8, 0xEE, 0xF6);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xCB, 0xD5, 0xE1));
            v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x0F, 0x17, 0x2A));
            v.widgets.active.weak_bg_fill = Color32::from_rgb(0xDB, 0xEA, 0xFE);
            v.widgets.active.bg_fill = Color32::from_rgb(0xDB, 0xEA, 0xFE);
            v.widgets.active.bg_stroke = Stroke::new(1.0_f32, theme::SELECTION);
            v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x1D, 0x4E, 0xD8));
            v.widgets.open.weak_bg_fill = Color32::from_rgb(0xEA, 0xF0, 0xF7);
            v.widgets.open.bg_fill = Color32::from_rgb(0xEA, 0xF0, 0xF7);
            v.widgets.open.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xCB, 0xD5, 0xE1));
            v.window_shadow = egui::epaint::Shadow {
                offset: [0, 6],
                blur: 18,
                spread: 0,
                color: Color32::from_black_alpha(26),
            };
            v.popup_shadow = egui::epaint::Shadow {
                offset: [0, 4],
                blur: 12,
                spread: 0,
                color: Color32::from_black_alpha(22),
            };
            v
        }
        ThemeMode::Dark => {
            let mut v = egui::Visuals::dark();
            v.panel_fill = Color32::from_rgb(0x1B, 0x20, 0x2B);
            v.window_fill = Color32::from_rgb(0x1F, 0x25, 0x33);
            v.extreme_bg_color = Color32::from_rgb(0x13, 0x17, 0x20);
            v.faint_bg_color = Color32::from_rgb(0x23, 0x2A, 0x38);
            v.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x33, 0x3E, 0x52));
            v.selection.bg_fill = Color32::from_rgb(0x1E, 0x3A, 0x5F);
            v.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x60, 0xA5, 0xFA));
            v.widgets.noninteractive.bg_fill = Color32::from_rgb(0x1B, 0x20, 0x2B);
            v.widgets.noninteractive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(0x2C, 0x35, 0x47));
            v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            v.widgets.inactive.bg_fill = Color32::from_rgb(0x25, 0x2C, 0x3B);
            v.widgets.inactive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(0x33, 0x3E, 0x52));
            v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x2B, 0x34, 0x46);
            v.widgets.hovered.bg_fill = Color32::from_rgb(0x2F, 0x39, 0x4C);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x47, 0x55, 0x69));
            v.widgets.active.weak_bg_fill = Color32::from_rgb(0x1E, 0x3A, 0x5F);
            v.widgets.active.bg_fill = Color32::from_rgb(0x1E, 0x3A, 0x5F);
            v.widgets.active.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x60, 0xA5, 0xFA));
            v.widgets.open.weak_bg_fill = Color32::from_rgb(0x2B, 0x34, 0x46);
            v.widgets.open.bg_fill = Color32::from_rgb(0x2B, 0x34, 0x46);
            v.window_shadow = egui::epaint::Shadow {
                offset: [0, 8],
                blur: 22,
                spread: 0,
                color: Color32::from_black_alpha(96),
            };
            v.popup_shadow = egui::epaint::Shadow {
                offset: [0, 4],
                blur: 14,
                spread: 0,
                color: Color32::from_black_alpha(80),
            };
            v
        }
    };
    let radius = egui::CornerRadius::same(6);
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    visuals.menu_corner_radius = egui::CornerRadius::same(8);
    visuals.widgets.noninteractive.corner_radius = radius;
    visuals.widgets.inactive.corner_radius = radius;
    visuals.widgets.hovered.corner_radius = radius;
    visuals.widgets.active.corner_radius = radius;
    visuals.widgets.open.corner_radius = radius;
    visuals.widgets.hovered.expansion = 0.0;
    visuals.widgets.active.expansion = 0.0;
    let egui_theme = match mode {
        ThemeMode::Light => egui::Theme::Light,
        ThemeMode::Dark => egui::Theme::Dark,
    };
    ctx.set_theme(egui_theme);
    ctx.set_visuals_of(egui_theme, visuals.clone());
    ctx.set_visuals(visuals);
}

/// T62：应用界面字号偏好（以 egui 默认样式为基准缩放全部文本样式，避免重复调用叠加缩放），
/// 同时应用统一的舒适控件内边距与菜单留白。
fn apply_ui_font(ctx: &Context, ui_font_size: f32) {
    let size = if ui_font_size.is_finite() {
        ui_font_size.clamp(11.0, 22.0)
    } else {
        14.0
    };
    let scale = size / 14.0;
    let base = egui::Style::default();
    ctx.all_styles_mut(|style| {
        for (text_style, font_id) in style.text_styles.iter_mut() {
            if let Some(base_font) = base.text_styles.get(text_style) {
                font_id.size = base_font.size * scale;
            }
        }
        style.spacing.button_padding = egui::vec2(9.0, 4.5);
        style.spacing.item_spacing = egui::vec2(7.0, 5.0);
        style.spacing.menu_margin = egui::Margin::same(8);
        style.spacing.window_margin = egui::Margin::same(14);
    });
}
// ---------------------------------------------------------------------------
// T26 跨图拖放/复制辅助：源拖拽组（受源文档选区与 T46/T47/T23 视图约束）、
// 过滤隐藏标记清理与只复制节点内的图片引用改写（资源迁移由 media.rs 负责）
// ---------------------------------------------------------------------------

/// 跨图拖放的源拖拽组：按源文档选区规则取顶层节点，并受源窗格拖拽启动时的专注/仅路径
/// 投影（T46/T47）与 T23 过滤隐藏约束——投影之外或隐藏的节点不能参与跨图复制。
pub(crate) fn drag_group_in_doc(
    doc: &Document,
    drag_id: NodeId,
    focus_root: Option<NodeId>,
    path_only: Option<NodeId>,
) -> Vec<NodeId> {
    let map = &doc.map;
    if map.find(drag_id).is_none() {
        return Vec::new();
    }
    let root = map.root.id;
    // 根/专注临时根自身的拖拽交给调用方按既有规则拒绝。
    if drag_id == root || focus_root == Some(drag_id) {
        return vec![drag_id];
    }
    // 源窗格当前显示投影（专注/仅路径）内的节点集合；T23 过滤隐藏节点同样不可参与拖出。
    let projection = if let Some(target) = path_only {
        map.project_path_only(target)
    } else if let Some(focus) = focus_root {
        map.project_focus(focus)
    } else {
        None
    };
    let mut projected_ids: HashSet<NodeId> = HashSet::new();
    if let Some(p) = &projection {
        p.for_each(|n| {
            projected_ids.insert(n.id);
        });
    }
    let visible = |id: NodeId| -> bool {
        let Some(node) = map.find(id) else {
            return false;
        };
        if projection.is_some() && !projected_ids.contains(&id) {
            return false;
        }
        !node.filter_hidden
    };
    if !visible(drag_id) {
        return Vec::new();
    }
    // 源文档完整选区（与 `selected_ids` 规则一致：主选在前、多选去重、过滤不存在）。
    let mut selected: Vec<NodeId> = Vec::new();
    if let Some(sel) = doc.selected {
        if map.find(sel).is_some() {
            selected.push(sel);
        }
    }
    for &id in &doc.multi_selected {
        if Some(id) != doc.selected && !selected.contains(&id) && map.find(id).is_some() {
            selected.push(id);
        }
    }
    if selected.len() > 1 && selected.contains(&drag_id) {
        // 多选批量：排除根/专注临时根/当前视图不可见节点后取顶层（忽略祖先也已选中的后代），按文档顺序。
        let candidates: Vec<NodeId> = selected
            .iter()
            .copied()
            .filter(|id| *id != root && focus_root != Some(*id) && visible(*id))
            .collect();
        let top: Vec<NodeId> = candidates
            .iter()
            .copied()
            .filter(|id| {
                let mut cur = map.parent_of(*id);
                while let Some(parent) = cur {
                    if parent != root && candidates.contains(&parent) {
                        return false;
                    }
                    cur = map.parent_of(parent);
                }
                true
            })
            .collect();
        let mut out: Vec<NodeId> = Vec::new();
        map.for_each(|node| {
            if top.contains(&node.id) && !out.contains(&node.id) {
                out.push(node.id);
            }
        });
        if !out.is_empty() {
            return out;
        }
    }
    vec![drag_id]
}

/// 清除复制子树内所有节点的 T23 过滤隐藏标记（视图状态不跨文档复制）。
fn clear_filter_hidden_in_subtree(node: &mut Node) {
    node.filter_hidden = false;
    node.filter_unfolded = false;
    for child in &mut node.children {
        clear_filter_hidden_in_subtree(child);
    }
}

/// 把跨图复制得到的图片引用改写映射只应用到被复制的节点子树（富文本标题与备注 HTML）；
/// 扫描/改写算法复用 `media::rewrite_html_image_srcs`，不触碰目标图原有节点（T29–T31）。
fn rewrite_node_img_srcs_with_mapping(node: &mut Node, mapping: &HashMap<String, String>) {
    if let Some(html) = node.rich_html.as_deref() {
        let (new_html, changed) = crate::media::rewrite_html_image_srcs(html, mapping);
        if changed > 0 {
            node.rich_html = Some(new_html);
        }
    }
    if let Some(html) = node.note_html.as_deref() {
        let (new_html, changed) = crate::media::rewrite_html_image_srcs(html, mapping);
        if changed > 0 {
            node.note_html = Some(new_html);
        }
    }
    for child in &mut node.children {
        rewrite_node_img_srcs_with_mapping(child, mapping);
    }
}

/// 把跨图复制得到的自定义图标代码改写映射只应用到被复制的节点子树（T37 + T26）；
/// 目标文档原有节点的同名图标引用保持不动。
fn rewrite_node_icon_codes_with_mapping(node: &mut Node, mapping: &HashMap<String, String>) {
    for icon in &mut node.icons {
        if let Some(new_code) = mapping.get(icon) {
            if new_code != icon {
                *icon = new_code.clone();
            }
        }
    }
    for child in &mut node.children {
        rewrite_node_icon_codes_with_mapping(child, mapping);
    }
}

/// 校验外部链接协议白名单，仅允许安全链接（防止恶意 .mm 借 ShellExecute 执行本地程序）。
pub(crate) fn is_safe_link(url: &str) -> bool {
    let s = url.trim();
    if s.is_empty() || s.chars().any(|c| c.is_control()) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
}

/// 箭头编辑表单校验失败时：写窗口内提示与状态栏，返回 false（不修改文档，T39）。
fn arrow_editor_invalid(app: &mut FreemindApp, ctx: &Context, msg: String) -> bool {
    if let Some(editor) = app.arrow_editor.as_mut() {
        editor.status = msg.clone();
    }
    app.set_status(ctx, msg);
    false
}

/// 提取 URL scheme（`http:`、`https:`、`mailto:`、`file:` 等，T38）。
///
/// 排除 Windows 盘符：单个字母后跟 `:` 且下一字符为 `/` 或 `\` 时视为本地路径。
fn url_scheme(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    let mut i = 1;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'+' | b'-' | b'.'))
    {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b':' {
        return None;
    }
    if i == 1 && matches!(bytes.get(i + 1), Some(b'/') | Some(b'\\')) {
        return None;
    }
    Some(&s[..i])
}

/// 把链接中的相对路径按当前导图目录解析；缺少基准目录时返回提示目标（T38）。
fn resolve_maybe_relative(raw: &str, base_dir: Option<&Path>) -> Result<PathBuf, LinkTarget> {
    let p = Path::new(raw);
    if p.is_absolute() {
        return Ok(p.to_path_buf());
    }
    match base_dir {
        Some(base) => Ok(base.join(p)),
        None => Err(LinkTarget::RelativeWithoutBase {
            raw: raw.to_string(),
        }),
    }
}

/// 解析链接文本（T38）：返回如何打开它；本函数不访问文件系统（存在性由打开流程检查）。
///
/// - `#ID`：当前导图节点；
/// - `路径.mm#ID`：跨图节点（相对路径基于 `base_dir`，即当前文档所在目录）；
/// - `路径.mm`：另一个导图文件；
/// - `http/https/mailto:`：外部 URL；
/// - `file:`、绝对路径或相对路径：本地文件/目录（打开前需确认）；
/// - 其它协议或控制字符：拒绝并保留原文。
pub(crate) fn classify_link(raw: &str, base_dir: Option<&Path>) -> LinkTarget {
    let s = raw.trim();
    if s.is_empty() {
        return LinkTarget::Invalid {
            detail: crate::i18n::trc("链接为空").to_string(),
        };
    }
    if s.chars().any(|c| c.is_control()) {
        return LinkTarget::Invalid {
            detail: crate::i18n::trc("链接包含控制字符").to_string(),
        };
    }
    if let Some(rest) = s.strip_prefix('#') {
        let id = rest.trim();
        if id.is_empty() {
            return LinkTarget::Invalid {
                detail: crate::i18n::trc("内部链接缺少节点 ID").to_string(),
            };
        }
        return LinkTarget::LocalNode {
            file_id: id.to_string(),
        };
    }
    if let Some(scheme) = url_scheme(s) {
        let lower = scheme.to_ascii_lowercase();
        if lower == "http" || lower == "https" || lower == "mailto" {
            if is_safe_link(s) {
                return LinkTarget::Url(s.to_string());
            }
            return LinkTarget::Invalid {
                detail: crate::i18n::trc("链接格式不合法").to_string(),
            };
        }
        if lower == "file" {
            let mut rest = &s[scheme.len() + 1..];
            if let Some(stripped) = rest.strip_prefix("//") {
                rest = stripped;
            }
            let rest = rest.trim();
            if rest.is_empty() {
                return LinkTarget::Invalid {
                    detail: crate::i18n::trc("file 链接缺少路径").to_string(),
                };
            }
            // Windows 下 file:///C:/dir/file 的路径部分会以 “/C:/...” 开头。
            let path_str = if cfg!(windows)
                && rest.starts_with('/')
                && rest.as_bytes().get(2) == Some(&b':')
            {
                &rest[1..]
            } else {
                rest
            };
            let path = Path::new(path_str);
            if path.is_absolute() {
                return LinkTarget::LocalPath {
                    path: path.to_path_buf(),
                };
            }
            return match resolve_maybe_relative(path_str, base_dir) {
                Ok(path) => LinkTarget::LocalPath { path },
                Err(t) => t,
            };
        }
        return LinkTarget::Unsafe { raw: s.to_string() };
    }
    // 本地 `.mm`：支持 `路径.mm#ID`（跨图节点）与 `路径.mm`（打开导图文件）。
    if let Some(hash) = s.rfind('#') {
        let (path_part, frag) = (&s[..hash], &s[hash + 1..]);
        if path_part.to_ascii_lowercase().ends_with(".mm") {
            let path = match resolve_maybe_relative(path_part, base_dir) {
                Ok(p) => p,
                Err(t) => return t,
            };
            let fid = frag.trim();
            if fid.is_empty() {
                return LinkTarget::MapFile { path };
            }
            return LinkTarget::CrossMapNode {
                path,
                file_id: fid.to_string(),
            };
        }
    }
    if s.to_ascii_lowercase().ends_with(".mm") {
        let path = match resolve_maybe_relative(s, base_dir) {
            Ok(p) => p,
            Err(t) => return t,
        };
        return LinkTarget::MapFile { path };
    }
    match resolve_maybe_relative(s, base_dir) {
        Ok(path) => LinkTarget::LocalPath { path },
        Err(t) => t,
    }
}

/// 原子写临时文件路径：与目标同目录、点号开头并带 `.tmp-<pid>-<纳秒>` 后缀，便于识别与清理。
fn atomic_temp_path(path: &Path) -> PathBuf {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    path.with_file_name(format!(
        ".{}.tmp-{}-{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("mindmap"),
        std::process::id(),
        ts
    ))
}

/// 原子写文件：先写入同目录临时文件，再用一次 rename 替换目标，避免异常中断损坏原文件。
///
/// 临时文件命名见 [`atomic_temp_path`]；任何失败都会清理临时文件，
/// 且**不会**退化为直接覆盖目标文件——替换失败时原文件保持原样，调用方可以稍后重试。
pub(crate) fn write_file_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = atomic_temp_path(path);
    if let Err(e) = std::fs::write(&tmp, data) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// 按导出设置生成文件字节（不选择路径、不修改文档；分支选项按传入的主选解析）。
///
/// 供同步的 [`FreemindApp::export_dialog_bytes`]（测试与程序化导出）和后台导出线程共用；
/// 只依赖传入的地图、样式、主选与设置，不接触应用状态，因此在后台线程中也能安全调用。
fn export_bytes_for(
    map: &MindMap,
    style: &LayoutStyle,
    selected: Option<NodeId>,
    state: &ExportDialogState,
    base_dir: Option<&Path>,
) -> anyhow::Result<Vec<u8>> {
    let scope = if state.branch_only {
        match selected.filter(|id| map.find(*id).is_some()) {
            Some(id) => ExportScope::Branch(id),
            None => anyhow::bail!(crate::i18n::trc("请先选择要导出的分支节点")),
        }
    } else {
        ExportScope::Whole
    };
    let options = ExportOptions {
        scope,
        fold: if state.current_fold {
            ExportFold::Current
        } else {
            ExportFold::Expanded
        },
        include_notes: state.include_notes,
        // GUI 默认开启备注附录；取消“包含备注”时备注连同附录一起不导出
        notes_appendix: state.include_notes,
    };
    match state.kind {
        ExportKind::Svg => {
            export::export_svg_with_options(map, style, base_dir, &options).map(String::into_bytes)
        }
        // T57：矢量 PDF。与其它格式共用 T70 后台导出任务、取消检查与标签页代际校验；
        // 只读取传入的地图/样式快照，导出期间/取消后不会把旧结果写入其它文档。
        ExportKind::Pdf => export::export_pdf_with_options(map, style, base_dir, &options),
        ExportKind::Opml => export::to_opml_with_options(map, &options).map(String::into_bytes),
        ExportKind::Markdown => {
            export::to_markdown_with_options(map, &options).map(String::into_bytes)
        }
        ExportKind::Html => export::to_html_with_options(map, &options).map(String::into_bytes),
        ExportKind::Png | ExportKind::Jpeg => {
            let size = if let Some(w) = state.width_px {
                BitmapSize::Width(w)
            } else if let Some(h) = state.height_px {
                BitmapSize::Height(h)
            } else {
                BitmapSize::Scale(state.scale)
            };
            let bitmap = BitmapOptions {
                size,
                transparent: state.transparent,
            };
            let format = if state.kind == ExportKind::Png {
                BitmapFormat::Png
            } else {
                BitmapFormat::Jpeg
            };
            export::export_bitmap_bytes(map, style, base_dir, &options, &bitmap, format)
        }
    }
}

/// 分支另存 `.mm` 的默认文件名主干：去掉文件系统不可用字符并限长，空标题回退为“分支”。
fn safe_branch_file_stem(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        return crate::i18n::trc("分支").to_string();
    }
    trimmed.chars().take(40).collect()
}

/// 64 位 FNV-1a：用于内容指纹与锁文件键（T12）。
fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// 路径比较：先原始比较，再尝试规范路径比较（T12）。
fn paths_same(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// 当前文件的跨实例锁文件键：规范路径的 FNV 指纹（T12）。
fn lock_key(path: &Path) -> u64 {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    content_hash(canonical.to_string_lossy().as_bytes())
}

/// 备份元数据路径：与备份文件同目录的 `<备份名>.meta`（T13）。
fn backup_meta_path(backup: &Path) -> PathBuf {
    let mut s = backup.as_os_str().to_os_string();
    s.push(".meta");
    PathBuf::from(s)
}

/// 写入草稿来源元数据；失败不影响备份本身，扫描时按“来源未知（旧备份）”处理。
fn write_backup_meta(backup: &Path, source: &DraftSource) {
    let (kind, source_path) = match source {
        DraftSource::Named(p) => ("named", Some(p)),
        DraftSource::Unnamed => ("unnamed", None),
        DraftSource::Unknown => ("unknown", None),
    };
    let mut content = format!("version=1\nkind={kind}\n");
    if let Some(p) = source_path {
        content.push_str(&format!("source={}\n", p.to_string_lossy()));
    }
    let _ = write_file_atomic(&backup_meta_path(backup), content.as_bytes());
}

/// 读取草稿来源元数据；缺失或格式不识别时返回 `DraftSource::Unknown`。
fn read_backup_source(backup: &Path) -> DraftSource {
    let Ok(text) = std::fs::read_to_string(backup_meta_path(backup)) else {
        return DraftSource::Unknown;
    };
    let mut kind = "";
    let mut source: Option<&str> = None;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("kind=") {
            kind = v.trim();
        } else if let Some(v) = line.strip_prefix("source=") {
            source = Some(v);
        }
    }
    match kind {
        "named" => match source {
            Some(p) if !p.is_empty() => DraftSource::Named(PathBuf::from(p)),
            _ => DraftSource::Unknown,
        },
        "unnamed" => DraftSource::Unnamed,
        _ => DraftSource::Unknown,
    }
}

/// 从 egui 事件中提取直接键入与 IME 活动（T16）。
///
/// 返回（是否有 IME 事件、文本）。IME 活跃时仅取 Commit 文本，忽略普通 Text 事件，
/// 避免同一次候选确认被重复写入；Ctrl/Alt 组合不当作直接键入。
fn typing_events(events: &[egui::Event], command: bool, alt: bool) -> (bool, String) {
    let ime_active = events
        .iter()
        .any(|event| matches!(event, egui::Event::Ime(_)));
    let mut text = String::new();
    if ime_active {
        for event in events {
            if let egui::Event::Ime(egui::ImeEvent::Commit(commit)) = event {
                text.push_str(commit);
            }
        }
    } else if !command && !alt {
        for event in events {
            if let egui::Event::Text(t) = event {
                text.push_str(t);
            }
        }
    }
    (ime_active, text)
}

/// 判断字符是否应粘在前一个字符后（组合记号、变体选择符、emoji 修饰符、标签、ZWJ 等；T17）。
fn is_grapheme_extension(c: char) -> bool {
    matches!(
        c,
        '\u{200D}'
            | '\u{FE0E}'
            | '\u{FE0F}'
            | '\u{20E3}'
            | '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE20}'..='\u{FE2F}'
            | '\u{1F3FB}'..='\u{1F3FF}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

fn is_regional_indicator(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// 第 `k` 个字符前是否为安全的字符簇边界（T17：不截断组合字符/常见 emoji 序列）。
fn safe_split_boundary(chars: &[char], k: usize) -> bool {
    if k == 0 || k >= chars.len() {
        return true;
    }
    let prev = chars[k - 1];
    let next = chars[k];
    if prev == '\r' && next == '\n' {
        return false;
    }
    if is_grapheme_extension(next) || prev == '\u{200D}' {
        return false;
    }
    if is_regional_indicator(prev) && is_regional_indicator(next) {
        let mut run = 0usize;
        let mut i = k;
        while i > 0 && is_regional_indicator(chars[i - 1]) {
            run += 1;
            i -= 1;
        }
        if run % 2 == 1 {
            return false;
        }
    }
    true
}

/// 将按字符计的光标位置对齐到不截断组合字符/emoji 的安全边界；
/// 优先向后找，找不到再向前找；返回的位置必须位于文字内部（两侧非空）。
fn grapheme_safe_split_index(text: &str, intended: usize) -> Option<usize> {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    if len < 2 || intended == 0 || intended >= len {
        return None;
    }
    (intended..len)
        .find(|&k| safe_split_boundary(&chars, k))
        .or_else(|| {
            (1..intended)
                .rev()
                .find(|&k| safe_split_boundary(&chars, k))
        })
}

/// 合并相邻节点文字：跳过空文字，相邻非空文字之间插入一个换行，避免内容粘连（T17）。
fn merge_combined_text(nodes: &[&Node]) -> String {
    let mut out = String::new();
    for node in nodes {
        let text = node.text.as_str();
        if text.is_empty() {
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') && !text.starts_with('\n') {
            out.push('\n');
        }
        out.push_str(text);
    }
    out
}

/// 合并后把仍存活节点上指向被合并节点的箭头与 `LINK="#ID"` 重映射到保留节点（T17）。
fn remap_merge_references(
    node: &mut Node,
    survivor: NodeId,
    removed_runtime: &HashSet<NodeId>,
    survivor_id: Option<&str>,
    removed_ids: &[String],
) {
    for arrow in &mut node.arrowlinks {
        if let Some(target) = arrow.target {
            if removed_runtime.contains(&target) {
                arrow.target = Some(survivor);
                if let Some(id) = survivor_id {
                    arrow.destination = id.to_string();
                }
            } else if target == survivor {
                if let Some(id) = survivor_id {
                    arrow.destination = id.to_string();
                }
            }
        } else if let Some(id) = survivor_id {
            if arrow.destination == id || removed_ids.iter().any(|rid| rid == &arrow.destination) {
                arrow.target = Some(survivor);
                arrow.destination = id.to_string();
            }
        }
    }
    if let Some(id) = survivor_id {
        if let Some(link) = node.link.clone() {
            if let Some(rest) = link.strip_prefix('#') {
                if removed_ids.iter().any(|rid| rid == rest) {
                    node.link = Some(format!("#{id}"));
                }
            }
        }
    }
    for child in &mut node.children {
        remap_merge_references(child, survivor, removed_runtime, survivor_id, removed_ids);
    }
}

/// 将文件时间格式化为 UTC `YYYY-MM-DD HH:MM:SS UTC`（不引入额外时间依赖）。
fn format_system_time_utc(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        sod / 3_600,
        (sod % 3_600) / 60,
        sod % 60
    )
}

/// 将 UTC 毫秒时间戳格式化为 `YYYY-MM-DD HH:MM:SS UTC`（T41）。
pub(crate) fn format_epoch_millis_utc(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        sod / 3_600,
        (sod % 3_600) / 60,
        sod % 60
    )
}

/// 节点 `CREATED`/`MODIFIED` 原始值的显示文本（T41）。
///
/// 未记录显示“未记录”；可解析（毫秒或旧秒级）显示 UTC 时间；其它值原样提示无法解析，
/// 但不会丢弃或改写原属性。
pub(crate) fn node_time_label(raw: Option<&str>) -> String {
    match raw.map(str::trim) {
        None | Some("") => crate::i18n::trc("未记录").to_string(),
        Some(text) => match parse_node_timestamp(text) {
            Some(ms) => format_epoch_millis_utc(ms),
            None => crate::ui_fmt!("无法解析（{text}）"),
        },
    }
}

/// 获取指定文件的跨实例编辑锁（T12）；被其它实例占用时置 `other_instance`。
///
/// 自由函数版本，供非活动标签页的异步打开/保存完成处理复用，只依赖传入的路径参数，
/// 不接触应用其它状态。锁目录不可用或系统不支持文件锁时只依赖内容指纹。
fn acquire_lock_at(
    doc_lock: &mut Option<(PathBuf, std::fs::File)>,
    other_instance: &mut bool,
    backup_root: Option<&Path>,
    path: &Path,
) {
    if let Some((locked_path, _)) = doc_lock.as_ref() {
        if !*other_instance && paths_same(locked_path, path) {
            return;
        }
    }
    *doc_lock = None;
    *other_instance = false;
    let lock_dir = backup_dir_at(backup_root).join("locks");
    if std::fs::create_dir_all(&lock_dir).is_err() {
        // 锁目录不可用时只依赖内容指纹，不因此阻塞普通保存
        return;
    }
    let lock_path = lock_dir.join(format!("{:016x}.lock", lock_key(path)));
    let file = match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
    {
        Ok(f) => f,
        Err(_) => return,
    };
    match file.try_lock() {
        Ok(()) => {
            *doc_lock = Some((path.to_path_buf(), file));
        }
        Err(std::fs::TryLockError::WouldBlock) => {
            *other_instance = true;
        }
        Err(std::fs::TryLockError::Error(_)) => {
            // 系统不支持或权限异常：不把普通保存误判为冲突，内容指纹仍生效
        }
    }
}

/// 备份/草稿根目录（T13）：优先使用测试或自定义覆盖，默认系统临时目录。
///
/// 抽成自由函数后，异步保存线程补写历史快照、以及非活动标签页获取编辑锁时
/// 也能只凭不可变的路径参数完成，不需要接触应用状态。
fn backup_dir_at(backup_root: Option<&Path>) -> PathBuf {
    backup_root
        .map(Path::to_path_buf)
        .unwrap_or_else(|| std::env::temp_dir().join("freemind-rs-backup"))
}

/// 历史版本目录：`<备份目录>/history`，与草稿/自动备份分开。
fn history_dir_at(backup_root: Option<&Path>) -> PathBuf {
    backup_dir_at(backup_root).join("history")
}

/// 列出属于指定来源、且带本应用 `kind=history` 元数据的快照（新→旧）。
fn history_entries_for_source_at(
    backup_root: Option<&Path>,
    source: &Path,
) -> Vec<(PathBuf, SystemTime)> {
    let dir = history_dir_at(backup_root);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for item in rd.flatten() {
        let path = item.path();
        let is_mm = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("mm"))
            .unwrap_or(false);
        if !is_mm {
            continue;
        }
        let Some(meta_source) = read_history_source(&path) else {
            continue;
        };
        if !paths_same(&meta_source, source) {
            continue;
        }
        let modified = item
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(UNIX_EPOCH);
        entries.push((path, modified));
    }
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    entries
}

/// 清理指定来源超出保留上限的本应用历史快照；不碰无 `kind=history` 元数据的文件。
fn prune_history_for_source_at(backup_root: Option<&Path>, source: &Path, limit: usize) -> usize {
    let limit = limit.max(1);
    let mut removed = 0usize;
    for (path, _) in history_entries_for_source_at(backup_root, source)
        .into_iter()
        .skip(limit)
    {
        if std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
        let _ = std::fs::remove_file(backup_meta_path(&path));
    }
    removed
}

/// 为已命名的来源写一个全 ID 历史快照；与最新版本内容相同则跳过（T14）。
///
/// 只依赖传入的地图副本、来源路径、备份根目录与保留上限，可在后台保存线程中调用；
/// 不触碰当前文档、选区或撤销栈。返回写入的版本文件路径。
fn capture_history_snapshot(
    snapshot: &MindMap,
    source: &Path,
    backup_root: Option<&Path>,
    limit: usize,
) -> Option<PathBuf> {
    let xml = mm::to_xml_with_all_ids(snapshot).ok()?;
    let entries = history_entries_for_source_at(backup_root, source);
    if let Some((latest, _)) = entries.first() {
        if std::fs::read(latest)
            .map(|bytes| bytes == xml.as_bytes())
            .unwrap_or(false)
        {
            return None;
        }
    }
    let dir = history_dir_at(backup_root);
    std::fs::create_dir_all(&dir).ok()?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let key = lock_key(source);
    let mut path = dir.join(format!("history-{key:016x}-{ts}.mm"));
    let mut seq = 1;
    while path.exists() {
        path = dir.join(format!("history-{key:016x}-{ts}-{seq}.mm"));
        seq += 1;
    }
    write_file_atomic(&path, xml.as_bytes()).ok()?;
    if !write_history_meta(&path, source) {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    let _ = prune_history_for_source_at(backup_root, source, limit);
    Some(path)
}

/// 写入历史版本侧车元数据（`kind=history` + 来源路径）；失败返回 false（T14）。
fn write_history_meta(snapshot: &Path, source: &Path) -> bool {
    let content = format!(
        "version=1\nkind=history\nsource={}\n",
        source.to_string_lossy()
    );
    write_file_atomic(&backup_meta_path(snapshot), content.as_bytes()).is_ok()
}

/// 仅当侧车元数据的 `kind=history` 时返回来源路径（T14）。
/// 草稿备份（`kind=named/unnamed`）、无元数据或其它应用生成的文件不会被当成历史版本，
/// 也不会进入历史清理流程。
fn read_history_source(snapshot: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(backup_meta_path(snapshot)).ok()?;
    let mut kind = "";
    let mut source: Option<&str> = None;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("kind=") {
            kind = v.trim();
        } else if let Some(v) = line.strip_prefix("source=") {
            source = Some(v);
        }
    }
    if kind != "history" {
        return None;
    }
    source.filter(|s| !s.trim().is_empty()).map(PathBuf::from)
}

/// 历史对比使用的节点摘要（按稳定 ID 标识；T14）。
#[derive(Clone)]
struct HistoryNodeInfo {
    id: String,
    parent: Option<String>,
    text: String,
    hash: u64,
}

/// 节点内容指纹：排除运行期 id、父子结构、折叠状态、保存风险与分支侧等
/// 非内容信息，仅用于判断“修改”（T14）。
fn history_node_content_hash(node: &Node) -> u64 {
    let mut buf = String::new();
    buf.push_str(&format!("text={:?}\n", node.text));
    buf.push_str(&format!("link={:?}\n", node.link));
    buf.push_str(&format!("extra_links={:?}\n", node.extra_links));
    buf.push_str(&format!("style={:?}\n", node.style));
    buf.push_str(&format!("color={:?}\n", node.color));
    buf.push_str(&format!("background={:?}\n", node.background));
    buf.push_str(&format!("max_width={:?}\n", node.max_width));
    buf.push_str(&format!("wrap={:?}\n", node.wrap));
    buf.push_str(&format!(
        "padding={:?},{:?}\n",
        node.padding_x, node.padding_y
    ));
    buf.push_str(&format!(
        "border={:?},{:?},{:?}\n",
        node.border_color, node.border_width, node.border_dash
    ));
    buf.push_str(&format!("font={:?}\n", node.font));
    buf.push_str(&format!("icons={:?}\n", node.icons));
    buf.push_str(&format!("cloud={:?}\n", node.cloud));
    buf.push_str(&format!("cloud_shape={:?}\n", node.cloud_shape));
    buf.push_str(&format!("edge={:?}\n", node.edge));
    buf.push_str(&format!("note={:?}\n", node.note));
    buf.push_str(&format!("note_html={:?}\n", node.note_html));
    buf.push_str(&format!("rich_html={:?}\n", node.rich_html));
    buf.push_str(&format!("attributes={:?}\n", node.attributes));
    buf.push_str(&format!("extra_attrs={:?}\n", node.extra_attrs));
    buf.push_str(&format!("extra_xml={:?}\n", node.extra_xml));
    for a in &node.arrowlinks {
        buf.push_str(&format!(
            "arrow={:?}|{:?}|{:?}|{:?}|{:?}\n",
            a.destination, a.start_arrow, a.end_arrow, a.color, a.extra_attrs
        ));
    }
    content_hash(buf.as_bytes())
}

/// 按前序遍历收集节点摘要；父节点与根节点使用稳定 ID（T14）。
fn collect_history_nodes(map: &MindMap, ids: &HashMap<NodeId, String>) -> Vec<HistoryNodeInfo> {
    fn rec(
        node: &Node,
        parent: Option<&str>,
        ids: &HashMap<NodeId, String>,
        out: &mut Vec<HistoryNodeInfo>,
    ) {
        let id = ids.get(&node.id).cloned().unwrap_or_default();
        out.push(HistoryNodeInfo {
            id: id.clone(),
            parent: parent.map(str::to_string),
            text: node.text.clone(),
            hash: history_node_content_hash(node),
        });
        for child in &node.children {
            rec(child, Some(&id), ids, out);
        }
    }
    let mut out = Vec::new();
    rec(&map.root, None, ids, &mut out);
    out
}

/// 每个父节点下的直接子节点 ID 顺序（用于判断同父相对顺序是否变化；T14）。
fn history_children_map(infos: &[HistoryNodeInfo]) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for node in infos {
        if let Some(parent) = &node.parent {
            map.entry(parent.clone()).or_default().push(node.id.clone());
        }
    }
    map
}

fn history_parent_label(
    parent: &Option<String>,
    infos: &HashMap<&str, &HistoryNodeInfo>,
) -> String {
    match parent {
        None => crate::i18n::trc("（根）").to_string(),
        Some(id) => infos
            .get(id.as_str())
            .map(|node| node.text.clone())
            .unwrap_or_else(|| id.clone()),
    }
}

/// 按稳定 ID 比较旧版本与当前文档，输出新增/删除/修改/移动（T14）。
fn diff_history_changes(
    old: &[HistoryNodeInfo],
    new: &[HistoryNodeInfo],
    old_root_id: &str,
    new_root_id: &str,
) -> Vec<HistoryChange> {
    let old_by: HashMap<&str, &HistoryNodeInfo> = old.iter().map(|n| (n.id.as_str(), n)).collect();
    let new_by: HashMap<&str, &HistoryNodeInfo> = new.iter().map(|n| (n.id.as_str(), n)).collect();
    let old_children = history_children_map(old);
    let new_children = history_children_map(new);
    let mut changes = Vec::new();

    for n in new {
        let Some(o) = old_by.get(n.id.as_str()).copied() else {
            changes.push(HistoryChange {
                kind: HistoryKind::Added,
                id: n.id.clone(),
                text: n.text.clone(),
                detail: crate::i18n::trc("当前文档新增；旧版本中不存在，无法从历史恢复")
                    .to_string(),
                restorable: false,
            });
            continue;
        };
        let restorable = n.id != new_root_id && n.id != old_root_id;
        if n.hash != o.hash {
            changes.push(HistoryChange {
                kind: HistoryKind::Modified,
                id: n.id.clone(),
                text: n.text.clone(),
                detail: crate::i18n::trc("节点内容或属性发生变化").to_string(),
                restorable,
            });
        }
        // 移动：父节点变化，或同父节点下在“两边都存在的兄弟”中的相对顺序变化。
        // 仅删除/新增兄弟导致的下标平移不算移动，避免产生噪声。
        let moved = match (n.parent.as_deref(), o.parent.as_deref()) {
            (None, None) => false,
            (Some(new_parent), Some(old_parent)) if new_parent == old_parent => {
                let old_rank = old_children.get(old_parent).and_then(|children| {
                    children
                        .iter()
                        .filter(|id| {
                            new_by
                                .get(id.as_str())
                                .map(|info| info.parent.as_deref() == Some(new_parent))
                                .unwrap_or(false)
                        })
                        .position(|id| id == &n.id)
                });
                let new_rank = new_children.get(new_parent).and_then(|children| {
                    children
                        .iter()
                        .filter(|id| {
                            old_by
                                .get(id.as_str())
                                .map(|info| info.parent.as_deref() == Some(old_parent))
                                .unwrap_or(false)
                        })
                        .position(|id| id == &n.id)
                });
                matches!((old_rank, new_rank), (Some(a), Some(b)) if a != b)
            }
            _ => true,
        };
        if moved {
            let detail = if n.parent == o.parent {
                crate::i18n::trc("同父节点下相对顺序变化").to_string()
            } else {
                crate::ui_fmt!(
                    "父节点：{} → {}",
                    history_parent_label(&o.parent, &old_by),
                    history_parent_label(&n.parent, &new_by)
                )
            };
            changes.push(HistoryChange {
                kind: HistoryKind::Moved,
                id: n.id.clone(),
                text: n.text.clone(),
                detail,
                restorable,
            });
        }
    }
    for o in old {
        if new_by.contains_key(o.id.as_str()) {
            continue;
        }
        changes.push(HistoryChange {
            kind: HistoryKind::Deleted,
            id: o.id.clone(),
            text: o.text.clone(),
            detail: crate::i18n::trc("旧版本中的节点，当前文档已删除").to_string(),
            restorable: o.id != old_root_id && o.id != new_root_id,
        });
    }
    changes
}

/// 收集以 `node` 为根的运行期 ID（含自身）。
fn collect_subtree_ids(node: &Node) -> Vec<NodeId> {
    let mut out = vec![node.id];
    for child in &node.children {
        out.extend(collect_subtree_ids(child));
    }
    out
}

fn reverse_node_ids(ids: &HashMap<NodeId, String>) -> HashMap<String, NodeId> {
    ids.iter()
        .map(|(runtime, file)| (file.clone(), *runtime))
        .collect()
}

/// 以全新的运行期 ID 克隆历史子树，保留文件内 ID、内容与旧位置（T14）。
fn clone_history_subtree(
    map: &mut MindMap,
    old: &Node,
    old_to_new: &mut HashMap<NodeId, NodeId>,
) -> Node {
    let new_id = map.alloc_id();
    let mut node = old.clone();
    node.id = new_id;
    node.children.clear();
    old_to_new.insert(old.id, new_id);
    for child in &old.children {
        node.children
            .push(clone_history_subtree(map, child, old_to_new));
    }
    node
}

/// 重映射“恢复出来的子树”内部箭头：内部目标按旧→新运行期 ID，外部目标按稳定 ID
/// 在当前地图中重新绑定；找不到目标时仅清空运行期 target，保留 destination 供后续解析（T14）。
fn remap_restored_arrowlinks(
    node: &mut Node,
    old_to_new: &HashMap<NodeId, NodeId>,
    old_ids: &HashMap<NodeId, String>,
    post_runtime_by_id: &HashMap<String, NodeId>,
) {
    for arrow in &mut node.arrowlinks {
        if let Some(old_target) = arrow.target {
            if let Some(new_target) = old_to_new.get(&old_target).copied() {
                arrow.target = Some(new_target);
                if let Some(id) = old_ids.get(&old_target) {
                    arrow.destination = id.clone();
                }
            } else if let Some(stable) = old_ids.get(&old_target) {
                match post_runtime_by_id.get(stable).copied() {
                    Some(runtime) => {
                        arrow.target = Some(runtime);
                        arrow.destination = stable.clone();
                    }
                    None => arrow.target = None,
                }
            } else {
                arrow.target = None;
            }
        }
    }
    for child in &mut node.children {
        remap_restored_arrowlinks(child, old_to_new, old_ids, post_runtime_by_id);
    }
}

/// 重映射恢复后位于子树之外的箭头：原指向被替换子树的链接按被替换前的稳定 ID
/// 改指向恢复后的同 ID 节点，找不到则清空 target（T14）。
fn remap_outside_arrowlinks(
    node: &mut Node,
    skip_root: NodeId,
    removed: &HashSet<NodeId>,
    current_before_ids: &HashMap<NodeId, String>,
    post_runtime_by_id: &HashMap<String, NodeId>,
) {
    if node.id == skip_root {
        return;
    }
    for arrow in &mut node.arrowlinks {
        if let Some(target) = arrow.target {
            if removed.contains(&target) {
                match current_before_ids
                    .get(&target)
                    .and_then(|stable| post_runtime_by_id.get(stable).map(|rt| (stable, *rt)))
                {
                    Some((stable, runtime)) => {
                        arrow.target = Some(runtime);
                        arrow.destination = stable.clone();
                    }
                    None => arrow.target = None,
                }
            }
        }
    }
    for child in &mut node.children {
        remap_outside_arrowlinks(
            child,
            skip_root,
            removed,
            current_before_ids,
            post_runtime_by_id,
        );
    }
}

/// 1970-01-01 起的天数 → (公历年, 月, 日)，用于无需第三方库的 UTC 时间显示。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    // Howard Hinnant 的 civil_from_days 算法（以 1970-01-01 为第 0 天）。
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

/// 生成草稿预览：根节点起前 4 个非空节点文字，限制 60 字符（T13）。
fn draft_preview(map: &MindMap) -> String {
    let mut parts: Vec<String> = Vec::new();
    map.for_each(|n| {
        if parts.len() >= 4 {
            return;
        }
        let text = n.text.replace(['\n', '\r'], " ");
        let text = text.trim();
        if !text.is_empty() {
            parts.push(text.to_string());
        }
    });
    let mut s = if parts.is_empty() {
        crate::i18n::trc("（空）").to_string()
    } else {
        parts.join(" / ")
    };
    const MAX_CHARS: usize = 60;
    if s.chars().count() > MAX_CHARS {
        s = s.chars().take(MAX_CHARS).collect::<String>();
        s.push('…');
    }
    s
}

#[cfg(test)]
mod tests;
