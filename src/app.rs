//! 应用核心状态、命令逻辑、剪贴板、搜索、偏好持久化与文件操作。
//!
//! 界面拆分结构：
//! - `app.rs`：状态与领域命令（撤销、剪贴板、搜索、文件/导入导出、样式编辑）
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
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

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
    /// 新建一个空白未命名文档（与 `FreemindApp::new` 的初始文档一致）。
    fn fresh() -> Self {
        let map = MindMap::new();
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
        let (prefs, prefs_issues) = AppPrefs::load_with_issues();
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
        let map = MindMap::new();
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
    // 只读、专注、层级折叠与大纲状态（T46–T49）
    // -----------------------------------------------------------------------

    /// 只读模式是否阻止本次写操作；阻止时更新状态栏并返回 `false`。
    pub(crate) fn ensure_writable(&mut self, ctx: &Context, what: &str) -> bool {
        self.ensure_writable_impl(ctx, what, false)
    }

    /// 保存/另存为/确认保存专用：只读仍拒绝，但不被不支持克隆组的编辑保护拦截
    ///（保存不修改克隆结构，并通过保存风险提示让用户确认保留原 hook）。
    fn ensure_writable_for_save(&mut self, ctx: &Context, what: &str) -> bool {
        self.ensure_writable_impl(ctx, what, true)
    }

    fn ensure_writable_impl(
        &mut self,
        ctx: &Context,
        what: &str,
        allow_unsupported_clone: bool,
    ) -> bool {
        if self.prefs.read_only {
            self.set_status(
                ctx,
                crate::ui_fmt!("只读模式：已禁止{what}（可在「视图 → 只读模式」关闭）"),
            );
            return false;
        }
        if !allow_unsupported_clone && self.selection_touches_unsupported_clone() {
            self.set_status(
                ctx,
                crate::i18n::trc(
                    "当前选区位于或包含受保护的 FreeMind 克隆组（children-only/嵌套/无效），已禁止修改以免破坏克隆关系；可查看、复制、导出或保存时确认风险",
                ),
            );
            return false;
        }
        true
    }

    /// 当前选区是否触及不支持的 FreeMind 克隆保护范围（成员/后代/祖先）。
    fn selection_touches_unsupported_clone(&self) -> bool {
        if !self.map.has_unsupported_clone_hooks() {
            return false;
        }
        self.selected_ids()
            .iter()
            .any(|id| self.map.unsupported_clone_affects(*id))
    }

    /// 切换只读模式（T47）：持久化到偏好；开启时取消进行中的编辑与拖拽，原树不变。
    pub(crate) fn toggle_read_only(&mut self, ctx: &Context) {
        self.prefs.read_only = !self.prefs.read_only;
        self.prefs.save();
        if self.prefs.read_only {
            if self.editing.is_some() {
                self.cancel_edit(ctx);
            }
            // 关闭与当前文档绑定的待确认导入/保存/合并弹窗，避免只读期间确认造成写入。
            self.clear_import_dialogs(ctx);
            // T32/T47：只读时不保留未提交的外观颜色输入草稿（外观写入由只读守卫统一阻止）。
            self.color_inputs = StyleColorInputs::default();
            self.note_editor = None;
            self.rich_editor = None;
            // T38/T39/T47：进入只读时关闭链接/箭头编辑窗口，只保留查看与导航。
            self.link_editor = None;
            self.arrow_editor = None;
            self.pending_link_open = None;
            // T28/T47：只读期间禁止常驻备注面板编辑/保存，进入只读时一并丢弃未保存草稿。
            self.note_panel.drafts.clear();
            self.note_panel.status.clear();
            self.note_panel.link_url.clear();
            self.pending_save = None;
            self.pending_merge = None;
            self.pending_keep_delete = None;
            // 清理预览会移动文件；进入只读时关闭待确认预览，查看器与附件列表保留可只读查看。
            self.pending_cleanup = None;
            self.drag = None;
            self.clear_drag_source_tracking();
            self.drop_target = None;
            self.linking_from = None;
            // T33/T47：进入只读清理已复制的格式刷瞬态（只读期间套用/清除均被阻止）。
            self.style_brush = None;
            // T26/T47：分屏另一窗格（以及后台标签页）文档里的待确认写入弹窗同样
            // 按全局只读清理，避免切回焦点后确认造成写入；查看器/附件列表保留只读查看。
            for entry in self.tabs.entries.iter_mut() {
                let doc = &mut entry.doc;
                doc.note_editor = None;
                doc.rich_editor = None;
                doc.pending_save = None;
                doc.pending_merge = None;
                doc.pending_keep_delete = None;
                doc.pending_cleanup = None;
                // T28/T26：另一窗格/后台文档的备注草稿同样按全局只读清理。
                doc.note_panel.drafts.clear();
                doc.note_panel.status.clear();
                doc.note_panel.link_url.clear();
                doc.color_inputs = StyleColorInputs::default();
                // T38/T39/T26：另一窗格/后台文档的链接/箭头编辑窗口与待确认外部打开
                // 同样按全局只读关闭，避免切回后写入或误开外部资源。
                doc.link_editor = None;
                doc.arrow_editor = None;
                doc.pending_link_open = None;
            }
            self.set_status(
                ctx,
                crate::i18n::trc("已开启只读模式：禁止修改、撤销重做与保存"),
            );
        } else {
            self.set_status(ctx, crate::i18n::trc("已关闭只读模式：可以继续编辑"));
        }
    }

    /// 切换全屏（T47）；状态用于菜单勾选与测试核对。
    pub(crate) fn toggle_fullscreen(&mut self, ctx: &Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        self.set_status(
            ctx,
            if self.fullscreen {
                crate::i18n::trc("已进入全屏（F11 退出）")
            } else {
                crate::i18n::trc("已退出全屏")
            },
        );
    }

    /// 校验专注/路径过滤目标是否仍存在；节点被删或撤销掉时自动还原视图。
    fn validate_view_state(&mut self) {
        let mut changed = false;
        if let Some(id) = self.focus_root {
            if self.map.find(id).is_none() {
                self.focus_root = None;
                self.path_only = None;
                if let Some(backup) = self.focus_view_backup.take() {
                    self.view = backup.view;
                }
                changed = true;
            }
        }
        if let Some(id) = self.path_only {
            if self.map.find(id).is_none() {
                self.path_only = None;
                changed = true;
            }
        }
        if changed {
            self.view_projection = None;
            self.view_projection_key = None;
            self.layout_rev = self.layout_rev.wrapping_sub(1);
        }
    }

    /// 按需重建专注/仅路径视图投影（只读副本，编辑仍写原树）。
    pub(crate) fn refresh_view_projection(&mut self) {
        self.validate_view_state();
        let key = (self.focus_root, self.path_only, self.map_rev);
        if self.view_projection_key == Some(key) {
            return;
        }
        let projection = if let Some(target) = self.path_only {
            self.map.project_path_only(target)
        } else if let Some(id) = self.focus_root {
            self.map.project_focus(id)
        } else {
            None
        };
        self.view_projection = projection;
        self.view_projection_key = Some(key);
    }

    /// 当前画布/侧栏应展示的地图：专注或仅路径时返回投影，否则为原树。
    pub(crate) fn display_map(&self) -> &MindMap {
        self.view_projection.as_ref().unwrap_or(&self.map)
    }

    /// 当前视图的根节点：专注模式为临时根，其余（含仅路径过滤）为真实根（T47）。
    pub(crate) fn view_root_id(&self) -> NodeId {
        self.focus_root
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(self.map.root.id)
    }

    /// 使投影与布局失效（专注/路径过滤变化时调用）。
    fn invalidate_view_projection(&mut self) {
        self.view_projection = None;
        self.view_projection_key = None;
        self.layout_rev = self.layout_rev.wrapping_sub(1);
    }

    /// 专注模式面包屑：从真实根到临时根（T47）。
    pub(crate) fn focus_breadcrumb(&self) -> Vec<(NodeId, String)> {
        let Some(root) = self.focus_root else {
            return Vec::new();
        };
        self.map
            .path_to(root)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|id| self.map.find(id).map(|n| (id, n.text.clone())))
            .collect()
    }

    /// 以当前选中节点作为临时根进入专注（T47）：不改原树与折叠状态，退出时恢复原视图。
    pub(crate) fn enter_focus(&mut self, ctx: &Context) {
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点再专注"));
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        }
        if id == self.map.root.id {
            self.set_status(
                ctx,
                crate::i18n::trc("根节点即全图视图；请选择非根节点专注"),
            );
            return;
        }
        if self.focus_root == Some(id) {
            return;
        }
        if self.focus_root.is_none() {
            self.focus_view_backup = Some(FocusBackupView { view: self.view });
        }
        self.focus_root = Some(id);
        self.path_only = None;
        self.select_only(id);
        self.invalidate_view_projection();
        self.fit_pending = true;
        self.set_status(
            ctx,
            crate::i18n::trc("已专注当前节点（临时根）；Esc /「全图」退出"),
        );
    }

    /// 在专注模式中切换临时根到同一路径上的节点；`id` 为根时退出专注。
    pub(crate) fn focus_jump(&mut self, id: NodeId, ctx: &Context) {
        let Some(current) = self.focus_root else {
            return;
        };
        if id == self.map.root.id {
            self.exit_focus(ctx);
            return;
        }
        if self.map.find(id).is_none() {
            return;
        }
        self.focus_root = Some(id);
        self.path_only = None;
        self.select_only(id);
        self.invalidate_view_projection();
        self.fit_pending = true;
        self.set_status(
            ctx,
            if current == id {
                crate::i18n::trc("已刷新专注视图").to_string()
            } else {
                crate::ui_fmt!("专注临时根：{}", self.node_display_label(id))
            },
        );
    }

    /// 专注模式“上级”：临时根切换到父节点；父节点是真实根时退出专注回到全图。
    pub(crate) fn focus_to_parent(&mut self, ctx: &Context) {
        let Some(current) = self.focus_root else {
            self.set_status(ctx, crate::i18n::trc("当前未处于专注模式"));
            return;
        };
        match self.map.parent_of(current) {
            Some(parent) if parent != self.map.root.id => self.focus_jump(parent, ctx),
            _ => self.exit_focus(ctx),
        }
    }

    /// 退出专注，恢复进入前的平移与缩放；原树从未被专注本身修改。
    pub(crate) fn exit_focus(&mut self, ctx: &Context) {
        if self.focus_root.take().is_none() {
            self.set_status(ctx, crate::i18n::trc("当前未处于专注模式"));
            return;
        }
        if let Some(backup) = self.focus_view_backup.take() {
            self.view = backup.view;
        }
        self.path_only = None;
        self.invalidate_view_projection();
        self.fit_pending = false;
        self.set_status(ctx, crate::i18n::trc("已退出专注，恢复全图视图"));
    }

    /// Home：回到真实根节点并退出专注/路径过滤，适应窗口显示全图（T47）。
    pub(crate) fn go_home(&mut self, ctx: &Context) {
        let root = self.map.root.id;
        let had_focus = self.focus_root.take().is_some();
        self.focus_view_backup = None;
        self.path_only = None;
        self.invalidate_view_projection();
        self.select_only(root);
        self.fit_pending = true;
        self.set_status(
            ctx,
            if had_focus {
                crate::i18n::trc("已回到根节点并退出专注（Home）")
            } else {
                crate::i18n::trc("已回到根节点（Home）")
            },
        );
    }

    /// 节点单行展示标签（截断过长文字，空标题用占位符）。
    pub(crate) fn node_display_label(&self, id: NodeId) -> String {
        let text = self
            .map
            .find(id)
            .map(|n| n.text.lines().next().unwrap_or("").trim().to_string())
            .unwrap_or_default();
        if text.is_empty() {
            crate::i18n::trc("（空节点）").to_string()
        } else if text.chars().count() > 18 {
            let mut s: String = text.chars().take(18).collect();
            s.push('…');
            s
        } else {
            text
        }
    }

    /// 记录层级折叠命令前的折叠/过滤/视图快照（只保留第一次，供“恢复原状态”）。
    fn remember_fold_state(&mut self, folds: Vec<(NodeId, bool)>, path_only: Option<NodeId>) {
        if self.fold_restore.is_none() {
            self.fold_restore = Some(FoldBackup {
                folds,
                path_only,
                view: self.view,
                focus_root: self.focus_root,
                focus_view: self.focus_view_backup.as_ref().map(|b| b.view),
            });
        }
    }

    /// T46 “展开至 N 层”：深度 < N 展开，深度 >= N 且有子节点的折叠；根始终展开。
    pub(crate) fn fold_to_level_cmd(&mut self, levels: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改折叠层级")) {
            return;
        }
        let levels = levels.clamp(1, 32);
        let folds_before = self.map.collect_fold_states();
        let path_before = self.path_only;
        let mut candidate = self.map.clone();
        let changed = candidate.fold_to_level(levels);
        if changed == 0 {
            self.set_status(ctx, crate::ui_fmt!("已处于展开至 {levels} 层的状态"));
            return;
        }
        self.remember_fold_state(folds_before, path_before);
        self.push_undo();
        self.map = candidate;
        self.path_only = None;
        self.invalidate_view_projection();
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已展开至 {levels} 层"));
    }

    /// T46 “递归展开当前”：展开主选节点及其全部后代。
    pub(crate) fn expand_current_recursive(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("展开当前分支")) {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let folds_before = self.map.collect_fold_states();
        let path_before = self.path_only;
        let mut candidate = self.map.clone();
        let changed = candidate.expand_subtree(id);
        if changed == 0 {
            self.set_status(ctx, crate::i18n::trc("当前分支已全部展开"));
            return;
        }
        self.remember_fold_state(folds_before, path_before);
        self.push_undo();
        self.map = candidate;
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已递归展开当前分支（{changed} 处）"));
    }

    /// T46 “折叠其他”：保留根到当前节点的路径与当前子树展开，其余分支折叠。
    pub(crate) fn fold_others_cmd(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("折叠其他分支")) {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(path) = self.map.path_to(id) else {
            return;
        };
        let folds_before = self.map.collect_fold_states();
        let path_before = self.path_only;
        let mut candidate = self.map.clone();
        let changed = candidate.fold_others_except(&path, id);
        if changed == 0 {
            self.set_status(ctx, crate::i18n::trc("其他分支已折叠"));
            return;
        }
        self.remember_fold_state(folds_before, path_before);
        self.push_undo();
        self.map = candidate;
        self.path_only = None;
        self.invalidate_view_projection();
        self.touch();
        self.set_status(
            ctx,
            crate::i18n::trc("已折叠其他分支（保留当前分支与路径）"),
        );
    }

    /// T46 “仅显示路径”：只显示根到主选节点的路径，隐藏节点仍在原树中。
    /// 这是视图过滤，不修改折叠状态/脏标记，也不产生撤销记录。
    pub(crate) fn show_only_path_cmd(&mut self, ctx: &Context) {
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let folds_before = self.map.collect_fold_states();
        let path_before = self.path_only;
        self.remember_fold_state(folds_before, path_before);
        // 专注与仅路径互斥：退出专注但保留折叠快照，以便恢复原状态。
        if self.focus_root.take().is_some() {
            self.focus_view_backup = None;
        }
        self.path_only = Some(id);
        self.invalidate_view_projection();
        self.fit_pending = true;
        self.set_status(
            ctx,
            crate::i18n::trc("仅显示当前路径（隐藏节点仍保留在文档中）；「恢复原状态」可还原"),
        );
    }

    /// T46 “恢复原状态”：还原最近层级折叠命令前的折叠状态、路径过滤与视图。
    pub(crate) fn restore_fold_state_cmd(&mut self, ctx: &Context) {
        let Some(backup) = self.fold_restore.take() else {
            if self.path_only.take().is_some() {
                self.invalidate_view_projection();
                self.fit_pending = false;
                self.set_status(ctx, crate::i18n::trc("已恢复原视图状态"));
            } else {
                self.set_status(ctx, crate::i18n::trc("没有可恢复的折叠状态"));
            }
            return;
        };
        let mut candidate = self.map.clone();
        let changed = candidate.apply_fold_states(&backup.folds);
        if changed > 0 && !self.ensure_writable(ctx, crate::i18n::trc("恢复折叠状态")) {
            self.fold_restore = Some(backup);
            return;
        }
        if changed > 0 {
            self.push_undo();
            self.map = candidate;
            self.touch();
        }
        self.path_only = backup.path_only;
        self.view = backup.view;
        self.focus_root = backup.focus_root;
        self.focus_view_backup = backup.focus_view.map(|view| FocusBackupView { view });
        self.invalidate_view_projection();
        self.fit_pending = false;
        self.set_status(
            ctx,
            if changed > 0 {
                crate::i18n::trc("已恢复折叠前状态")
            } else {
                crate::i18n::trc("已恢复原视图状态")
            },
        );
    }

    // -----------------------------------------------------------------------
    // 独占大纲编辑与批量操作（T48/T49）
    // -----------------------------------------------------------------------

    /// 大纲当前可见行（文档顺序）：遵循与画布相同的折叠状态，折叠节点的后代不列出。
    /// T23：条件过滤隐藏的节点（`filter_hidden`）同样跳过，保持与画布/侧栏大纲同步。
    /// （运行期大纲编辑列表使用虚拟化行缓存；本函数保留为测试对照与外部调用语义说明。）
    #[allow(dead_code)]
    pub(crate) fn outline_visible_ids(&self) -> Vec<(NodeId, usize)> {
        fn rec(n: &Node, depth: usize, out: &mut Vec<(NodeId, usize)>) {
            if n.filter_hidden {
                return;
            }
            out.push((n.id, depth));
            if !n.is_folded_for_view() {
                for c in &n.children {
                    rec(c, depth + 1, out);
                }
            }
        }
        let mut out = Vec::new();
        rec(&self.map.root, 0, &mut out);
        out
    }

    /// 释放 egui 键盘焦点并停止文本输入，保证退出大纲后画布快捷键恢复响应（T48）。
    pub(crate) fn release_keyboard_focus(ctx: &Context) {
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
            m.stop_text_input();
        });
    }

    /// 进入/退出独占大纲编辑模式（T48）。
    ///
    /// 进入前提交画布内联编辑；退出时提交大纲内联编辑并释放键盘焦点，
    /// 使画布恢复 Tab 添加子节点等既有快捷键。
    pub(crate) fn set_outline_mode(&mut self, enabled: bool, ctx: &Context) {
        if enabled == self.outline_mode {
            return;
        }
        // T26/T48：大纲编辑是独占中央区模式，与分屏互斥；进入大纲编辑前先收起分屏，
        // 并保留当前焦点文档作为单窗格显示（另一窗格文档仍留在标签页中）。
        if enabled && self.split_enabled() {
            self.collapse_split_keeping_focus();
        }
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        if !enabled {
            Self::release_keyboard_focus(ctx);
            self.outline_pending_focus = None;
            self.outline_batch_note_open = false;
        }
        self.outline_mode = enabled;
        self.set_status(
            ctx,
            if enabled {
                crate::i18n::trc("独占大纲编辑：双击/F2 行内改名，Enter 新增，Tab 降级，Shift+Tab 升级，Ctrl+多选")
            } else {
                crate::i18n::trc("已返回画布：Tab 仍可添加子节点")
            },
        );
    }

    /// 大纲行内改名入口（T48）：选中目标节点并进入编辑，下一帧聚焦输入框。
    pub(crate) fn outline_begin_edit(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点文字")) {
            return;
        }
        if self.map.find(id).is_none() {
            return;
        }
        if self.editing.as_ref().map(|e| e.id) != Some(id) {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            if self.map.find(id).is_none() {
                return;
            }
            self.select_only(id);
            let prev_dirty = self.dirty;
            self.start_edit(id, false, prev_dirty);
        }
        self.outline_pending_focus = Some(id);
    }

    /// 大纲中按 Enter：先提交当前行内编辑，再新增兄弟节点并开始编辑（T48）。
    ///
    /// 若当前是空的新建节点，提交会回滚该空节点，此时不再额外新增，避免误建节点。
    pub(crate) fn outline_enter_new(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("新增节点")) {
            return;
        }
        if let Some(editing_id) = self.editing.as_ref().map(|e| e.id) {
            self.commit_edit(ctx);
            if self.map.find(editing_id).is_none() {
                self.outline_pending_focus = None;
                return;
            }
            self.select_only(editing_id);
        }
        self.add_sibling_node(ctx);
        if let Some(id) = self.editing.as_ref().map(|e| e.id) {
            self.outline_pending_focus = Some(id);
        }
    }

    /// 大纲中 Tab/Shift+Tab：降一级/升一级并保持该节点处于编辑状态（T48）。
    pub(crate) fn outline_indent(&mut self, demote: bool, ctx: &Context) {
        if !self.ensure_writable(
            ctx,
            if demote {
                crate::i18n::trc("降级节点")
            } else {
                crate::i18n::trc("升级节点")
            },
        ) {
            return;
        }
        let Some(target) = self
            .editing
            .as_ref()
            .map(|e| e.id)
            .or(self.selected)
            .filter(|id| self.map.find(*id).is_some())
        else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.editing.is_some() {
            self.commit_edit(ctx);
            if self.map.find(target).is_none() {
                self.outline_pending_focus = None;
                return;
            }
            self.select_only(target);
        }
        if demote {
            self.demote_selected(ctx);
        } else {
            self.promote_selected(ctx);
        }
        if self.map.find(target).is_some() {
            let prev_dirty = self.dirty;
            self.start_edit(target, false, prev_dirty);
            self.outline_pending_focus = Some(target);
        }
    }

    /// 大纲多行粘贴（T49）：解析外部缩进大纲并插入到主选节点下，一次撤销。
    pub(crate) fn outline_paste_multiline(&mut self, text: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("粘贴大纲")) {
            return;
        }
        if text.trim().is_empty() {
            self.set_status(ctx, crate::i18n::trc("剪贴板为空"));
            return;
        }
        self.paste_into_selected(ctx, Some(text));
    }

    /// 大纲拖动排序（T49）：把一组节点移动到目标节点之前/之后，一次撤销。
    ///
    /// - 自动过滤根节点/专注临时根与“祖先已选中的后代”，按文档顺序插入；
    /// - 禁止拖入自身、自身后代或作为目标父节点形成循环；
    /// - 目标父节点自动展开；同父且顺序未变化时不写文档、不产生撤销。
    pub(crate) fn move_nodes_relative(
        &mut self,
        ids: &[NodeId],
        target: NodeId,
        after: bool,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("拖动排序")) {
            return false;
        }
        let Some(target_parent) = self.map.parent_of(target) else {
            self.set_status(ctx, crate::i18n::trc("不能拖动到根节点位置"));
            return false;
        };
        let mut moving: Vec<NodeId> = Vec::new();
        for id in ids {
            if self.map.find(*id).is_none()
                || self.map.is_root(*id)
                || self.focus_root == Some(*id)
                || moving.contains(id)
            {
                continue;
            }
            moving.push(*id);
        }
        let moving_set: HashSet<NodeId> = moving.iter().copied().collect();
        moving.retain(|id| {
            let mut cur = self.map.parent_of(*id);
            while let Some(p) = cur {
                if moving_set.contains(&p) {
                    return false;
                }
                cur = self.map.parent_of(p);
            }
            true
        });
        if moving.is_empty() {
            self.set_status(ctx, crate::i18n::trc("没有可移动的节点"));
            return false;
        }
        if moving.contains(&target) {
            self.set_status(ctx, crate::i18n::trc("不能把节点拖动到自身位置"));
            return false;
        }
        if moving
            .iter()
            .any(|id| target_parent == *id || self.map.is_descendant_of(target_parent, *id))
        {
            self.set_status(ctx, crate::i18n::trc("不能把节点移动到自己的子节点内"));
            return false;
        }
        // 按文档顺序排列移动组，保持原有相对顺序。
        let mut order: HashMap<NodeId, usize> = HashMap::new();
        let mut counter = 0usize;
        self.map.for_each(|n| {
            order.insert(n.id, counter);
            counter += 1;
        });
        moving.sort_by_key(|id| order.get(id).copied().unwrap_or(usize::MAX));

        let all_same_parent = moving
            .iter()
            .all(|id| self.map.parent_of(*id) == Some(target_parent));
        let before_children: Vec<NodeId> = if all_same_parent {
            self.map
                .find(target_parent)
                .map(|p| p.children.iter().map(|c| c.id).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let parent_folded_before = self
            .map
            .find(target_parent)
            .map(|p| p.folded)
            .unwrap_or(false);
        let before_dirty = self.dirty;

        self.push_undo();
        let Some(detached) = self.detach_nodes_for_move(&moving) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = before_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("拖动排序失败；未修改文档"));
            return false;
        };
        let inserted = match self.map.find_mut(target_parent) {
            Some(parent) => match parent.children.iter().position(|c| c.id == target) {
                Some(target_idx) => {
                    let insert_at = if after { target_idx + 1 } else { target_idx };
                    parent.children.splice(insert_at..insert_at, detached);
                    parent.folded = false;
                    true
                }
                None => false,
            },
            None => false,
        };
        if !inserted {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = before_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("拖动排序失败；未修改文档"));
            return false;
        }
        if target_parent != self.map.root.id {
            for id in &moving {
                if let Some(node) = self.map.find_mut(*id) {
                    node.position = None;
                }
            }
        }
        if all_same_parent {
            let after_children: Vec<NodeId> = self
                .map
                .find(target_parent)
                .map(|p| p.children.iter().map(|c| c.id).collect())
                .unwrap_or_default();
            if before_children == after_children {
                if let Some(prev) = self.undo.pop() {
                    self.map = prev;
                    self.dirty = before_dirty;
                }
                if let Some(node) = self.map.find_mut(target_parent) {
                    node.folded = parent_folded_before;
                }
                self.set_status(ctx, crate::i18n::trc("顺序未变化"));
                return false;
            }
        }
        let primary = self
            .selected
            .filter(|id| moving.contains(id))
            .unwrap_or(moving[0]);
        self.touch();
        self.select_group(&moving, primary);
        self.ensure_visible_pending = Some(primary);
        let status = if moving.len() == 1 {
            crate::i18n::trc("已拖动排序节点").to_string()
        } else {
            crate::ui_fmt!("已拖动排序 {} 个节点", moving.len())
        };
        self.set_status(ctx, status);
        true
    }

    /// 批量设置备注（T49）：一次撤销覆盖全部目标节点；已有富文本备注保留外框并重建纯文本正文。
    pub(crate) fn apply_batch_note(&mut self, ids: &[NodeId], text: &str, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("批量编辑备注")) {
            return false;
        }
        let mut targets: Vec<NodeId> = Vec::new();
        for id in ids {
            if self.map.find(*id).is_some() && !targets.contains(id) {
                targets.push(*id);
            }
        }
        if targets.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先选择要设置备注的节点"));
            return false;
        }
        let new_note = text.trim_end();
        let new_note_empty = new_note.trim().is_empty();
        let mut changes: Vec<(NodeId, Option<String>, Option<String>)> = Vec::new();
        for id in &targets {
            let Some(node) = self.map.find(*id) else {
                continue;
            };
            let old_note = node.note.clone().unwrap_or_default();
            let same = if new_note_empty {
                node.note.is_none() || old_note.is_empty()
            } else {
                old_note == new_note
            };
            if same {
                continue;
            }
            if new_note_empty {
                changes.push((*id, None, None));
            } else {
                let html = node.note_html.as_deref().map(|raw| {
                    crate::rich::rebuild_html(Some(raw), &crate::rich::plain_to_note_body(new_note))
                });
                changes.push((*id, Some(new_note.to_string()), html));
            }
        }
        if changes.is_empty() {
            self.set_status(ctx, crate::i18n::trc("所选节点的备注未变化"));
            return false;
        }
        let count = changes.len();
        self.push_undo();
        for (id, note, html) in changes {
            if let Some(node) = self.map.find_mut(id) {
                node.note = note;
                node.note_html = html;
            }
            // T28/T49：批量备注已写入该节点，作废常驻备注面板里的旧草稿，避免旧内容覆盖。
            self.note_panel.drafts.remove(&id);
        }
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已为 {count} 个节点设置备注"));
        true
    }

    /// 把批量备注应用到当前选区（T49）。
    pub(crate) fn apply_batch_note_selected(&mut self, ctx: &Context) -> bool {
        let ids = self.selected_ids();
        let text = self.outline_batch_note.clone();
        self.apply_batch_note(&ids, &text, ctx)
    }

    /// 取得当前完整选区：主选区在最前，去重并过滤已不存在的节点（T08）。
    pub(crate) fn selected_ids(&self) -> Vec<NodeId> {
        let mut ids = Vec::new();
        if let Some(sel) = self.selected {
            if self.map.find(sel).is_some() {
                ids.push(sel);
            }
        }
        for &id in &self.multi_selected {
            if Some(id) != self.selected && !ids.contains(&id) && self.map.find(id).is_some() {
                ids.push(id);
            }
        }
        ids
    }

    /// E-01：解析样式/图标动作的目标节点。
    ///
    /// 当 `id` 属于当前明确多选（2 个及以上）时，动作作用于全部选中节点（主选在前）；
    /// 否则只作用于 `id`（右键未选中节点时不误改现有选区）。不改写主选/选区顺序。
    fn action_target_ids(&self, id: NodeId) -> Vec<NodeId> {
        let selected = self.selected_ids();
        if selected.len() > 1 && selected.contains(&id) {
            selected
        } else {
            vec![id]
        }
    }

    /// 节点是否在选区内（T08）。
    pub(crate) fn is_multi_selected(&self, id: NodeId) -> bool {
        self.selected == Some(id) || self.multi_selected.contains(&id)
    }

    /// 单选（普通点击、导航、新节点等；T08）。
    pub(crate) fn select_only(&mut self, id: NodeId) {
        self.selected = Some(id);
        self.multi_selected = vec![id];
        self.selection_anchor = Some(id);
        self.sync_search_selection();
        self.ensure_selection_in_view();
    }

    /// 清空选区（点击画布空白；T08）。
    pub(crate) fn clear_selection(&mut self) {
        self.selected = None;
        self.multi_selected.clear();
        self.selection_anchor = None;
        self.sync_search_selection();
    }

    /// 更新主选区但保留已有多选（用于编辑主节点等单节点操作；T08）。
    pub(crate) fn set_primary_selection(&mut self, id: NodeId) {
        if self.multi_selected.contains(&id) {
            self.selected = Some(id);
            self.sync_search_selection();
            self.ensure_selection_in_view();
        } else {
            self.select_only(id);
        }
    }

    /// Ctrl 点选：已选则移除，未选则加入（T08）。
    pub(crate) fn toggle_select_node(&mut self, id: NodeId) {
        if self.map.find(id).is_none() {
            return;
        }
        // 容错：主选区未在集合中时先补入，避免直接赋值 selected 造成状态不一致
        if let Some(sel) = self.selected {
            if !self.multi_selected.contains(&sel) && self.map.find(sel).is_some() {
                self.multi_selected.insert(0, sel);
            }
        }
        if self.multi_selected.contains(&id) {
            self.multi_selected.retain(|x| *x != id);
            if self.selected == Some(id) {
                self.selected = self.multi_selected.last().copied();
            }
            if self.selection_anchor == Some(id) {
                self.selection_anchor = self.selected;
            }
            if self.multi_selected.is_empty() {
                self.selected = None;
                self.selection_anchor = None;
            }
        } else {
            self.multi_selected.push(id);
            self.selected = Some(id);
            self.selection_anchor = Some(id);
        }
        self.sync_search_selection();
    }

    /// Shift 点选：选择锚点与当前节点之间的同父连续兄弟（T08）。
    pub(crate) fn select_range_to(&mut self, id: NodeId) {
        if self.map.find(id).is_none() {
            return;
        }
        let Some(parent) = self.map.parent_of(id) else {
            self.select_only(id);
            return;
        };
        let anchor = match self.selection_anchor {
            Some(a) => a,
            None => match self.selected {
                Some(sel) => {
                    self.selection_anchor = Some(sel);
                    sel
                }
                None => {
                    self.select_only(id);
                    return;
                }
            },
        };
        if anchor == id || self.map.parent_of(anchor) != Some(parent) {
            self.select_only(id);
            return;
        }
        let Some(siblings) = self
            .map
            .find(parent)
            .map(|p| p.children.iter().map(|c| c.id).collect::<Vec<_>>())
        else {
            self.select_only(id);
            return;
        };
        let (Some(ai), Some(ci)) = (
            siblings.iter().position(|x| *x == anchor),
            siblings.iter().position(|x| *x == id),
        ) else {
            self.select_only(id);
            return;
        };
        let (lo, hi) = if ai <= ci { (ai, ci) } else { (ci, ai) };
        self.multi_selected = siblings[lo..=hi].to_vec();
        self.selected = Some(id);
        // 锚点保持不变，允许再次 Shift 从同一锚点扩展/收缩范围
        self.sync_search_selection();
    }

    /// 取主选节点为根的子树 ID（含自身，按文档顺序）；T20。
    fn subtree_ids(&self, id: NodeId) -> Vec<NodeId> {
        fn walk(node: &Node, out: &mut Vec<NodeId>) {
            out.push(node.id);
            for child in &node.children {
                walk(child, out);
            }
        }
        let mut ids = Vec::new();
        if let Some(node) = self.map.find(id) {
            walk(node, &mut ids);
        }
        ids
    }

    /// 全选整图（含根；T20）。保留当前主选（仍存在时），否则主选落到第一个节点。
    pub(crate) fn select_all_nodes(&mut self, ctx: &Context) {
        let mut ids = Vec::new();
        self.map.for_each(|node| ids.push(node.id));
        let Some(&first) = ids.first() else {
            return;
        };
        let primary = self
            .selected
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(first);
        self.selected = Some(primary);
        self.multi_selected = ids;
        self.selection_anchor = Some(primary);
        self.sync_search_selection();
        self.set_status(
            ctx,
            crate::ui_fmt!("已选择全部 {} 个节点（含根）", self.multi_selected.len()),
        );
    }

    /// 选择主选节点的全部同级兄弟（同一父节点、按文档顺序；T20）。
    pub(crate) fn select_siblings(&mut self, ctx: &Context) {
        let Some(primary) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(parent) = self.map.parent_of(primary) else {
            self.set_status(ctx, crate::i18n::trc("根节点没有同级节点"));
            return;
        };
        let Some(siblings) = self
            .map
            .find(parent)
            .map(|p| p.children.iter().map(|child| child.id).collect::<Vec<_>>())
        else {
            return;
        };
        if siblings.is_empty() {
            self.set_status(ctx, crate::i18n::trc("没有同级节点"));
            return;
        }
        self.selected = Some(primary);
        self.multi_selected = siblings;
        self.selection_anchor = Some(primary);
        self.set_status(
            ctx,
            crate::ui_fmt!("已选择 {} 个同级节点", self.multi_selected.len()),
        );
    }

    /// 只选择主选节点的直接孩子（不含孙级；T20）。主选落到第一个孩子。
    pub(crate) fn select_direct_children(&mut self, ctx: &Context) {
        let Some(primary) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(children) = self
            .map
            .find(primary)
            .map(|p| p.children.iter().map(|child| child.id).collect::<Vec<_>>())
        else {
            return;
        };
        let Some(&first) = children.first() else {
            self.set_status(ctx, crate::i18n::trc("当前节点没有直接孩子"));
            return;
        };
        self.selected = Some(first);
        self.multi_selected = children;
        self.selection_anchor = Some(first);
        self.sync_search_selection();
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已选择 {} 个直接孩子（仅下一层）",
                self.multi_selected.len()
            ),
        );
    }

    /// 选择主选节点的整条分支（当前节点及全部后代；T20）。
    pub(crate) fn select_branch(&mut self, ctx: &Context) {
        let Some(primary) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let ids = self.subtree_ids(primary);
        self.selected = Some(primary);
        self.selection_anchor = Some(primary);
        let count = ids.len();
        self.multi_selected = ids;
        self.set_status(
            ctx,
            crate::ui_fmt!("已选择整分支 {count} 个节点（含自身及全部后代）"),
        );
    }

    /// 按文档顺序取得与屏幕框选矩形相交的可见节点（T20）。
    pub(crate) fn nodes_in_screen_rect(&self, canvas: Rect, screen: Rect) -> Vec<NodeId> {
        let mut ids = Vec::new();
        self.map.for_each(|node| {
            if let Some(nb) = self.layout.boxes.get(&node.id) {
                if self.view.rect_to_screen(canvas, nb.rect).intersects(screen) {
                    ids.push(node.id);
                }
            }
        });
        ids
    }

    /// 应用框选结果：默认替换选区；按住 Ctrl/Cmd 时追加（T20）。
    pub(crate) fn select_marquee(&mut self, ids: &[NodeId], additive: bool, ctx: &Context) {
        if ids.is_empty() {
            if additive {
                self.set_status(ctx, crate::i18n::trc("框选未命中节点；已保留原选区"));
            } else {
                self.clear_selection();
                self.set_status(ctx, crate::i18n::trc("框选未命中节点"));
            }
            return;
        }
        if additive {
            let mut merged = self.selected_ids();
            for &id in ids {
                if self.map.find(id).is_some() && !merged.contains(&id) {
                    merged.push(id);
                }
            }
            let primary = self
                .selected
                .filter(|id| merged.contains(id))
                .or_else(|| merged.first().copied());
            self.selected = primary;
            self.multi_selected = merged;
            self.selection_anchor = primary;
            self.sync_search_selection();
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "框选追加 {} 个，共 {} 个节点",
                    ids.len(),
                    self.selected_ids().len()
                ),
            );
        } else {
            let valid: Vec<NodeId> = ids
                .iter()
                .copied()
                .filter(|id| self.map.find(*id).is_some())
                .collect();
            let Some(&primary) = valid.first() else {
                self.clear_selection();
                return;
            };
            self.selected = Some(primary);
            self.multi_selected = valid;
            self.selection_anchor = Some(primary);
            self.sync_search_selection();
            self.set_status(
                ctx,
                crate::ui_fmt!("框选了 {} 个节点", self.multi_selected.len()),
            );
        }
    }

    /// 结束空白画布框选（松开鼠标或失去按压时调用），结算选区并清除矩形（T20）。
    pub(crate) fn finish_marquee(&mut self, ctx: &Context, canvas: Rect) {
        let Some(marquee) = self.marquee.take() else {
            return;
        };
        let screen = Rect::from_two_pos(marquee.start, marquee.current);
        let ids = self.nodes_in_screen_rect(canvas, screen);
        let additive = ctx.input(|i| i.modifiers.command);
        self.select_marquee(&ids, additive, ctx);
    }

    /// 从一个选区中取出批量操作顶层目标：忽略根、去掉“祖先也在选区”的后代，
    /// 并按文档顺序返回；T21。用于批量移动/剪切/复制及共用父节点。
    fn top_level_ids(&self, selected: &[NodeId]) -> Vec<NodeId> {
        let root = self.map.root.id;
        let focus_root = self.focus_root;
        if selected.is_empty() {
            return Vec::new();
        }
        if selected.len() == 1 {
            let id = selected[0];
            return if id != root && Some(id) != focus_root && self.map.find(id).is_some() {
                vec![id]
            } else {
                Vec::new()
            };
        }
        let candidates: Vec<NodeId> = selected
            .iter()
            .copied()
            .filter(|id| *id != root && Some(*id) != focus_root && self.map.find(*id).is_some())
            .collect();
        let top: Vec<NodeId> = candidates
            .iter()
            .copied()
            .filter(|id| {
                let mut cur = self.map.parent_of(*id);
                while let Some(parent) = cur {
                    if parent != root && candidates.contains(&parent) {
                        return false;
                    }
                    cur = self.map.parent_of(parent);
                }
                true
            })
            .collect();
        let mut out = Vec::new();
        self.map.for_each(|node| {
            if top.contains(&node.id) && !out.contains(&node.id) {
                out.push(node.id);
            }
        });
        out
    }

    /// 当前选区对应的批量顶层目标（不含根、按文档顺序；T21）。
    pub(crate) fn batch_top_level_selected(&self) -> Vec<NodeId> {
        self.top_level_ids(&self.selected_ids())
    }

    /// 复制操作的源节点：单选根节点保留原有“复制整树”行为；其余情况按批量
    /// 目标处理（不含根、去重祖先、按文档顺序；T21）。
    fn copy_source_ids(&self) -> Vec<NodeId> {
        let selected = self.selected_ids();
        if selected.len() == 1 && selected.first() == Some(&self.map.root.id) {
            return vec![self.map.root.id];
        }
        if selected.len() == 1
            && self.focus_root == selected.first().copied()
            && self.map.find(selected[0]).is_some()
        {
            // 专注临时根与真实根一样可单独复制其自身（视图根）子树。
            return vec![selected[0]];
        }
        self.top_level_ids(&selected)
    }

    /// 拖拽组：若按下的节点是多选成员且不是根，则移动/复制全部顶层选中节点；
    /// 否则只处理该节点（T21）。
    pub(crate) fn drag_group_for(&self, drag_id: NodeId) -> Vec<NodeId> {
        if self.map.is_root(drag_id) || self.focus_root == Some(drag_id) {
            return vec![drag_id];
        }
        let selected = self.selected_ids();
        if selected.len() > 1 && selected.contains(&drag_id) {
            let group = self.top_level_ids(&selected);
            if !group.is_empty() {
                return group;
            }
        }
        vec![drag_id]
    }

    /// 设为多选并指定主选；用于批量移动/复制后的选区恢复（T21）。
    fn select_group(&mut self, ids: &[NodeId], primary: NodeId) {
        let valid: Vec<NodeId> = ids
            .iter()
            .copied()
            .filter(|id| self.map.find(*id).is_some())
            .collect();
        if valid.is_empty() {
            self.clear_selection();
            return;
        }
        let primary = if valid.contains(&primary) {
            primary
        } else {
            valid[0]
        };
        self.selected = Some(primary);
        self.multi_selected = valid;
        self.selection_anchor = Some(primary);
        self.sync_search_selection();
        self.ensure_selection_in_view();
    }

    /// 多个顶层子树的缩进文字，换行连接；用于系统剪贴板文本（T21）。
    fn forest_to_text(&self, ids: &[NodeId]) -> String {
        ids.iter()
            .filter_map(|id| self.map.subtree_to_indented_text(*id))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// 从文档中摘除一组互不为祖先的节点，保留节点数据、ID 与引用；返回
    /// 文档顺序的节点列表（T21 批量移动/共同父节点使用）。调用方须先验证节点
    /// 与其父节点存在。
    fn detach_nodes_for_move(&mut self, ids: &[NodeId]) -> Option<Vec<Node>> {
        let mut removed = Vec::with_capacity(ids.len());
        // 逆文档顺序摘除，避免同一父节点中后续下标移动影响前面节点。
        for id in ids.iter().rev() {
            let parent = self.map.parent_of(*id)?;
            let idx = self.map.index_of(parent, *id)?;
            let p = self.map.find_mut(parent)?;
            removed.push(p.children.remove(idx));
        }
        removed.reverse();
        Some(removed)
    }

    /// 撤销/重做后修复选区：过滤失效节点、去重、主选区必须属于集合（T08）。
    pub(crate) fn fix_selection(&mut self) {
        let mut present: Vec<NodeId> = Vec::new();
        self.map.for_each(|n| present.push(n.id));
        self.multi_selected.retain(|id| present.contains(id));
        let mut seen: Vec<NodeId> = Vec::new();
        self.multi_selected.retain(|id| {
            if seen.contains(id) {
                false
            } else {
                seen.push(*id);
                true
            }
        });
        if let Some(id) = self.selected {
            if self.map.find(id).is_none() {
                self.selected = None;
            }
        }
        if self.selected.is_none() {
            self.selected = self.multi_selected.first().copied();
        }
        if let Some(id) = self.selected {
            if !self.multi_selected.contains(&id) {
                self.multi_selected.insert(0, id);
            }
        } else {
            let root = self.map.root.id;
            self.selected = Some(root);
            self.multi_selected = vec![root];
        }
        if self
            .selection_anchor
            .map(|id| !self.multi_selected.contains(&id) || self.map.find(id).is_none())
            .unwrap_or(false)
        {
            self.selection_anchor = self.selected;
        }
        if self.selection_anchor.is_none() {
            self.selection_anchor = self.selected;
        }
        self.sync_search_selection();
        self.ensure_selection_in_view();
        self.refresh_view_projection();
    }

    /// 若当前选区被专注/仅路径视图过滤隐藏（例如搜索跳转、大纲选择或插入新节点），自动退出
    /// 对应视图过滤，保证选中节点在全图中可见；不修改原树与折叠状态（T46/T47）。
    fn ensure_selection_in_view(&mut self) {
        let selected = self.selected_ids();
        if selected.is_empty() {
            return;
        }
        if let Some(target) = self.path_only {
            let visible = self
                .map
                .path_to(target)
                .map(|path| selected.iter().all(|id| path.contains(id)))
                .unwrap_or(false);
            if !visible {
                self.path_only = None;
                self.invalidate_view_projection();
            }
        }
        if let Some(focus) = self.focus_root {
            let visible = selected
                .iter()
                .all(|id| *id == focus || self.map.is_descendant_of(*id, focus));
            if !visible {
                self.focus_root = None;
                if let Some(backup) = self.focus_view_backup.take() {
                    self.view = backup.view;
                }
                self.invalidate_view_projection();
            }
        }
    }

    /// T23 过滤隐藏与 T46/T47 投影协同校正：
    /// - 当前编辑节点被过滤隐藏时放弃未提交的内联编辑（新建节点按原撤销回滚）；
    /// - 专注临时根/仅路径目标被过滤隐藏时退出对应视图过滤并还原视图；
    /// - 过滤隐藏/匹配刷新后重算投影缓存，避免把隐藏节点与投影混用。
    fn reconcile_view_filters_with_filter(&mut self) {
        let editing_hidden = self
            .editing
            .as_ref()
            .map(|e| self.map.find(e.id).map(|n| n.filter_hidden).unwrap_or(true))
            .unwrap_or(false);
        if editing_hidden {
            if let Some(ed) = self.editing.take() {
                if ed.is_new {
                    self.rollback_new_edit(ed);
                    // 回滚后重新应用当前过滤隐藏标记与选区约束。
                    self.reapply_filter_visibility();
                    if self.filter.active {
                        self.prune_hidden_selection();
                    }
                }
            }
            self.outline_pending_focus = None;
        }
        let mut filter_exited = false;
        if let Some(focus) = self.focus_root {
            let hidden = self
                .map
                .find(focus)
                .map(|n| n.filter_hidden)
                .unwrap_or(true);
            if hidden {
                self.focus_root = None;
                if let Some(backup) = self.focus_view_backup.take() {
                    self.view = backup.view;
                }
                filter_exited = true;
            }
        }
        if let Some(target) = self.path_only {
            let hidden = self
                .map
                .find(target)
                .map(|n| n.filter_hidden)
                .unwrap_or(true);
            if hidden {
                self.path_only = None;
                filter_exited = true;
            }
        }
        if filter_exited {
            self.invalidate_view_projection();
        }
        self.ensure_selection_in_view();
        self.refresh_view_projection();
    }

    /// 清理专注/仅路径/折叠恢复/大纲焦点等视图模式瞬态（切换或重载文档时）。
    fn clear_view_modes_transient(&mut self) {
        // T48：大纲编辑与批量备注面板是当前文档的临时界面状态，切换/关闭/新建/打开/导入
        // 替换文档时一并退出，绝不能把上一张图的大纲/批量缓冲带到新文档。
        self.outline_mode = false;
        self.focus_root = None;
        self.focus_view_backup = None;
        self.path_only = None;
        self.fold_restore = None;
        self.view_projection = None;
        self.view_projection_key = None;
        self.outline_pending_focus = None;
        self.outline_batch_note_open = false;
        self.outline_batch_note.clear();
        // 视图过滤被清除后布局需按原树重算（即使切换标签页后旧布局来自投影）。
        self.layout_rev = self.layout_rev.wrapping_sub(1);
    }

    /// 让出并返回当前扁平字段中的 T46–T48 视图模式状态（分屏临时渲染另一窗格用）。
    fn take_view_modes_snapshot(&mut self) -> ViewModeSnapshot {
        ViewModeSnapshot {
            focus_root: self.focus_root.take(),
            focus_view_backup: self.focus_view_backup.take(),
            path_only: self.path_only.take(),
            fold_restore: self.fold_restore.take(),
            view_projection: self.view_projection.take(),
            view_projection_key: self.view_projection_key.take(),
            outline_mode: std::mem::replace(&mut self.outline_mode, false),
            outline_pending_focus: self.outline_pending_focus.take(),
            outline_batch_note_open: std::mem::replace(&mut self.outline_batch_note_open, false),
            outline_batch_note: std::mem::take(&mut self.outline_batch_note),
            style_brush: self.style_brush.take(),
        }
    }

    /// 恢复先前让出的视图模式状态（分屏临时渲染另一窗格结束、换回焦点文档后调用）。
    fn restore_view_modes_snapshot(&mut self, snap: ViewModeSnapshot) {
        self.focus_root = snap.focus_root;
        self.focus_view_backup = snap.focus_view_backup;
        self.path_only = snap.path_only;
        self.fold_restore = snap.fold_restore;
        self.view_projection = snap.view_projection;
        self.view_projection_key = snap.view_projection_key;
        self.outline_mode = snap.outline_mode;
        self.outline_pending_focus = snap.outline_pending_focus;
        self.outline_batch_note_open = snap.outline_batch_note_open;
        self.outline_batch_note = snap.outline_batch_note;
        self.style_brush = snap.style_brush;
    }

    /// 退出并清理独占大纲编辑瞬态（开启分屏前调用）：提交/释放键盘焦点，
    /// 清掉待聚焦行与批量备注缓冲，避免进入分屏后仍抢键盘或把旧大纲瞬态带到双窗格。
    fn clear_outline_ui_state(&mut self, ctx: &Context) {
        if self.outline_mode {
            self.set_outline_mode(false, ctx);
        }
        self.outline_pending_focus = None;
        self.outline_batch_note_open = false;
        self.outline_batch_note.clear();
        Self::release_keyboard_focus(ctx);
    }

    pub(crate) fn reset_transient_state(&mut self) {
        // T22：切换/新建文档前关闭搜索并恢复临时展开，避免旧分支状态套用到新文档。
        self.close_search();
        // T55：当前文档被加载/新建/替换时关闭导出设置窗口，避免对话框引用旧文档。
        self.export_dialog = None;
        // T59/T60：当前文档被替换时同时关闭打印预览窗口，避免预览缩略图引用旧文档。
        self.print_dialog = None;
        // T23：视图过滤属于当前文档；切换/新建文档时关闭并清空条件（已保存预设仍保留）。
        self.reset_filter_state_for_document();
        // T40：属性编辑器行内编辑草稿属于旧文档，替换内容时清空。
        self.attr_editor = AttributeEditor::default();
        // T32/T26：样式面板颜色输入缓冲与外观编辑草稿属于旧文档，替换内容时清空。
        self.color_inputs = StyleColorInputs::default();
        self.editing = None;
        self.note_editor = None;
        self.rich_editor = None;
        // T28：切换/新建文档时不保留旧文档的备注草稿
        self.note_panel.drafts.clear();
        self.note_panel.status.clear();
        self.note_panel.last_selected = None;
        self.note_panel.link_url.clear();
        self.pending_save = None;
        self.pending_conflict = None;
        self.pending_keep_delete = None;
        self.pending_merge = None;
        self.marquee = None;
        self.history_view = None;
        self.last_history_time = 0.0;
        self.last_history_rev = 0;
        self.doc_lock = None;
        self.disk_state = None;
        self.other_instance = false;
        self.drag = None;
        self.clear_drag_source_tracking();
        self.drop_target = None;
        self.linking_from = None;
        self.tabs.pending_pane_focus = None;
        self.image_viewer = None;
        self.show_resources = false;
        self.pending_cleanup = None;
        // T33：格式刷快照属于当前文档交互，替换文档时清除，避免把旧图样式套到新图。
        self.style_brush = None;
        // T38/T39/T42：链接/箭头编辑窗口、待确认外部打开与链接/克隆提示属于被替换文档。
        self.link_editor = None;
        self.arrow_editor = None;
        self.pending_link_open = None;
        self.link_notice = None;
        self.clone_notice = None;
        self.clear_view_modes_transient();
    }

    pub(crate) fn set_theme(&mut self, ctx: &Context, mode: ThemeMode) {
        if self.prefs.theme != mode {
            self.prefs.theme = mode;
            apply_visuals(ctx, mode);
            self.prefs.save();
            self.set_status(
                ctx,
                if mode.is_dark() {
                    crate::i18n::trc("已切换到深色主题")
                } else {
                    crate::i18n::trc("已切换到浅色主题")
                },
            );
        }
    }

    /// 切换导图主题（T34）：只改变画布/导出配色，不改文档、不产生撤销、不更新时间戳。
    ///
    /// 与界面深浅（`prefs.theme`）完全独立；切换界面主题不会调用本方法。
    pub(crate) fn set_map_theme(&mut self, ctx: &Context, map_theme: MapTheme) {
        if self.style.map_theme == map_theme && self.prefs.map_theme == map_theme {
            return;
        }
        self.style.map_theme = map_theme;
        self.prefs.map_theme = map_theme;
        self.style.custom_map_theme = self.prefs.custom_map_theme.clone();
        self.persist_theme_prefs();
        self.set_status(ctx, crate::ui_fmt!("已切换导图主题：{}", map_theme.label()));
        ctx.request_repaint();
    }

    /// 更新自定义导图主题颜色（T34）；自动选中“自定义”主题。
    ///
    /// 仅影响画布/导出配色，不修改文档数据；非法/未变化时不写偏好。
    pub(crate) fn set_custom_map_colors(
        &mut self,
        ctx: &Context,
        background: egui::Color32,
        root_fill: egui::Color32,
        accent: egui::Color32,
    ) {
        let next = CustomMapTheme {
            background: theme::to_hex(background),
            root_fill: theme::to_hex(root_fill),
            accent: theme::to_hex(accent),
        };
        let next_theme = MapTheme::Custom;
        if self.prefs.custom_map_theme == next
            && self.style.custom_map_theme == next
            && self.style.map_theme == next_theme
            && self.prefs.map_theme == next_theme
        {
            return;
        }
        self.style.map_theme = next_theme;
        self.prefs.map_theme = next_theme;
        self.style.custom_map_theme = next.clone();
        self.prefs.custom_map_theme = next;
        self.persist_theme_prefs();
        self.set_status(ctx, crate::i18n::trc("已更新自定义导图主题颜色"));
        ctx.request_repaint();
    }

    /// 持久化主题偏好；单元测试下不写真实用户配置目录（避免测试污染本机偏好）。
    fn persist_theme_prefs(&self) {
        if !cfg!(test) {
            self.prefs.save();
        }
    }

    pub(crate) fn set_layout_mode(&mut self, ctx: &Context, mode: LayoutMode) {
        if self.style.mode != mode {
            self.style.mode = mode;
            self.prefs.layout_mode = mode;
            self.layout_rev = self.layout_rev.wrapping_sub(1);
            self.fit_pending = true;
            self.prefs.save();
            self.set_status(
                ctx,
                match mode {
                    LayoutMode::MindMap => crate::i18n::trc("已切换到双向思维导图布局"),
                    LayoutMode::LogicRight => crate::i18n::trc("已切换到向右逻辑图布局"),
                },
            );
        }
    }

    pub(crate) fn toggle_auto_wrap(&mut self, ctx: &Context) {
        self.prefs.auto_wrap = !self.prefs.auto_wrap;
        // T62：折行宽度来自偏好（默认 280），不再写死。
        self.style.max_text_w = if self.prefs.auto_wrap {
            Some(self.prefs.wrap_width)
        } else {
            None
        };
        self.layout_rev = self.layout_rev.wrapping_sub(1);
        self.prefs.save();
        self.set_status(
            ctx,
            if self.prefs.auto_wrap {
                crate::i18n::trc("已开启长文本自动折行")
            } else {
                crate::i18n::trc("已关闭长文本自动折行")
            },
        );
    }

    // -----------------------------------------------------------------------
    // 文件操作、导入、导出与定时草稿备份
    // -----------------------------------------------------------------------

    /// 备份/草稿目录：优先使用测试或自定义覆盖，默认系统临时目录下的 freemind-rs-backup。
    fn backup_dir(&self) -> PathBuf {
        self.backup_root
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("freemind-rs-backup"))
    }

    /// 当前文档的草稿来源标记：未命名文档与已命名文件分开记录（T13）。
    fn current_draft_source(&self) -> DraftSource {
        match &self.file_path {
            Some(p) => DraftSource::Named(p.clone()),
            None => DraftSource::Unnamed,
        }
    }

    /// T62：按当前偏好刷新布局样式（节点字号、折行宽度与布局模式），触发重排。
    pub(crate) fn refresh_style_from_prefs(&mut self) {
        let style = self.prefs.layout_style();
        self.style.mode = style.mode;
        self.style.root_font = style.root_font;
        self.style.level1_font = style.level1_font;
        self.style.node_font = style.node_font;
        self.style.max_text_w = style.max_text_w;
        self.style.map_theme = style.map_theme;
        self.style.custom_map_theme = style.custom_map_theme;
        self.layout_rev = self.layout_rev.wrapping_sub(1);
    }

    /// 新建/打开前自动备份当前未保存内容（避免误操作丢数据），返回备份路径。
    pub(crate) fn backup_current(&mut self, _ctx: &Context) -> Option<PathBuf> {
        if !self.dirty {
            return None;
        }
        // T22：备份草稿同样不得写入搜索的临时展开。
        let snapshot = self.map_snapshot_without_search_folds();
        let xml = mm::to_xml(&snapshot).ok()?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = self.backup_dir();
        std::fs::create_dir_all(&dir).ok()?;
        // 纳秒时间戳 + 冲突序号，保证短时间多次备份（如已命名/未命名文档连续切换）互不覆盖。
        let mut path = dir.join(format!("backup-{ts}.mm"));
        let mut seq = 1;
        while path.exists() {
            path = dir.join(format!("backup-{ts}-{seq}.mm"));
            seq += 1;
        }
        write_file_atomic(&path, xml.as_bytes()).ok()?;
        let source = self.current_draft_source();
        write_backup_meta(&path, &source);
        Some(path)
    }

    /// 定时静默刷新草稿备份（每 120 秒且有未保存改动时写一次，不打扰用户）。
    fn tick_autosave(&mut self, ctx: &Context) {
        if !self.dirty || self.map_rev == self.last_autosave_rev {
            return;
        }
        let now = ctx.input(|i| i.time);
        // T62：草稿静默备份间隔可配置（默认 120 秒）。
        let interval = self.prefs.autosave_interval_secs.max(1) as f64;
        if now - self.last_autosave_time < interval {
            return;
        }
        self.last_autosave_time = now;
        self.last_autosave_rev = self.map_rev;
        // T22：自动草稿不应记录搜索的临时展开。
        let snapshot = self.map_snapshot_without_search_folds();
        if let Ok(xml) = mm::to_xml(&snapshot) {
            let dir = self.backup_dir();
            let path = dir.join("autosave.mm");
            if std::fs::create_dir_all(&dir).is_ok()
                && write_file_atomic(&path, xml.as_bytes()).is_ok()
            {
                write_backup_meta(&path, &self.current_draft_source());
            }
        }
    }

    /// 扫描备份目录，生成带来源、时间与预览的草稿列表（T13）。
    pub(crate) fn scan_drafts(&self) -> Vec<DraftEntry> {
        let dir = self.backup_dir();
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut entries = Vec::new();
        for item in rd.flatten() {
            let path = item.path();
            let is_mm = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_ascii_lowercase().ends_with(".mm"))
                .unwrap_or(false);
            if !is_mm {
                continue;
            }
            let modified = item
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            let source = read_backup_source(&path);
            let (preview, nodes, valid) = match std::fs::read(&path) {
                Ok(bytes) => match mm::parse(&bytes) {
                    Ok(map) => (draft_preview(&map), map.total_nodes(), true),
                    Err(e) => (crate::ui_fmt!("无法解析：{e}"), 0, false),
                },
                Err(e) => (crate::ui_fmt!("无法读取：{e}"), 0, false),
            };
            entries.push(DraftEntry {
                path,
                source,
                modified,
                modified_label: format_system_time_utc(modified),
                preview,
                nodes,
                valid,
            });
        }
        entries.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.path.cmp(&b.path))
        });
        entries
    }

    // -----------------------------------------------------------------------
    // 历史版本（T14）：全 ID 快照、按 ID 对比、只清理本应用生成的过期版本、恢复单分支
    // -----------------------------------------------------------------------

    /// 列出属于指定来源、且带本应用 `kind=history` 元数据的快照（新→旧）。
    fn history_entries_for_source(&self, source: &Path) -> Vec<(PathBuf, SystemTime)> {
        history_entries_for_source_at(self.backup_root.as_deref(), source)
    }

    /// 列出当前来源的历史版本；损坏文件仍列出但标记 `valid=false`（T14）。
    pub(crate) fn list_history_versions(&self, source: &Path) -> Vec<HistoryVersion> {
        self.history_entries_for_source(source)
            .into_iter()
            .map(|(path, modified)| {
                let (nodes, valid) = match std::fs::read(&path) {
                    Ok(bytes) => match mm::parse(&bytes) {
                        Ok(map) => (map.total_nodes(), true),
                        Err(_) => (0, false),
                    },
                    Err(_) => (0, false),
                };
                HistoryVersion {
                    path,
                    modified_label: format_system_time_utc(modified),
                    nodes,
                    valid,
                }
            })
            .collect()
    }

    /// 清理当前来源超出保留上限的本应用历史快照；不碰无 `kind=history` 元数据的文件。
    fn prune_history_for_source(&self, source: &Path, limit: usize) -> usize {
        prune_history_for_source_at(self.backup_root.as_deref(), source, limit)
    }

    /// 用户修改保留上限后立即按当前来源清理一次（T14）。
    pub(crate) fn prune_current_history(&mut self) {
        if let Some(source) = self.file_path.clone() {
            let _ = self.prune_history_for_source(&source, self.prefs.history_limit);
        }
    }

    /// 为当前已命名文件写一个全 ID 历史快照；与最新版本内容相同则跳过（T14）。
    pub(crate) fn capture_history_version(&mut self) -> Option<PathBuf> {
        let source = self.file_path.clone()?;
        // T22：历史快照不记录搜索的临时展开。
        let snapshot = self.map_snapshot_without_search_folds();
        let backup_root = self.backup_root.clone();
        let path = capture_history_snapshot(
            &snapshot,
            &source,
            backup_root.as_deref(),
            self.prefs.history_limit,
        )?;
        self.last_history_rev = self.map_rev;
        Some(path)
    }

    /// 定时历史快照：有未保存修改且达到配置间隔时写一版（T14）。
    fn tick_history(&mut self, ctx: &Context) {
        if !self.dirty || self.map_rev == self.last_history_rev || self.file_path.is_none() {
            return;
        }
        let now = ctx.input(|i| i.time);
        let interval = self.prefs.history_interval_secs.max(1) as f64;
        if now - self.last_history_time < interval {
            return;
        }
        self.last_history_time = now;
        self.last_history_rev = self.map_rev;
        let _ = self.capture_history_version();
    }

    /// 打开历史版本窗口（T14）；未命名文档也允许进入以查看配置说明。
    pub(crate) fn open_history_view(&mut self, _ctx: &Context) {
        let message = if self.file_path.is_none() {
            crate::i18n::trc("当前文档尚未保存到文件：历史快照仅对已命名文件启用，可先保存。")
                .to_string()
        } else {
            String::new()
        };
        self.reload_history_view(None, message);
    }

    /// 重新列出当前文件的历史版本，并计算选中版本相对当前文档的 ID 对比（T14）。
    pub(crate) fn reload_history_view(&mut self, keep_version: Option<&Path>, mut message: String) {
        let source = self.file_path.clone();
        let versions = source
            .as_ref()
            .map(|source| self.list_history_versions(source))
            .unwrap_or_default();
        let selected = keep_version
            .and_then(|path| versions.iter().position(|v| v.path == path))
            .unwrap_or(0)
            .min(versions.len().saturating_sub(1));
        let selected_version = versions.get(selected).cloned();
        let (diff_for, changes) = match selected_version {
            Some(version) if version.valid => match self.diff_history_version(&version.path) {
                Ok(changes) => (Some(version.path), changes),
                Err(e) => {
                    if message.is_empty() {
                        message = e;
                    }
                    (Some(version.path), Vec::new())
                }
            },
            Some(version) => {
                if message.is_empty() {
                    message = crate::i18n::trc("该历史版本无法解析，未计算对比").to_string();
                }
                (Some(version.path), Vec::new())
            }
            None => (None, Vec::new()),
        };
        self.history_view = Some(HistoryView {
            source,
            versions,
            selected,
            changes,
            diff_for,
            selected_change: None,
            message,
            diff_map_rev: self.map_rev,
        });
    }

    /// 选择某个历史版本并重算对比（T14）。
    pub(crate) fn select_history_version(&mut self, index: usize) {
        let Some(version) = self
            .history_view
            .as_ref()
            .and_then(|view| view.versions.get(index))
            .cloned()
        else {
            return;
        };
        let result = if version.valid {
            self.diff_history_version(&version.path)
        } else {
            Err(crate::i18n::trc("该历史版本无法解析，未计算对比").to_string())
        };
        if let Some(view) = self.history_view.as_mut() {
            view.selected = index;
            view.selected_change = None;
            view.diff_for = Some(version.path);
            match result {
                Ok(changes) => {
                    view.changes = changes;
                    view.message.clear();
                }
                Err(e) => {
                    view.changes = Vec::new();
                    view.message = e;
                }
            }
            view.diff_map_rev = self.map_rev;
        }
    }

    /// 当前文档变化后刷新历史窗口中的对比（保持选中版本，T14）。
    pub(crate) fn refresh_history_diff_if_stale(&mut self) {
        let Some(view) = self.history_view.as_ref() else {
            return;
        };
        if view.diff_map_rev == self.map_rev {
            return;
        }
        let Some(path) = view.diff_for.clone() else {
            if let Some(view) = self.history_view.as_mut() {
                view.diff_map_rev = self.map_rev;
            }
            return;
        };
        let result = self.diff_history_version(&path);
        if let Some(view) = self.history_view.as_mut() {
            match result {
                Ok(changes) => {
                    view.changes = changes;
                    view.message.clear();
                }
                Err(e) => {
                    view.changes = Vec::new();
                    view.message = e;
                }
            }
            view.selected_change = None;
            view.diff_map_rev = self.map_rev;
        }
    }

    /// 按稳定 ID 对比历史版本与当前文档（T14）。
    pub(crate) fn diff_history_version(
        &self,
        version_path: &Path,
    ) -> Result<Vec<HistoryChange>, String> {
        let bytes =
            std::fs::read(version_path).map_err(|e| crate::ui_fmt!("读取历史版本失败：{e}"))?;
        let old_map = mm::parse(&bytes).map_err(|e| crate::ui_fmt!("解析历史版本失败：{e}"))?;
        let old_ids = mm::all_ids(&old_map);
        let new_ids = mm::all_ids(&self.map);
        let old_nodes = collect_history_nodes(&old_map, &old_ids);
        let new_nodes = collect_history_nodes(&self.map, &new_ids);
        let old_root_id = old_ids.get(&old_map.root.id).cloned().unwrap_or_default();
        let new_root_id = new_ids.get(&self.map.root.id).cloned().unwrap_or_default();
        Ok(diff_history_changes(
            &old_nodes,
            &new_nodes,
            &old_root_id,
            &new_root_id,
        ))
    }

    /// 从历史版本恢复单分支（含子树、旧位置与相对顺序；T14）。
    ///
    /// 只恢复该节点及其子树；根节点不支持。恢复前校验稳定 ID 冲突；恢复后重映射
    /// 新旧子树的箭头引用，并推入一条撤销记录。
    pub(crate) fn restore_history_branch(
        &mut self,
        version_path: &Path,
        id: &str,
        ctx: &Context,
    ) -> Result<(), String> {
        if !self.ensure_writable(ctx, crate::i18n::trc("恢复历史分支")) {
            return Err(crate::i18n::trc("只读模式：已禁止恢复历史分支").to_string());
        }
        let bytes =
            std::fs::read(version_path).map_err(|e| crate::ui_fmt!("读取历史版本失败：{e}"))?;
        let old_map = mm::parse(&bytes).map_err(|e| crate::ui_fmt!("解析历史版本失败：{e}"))?;
        let old_ids = mm::all_ids(&old_map);
        let old_runtime = old_ids
            .iter()
            .find_map(|(runtime, file_id)| (file_id == id).then_some(*runtime))
            .ok_or_else(|| crate::i18n::trc("历史版本中没有该节点").to_string())?;
        if old_runtime == old_map.root.id {
            return Err(crate::i18n::trc("根节点（整图）不支持按分支恢复").to_string());
        }
        let old_node = old_map
            .find(old_runtime)
            .ok_or_else(|| crate::i18n::trc("历史版本节点不存在").to_string())?;
        let old_parent_runtime = old_map
            .parent_of(old_runtime)
            .ok_or_else(|| crate::i18n::trc("根节点不支持按分支恢复").to_string())?;
        let old_parent_id = old_ids
            .get(&old_parent_runtime)
            .cloned()
            .ok_or_else(|| crate::i18n::trc("历史版本旧父节点没有稳定 ID").to_string())?;
        let old_index = old_map
            .index_of(old_parent_runtime, old_runtime)
            .unwrap_or(0);
        let old_subtree_ids: Vec<String> = collect_subtree_ids(old_node)
            .into_iter()
            .filter_map(|runtime| old_ids.get(&runtime).cloned())
            .collect();

        let current_ids = mm::all_ids(&self.map);
        let current_runtime_by_id = reverse_node_ids(&current_ids);
        let target_current = current_runtime_by_id.get(id).copied();
        if let Some(target) = target_current {
            if target == self.map.root.id {
                return Err(crate::i18n::trc("根节点（整图）不支持按分支恢复").to_string());
            }
        }
        let mut removed_set: HashSet<NodeId> = HashSet::new();
        if let Some(target) = target_current {
            if let Some(node) = self.map.find(target) {
                removed_set.extend(collect_subtree_ids(node));
            }
        }
        let current_outside_ids: Vec<String> = current_ids
            .iter()
            .filter(|(runtime, _)| !removed_set.contains(runtime))
            .map(|(_, file_id)| file_id.clone())
            .collect();
        let collisions: Vec<String> = old_subtree_ids
            .iter()
            .filter(|file_id| current_outside_ids.contains(file_id))
            .cloned()
            .collect();
        if !collisions.is_empty() {
            let shown = collisions
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join("、");
            return Err(crate::ui_fmt!(
                "恢复冲突：ID {} 在当前文档的其他分支中仍被使用，已取消恢复",
                shown
            ));
        }
        let Some(old_parent_current) = current_runtime_by_id.get(&old_parent_id).copied() else {
            return Err(
                crate::i18n::trc("旧父节点在当前文档中不存在，无法只恢复该分支").to_string(),
            );
        };
        if removed_set.contains(&old_parent_current) {
            return Err(crate::i18n::trc("旧父节点位于将被替换的子树内，无法安全恢复").to_string());
        }

        // 预校验通过后再分配运行期 ID 并修改地图
        let mut old_to_new: HashMap<NodeId, NodeId> = HashMap::new();
        let restored = clone_history_subtree(&mut self.map, old_node, &mut old_to_new);
        let new_root = restored.id;
        self.push_undo();
        if let Some(target) = target_current {
            if let Some(parent) = self.map.parent_of(target) {
                if let Some(parent_node) = self.map.find_mut(parent) {
                    if let Some(pos) = parent_node.children.iter().position(|c| c.id == target) {
                        parent_node.children.remove(pos);
                    }
                }
            }
        }
        let inserted = match self.map.find_mut(old_parent_current) {
            Some(parent) => {
                let idx = old_index.min(parent.children.len());
                parent.children.insert(idx, restored);
                parent.folded = false;
                true
            }
            None => false,
        };
        if !inserted {
            // 预校验已保证旧父节点存在；仍保留回滚兜底
            if let Some(previous) = self.undo.pop() {
                self.map = previous;
            }
            return Err(crate::i18n::trc("旧父节点在当前文档中不存在，已取消恢复").to_string());
        }

        let post_ids = mm::all_ids(&self.map);
        let post_runtime_by_id = reverse_node_ids(&post_ids);
        if let Some(node) = self.map.find_mut(new_root) {
            remap_restored_arrowlinks(node, &old_to_new, &old_ids, &post_runtime_by_id);
        }
        if !removed_set.is_empty() {
            remap_outside_arrowlinks(
                &mut self.map.root,
                new_root,
                &removed_set,
                &current_ids,
                &post_runtime_by_id,
            );
        }
        self.map.resolve_arrowlinks();
        self.map.expand_ancestors(new_root);
        self.touch();
        self.select_only(new_root);
        self.ensure_visible_pending = Some(new_root);
        self.set_status(
            ctx,
            crate::ui_fmt!("已恢复历史分支：{}（可撤销）", old_node.text),
        );
        Ok(())
    }

    /// 启动时扫描一次备份目录；有草稿则打开恢复窗口（T13）。
    pub(crate) fn check_startup_drafts(&mut self) {
        if self.drafts_scanned {
            return;
        }
        self.drafts_scanned = true;
        let _ = self.reopen_draft_recovery();
    }

    /// 手动重新扫描备份目录并打开草稿恢复窗口；没有可恢复草稿时返回 false（T13）。
    pub(crate) fn reopen_draft_recovery(&mut self) -> bool {
        let entries = self.scan_drafts();
        if entries.is_empty() {
            self.draft_recovery = None;
            return false;
        }
        // 默认选中第一个可恢复条目；若全部损坏则选第一个，由用户决定稍后处理。
        let selected = entries.iter().position(|e| e.valid).unwrap_or(0);
        self.draft_recovery = Some(DraftRecovery {
            entries,
            selected,
            message: String::new(),
        });
        true
    }

    /// 稍后处理/关闭草稿恢复窗口：不删除任何备份文件（T13）。
    pub(crate) fn dismiss_draft_recovery(&mut self) {
        self.draft_recovery = None;
    }

    /// 恢复失败：在窗口和状态栏提示，保留草稿窗口与备份文件。
    fn draft_fail(&mut self, ctx: &Context, msg: String) {
        if let Some(r) = self.draft_recovery.as_mut() {
            r.message = msg.clone();
        }
        self.set_status(ctx, msg);
    }

    /// 将草稿按“副本”恢复到当前文档（T13）。
    ///
    /// - 不写入或覆盖任何原文件；恢复后的文档没有文件路径且标记为未保存，需用户另存；
    /// - 不删除备份文件；
    /// - 当前文档有未保存修改时先另存一份备份，备份失败则取消恢复；
    /// - 备份损坏或消失时拒绝恢复并保留原文档。
    pub(crate) fn restore_draft(&mut self, index: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("恢复草稿")) {
            return false;
        }
        // T52：恢复草稿会替换当前文档，先丢弃待确认的导入对话框，避免确认后落到新文档。
        self.clear_import_dialogs(ctx);
        let Some(entry) = self
            .draft_recovery
            .as_ref()
            .and_then(|r| r.entries.get(index))
            .cloned()
        else {
            return false;
        };
        let bytes = match std::fs::read(&entry.path) {
            Ok(b) => b,
            Err(e) => {
                self.draft_fail(ctx, crate::ui_fmt!("无法读取草稿：{e}；备份文件保留"));
                return false;
            }
        };
        let map = match mm::parse(&bytes) {
            Ok(m) => m,
            Err(e) => {
                self.draft_fail(ctx, crate::ui_fmt!("草稿无法解析：{e}；备份文件保留"));
                return false;
            }
        };
        // 先保住当前未保存工作；备份失败则不用草稿覆盖当前文档。
        let safety_backup = if self.dirty {
            match self.backup_current(ctx) {
                Some(p) => Some(p),
                None => {
                    self.draft_fail(
                        ctx,
                        crate::i18n::trc(crate::i18n::trc(
                            "当前文档有未保存修改且无法备份，已取消恢复；请先保存当前文档",
                        ))
                        .to_string(),
                    );
                    return false;
                }
            }
        } else {
            None
        };
        self.reset_transient_state();
        self.map = map;
        self.map_rev += 1;
        self.time_baseline = self.map.clone();
        self.undo.clear();
        self.redo.clear();
        self.select_only(self.map.root.id);
        self.file_path = None;
        self.dirty = true;
        self.fit_pending = true;
        self.draft_recovery = None;
        self.drafts_scanned = true;
        let mut msg = crate::ui_fmt!(
            "已按副本恢复草稿（{}）；原文件与备份均未改动，请另存为新文件",
            entry.source_label()
        );
        if let Some(p) = safety_backup {
            msg.push_str(&crate::ui_fmt!(
                "；恢复前的未保存修改已备份到 {}",
                p.display()
            ));
        }
        self.set_status(ctx, msg);
        true
    }

    pub(crate) fn action_new(&mut self, ctx: &Context) {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        self.clear_import_dialogs(ctx);
        // T25：当前就是空白未命名标签页时直接复用（保持“新建即清空”的单文档体验）；
        // 否则新开一个标签页，原文档保留在原标签页中，不会被覆盖。
        if self.current_tab_is_pristine_blank() {
            self.reset_transient_state();
            self.map = MindMap::new();
            self.time_baseline = self.map.clone();
            self.undo.clear();
            self.redo.clear();
            self.select_only(self.map.root.id);
            self.file_path = None;
            self.dirty = false;
            self.map_rev += 1;
            self.fit_pending = true;
            self.set_status(ctx, crate::i18n::trc("已新建思维导图"));
        } else {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.append_fresh_tab(false);
            self.set_status(ctx, crate::i18n::trc("已新建思维导图（新标签页）"));
        }
        self.tabs.session_dirty = true;
    }

    /// 从内置内容模板新建文档副本（T34：会议 / 项目 / 学习 / SWOT）。
    ///
    /// 模板本身是只读定义，每次构建全新导图；用户编辑的是副本，不会改动模板。
    /// 复用空白未命名标签页或新开标签页，保留其它标签页及其未保存修改；新文档未保存
    /// （无路径、脏标记为 true），不会写入任何模板文件。
    pub(crate) fn action_new_from_template(&mut self, kind: TemplateKind, ctx: &Context) {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        self.clear_import_dialogs(ctx);
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        if !self.current_tab_is_pristine_blank() {
            self.append_fresh_tab(false);
        }
        self.reset_transient_state();
        self.map = templates::build(kind);
        self.time_baseline = self.map.clone();
        self.undo.clear();
        self.redo.clear();
        self.select_only(self.map.root.id);
        self.file_path = None;
        // 模板内容尚未保存到文件，标记为未保存，关闭时会提示保存以免内容丢失。
        self.dirty = true;
        self.map_rev = self.map_rev.wrapping_add(1);
        self.fit_pending = true;
        self.cached_title.clear();
        self.set_status(
            ctx,
            crate::ui_fmt!("已从模板新建：{}（副本未保存，可另存为 .mm）", kind.label()),
        );
        self.tabs.session_dirty = true;
    }

    // -----------------------------------------------------------------------
    // T70：后台异步任务（打开 / 保存 / 导出）、取消与文档代际校验
    // -----------------------------------------------------------------------

    /// 当前活动标签页的稳定 uid（T25 文档身份）。
    fn current_tab_uid(&self) -> u64 {
        self.tabs.entries[self.tabs.active].uid
    }

    /// 按稳定 uid 查找标签页索引；标签页关闭后返回 None。
    fn tab_index_by_uid(&self, uid: u64) -> Option<usize> {
        self.tabs.entries.iter().position(|entry| entry.uid == uid)
    }

    /// 处理所有已完成的后台任务（每帧在 `update` 开头调用一次）。
    ///
    /// 每个结果都会核对“标签页仍存在 + 内容版本未变 + 任务未被取消”，
    /// 过期或不匹配的结果只丢弃，绝不写入其它文档或已关闭的文档。
    pub(crate) fn poll_async_tasks(&mut self, ctx: &Context) {
        // T73：先同步线程本地界面语言（与界面渲染一致），后台任务的回传提示按当前语言翻译。
        let _ = self.ui_lang();
        let finished = self.async_tasks.take_finished();
        for job in finished {
            let FinishedJob {
                kind,
                tab_uid,
                map_rev,
                output,
                ..
            } = job;
            match output {
                JobOutput::Open(result) => {
                    self.finish_async_open(tab_uid, &kind, map_rev, result, ctx)
                }
                JobOutput::Save(result) => {
                    self.finish_async_save(tab_uid, &kind, map_rev, result, ctx)
                }
                JobOutput::Export(result) => self.finish_async_export(tab_uid, &kind, result, ctx),
                JobOutput::Print(result) => self.finish_async_print(tab_uid, &kind, result, ctx),
            }
        }
    }

    /// T70/T73：把后台任务返回的中文提示/错误按当前界面语言翻译（未登记模板时回退中文原文）。
    fn async_message(&self, msg: &str) -> String {
        crate::i18n::translate(self.ui_lang(), msg)
    }

    /// 处理异步打开结果：只写回发起任务的标签页；标签页关闭或内容已变化时丢弃。
    fn finish_async_open(
        &mut self,
        tab_uid: u64,
        kind: &JobKind,
        map_rev: u64,
        result: Result<OpenedPayload, String>,
        ctx: &Context,
    ) {
        let JobKind::Open {
            path,
            created_tab,
            prev_tab_uid,
        } = kind.clone()
        else {
            return;
        };
        let Some(idx) = self.tab_index_by_uid(tab_uid) else {
            // 标签页已关闭：结果直接丢弃，不写状态栏，避免干扰当前文档。
            return;
        };
        let current_rev = if idx == self.tabs.active {
            self.map_rev
        } else {
            self.tabs.entries[idx].doc.map_rev
        };
        if current_rev != map_rev {
            // 打开期间该标签页被编辑或被替换：保留用户内容，丢弃旧打开结果。
            if idx == self.tabs.active {
                self.set_status(
                    ctx,
                    crate::ui_fmt!(
                        "打开 {} 的结果已过期（标签页内容已变化），已丢弃，未覆盖当前文档",
                        path.display()
                    ),
                );
            }
            return;
        }
        match result {
            Ok(payload) => {
                let is_active = idx == self.tabs.active;
                let other_instance;
                if is_active {
                    // 活动标签页：与同步 load_file 成功路径保持完全一致。
                    self.reset_transient_state();
                    self.map = *payload.map;
                    self.map_rev += 1;
                    self.time_baseline = self.map.clone();
                    self.undo.clear();
                    self.redo.clear();
                    self.select_only(self.map.root.id);
                    self.file_path = Some(path.clone());
                    self.dirty = false;
                    self.fit_pending = true;
                    // T12：记录磁盘内容基线并获取跨实例编辑锁
                    self.remember_disk_state_hash(&path, payload.hash);
                    other_instance = self.other_instance;
                } else {
                    // 非活动标签页：只改写发起打开的那个标签页条目（用户可能已切到别的标签页）。
                    // 用全新文档状态替换空白标签页，避免旧搜索/过滤/编辑器瞬态残留。
                    let mut doc = Document::fresh();
                    doc.map = *payload.map;
                    doc.map_rev = doc.map_rev.wrapping_add(1);
                    doc.cached_total_nodes = doc.map.total_nodes();
                    doc.cached_visible_nodes = doc.map.visible_nodes();
                    doc.time_baseline = doc.map.clone();
                    doc.undo.clear();
                    doc.redo.clear();
                    let root = doc.map.root.id;
                    doc.selected = Some(root);
                    doc.multi_selected = vec![root];
                    doc.selection_anchor = Some(root);
                    doc.file_path = Some(path.clone());
                    doc.dirty = false;
                    doc.fit_pending = true;
                    doc.disk_state = Some(DiskState {
                        path: path.clone(),
                        hash: payload.hash,
                    });
                    acquire_lock_at(
                        &mut doc.doc_lock,
                        &mut doc.other_instance,
                        self.backup_root.as_deref(),
                        &path,
                    );
                    other_instance = doc.other_instance;
                    self.tabs.entries[idx].doc = doc;
                }
                self.prefs.record_recent(&path);
                self.tabs.session_dirty = true;
                let msg = if other_instance {
                    crate::ui_fmt!(
                        "已打开 {}（另一实例正在编辑；保存时将提示冲突）",
                        path.display()
                    )
                } else {
                    crate::ui_fmt!("已打开 {}", path.display())
                };
                let msg = if is_active {
                    self.with_clone_compat_warning(msg)
                } else {
                    msg
                };
                self.set_status(ctx, msg);
            }
            Err(e) => {
                if created_tab && idx == self.tabs.active && self.current_tab_is_pristine_blank() {
                    // 本次新建的空白标签页加载失败且仍未被使用：关闭它并回到原标签页。
                    let fallback = prev_tab_uid
                        .and_then(|uid| self.tab_index_by_uid(uid))
                        .unwrap_or_else(|| idx.saturating_sub(1));
                    self.drop_fresh_active_tab(fallback);
                }
                self.set_status(ctx, self.async_message(&e));
            }
        }
    }

    /// 处理异步保存结果：只更新发起保存的标签页；文档被替换或关闭时丢弃。
    fn finish_async_save(
        &mut self,
        tab_uid: u64,
        kind: &JobKind,
        map_rev: u64,
        result: Result<SavedPayload, String>,
        ctx: &Context,
    ) {
        let JobKind::Save { path } = kind.clone() else {
            return;
        };
        let Some(idx) = self.tab_index_by_uid(tab_uid) else {
            // 标签页已关闭：不更新任何文档状态（文件可能已按快照写出，但绝不写回关闭的文档）。
            return;
        };
        let is_active = idx == self.tabs.active;
        // 文档在保存期间被另存/打开替换到别的路径时，本次结果属于旧路径，不能覆盖新文档的磁盘基线。
        let current_path = if is_active {
            self.file_path.clone()
        } else {
            self.tabs.entries[idx].doc.file_path.clone()
        };
        let same_path = current_path
            .as_deref()
            .map(|p| paths_same(p, &path))
            .unwrap_or(false);
        match result {
            Ok(saved) => {
                if !same_path {
                    return;
                }
                if is_active {
                    self.remember_disk_state_hash(&path, saved.hash);
                    if self.map_rev == map_rev {
                        self.dirty = false;
                        self.map.clear_save_risks();
                        // T41：保存时迁移资源/改写相对路径不代表用户编辑，同步时间基线。
                        self.time_baseline = self.map.clone();
                        self.last_history_rev = self.map_rev;
                        self.set_status(ctx, crate::ui_fmt!("已保存 {}", path.display()));
                    } else {
                        self.set_status(
                            ctx,
                            crate::ui_fmt!(
                                "已写入 {}，但保存期间文档又有修改，仍为未保存状态；请再次保存",
                                path.display()
                            ),
                        );
                    }
                } else {
                    let backup_root = self.backup_root.clone();
                    let doc = &mut self.tabs.entries[idx].doc;
                    doc.disk_state = Some(DiskState {
                        path: path.clone(),
                        hash: saved.hash,
                    });
                    acquire_lock_at(
                        &mut doc.doc_lock,
                        &mut doc.other_instance,
                        backup_root.as_deref(),
                        &path,
                    );
                    if doc.map_rev == map_rev {
                        doc.dirty = false;
                        doc.map.clear_save_risks();
                        doc.time_baseline = doc.map.clone();
                        doc.last_history_rev = doc.map_rev;
                    }
                }
            }
            Err(e) => {
                if is_active && same_path {
                    self.set_status(ctx, self.async_message(&e));
                }
            }
        }
    }

    /// 处理异步导出结果：导出文件是独立输出，不修改任何文档；
    /// 标签页关闭或已不是活动标签页时不写状态栏，避免旧任务消息落到新文档上。
    fn finish_async_export(
        &mut self,
        tab_uid: u64,
        kind: &JobKind,
        result: Result<(), String>,
        ctx: &Context,
    ) {
        let success_msg = match kind {
            JobKind::Export { path } => crate::ui_fmt!("已导出 {}", path.display()),
            JobKind::ExportBranch { path } => {
                crate::ui_fmt!("已另存分支：{}（当前文档未改动）", path.display())
            }
            _ => return,
        };
        let Some(idx) = self.tab_index_by_uid(tab_uid) else {
            return;
        };
        if idx != self.tabs.active {
            return;
        }
        match result {
            Ok(()) => self.set_status(ctx, success_msg),
            Err(e) => self.set_status(ctx, self.async_message(&e)),
        }
    }

    /// 处理异步打印结果（T60）：成功时按目标（文件/设备）与页数提示，失败时显示原因。
    ///
    /// 打印只产生独立输出，不修改任何文档；标签页关闭或已不是活动标签页时不写状态栏。
    fn finish_async_print(
        &mut self,
        tab_uid: u64,
        kind: &JobKind,
        result: Result<crate::print::PrintJobOutcome, String>,
        ctx: &Context,
    ) {
        if !kind.is_print() {
            return;
        }
        let Some(idx) = self.tab_index_by_uid(tab_uid) else {
            return;
        };
        if idx != self.tabs.active {
            return;
        }
        match result {
            Ok(outcome) => {
                let msg = if let Some(path) = outcome.path {
                    crate::ui_fmt!("打印文件已写出：{}（{} 页）", path.display(), outcome.pages)
                } else {
                    crate::ui_fmt!(
                        "已发送到打印机：{}（{} 页）",
                        outcome.device.unwrap_or_default(),
                        outcome.pages
                    )
                };
                self.set_status(ctx, msg);
            }
            Err(e) => self.set_status(ctx, self.async_message(&e)),
        }
    }

    /// T70：后台异步打开 `.mm` 文件（UI 入口使用）。
    ///
    /// 只把“读取 + 解析”放到工作线程；标签页复用/新建与失败回退仍遵循 T25 规则：
    /// - 空白未命名标签页就地打开，否则追加新标签页并把原文档留在原标签页；
    /// - 任务完成时若目标标签页已关闭、或内容版本已变化（用户编辑/重新打开），结果丢弃；
    /// - 用户切到别的标签页时，结果仍写回**发起打开的标签页**，绝不写入当前活动的新文档。
    /// - OPML/Markdown 打开依赖导入语义（T52/T54 不受影响），仍走同步 `open_path_with_backup`。
    pub(crate) fn open_path_async(&mut self, path: &Path, ctx: &Context) {
        self.clear_import_dialogs(ctx);
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        // T12/T25：同路径已在标签页中打开时切换过去，不重复加载。
        if let Some(idx) = self.find_tab_by_path(path) {
            if idx != self.tabs.active {
                self.switch_tab(idx, ctx);
            }
            self.set_status(
                ctx,
                crate::ui_fmt!("{} 已打开，沿用当前文档", path.display()),
            );
            return;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if matches!(ext.as_str(), "opml" | "md" | "markdown") {
            // 大纲导入有独立语义（T52/T54），保持同步路径不变。
            self.open_path_with_backup(path, ctx);
            return;
        }
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        let backup = self.backup_current(ctx);
        let reuse = self.current_tab_is_pristine_blank();
        let prev_uid = if reuse {
            None
        } else {
            Some(self.current_tab_uid())
        };
        if !reuse {
            self.append_fresh_tab(false);
        }
        let uid = self.current_tab_uid();
        let map_rev = self.map_rev;
        // 同一标签页重新发起打开：取消旧的打开任务（旧结果不再处理）。
        self.async_tasks
            .cancel_kind_for_tab(uid, |kind| kind.is_open());
        let repaint_ctx = ctx.clone();
        let worker_path = path.to_path_buf();
        self.async_tasks.spawn(
            JobKind::Open {
                path: path.to_path_buf(),
                created_tab: !reuse,
                prev_tab_uid: prev_uid,
            },
            uid,
            map_rev,
            move || repaint_ctx.request_repaint(),
            move |cancel| {
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Open(Err("打开任务已取消".to_string()));
                }
                match std::fs::read(&worker_path) {
                    Ok(bytes) => {
                        // 解析在后台线程进行；解析前再检查一次取消标记。
                        if cancel.load(Ordering::SeqCst) {
                            return JobOutput::Open(Err("打开任务已取消".to_string()));
                        }
                        match mm::parse(&bytes) {
                            Ok(map) => {
                                // 文件内容指纹在后台计算，UI 线程不再重复哈希大文件。
                                JobOutput::Open(Ok(OpenedPayload {
                                    map: Box::new(map),
                                    hash: content_hash(&bytes),
                                }))
                            }
                            Err(e) => {
                                JobOutput::Open(Err(format!("不是有效的 FreeMind 文件：{e}")))
                            }
                        }
                    }
                    Err(e) => JobOutput::Open(Err(format!("读取文件失败：{e}"))),
                }
            },
        );
        let mut msg = crate::ui_fmt!("正在打开 {} …", path.display());
        if let Some(p) = backup {
            msg.push_str(&crate::ui_fmt!("（旧内容备份到 {}）", p.display()));
        }
        self.set_status(ctx, msg);
    }

    /// T70：异步保存是否可用——只对“已命名且保存到当前路径、无需资源迁移”的文档启用。
    ///
    /// 暂存图片（T29/T31）、备注草稿/编辑器中的待迁移图片仍走同步 `write_file`，
    /// 保留其资源迁移与失败回滚语义；保存风险/冲突确认也仍由同步流程处理。
    fn async_save_eligible(&self, path: &Path) -> bool {
        let Some(current) = self.file_path.as_deref() else {
            return false;
        };
        if !paths_same(current, path) {
            return false;
        }
        if self.pending_save.is_some() || self.pending_conflict.is_some() {
            return false;
        }
        !self.has_pending_save_resources()
    }

    /// 当前文档是否包含需要同步保存流程处理/报告的资源：
    /// 暂存图片（含富文本编辑器、备注面板草稿、图片查看器），以及暂存或缺失/非法的自定义图标（T37）。
    fn has_pending_save_resources(&self) -> bool {
        if crate::media::collect_image_srcs(&self.map)
            .iter()
            .any(|src| crate::media::is_pending_image(src))
        {
            return true;
        }
        let html_has_pending = |html: &str| {
            crate::media::html_image_srcs(html)
                .iter()
                .any(|src| crate::media::is_pending_image(src))
        };
        if self
            .rich_editor
            .as_ref()
            .map(|e| html_has_pending(&e.html))
            .unwrap_or(false)
        {
            return true;
        }
        if self
            .image_viewer
            .as_ref()
            .map(|v| crate::media::is_pending_image(&v.src))
            .unwrap_or(false)
        {
            return true;
        }
        if self
            .note_panel
            .drafts
            .values()
            .any(|draft| html_has_pending(&draft.html))
        {
            return true;
        }
        // T37：暂存自定义图标、缺失/非法自定义图标需要同步 `write_file` 里的
        // `prepare_save_resources`（写入 icons/、改名并回报缺失），异步保存跳过资源迁移，
        // 因此这些情况回退同步保存；正常 user: 图标原地保存是 no-op，仍可走异步。
        let base = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let mut icons_need_sync = false;
        self.map.for_each(|node| {
            for code in &node.icons {
                if crate::icons::is_pending_icon(code) {
                    icons_need_sync = true;
                } else if crate::icons::is_custom_icon(code) {
                    match crate::icons::custom_icon_name(code) {
                        Some(name) if base.join("icons").join(name).is_file() => {}
                        _ => icons_need_sync = true,
                    }
                }
            }
        });
        icons_need_sync
    }

    /// T70：UI 入口的保存。满足条件时把序列化与写盘交给后台线程，否则回退同步保存。
    ///
    /// 与同步 `save_document` 相同的前置检查（只读、待确认保存/冲突、外部修改、保存风险）
    /// 仍在 UI 线程完成；同一标签页已有保存任务时拒绝重复启动，避免旧结果覆盖新基线。
    pub(crate) fn save_document_async(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable_for_save(ctx, "保存文档") {
            return false;
        }
        if self.pending_save.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存风险提示"));
            return false;
        }
        if self.pending_conflict.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存冲突提示"));
            return false;
        }
        let Some(path) = self.file_path.clone() else {
            return self.save_as(ctx);
        };
        if self.check_external_conflict(&path, ctx) {
            return false;
        }
        if self.risky_save_guard(&path, false, ctx) {
            return false;
        }
        let uid = self.current_tab_uid();
        if self.async_tasks.has_pending_save(uid) {
            self.set_status(ctx, crate::i18n::trc("正在保存当前文档，请稍候"));
            return false;
        }
        if !self.async_save_eligible(&path) {
            return self.write_file(&path, ctx);
        }
        self.start_async_save(path, ctx);
        true
    }

    /// 启动异步保存：在 UI 线程取地图快照（还原搜索临时展开），后台线程序列化、原子写盘并记录历史快照。
    fn start_async_save(&mut self, path: PathBuf, ctx: &Context) {
        let uid = self.current_tab_uid();
        let map_rev = self.map_rev;
        // T22：与 write_file 一致，快照还原搜索临时展开的折叠、剔除过滤临时隐藏。
        let snapshot = self.map_snapshot_without_search_folds();
        let backup_root = self.backup_root.clone();
        let history_limit = self.prefs.history_limit;
        let repaint_ctx = ctx.clone();
        let worker_path = path.clone();
        let worker_source = path.clone();
        self.async_tasks.spawn(
            JobKind::Save { path: path.clone() },
            uid,
            map_rev,
            move || repaint_ctx.request_repaint(),
            move |cancel| {
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Save(Err("保存已取消，原文件未改动".to_string()));
                }
                let xml = match mm::to_xml(&snapshot) {
                    Ok(xml) => xml,
                    Err(e) => return JobOutput::Save(Err(format!("序列化失败：{e}"))),
                };
                // 写盘前最后一次检查取消：已取消的任务不产生输出文件。
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Save(Err("保存已取消，原文件未改动".to_string()));
                }
                match write_file_atomic(&worker_path, xml.as_bytes()) {
                    Ok(()) => {
                        // T14：保存成功后记录一版历史快照（与同步保存相同，内容未变时跳过）；
                        // 在后台线程完成，避免大图全 ID 序列化阻塞界面。
                        let _ = capture_history_snapshot(
                            &snapshot,
                            &worker_source,
                            backup_root.as_deref(),
                            history_limit,
                        );
                        JobOutput::Save(Ok(SavedPayload {
                            hash: content_hash(xml.as_bytes()),
                        }))
                    }
                    Err(e) => {
                        JobOutput::Save(Err(format!("写入失败：{e}（原文件未改动，可重试）")))
                    }
                }
            },
        );
        self.set_status(ctx, crate::ui_fmt!("正在保存 {} …", path.display()));
    }

    pub(crate) fn action_open(&mut self, ctx: &Context) {
        self.clear_import_dialogs(ctx);
        if let Some(path) = crate::platform::pick_file(
            crate::i18n::trc("思维导图与大纲"),
            &["mm", "mindmap", "opml", "md", "markdown"],
        ) {
            // T70：UI 打开走后台线程读取+解析（OPML/Markdown 在大纲分支内部回退同步）。
            self.open_path_async(&path, ctx);
        }
    }

    /// 打开外部文件（自动识别 `.mm` / `.opml` / `.md`），覆盖前自动备份。
    pub(crate) fn open_path_with_backup(&mut self, path: &Path, ctx: &Context) {
        self.clear_import_dialogs(ctx);
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        // T12/T25：文件已在某个标签页中打开时切换到该标签页并沿用当前文档，
        // 避免重复加载/误覆盖未保存修改。
        if let Some(idx) = self.find_tab_by_path(path) {
            if idx != self.tabs.active {
                self.switch_tab(idx, ctx);
            }
            self.set_status(
                ctx,
                crate::ui_fmt!("{} 已打开，沿用当前文档", path.display()),
            );
            return;
        }
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        let backup = self.backup_current(ctx);
        // T25：当前是空白未命名标签页时直接在其中打开（保持既有单文档体验）；
        // 否则新开标签页，未保存修改留在原标签页中不会被覆盖。
        let reuse = self.current_tab_is_pristine_blank();
        let prev = self.tabs.active;
        if !reuse {
            self.append_fresh_tab(false);
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let ok = match ext.as_str() {
            "opml" => self.load_opml_file(path, ctx),
            "md" | "markdown" => self.load_markdown_file(path, ctx),
            _ => self.load_file(path, ctx),
        };
        if ok {
            let mut msg = crate::ui_fmt!("已打开 {}", path.display());
            if let Some(p) = backup {
                msg.push_str(&crate::ui_fmt!("（旧内容备份到 {}）", p.display()));
            }
            if self.other_instance {
                msg.push_str("；另一实例正在编辑，保存时将提示冲突");
            }
            let msg = self.with_clone_compat_warning(msg);
            self.set_status(ctx, msg);
            self.tabs.session_dirty = true;
        } else if !reuse {
            // 加载失败：移除刚开的空白标签页并回到原标签页，原文档与磁盘文件不变。
            self.drop_fresh_active_tab(prev);
        }
    }

    pub(crate) fn load_file(&mut self, path: &Path, ctx: &Context) -> bool {
        match std::fs::read(path) {
            Ok(bytes) => match mm::parse(&bytes) {
                Ok(map) => {
                    self.reset_transient_state();
                    self.map = map;
                    self.map_rev += 1;
                    self.time_baseline = self.map.clone();
                    self.undo.clear();
                    self.redo.clear();
                    self.select_only(self.map.root.id);
                    self.file_path = Some(path.to_path_buf());
                    self.dirty = false;
                    self.fit_pending = true;
                    // T12：记录磁盘内容基线并获取跨实例编辑锁
                    self.remember_disk_state(path, &bytes);
                    self.prefs.record_recent(path);
                    if self.other_instance {
                        let msg = crate::ui_fmt!(
                            "已打开 {}（另一实例正在编辑；保存时将提示冲突）",
                            path.display()
                        );
                        let msg = self.with_clone_compat_warning(msg);
                        self.set_status(ctx, msg);
                    } else {
                        let msg = self
                            .with_clone_compat_warning(crate::ui_fmt!("已打开 {}", path.display()));
                        self.set_status(ctx, msg);
                    }
                    true
                }
                Err(e) => {
                    self.set_status(ctx, crate::ui_fmt!("不是有效的 FreeMind 文件：{e}"));
                    false
                }
            },
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}"));
                false
            }
        }
    }

    pub(crate) fn action_import(&mut self, ctx: &Context, kind: ImportKind) {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入文件")) {
            return;
        }
        // 同一时刻只保留一个导入对话框；选择新的导入时先丢弃旧的待确认状态。
        self.clear_import_dialogs(ctx);
        match kind {
            ImportKind::Txt | ImportKind::Html => {
                self.action_import_text(ctx, kind);
                return;
            }
            ImportKind::Directory => {
                self.action_import_directory(ctx);
                return;
            }
            ImportKind::Xmind => {
                self.action_import_xmind(ctx);
                return;
            }
            _ => {}
        }
        let (title, exts): (&str, &[&str]) = match kind {
            ImportKind::Markdown => (
                crate::i18n::trc("Markdown 大纲"),
                &["md", "markdown", "txt"],
            ),
            ImportKind::Opml => (crate::i18n::trc("OPML 大纲"), &["opml", "xml"]),
            ImportKind::Json => (crate::i18n::trc("JSON 数据"), &["json"]),
            ImportKind::Csv => (crate::i18n::trc("CSV 表格数据"), &["csv"]),
            ImportKind::Txt | ImportKind::Html | ImportKind::Directory | ImportKind::Xmind => {
                unreachable!()
            }
        };
        let Some(path) = crate::platform::pick_file(title, exts) else {
            return;
        };
        let backup = self.backup_current(ctx);
        let ok = match kind {
            ImportKind::Markdown => self.load_markdown_file(&path, ctx),
            ImportKind::Opml => self.load_opml_file(&path, ctx),
            ImportKind::Json => self.load_structured_file(&path, ctx, true),
            ImportKind::Csv => self.load_structured_file(&path, ctx, false),
            ImportKind::Txt | ImportKind::Html | ImportKind::Directory | ImportKind::Xmind => {
                unreachable!()
            }
        };
        if ok {
            if let Some(p) = backup {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("已导入 {}（旧内容备份到 {}）", path.display(), p.display()),
                );
            }
        }
    }

    fn load_opml_file(&mut self, path: &Path, ctx: &Context) -> bool {
        match std::fs::read(path) {
            Ok(bytes) => match import::from_opml(&bytes) {
                Ok(map) => {
                    self.apply_imported_map(map);
                    self.set_status(
                        ctx,
                        crate::ui_fmt!("已导入 OPML：{}（请另存为 .mm）", path.display()),
                    );
                    true
                }
                Err(e) => {
                    self.set_status(ctx, crate::ui_fmt!("导入 OPML 失败：{e}"));
                    false
                }
            },
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}"));
                false
            }
        }
    }

    fn load_markdown_file(&mut self, path: &Path, ctx: &Context) -> bool {
        match std::fs::read(path) {
            Ok(bytes) => {
                let text = match std::str::from_utf8(
                    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes),
                ) {
                    Ok(s) => s.to_string(),
                    Err(_) => encoding_rs::GB18030.decode(&bytes).0.into_owned(),
                };
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(crate::i18n::trc("导入的大纲"));
                let map = import::from_markdown(&text, stem);
                self.apply_imported_map(map);
                self.set_status(
                    ctx,
                    crate::ui_fmt!("已导入 Markdown：{}（请另存为 .mm）", path.display()),
                );
                true
            }
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}"));
                false
            }
        }
    }

    /// 读取 JSON/CSV 结构化数据并导入（格式由 `is_json` 选择）；解析失败时保留后端行号错误。
    fn load_structured_file(&mut self, path: &Path, ctx: &Context, is_json: bool) -> bool {
        let label = if is_json { "JSON" } else { "CSV" };
        match std::fs::read(path) {
            Ok(bytes) => {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(crate::i18n::trc("导入的大纲"));
                let parsed = if is_json {
                    import::from_json_bytes(&bytes, stem)
                } else {
                    import::from_csv_bytes(&bytes, stem)
                };
                match parsed {
                    Ok(map) => {
                        self.apply_imported_map(map);
                        self.set_status(
                            ctx,
                            crate::ui_fmt!("已导入 {label}：{}（请另存为 .mm）", path.display()),
                        );
                        true
                    }
                    Err(e) => {
                        self.set_status(ctx, crate::ui_fmt!("导入 {label} 失败：{e}"));
                        false
                    }
                }
            }
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}"));
                false
            }
        }
    }

    // -----------------------------------------------------------------------
    // T52 文本 / 结构化 HTML / 目录树导入
    // -----------------------------------------------------------------------

    /// 读取并准备导入当前打开的编码失败对话框（UI 用）。
    pub(crate) fn pending_text_decode(&self, ctx: &Context) -> Option<PendingTextDecode> {
        import_ctx_get(ctx, TEXT_DECODE_DIALOG_KEY)
    }

    /// 写入/清空编码失败待处理对话框（UI 用）。
    pub(crate) fn set_pending_text_decode(
        &self,
        ctx: &Context,
        pending: Option<PendingTextDecode>,
    ) {
        import_ctx_set(ctx, TEXT_DECODE_DIALOG_KEY, pending);
    }

    /// 当前目录树预览对话框（UI 用）。
    pub(crate) fn dir_import_dialog(&self, ctx: &Context) -> Option<DirImportDialog> {
        import_ctx_get(ctx, DIR_IMPORT_DIALOG_KEY)
    }

    /// 写入/清空目录树预览对话框（UI 用）。
    pub(crate) fn set_dir_import_dialog(&self, ctx: &Context, dialog: Option<DirImportDialog>) {
        import_ctx_set(ctx, DIR_IMPORT_DIALOG_KEY, dialog);
    }

    /// 关闭所有待确认的导入对话框（不修改当前导图）。
    pub(crate) fn clear_import_dialogs(&self, ctx: &Context) {
        import_ctx_set::<DirImportDialog>(ctx, DIR_IMPORT_DIALOG_KEY, None);
        import_ctx_set::<PendingTextDecode>(ctx, TEXT_DECODE_DIALOG_KEY, None);
        import_ctx_set::<XmindDialog>(ctx, XMIND_DIALOG_KEY, None);
    }

    /// T52：选择 TXT/HTML 文件并尝试导入（编码失败时进入可取消的待处理状态）。
    fn action_import_text(&mut self, ctx: &Context, kind: ImportKind) {
        let (title, exts): (&str, &[&str]) = match kind {
            ImportKind::Txt => (crate::i18n::trc("TXT 缩进大纲"), &["txt"]),
            ImportKind::Html => (crate::i18n::trc("结构化 HTML"), &["html", "htm"]),
            _ => return,
        };
        let Some(path) = crate::platform::pick_file(title, exts) else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => self.start_text_import(path, bytes, kind, ctx),
            Err(e) => self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}")),
        }
    }

    /// T52：对已读取的字节执行严格编码识别；失败时只挂起待处理对话框，
    /// 不调用 `apply_imported_map`，因此当前导图与撤销栈保持不变。
    pub(crate) fn start_text_import(
        &mut self,
        path: PathBuf,
        bytes: Vec<u8>,
        kind: ImportKind,
        ctx: &Context,
    ) {
        let text_kind = match kind {
            ImportKind::Html => TextImportKind::Html,
            _ => TextImportKind::Txt,
        };
        match import::decode_text_import(&bytes) {
            Ok(text) => self.finish_text_import(&path, &text, text_kind, ctx),
            Err(e) => {
                let reason = e.to_string();
                self.set_pending_text_decode(
                    ctx,
                    Some(PendingTextDecode {
                        path,
                        bytes,
                        kind: text_kind,
                        reason: reason.clone(),
                    }),
                );
                self.set_status(
                    ctx,
                    crate::ui_fmt!(
                        "无法识别文本编码：{reason}（当前导图未改动，请选择取消或强制导入）"
                    ),
                );
            }
        }
    }

    /// 解析并应用文本/HTML 导入；成功前不触碰当前导图，成功后替换并记录备份。
    fn finish_text_import(&mut self, path: &Path, text: &str, kind: TextImportKind, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入文本/HTML")) {
            return;
        }
        self.set_pending_text_decode(ctx, None);
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(crate::i18n::trc("导入的大纲"));
        let label = match kind {
            TextImportKind::Txt => "TXT",
            TextImportKind::Html => "HTML",
        };
        let parsed = match kind {
            TextImportKind::Txt => import::from_txt(text, stem),
            TextImportKind::Html => import::from_html(text, stem),
        };
        match parsed {
            Ok(map) => {
                let backup = self.backup_current(ctx);
                self.apply_imported_map(map);
                let mut msg = crate::ui_fmt!("已导入 {label}：{}（请另存为 .mm）", path.display());
                if let Some(p) = backup {
                    msg.push_str(&crate::ui_fmt!("；旧内容备份到 {}", p.display()));
                }
                self.set_status(ctx, msg);
            }
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("导入 {label} 失败：{e}（当前导图未改动）"),
                );
            }
        }
    }

    /// T52：取消编码失败后的待处理导入；当前导图不变。
    pub(crate) fn cancel_pending_text_decode(&mut self, ctx: &Context) {
        if import_ctx_take::<PendingTextDecode>(ctx, TEXT_DECODE_DIALOG_KEY).is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消导入（当前导图未改动）"));
        }
    }

    /// T52：用户确认按指定编码有损强制导入。解析失败时仍不改动当前导图。
    pub(crate) fn force_pending_text_decode(
        &mut self,
        encoding: import::TextEncoding,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("强制导入文本/HTML")) {
            return;
        }
        let Some(pending) = import_ctx_take::<PendingTextDecode>(ctx, TEXT_DECODE_DIALOG_KEY)
        else {
            return;
        };
        let text = import::decode_text_lossy(&pending.bytes, encoding);
        self.finish_text_import(&pending.path, &text, pending.kind, ctx);
    }

    /// T52：目录树导入入口（先选目录，再显示只读预览）。
    pub(crate) fn action_import_directory(&mut self, ctx: &Context) {
        let Some(path) = pick_directory_dialog() else {
            return;
        };
        self.open_dir_import(path, ctx);
    }

    /// T52：扫描目录并打开预览对话框（不修改当前导图）。
    pub(crate) fn open_dir_import(&mut self, path: PathBuf, ctx: &Context) {
        let options = import::DirImportOptions::default();
        match import::preview_directory(&path, &options) {
            Ok(plan) => {
                let msg = crate::ui_fmt!(
                    "目录树预览：{}（{} 个节点；确认导入前不会修改当前导图）",
                    path.display(),
                    plan.total_nodes()
                );
                self.set_dir_import_dialog(
                    ctx,
                    Some(DirImportDialog {
                        path,
                        options,
                        plan,
                        error: None,
                    }),
                );
                self.set_status(ctx, msg);
            }
            Err(e) => self.set_status(ctx, crate::ui_fmt!("扫描目录失败：{e}")),
        }
    }

    /// T52：按对话框中的当前选项重新扫描并刷新预览。
    pub(crate) fn refresh_dir_import(&mut self, ctx: &Context) {
        let Some(dialog) = self.dir_import_dialog(ctx) else {
            return;
        };
        match import::preview_directory(&dialog.path, &dialog.options) {
            Ok(plan) => {
                let count = plan.total_nodes();
                self.set_dir_import_dialog(
                    ctx,
                    Some(DirImportDialog {
                        plan,
                        error: None,
                        ..dialog
                    }),
                );
                self.set_status(ctx, crate::ui_fmt!("已刷新目录预览：{count} 个节点"));
            }
            Err(e) => {
                self.set_dir_import_dialog(
                    ctx,
                    Some(DirImportDialog {
                        error: Some(crate::ui_fmt!("扫描目录失败：{e}")),
                        ..dialog
                    }),
                );
            }
        }
    }

    /// T52：确认目录树预览后导入；替换前备份旧内容，失败时当前导图不变。
    pub(crate) fn confirm_dir_import(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入目录树")) {
            return;
        }
        let Some(dialog) = import_ctx_take::<DirImportDialog>(ctx, DIR_IMPORT_DIALOG_KEY) else {
            return;
        };
        let fallback = dialog
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(crate::i18n::trc("目录树"));
        let node_count = dialog.plan.total_nodes();
        match dialog.plan.to_mind_map(fallback) {
            Ok(map) => {
                let backup = self.backup_current(ctx);
                self.apply_imported_map(map);
                let mut msg = crate::ui_fmt!(
                    "已导入目录树：{}（{} 个节点，请另存为 .mm）",
                    dialog.path.display(),
                    node_count
                );
                if let Some(p) = backup {
                    msg.push_str(&crate::ui_fmt!("；旧内容备份到 {}", p.display()));
                }
                self.set_status(ctx, msg);
            }
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("导入目录树失败：{e}（当前导图未改动）"));
            }
        }
    }

    /// T52：取消目录树导入；当前导图不变。
    pub(crate) fn cancel_dir_import(&mut self, ctx: &Context) {
        if import_ctx_take::<DirImportDialog>(ctx, DIR_IMPORT_DIALOG_KEY).is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消目录树导入（当前导图未改动）"));
        }
    }

    // -----------------------------------------------------------------------
    // T54 XMind 导入（多画布选择 + 预览报告 + 确认/取消）
    // -----------------------------------------------------------------------

    /// 当前 XMind 选择/预览对话框（UI 用）。
    pub(crate) fn xmind_dialog(&self, ctx: &Context) -> Option<XmindDialog> {
        import_ctx_get(ctx, XMIND_DIALOG_KEY)
    }

    /// 写入/清空 XMind 导入对话框（UI 用）。
    pub(crate) fn set_xmind_dialog(&self, ctx: &Context, dialog: Option<XmindDialog>) {
        import_ctx_set(ctx, XMIND_DIALOG_KEY, dialog);
    }

    /// T54：选择 XMind 文件并列出画布（只读；不修改当前导图）。
    fn action_import_xmind(&mut self, ctx: &Context) {
        let Some(path) = crate::platform::pick_file(crate::i18n::trc("XMind 文件"), &["xmind"])
        else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => self.start_xmind_import(path, bytes, ctx),
            Err(e) => self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}")),
        }
    }

    /// T54：解析 XMind 画布列表并打开选择对话框；失败只报状态，不修改当前图。
    pub(crate) fn start_xmind_import(&mut self, path: PathBuf, bytes: Vec<u8>, ctx: &Context) {
        match import::xmind_list_sheets(&bytes) {
            Ok(sheets) => {
                let count = sheets.len();
                self.set_xmind_dialog(
                    ctx,
                    Some(XmindDialog {
                        path: path.clone(),
                        bytes,
                        sheets,
                        selected: 0,
                        preview: None,
                        error: None,
                    }),
                );
                self.set_status(
                    ctx,
                    crate::ui_fmt!(
                        "XMind 画布：{}（共 {count} 个画布；选择并预览，确认前不会修改当前导图）",
                        path.display()
                    ),
                );
            }
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("读取 XMind 失败：{e}（当前导图未改动）"),
                );
            }
        }
    }

    /// T54：按对话框中选中的画布生成导图预览与未支持内容报告（尚未替换当前图）。
    pub(crate) fn preview_xmind_sheet(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.xmind_dialog(ctx) else {
            return;
        };
        let stem = dialog
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("XMind")
            .to_string();
        match import::from_xmind_sheet(&dialog.bytes, dialog.selected, &stem) {
            Ok(preview) => {
                dialog.preview = Some(preview);
                dialog.error = None;
            }
            Err(e) => {
                dialog.preview = None;
                dialog.error = Some(crate::ui_fmt!("导入 XMind 画布失败：{e}"));
            }
        }
        self.set_xmind_dialog(ctx, Some(dialog));
    }

    /// T54：用户确认预览后替换当前导图；替换前备份旧内容，成功后清空对话框。
    pub(crate) fn confirm_xmind_import(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入 XMind")) {
            return;
        }
        let Some(mut dialog) = import_ctx_take::<XmindDialog>(ctx, XMIND_DIALOG_KEY) else {
            return;
        };
        let Some(preview) = dialog.preview.take() else {
            // 没有预览时不应确认；保持当前导图不变。
            self.set_status(
                ctx,
                crate::i18n::trc("XMind 导入尚未生成预览（当前导图未改动）"),
            );
            return;
        };
        let backup = self.backup_current(ctx);
        let report = preview.report;
        self.apply_imported_map(preview.map);
        let mut msg = crate::ui_fmt!(
            "已导入 XMind：{}（{} 个节点，请另存为 .mm）",
            dialog.path.display(),
            report.node_count
        );
        if let Some(p) = backup {
            msg.push_str(&crate::ui_fmt!("；旧内容备份到 {}", p.display()));
        }
        if !report.unsupported.is_empty() {
            msg.push_str(&crate::ui_fmt!(
                "；未映射内容 {} 项（详见导入预览报告）",
                report.unsupported.len()
            ));
        }
        self.set_status(ctx, msg);
    }

    /// T54：取消 XMind 导入；当前导图与撤销栈不变。
    pub(crate) fn cancel_xmind_import(&mut self, ctx: &Context) {
        if import_ctx_take::<XmindDialog>(ctx, XMIND_DIALOG_KEY).is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消 XMind 导入（当前导图未改动）"));
        }
    }

    fn apply_imported_map(&mut self, map: MindMap) {
        self.reset_transient_state();
        self.map = map;
        self.map_rev += 1;
        self.time_baseline = self.map.clone();
        self.undo.clear();
        self.redo.clear();
        self.select_only(self.map.root.id);
        self.file_path = None;
        self.dirty = true;
        self.fit_pending = true;
    }

    /// 保存到当前路径（无路径则弹出另存为），返回是否成功。
    pub(crate) fn save_document(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable_for_save(ctx, crate::i18n::trc("保存文档")) {
            return false;
        }
        if self.pending_save.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存风险提示"));
            return false;
        }
        if self.pending_conflict.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存冲突提示"));
            return false;
        }
        match self.file_path.clone() {
            Some(path) => {
                if self.check_external_conflict(&path, ctx) {
                    return false;
                }
                if self.risky_save_guard(&path, false, ctx) {
                    return false;
                }
                self.write_file(&path, ctx)
            }
            None => self.save_as(ctx),
        }
    }

    pub(crate) fn save_as(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable_for_save(ctx, crate::i18n::trc("另存为")) {
            return false;
        }
        if self.pending_save.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存风险提示"));
            return false;
        }
        if self.pending_conflict.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存冲突提示"));
            return false;
        }
        let default_name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| crate::i18n::trc("未命名.mm").to_string());
        let Some(path) = crate::platform::save_file(
            crate::i18n::trc("FreeMind 思维导图"),
            &["mm"],
            &default_name,
            self.file_path.as_ref().and_then(|p| p.parent()),
        ) else {
            return false;
        };
        let path = if path.extension().is_none() {
            path.with_extension("mm")
        } else {
            path
        };
        self.save_as_path(&path, ctx)
    }

    /// 将当前文档另存到指定路径（另存为与冲突处理复用；T12）。
    fn save_as_path(&mut self, path: &Path, ctx: &Context) -> bool {
        if self.check_external_conflict(path, ctx) {
            return false;
        }
        if self.risky_save_guard(path, true, ctx) {
            return false;
        }
        if self.write_file(path, ctx) {
            self.prefs.record_recent(path);
            true
        } else {
            false
        }
    }

    /// 保存前拦截：把未保留内容 / 无法解析的箭头列为风险并等待确认。
    ///
    /// 返回 true 表示已转为待确认状态、未写入文件；无风险时返回 false。
    fn risky_save_guard(&mut self, path: &Path, from_save_as: bool, ctx: &Context) -> bool {
        let risks = self.map.save_risks();
        if risks.is_empty() {
            return false;
        }
        self.pending_save = Some(PendingSave {
            path: path.to_path_buf(),
            risks,
            from_save_as,
        });
        self.set_status(
            ctx,
            crate::i18n::trc("检测到可能丢失的内容，请先确认保存方式"),
        );
        true
    }

    /// 用户在风险提示中明确选择“仍然保存”：写回目标路径，并清理解析阶段的保留风险。
    pub(crate) fn confirm_pending_save(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable_for_save(ctx, crate::i18n::trc("确认保存")) {
            return false;
        }
        let Some(pending) = self.pending_save.take() else {
            return false;
        };
        // 等待风险确认期间外部文件也可能变化；若冲突则恢复待保存提示，不写入。
        if self.check_external_conflict(&pending.path, ctx) {
            self.pending_save = Some(pending);
            return false;
        }
        if self.write_file(&pending.path, ctx) {
            self.prefs.record_recent(&pending.path);
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "已按确认写入 {}（未保留内容已丢弃）",
                    pending.path.display()
                ),
            );
            true
        } else {
            false
        }
    }

    /// 用户选择“另存为副本…”：写入新路径并把当前文档切换到副本，原文件保持不变。
    pub(crate) fn confirm_pending_save_as(&mut self, path: &Path, ctx: &Context) -> bool {
        let Some(pending) = self.pending_save.take() else {
            return false;
        };
        if pending.path.as_path() == path {
            self.pending_save = Some(pending);
            self.set_status(
                ctx,
                crate::i18n::trc("请选择与原文件不同的路径，或使用“仍然保存”"),
            );
            return false;
        }
        if self.write_file(path, ctx) {
            self.prefs.record_recent(path);
            self.set_status(
                ctx,
                crate::ui_fmt!("已另存副本 {}；原文件保持不变", path.display()),
            );
            true
        } else {
            false
        }
    }

    /// 取消待确认保存：不写文件，原文件与未保存状态保持不变。
    pub(crate) fn cancel_pending_save(&mut self, ctx: &Context) {
        if self.pending_save.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消保存，原文件未改动"));
        }
    }

    /// 新建/打开前若目标即当前文件，则沿用当前文档（T12：同路径复用文档）。
    fn same_path_as_current(&self, path: &Path) -> bool {
        self.file_path
            .as_deref()
            .map(|current| paths_same(current, path))
            .unwrap_or(false)
    }

    /// 获取当前文件的跨实例编辑锁；被其它实例占用时设置 `other_instance`（T12）。
    fn acquire_doc_lock(&mut self, path: &Path) {
        acquire_lock_at(
            &mut self.doc_lock,
            &mut self.other_instance,
            self.backup_root.as_deref(),
            path,
        );
    }

    /// 记录刚打开/保存成功文件的内容指纹，并刷新编辑锁（T12）。
    fn remember_disk_state(&mut self, path: &Path, bytes: &[u8]) {
        self.remember_disk_state_hash(path, content_hash(bytes));
    }

    /// 只凭已算好的内容指纹记录磁盘状态（异步任务在后台线程已算好指纹；T70）。
    fn remember_disk_state_hash(&mut self, path: &Path, hash: u64) {
        self.disk_state = Some(DiskState {
            path: path.to_path_buf(),
            hash,
        });
        self.acquire_doc_lock(path);
    }

    /// 保存前检查外部改写/删除与第二实例编辑；冲突时进入待确认状态并返回 true（T12）。
    fn check_external_conflict(&mut self, path: &Path, ctx: &Context) -> bool {
        if self.pending_conflict.is_some() {
            return true;
        }
        if !self.same_path_as_current(path) {
            return false;
        }
        let mut conflict = PendingConflict {
            path: path.to_path_buf(),
            ..PendingConflict::default()
        };
        if self.other_instance {
            // 另一实例可能已关闭：重新尝试获取锁
            self.acquire_doc_lock(path);
            if self.other_instance {
                conflict.other_instance = true;
            }
        }
        if let Some(state) = self
            .disk_state
            .as_ref()
            .filter(|s| paths_same(&s.path, path))
        {
            match std::fs::read(path) {
                Ok(bytes) => {
                    if content_hash(&bytes) != state.hash {
                        conflict.changed = true;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => conflict.deleted = true,
                Err(_) => conflict.changed = true,
            }
        }
        if conflict.changed || conflict.deleted || conflict.other_instance {
            self.set_status(
                ctx,
                crate::i18n::trc("检测到文件外部变化或其它实例编辑，保存已暂停；原文件未覆盖"),
            );
            self.pending_conflict = Some(conflict);
            true
        } else {
            false
        }
    }

    /// 冲突窗口“取消”：不写文件，保留当前未保存状态（T12）。
    pub(crate) fn cancel_conflict(&mut self, ctx: &Context) {
        if self.pending_conflict.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消保存，外部文件未被覆盖"));
        }
    }

    /// 冲突窗口“重新加载”：先备份当前未保存修改，再从磁盘重载（T12）。
    pub(crate) fn reload_conflicted_file(&mut self, ctx: &Context) -> bool {
        let Some(conflict) = self.pending_conflict.clone() else {
            return false;
        };
        if conflict.deleted {
            self.set_status(
                ctx,
                crate::i18n::trc("文件已被外部删除或移走，无法重新加载；请另存为"),
            );
            return false;
        }
        let backup = if self.dirty {
            match self.backup_current(ctx) {
                Some(p) => Some(p),
                None => {
                    self.set_status(
                        ctx,
                        crate::i18n::trc("当前未保存修改无法备份，已取消重新加载"),
                    );
                    return false;
                }
            }
        } else {
            None
        };
        // load_file 成功后会重置冲突确认状态；失败时保留冲突窗口与当前文档。
        if !self.load_file(&conflict.path, ctx) {
            return false;
        }
        let mut msg = crate::ui_fmt!("已重新加载外部修改后的 {}", conflict.path.display());
        if let Some(p) = backup {
            msg.push_str(&crate::ui_fmt!(
                "；重载前的未保存修改已备份到 {}",
                p.display()
            ));
        }
        self.set_status(ctx, msg);
        true
    }

    /// 冲突窗口“另存为…”：清除冲突状态并复用现有另存为流程（T12）。
    pub(crate) fn conflict_save_as(&mut self, ctx: &Context) -> bool {
        if self.pending_conflict.is_none() {
            return false;
        }
        self.pending_conflict = None;
        self.save_as(ctx)
    }

    fn write_file(&mut self, path: &Path, ctx: &Context) -> bool {
        // T70：同步写文件（保存副本/风险确认/关闭确认/右键另存等）前，取消当前标签页
        // 正在进行的异步保存，避免旧异步结果稍后覆盖这里的磁盘基线。
        let active_uid = self.current_tab_uid();
        self.async_tasks
            .cancel_kind_for_tab(active_uid, |kind| kind.is_save());
        // T29/T31：保存前先把未命名文档的暂存图片写入 images/，另存为/首次保存时迁移已有资源
        // 并改写为相对路径；目标已有同名不同内容文件时自动改名，不覆盖、不删除原资源。
        let new_base = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let old_base = self.map_base_dir();
        // 写入失败时回滚地图/编辑器引用，避免出现“资源已迁移但文件未写入”的不一致。
        let map_before = self.map.clone();
        let editor_before = self.rich_editor.as_ref().map(|e| e.html.clone());
        let viewer_before = self.image_viewer.as_ref().map(|v| v.src.clone());
        let (resource_report, mapping) = match crate::media::prepare_save_resources(
            &mut self.map,
            old_base.as_deref(),
            &new_base,
            true,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("准备图片资源失败，未写入：{e}"));
                return false;
            }
        };
        if !mapping.is_empty() {
            if let Some(editor) = self.rich_editor.as_mut() {
                let (new_html, _) = crate::media::rewrite_html_image_srcs(&editor.html, &mapping);
                editor.html = new_html;
            }
            if let Some(viewer) = self.image_viewer.as_mut() {
                if let Some(new_src) = mapping.get(&viewer.src) {
                    viewer.src = new_src.clone();
                }
            }
        }
        // T22：搜索临时展开的折叠状态不写入文档；序列化前临时还原为搜索前状态，
        // 写完后再恢复搜索展开显示（不改变用户文档内容）。
        let search_folds = self.search.fold_backup.clone();
        for (id, was_folded) in &search_folds {
            if let Some(node) = self.map.find_mut(*id) {
                node.folded = *was_folded;
            }
        }
        let serialized = mm::to_xml(&self.map);
        for (id, _) in &search_folds {
            if let Some(node) = self.map.find_mut(*id) {
                node.folded = false;
            }
        }
        match serialized {
            Ok(xml) => match write_file_atomic(path, xml.as_bytes()) {
                Ok(_) => {
                    self.file_path = Some(path.to_path_buf());
                    self.dirty = false;
                    // 解析阶段未保留内容已随本次写入丢弃；无法解析的箭头仍由 save_risks() 动态提示
                    self.map.clear_save_risks();
                    // T37：保存成功后才丢弃已物化的暂存图标；写入失败时内存暂存保留可重试。
                    crate::icons::discard_pending_icons_in_map(&map_before);
                    // T41：保存时写入/迁移图片资源并改写相对路径不代表用户编辑节点内容，
                    // 同步时间基线，避免下次编辑误把改写过 src 的节点标成已修改。
                    self.time_baseline = self.map.clone();
                    // T28/T29/T31：保存时图片资源可能被迁移或把暂存 token 改写为相对路径，
                    // 常驻备注面板的未保存草稿同步改写图片 src，避免之后保存备注把旧路径写回去。
                    if !mapping.is_empty() {
                        for draft in self.note_panel.drafts.values_mut() {
                            let (new_html, _) =
                                crate::media::rewrite_html_image_srcs(&draft.html, &mapping);
                            draft.html = new_html;
                        }
                        // T29/T31 + T69：保存迁移可能把暂存/外部图片改写为相对路径（富文本与
                        // base_dir 变化）。即使不推进 map_rev，也要让增量布局、缩略图与大纲缓存
                        // 失效并重新测量富文本图片尺寸，避免继续显示旧布局/旧缓存。
                        self.layout_rev = self.layout_rev.wrapping_sub(1);
                        self.minimap_cache = None;
                        self.outline_cache = None;
                    }
                    // 记录本次写入内容作为后续外部修改检测基线，并刷新跨实例锁（T12）
                    self.remember_disk_state(path, xml.as_bytes());
                    // 保存成功后记录一版历史快照（内容未变时自动跳过；T14）
                    self.capture_history_version();
                    let mut msg = crate::ui_fmt!("已保存 {}", path.display());
                    if resource_report.copied > 0 || resource_report.reused > 0 {
                        msg.push_str(&crate::ui_fmt!(
                            "（图片资源：复制/写入 {} 个，复用 {} 个）",
                            resource_report.copied,
                            resource_report.reused
                        ));
                    }
                    if !resource_report.missing.is_empty() {
                        msg.push_str(&crate::ui_fmt!(
                            "；{} 个图片引用缺失未复制",
                            resource_report.missing.len()
                        ));
                    }
                    if resource_report.icons_copied > 0 || resource_report.icons_reused > 0 {
                        msg.push_str(&crate::ui_fmt!(
                            "（自定义图标：复制/写入 {} 个，复用 {} 个）",
                            resource_report.icons_copied,
                            resource_report.icons_reused
                        ));
                    }
                    if !resource_report.icons_missing.is_empty() {
                        msg.push_str(&crate::ui_fmt!(
                            "；{} 个自定义图标缺失未复制（名称与顺序保留）",
                            resource_report.icons_missing.len()
                        ));
                    }
                    self.set_status(ctx, msg);
                    true
                }
                Err(e) => {
                    self.restore_resources_after_failed_write(
                        map_before,
                        &mapping,
                        &new_base,
                        editor_before,
                        viewer_before,
                    );
                    self.set_status(ctx, crate::ui_fmt!("写入失败：{e}（原文件未改动，可重试）"));
                    false
                }
            },
            Err(e) => {
                self.restore_resources_after_failed_write(
                    map_before,
                    &mapping,
                    &new_base,
                    editor_before,
                    viewer_before,
                );
                self.set_status(ctx, crate::ui_fmt!("序列化失败：{e}"));
                false
            }
        }
    }

    /// 保存写入失败后回滚资源迁移：恢复地图/编辑器引用，并把已消费的暂存图片按原 token 放回内存。
    fn restore_resources_after_failed_write(
        &mut self,
        map_before: MindMap,
        mapping: &HashMap<String, String>,
        new_base: &Path,
        editor_before: Option<String>,
        viewer_before: Option<String>,
    ) {
        if !mapping.is_empty() {
            for (old, new) in mapping {
                if crate::media::is_pending_image(old) {
                    let path = new_base.join(new);
                    if let Ok(bytes) = std::fs::read(&path) {
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image.png");
                        crate::media::restore_pending_image(old, name, bytes);
                    }
                }
            }
        }
        self.map = map_before;
        if let (Some(editor), Some(html)) = (self.rich_editor.as_mut(), editor_before) {
            editor.html = html;
        }
        if let (Some(viewer), Some(src)) = (self.image_viewer.as_mut(), viewer_before) {
            viewer.src = src;
        }
    }

    /// 打开导出设置窗口（T55/T56）：先选范围/折叠/备注/位图参数，确认后再选择保存位置。
    pub(crate) fn open_export_dialog(&mut self, kind: ExportKind) {
        self.export_dialog = Some(ExportDialogState::new(kind));
    }

    /// 关闭导出设置窗口（取消或点右上角关闭）。
    pub(crate) fn close_export_dialog(&mut self) {
        self.export_dialog = None;
    }

    /// 打开打印预览窗口（T59/T60）：初始化打印设置、枚举系统打印设备并准备预览。
    ///
    /// 只读取当前文档与样式；打开预览不修改地图、选区、撤销栈或脏标记，只读模式也可使用。
    pub(crate) fn open_print_preview(&mut self) {
        let report = crate::print::system_printers_report();
        let mut state = PrintDialogState {
            options: PrintOptions::default(),
            range: String::new(),
            to_printer: false,
            printers: Vec::new(),
            printer: None,
            printer_issue: None,
            preview: None,
            error: None,
        };
        state.apply_printer_report(report);
        self.print_dialog = Some(state);
    }

    /// 关闭打印预览窗口。
    pub(crate) fn close_print_dialog(&mut self) {
        self.print_dialog = None;
    }

    /// 重新枚举系统打印设备（保留仍然存在的当前选择）。
    pub(crate) fn refresh_print_printers(&mut self) {
        let report = crate::print::system_printers_report();
        if let Some(dialog) = self.print_dialog.as_mut() {
            dialog.apply_printer_report(report);
        }
    }

    /// 打印预览签名：文档修订号、布局修订号、打印设置与导图主题任一变化都会触发重建。
    fn print_preview_signature(&self, options: &PrintOptions) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.map_rev.hash(&mut hasher);
        self.layout_rev.hash(&mut hasher);
        format!(
            "{options:?}|{:?}|{:?}",
            self.style.map_theme, self.style.custom_map_theme
        )
        .hash(&mut hasher);
        hasher.finish()
    }

    /// 确保打印预览缓存与当前文档/设置一致（每帧绘制窗口前调用）。
    ///
    /// 缓存按签名失效；预览重新生成时使用与 PDF 输出相同的分页计划与几何，因此页面缩略图
    /// 真实显示每页内容，且页数与输出一致。渲染在离屏 egui 上下文中进行，不依赖窗口大小。
    pub(crate) fn ensure_print_preview(&mut self, ctx: &Context) {
        let Some(dialog) = self.print_dialog.as_ref() else {
            return;
        };
        let signature = self.print_preview_signature(&dialog.options);
        if dialog.preview.as_ref().map(|p| p.signature) == Some(signature) {
            return;
        }
        let options = dialog.options.clone();
        let base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let rendered = crate::export::render_print_preview(
            &self.map,
            &self.style,
            base_dir.as_deref(),
            &options,
            crate::print::PREVIEW_WIDTH_PX,
        );
        let (plan, textures, error) = match rendered {
            Ok((plan, bitmaps)) => {
                let mut textures = Vec::with_capacity(bitmaps.len());
                for (index, bitmap) in bitmaps.iter().enumerate() {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [bitmap.width as usize, bitmap.height as usize],
                        &bitmap.rgba,
                    );
                    textures.push(ctx.load_texture(
                        format!("print-preview-{signature}-{index}"),
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                (Some(plan), textures, None)
            }
            Err(e) => (None, Vec::new(), Some(format!("生成打印预览失败：{e}"))),
        };
        // 生成期间设置可能被改动：仅当签名仍一致时写入缓存，否则下一帧会按新设置重建。
        let still_current = self
            .print_dialog
            .as_ref()
            .map(|dialog| self.print_preview_signature(&dialog.options))
            == Some(signature);
        if still_current {
            if let Some(dialog) = self.print_dialog.as_mut() {
                dialog.preview = Some(PrintPreviewCache {
                    signature,
                    plan,
                    textures,
                    error,
                });
            }
        }
    }

    /// 校验当前打印对话框的页码范围，返回选中的 0 起始页下标（按页序升序去重）。
    ///
    /// 页数来自当前预览的分页计划；预览未生成/生成失败或范围非法时返回中文错误说明。
    pub(crate) fn print_dialog_pages(&self) -> Result<Vec<usize>, String> {
        let Some(dialog) = self.print_dialog.as_ref() else {
            return Err("打印窗口未打开".to_string());
        };
        let Some(preview) = dialog.preview.as_ref() else {
            return Err("打印预览尚未生成".to_string());
        };
        let Some(plan) = preview.plan.as_ref() else {
            return Err(preview
                .error
                .clone()
                .unwrap_or_else(|| "打印预览生成失败".to_string()));
        };
        crate::print::parse_page_range(&dialog.range, plan.page_count())
    }

    /// 当前标签页是否有正在进行的打印任务（T60：对话框显示“正在打印”与取消按钮）。
    pub(crate) fn print_job_running(&self) -> bool {
        let uid = self.current_tab_uid();
        self.async_tasks
            .has_pending(|kind, job_uid| kind.is_print() && job_uid == uid)
    }

    /// 取消当前标签页上正在进行的打印任务（T60）。
    ///
    /// 任务从待处理列表移除并置取消标记，工作线程在生成前/写盘或提交前检查标记，
    /// 已取消的任务不产生输出文件、不提交打印机、也不再回传状态栏提示。
    pub(crate) fn cancel_print_job(&mut self, ctx: &Context) {
        let uid = self.current_tab_uid();
        let cancelled = self
            .async_tasks
            .cancel_where(|kind, job_uid| kind.is_print() && job_uid == uid);
        if cancelled > 0 {
            self.set_status(ctx, crate::i18n::trc("已取消打印"));
        } else {
            self.set_status(ctx, crate::i18n::trc("没有正在进行的打印任务"));
        }
    }

    /// 打印输出文件的默认名称：已保存文档沿用文件名，未命名文档使用“思维导图.pdf”。
    fn print_default_file_name(&self) -> String {
        let stem = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| crate::i18n::trc("思维导图").to_string());
        format!("{stem}.pdf")
    }

    /// 确认打印（T60）：校验页码与设备后启动后台打印任务。
    ///
    /// - 虚拟打印：弹出保存对话框选择多页 PDF 输出路径（取消保存则保持窗口不启动任务）；
    /// - 系统打印：要求已枚举到设备且选中了有效设备，否则在窗口内给出明确错误；
    /// - 启动成功后窗口保持打开，可看到“正在打印…”并取消尚未提交的任务。
    pub(crate) fn confirm_print_dialog(&mut self, ctx: &Context) -> bool {
        if self.print_dialog.is_none() {
            return false;
        }
        if let Err(message) = self.print_dialog_pages() {
            if let Some(dialog) = self.print_dialog.as_mut() {
                dialog.error = Some(message);
            }
            return false;
        }
        let Some(dialog) = self.print_dialog.as_ref() else {
            return false;
        };
        let options = dialog.options.clone();
        let range = dialog.range.clone();
        let to_printer = dialog.to_printer;
        let printer = dialog.printer.clone();
        let printers = dialog.printers.clone();
        let printer_issue = dialog.printer_issue.clone();
        if to_printer {
            if printers.is_empty() {
                if let Some(dialog) = self.print_dialog.as_mut() {
                    // 优先显示平台诊断（如 Unix 未安装 CUPS 命令）；没有诊断时回退通用提示。
                    dialog.error = Some(
                        printer_issue.unwrap_or_else(|| crate::print::NO_PRINTER_MSG.to_string()),
                    );
                }
                return false;
            }
            let Some(device) = printer else {
                if let Some(dialog) = self.print_dialog.as_mut() {
                    dialog.error = Some("请选择要使用的打印机".to_string());
                }
                return false;
            };
            if !printers.iter().any(|x| x == &device) {
                if let Some(dialog) = self.print_dialog.as_mut() {
                    dialog.error = Some(format!("未找到打印设备：{device}"));
                }
                return false;
            }
            if let Some(dialog) = self.print_dialog.as_mut() {
                dialog.error = None;
            }
            self.start_print_job(PrintJobKind::Printer { device }, options, range, ctx);
            return true;
        }
        // 虚拟打印：先让用户选择输出文件；取消保存对话框不启动任务。
        let default_name = self.print_default_file_name();
        let Some(path) =
            crate::platform::save_file(crate::i18n::trc("PDF 文档"), &["pdf"], &default_name, None)
        else {
            return false;
        };
        let path = if path.extension().is_none() {
            path.with_extension("pdf")
        } else {
            path
        };
        if let Some(dialog) = self.print_dialog.as_mut() {
            dialog.error = None;
        }
        self.start_print_job(PrintJobKind::File { path }, options, range, ctx);
        true
    }

    /// 启动后台打印任务（T59/T60 × T70）。
    ///
    /// 多页 PDF 生成与写盘/设备提交都在工作线程完成；只读取当前文档的副本，不修改地图、
    /// 撤销栈、选区与脏标记，也不阻塞界面。任务带协作式取消标记，完成提示只对仍存在的
    /// 活动标签页显示；关闭标签页会取消其打印任务且不写文件。
    pub(crate) fn start_print_job(
        &mut self,
        kind: PrintJobKind,
        options: PrintOptions,
        range: String,
        ctx: &Context,
    ) {
        let uid = self.current_tab_uid();
        let map_rev = self.map_rev;
        let map = self.map.clone();
        let style = self.style.clone();
        let base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let repaint_ctx = ctx.clone();
        let job_kind = kind.clone();
        self.async_tasks.spawn(
            JobKind::Print { kind },
            uid,
            map_rev,
            move || repaint_ctx.request_repaint(),
            move |cancel| {
                let is_cancelled = || cancel.load(Ordering::SeqCst);
                let backend = crate::print::SystemPrintBackend;
                let result = crate::print::run_print_job(
                    &map,
                    &style,
                    base_dir.as_deref(),
                    &options,
                    &range,
                    &job_kind,
                    &backend,
                    &is_cancelled,
                );
                JobOutput::Print(result)
            },
        );
        self.set_status(ctx, crate::i18n::trc("正在准备打印…"));
    }

    /// 按导出设置执行导出：选择保存路径后写出文件（T55/T56 × T70）。
    ///
    /// 只读取当前文档并导出派生副本，不修改地图、撤销栈、选中、脏标记与路径；
    /// SVG/位图按统一选项（范围/折叠/备注）在离屏上下文中测量布局，位图为离屏整图渲染，
    /// 与窗口大小和当前视图无关。
    ///
    /// T70：生成字节与写文件都在后台线程执行（大图位图渲染/离线 HTML 导出可能耗时数百毫秒），
    /// 界面与其它标签页保持可交互。导出任务不直接改文档；完成时仅当发起导出的标签页仍存在
    /// 且仍为活动标签页时才更新状态栏。用户关闭该标签页会取消任务，工作线程在写盘前检查取消标记，
    /// 已取消的导出不产生输出文件。
    pub(crate) fn confirm_export_dialog(&mut self, ctx: &Context) {
        let Some(state) = self.export_dialog.take() else {
            return;
        };
        if state.branch_only
            && self
                .selected
                .filter(|id| self.map.find(*id).is_some())
                .is_none()
        {
            self.set_status(ctx, crate::i18n::trc("请先选择要导出的分支节点"));
            return;
        }
        let (filter_name, ext, default_name) = export_kind_meta(state.kind);
        let Some(path) = crate::platform::save_file(filter_name, &[ext], default_name, None) else {
            return;
        };
        let path = if path.extension().is_none() {
            path.with_extension(ext)
        } else {
            path
        };
        // 富文本节点里的相对图片路径以当前 .mm 所在目录为基准
        let base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        self.start_export_job(state, path, base_dir, ctx);
    }

    /// 启动导出后台任务（导出设置窗口与自动测试共用）。
    ///
    /// 导出只读当前文档：把地图/样式/选区复制一份交给后台线程生成字节并写盘，
    /// 不修改地图、撤销栈、选中、脏标记与路径。任务完成时由 `finish_async_export`
    /// 校验标签页身份，标签页已关闭或不是活动标签页时不写状态栏。
    pub(crate) fn start_export_job(
        &mut self,
        state: ExportDialogState,
        path: PathBuf,
        base_dir: Option<PathBuf>,
        ctx: &Context,
    ) {
        // 导出只读当前文档：把地图/样式/选区复制一份交给后台线程，不持有应用状态。
        let uid = self.current_tab_uid();
        let map_rev = self.map_rev;
        let map = self.map.clone();
        let style = self.style.clone();
        let selected = self.selected;
        let repaint_ctx = ctx.clone();
        let worker_path = path.clone();
        self.async_tasks.spawn(
            JobKind::Export { path: path.clone() },
            uid,
            map_rev,
            move || repaint_ctx.request_repaint(),
            move |cancel| {
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Export(Err("导出已取消，未写出文件".to_string()));
                }
                let bytes =
                    match export_bytes_for(&map, &style, selected, &state, base_dir.as_deref()) {
                        Ok(bytes) => bytes,
                        Err(e) => return JobOutput::Export(Err(format!("导出失败：{e}"))),
                    };
                // 写盘前最后一次检查取消：标签页已关闭/任务已取消时不写输出文件。
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Export(Err("导出已取消，未写出文件".to_string()));
                }
                match write_file_atomic(&worker_path, &bytes) {
                    Ok(()) => JobOutput::Export(Ok(())),
                    Err(e) => JobOutput::Export(Err(format!("导出失败：{e}"))),
                }
            },
        );
        self.set_status(ctx, crate::ui_fmt!("正在导出 {} …", path.display()));
    }

    /// 按导出设置生成文件字节（不选择路径、不修改文档；分支选项按当前主选解析）。
    ///
    /// 供 [`Self::confirm_export_dialog`] 与自动测试复用，覆盖全部导出格式与范围/折叠/备注/位图选项。
    #[allow(dead_code)] // 保留给自动测试与程序化导出复用（界面已改走后台线程）
    pub(crate) fn export_dialog_bytes(
        &self,
        state: &ExportDialogState,
        base_dir: Option<&Path>,
    ) -> anyhow::Result<Vec<u8>> {
        export_bytes_for(&self.map, &self.style, self.selected, state, base_dir)
    }

    /// T55：把当前主选分支另存为独立 `.mm` 文件（T70：后台线程生成并写盘）。
    ///
    /// 不修改当前文档（地图、路径、脏标记、撤销栈、选中均保持不变），只读取并克隆分支；
    /// 分支保留全部后代（含折叠隐藏的节点）、备注与分支内部箭头链接，指向分支外的箭头链接会被清理。
    /// 与导出设置窗口相同：任务完成时只对仍存在的原标签页提示，标签页关闭即取消且不写文件。
    pub(crate) fn export_selected_branch_mm(&mut self, ctx: &Context) {
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择要另存的分支节点"));
            return;
        };
        let title = self
            .map
            .find(id)
            .map(|n| n.text.clone())
            .unwrap_or_default();
        let default_name = format!("{}.mm", safe_branch_file_stem(&title));
        let Some(path) = crate::platform::save_file(
            crate::i18n::trc("FreeMind 分支"),
            &["mm"],
            &default_name,
            None,
        ) else {
            return;
        };
        let path = if path.extension().is_none() {
            path.with_extension("mm")
        } else {
            path
        };
        self.start_branch_export_job(id, path, ctx);
    }

    /// 启动“分支另存”后台任务（分支另存入口与自动测试共用）：后台线程克隆分支并写盘。
    pub(crate) fn start_branch_export_job(&mut self, id: NodeId, path: PathBuf, ctx: &Context) {
        let uid = self.current_tab_uid();
        let map_rev = self.map_rev;
        let map = self.map.clone();
        let repaint_ctx = ctx.clone();
        let worker_path = path.clone();
        self.async_tasks.spawn(
            JobKind::ExportBranch { path: path.clone() },
            uid,
            map_rev,
            move || repaint_ctx.request_repaint(),
            move |cancel| {
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Export(Err("另存分支已取消，未写出文件".to_string()));
                }
                let xml = match export::branch_to_mm(&map, id) {
                    Ok(xml) => xml,
                    Err(e) => return JobOutput::Export(Err(format!("另存分支失败：{e}"))),
                };
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Export(Err("另存分支已取消，未写出文件".to_string()));
                }
                match write_file_atomic(&worker_path, xml.as_bytes()) {
                    Ok(()) => JobOutput::Export(Ok(())),
                    Err(e) => JobOutput::Export(Err(format!("另存分支失败：{e}"))),
                }
            },
        );
        self.set_status(ctx, crate::ui_fmt!("正在另存分支：{} …", path.display()));
    }

    /// T55：把主选分支的 `.mm` 文本写入指定路径（不修改当前文档状态）。供“分支另存”与测试复用。
    #[allow(dead_code)] // 保留给自动测试与程序化分支导出复用（界面已改走后台线程）
    pub(crate) fn export_branch_mm_to_path(&self, id: NodeId, path: &Path) -> anyhow::Result<()> {
        let xml = export::branch_to_mm(&self.map, id)?;
        write_file_atomic(path, xml.as_bytes()).map_err(|e| anyhow::anyhow!("{e}"))
    }

    /// T55：把另一个 `.mm` 文件作为子树插入当前导图（仅修改当前目标图，可一步撤销）。
    pub(crate) fn insert_map_dialog(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("插入导图")) {
            return;
        }
        let Some(path) = crate::platform::pick_file(crate::i18n::trc("插入导图（.mm）"), &["mm"])
        else {
            return;
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取 {} 失败：{e}", path.display()));
                return;
            }
        };
        let external = match mm::parse(&bytes) {
            Ok(m) => m,
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("插入导图失败：不是有效的 .mm 文件：{e}"),
                );
                return;
            }
        };
        let count = external.total_nodes();
        if self.insert_external_map(external).is_some() {
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "已插入导图：{}（{count} 个节点，可一步撤销）",
                    path.display()
                ),
            );
        } else {
            self.set_status(ctx, crate::i18n::trc("插入导图失败，未修改文档"));
        }
    }

    /// T55：把外部导图（解析结果）的根子树插入当前选中节点下（无选区时为根节点下）。
    ///
    /// 只改当前目标图：经 `insert_subtree` 重新分配运行期 ID 并清理文件内 ID 与箭头链接，
    /// 内容保留（备注、富文本、属性等）；插入节点作为新的主选并展开可见。
    /// 成功后可用一次撤销还原；失败时不改地图、不留下撤销记录。
    pub(crate) fn insert_external_map(&mut self, external: MindMap) -> Option<NodeId> {
        if self.prefs.read_only {
            return None;
        }
        let parent = self
            .selected
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(self.map.root.id);
        self.map.find(parent)?;
        let mut root = external.root;
        // 被插入的根作为普通子节点：方位不继承、自身折叠展开，避免插入后看不到内容
        root.position = None;
        root.folded = false;
        self.push_undo();
        match self.map.insert_subtree(parent, root, None) {
            Some(new_id) => {
                self.touch();
                self.select_only(new_id);
                self.ensure_visible_pending = Some(new_id);
                Some(new_id)
            }
            None => {
                if let Some(prev) = self.undo.pop() {
                    self.map = prev;
                }
                None
            }
        }
    }

    // -----------------------------------------------------------------------
    // 编辑操作、剪贴板、兄弟排序与样式修改
    // -----------------------------------------------------------------------

    pub(crate) fn start_edit(&mut self, id: NodeId, is_new: bool, prev_dirty: bool) {
        if self.prefs.read_only {
            return;
        }
        let text = self
            .map
            .find(id)
            .map(|n| n.text.clone())
            .unwrap_or_default();
        self.editing = Some(Editing {
            id,
            buf: text,
            is_new,
            prev_dirty,
            just_opened: true,
        });
        self.set_primary_selection(id);
        self.ensure_visible_pending = Some(id);
    }

    fn rollback_new_edit(&mut self, ed: Editing) {
        let parent = self.map.parent_of(ed.id);
        if let Some(prev) = self.undo.pop() {
            self.map = prev;
            self.dirty = ed.prev_dirty;
            self.map_rev += 1;
        } else {
            self.map.remove_node(ed.id);
            self.map_rev += 1;
        }
        // T23：撤销新建节点后同步过滤视图与选区。
        self.reapply_filter_visibility();
        if self.filter.active {
            self.prune_hidden_selection();
        }
        // T41：回滚也恢复时间基线，避免把被取消的新建算作后续编辑。
        self.time_baseline = self.map.clone();
        let next = parent
            .filter(|id| self.map.find(*id).is_some())
            .or(Some(self.map.root.id));
        if let Some(id) = next {
            self.select_only(id);
        }
    }

    pub(crate) fn commit_edit(&mut self, ctx: &Context) {
        let Some(ed) = self.editing.take() else {
            return;
        };
        // T71：提交后释放内联编辑框焦点，避免紧接着的键入被焦点状态吞掉。
        let editor_id = egui::Id::new((self.current_pane_key(), "inline_node_editor", ed.id));
        ctx.memory_mut(|m| {
            m.surrender_focus(editor_id);
        });
        if self.prefs.read_only {
            return;
        }
        if self.map.unsupported_clone_affects(ed.id) {
            let id = ed.id;
            if ed.is_new {
                self.rollback_new_edit(ed);
            } else {
                self.set_primary_selection(id);
            }
            self.set_status(
                ctx,
                crate::i18n::trc("该节点位于不支持的 FreeMind 克隆保护范围，已取消文字修改"),
            );
            return;
        }
        let new_text = ed.buf.trim_end().to_string();
        let old_text = self
            .map
            .find(ed.id)
            .map(|n| n.text.clone())
            .unwrap_or_default();

        if ed.is_new && new_text.trim().is_empty() {
            self.rollback_new_edit(ed);
            return;
        }
        if new_text != old_text {
            if !ed.is_new {
                self.push_undo();
            }
            if let Some(n) = self.map.find_mut(ed.id) {
                n.text = new_text;
            }
            self.touch();
            self.set_status(ctx, crate::i18n::trc("已修改节点文字"));
        }
        self.set_primary_selection(ed.id);
        self.ensure_visible_pending = Some(ed.id);
    }

    pub(crate) fn cancel_edit(&mut self, ctx: &Context) {
        let Some(ed) = self.editing.take() else {
            return;
        };
        // T71：内联编辑框已移除，立即释放其焦点，避免下一帧直接键入被
        // `wants_keyboard_input` 误判拦截而丢字。
        let editor_id = egui::Id::new((self.current_pane_key(), "inline_node_editor", ed.id));
        ctx.memory_mut(|m| {
            m.surrender_focus(editor_id);
        });
        if ed.is_new {
            self.rollback_new_edit(ed);
        } else {
            self.set_primary_selection(ed.id);
        }
    }

    /// 在当前内联编辑缓冲区中按字符光标拆分节点（T17）。
    ///
    /// 原节点保留前半段及其子节点、备注、LINK、ID、箭头等全部既有信息；新兄弟节点
    /// 接收后半段并复制视觉样式，但不复制备注、链接、属性、ID 与箭头。光标落在
    /// 组合字符/常见 emoji 序列内部时自动对齐到安全边界；只允许在文字内部拆分。
    pub(crate) fn split_editing_at(&mut self, char_index: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("拆分节点")) {
            return false;
        }
        let Some(ed) = self.editing.as_ref() else {
            self.set_status(ctx, crate::i18n::trc("请先进入节点编辑再按光标拆分"));
            return false;
        };
        let id = ed.id;
        let buf = ed.buf.clone();
        let Some(parent) = self.map.parent_of(id) else {
            self.set_status(ctx, crate::i18n::trc("根节点不支持拆分"));
            return false;
        };
        if self
            .map
            .find(id)
            .map(|n| n.rich_html.is_some())
            .unwrap_or(false)
        {
            self.set_status(ctx, crate::i18n::trc("富文本节点不支持按光标拆分"));
            return false;
        }
        let Some(boundary) = grapheme_safe_split_index(&buf, char_index) else {
            self.set_status(ctx, crate::i18n::trc("请把光标放在文字中间再拆分"));
            return false;
        };
        let mut chars = buf.chars();
        let first: String = chars.by_ref().take(boundary).collect();
        let second: String = chars.collect();
        // 记录原节点的视觉样式与根级方向，之后复制到新兄弟节点（含 T32/T35 外观字段）。
        let (
            position,
            font,
            color,
            background,
            style,
            max_width,
            wrap,
            padding_x,
            padding_y,
            border_color,
            border_width,
            border_dash,
            icons,
            cloud,
            cloud_shape,
            edge,
        ) = {
            let Some(node) = self.map.find(id) else {
                self.set_status(ctx, crate::i18n::trc("节点已不存在"));
                return false;
            };
            (
                if parent == self.map.root.id {
                    node.position.clone()
                } else {
                    None
                },
                node.font.clone(),
                node.color.clone(),
                node.background.clone(),
                node.style.clone(),
                node.max_width,
                node.wrap,
                node.padding_x,
                node.padding_y,
                node.border_color.clone(),
                node.border_width,
                node.border_dash.clone(),
                node.icons.clone(),
                node.cloud.clone(),
                node.cloud_shape.clone(),
                node.edge.clone(),
            )
        };
        let prev_dirty = self.dirty;
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.text = first;
        }
        let Some(new_id) = self.map.add_sibling(id, second, true) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("无法插入拆分后的兄弟节点"));
            return false;
        };
        if let Some(node) = self.map.find_mut(new_id) {
            node.position = position;
            node.font = font;
            node.color = color;
            node.background = background;
            node.style = style;
            node.max_width = max_width;
            node.wrap = wrap;
            node.padding_x = padding_x;
            node.padding_y = padding_y;
            node.border_color = border_color;
            node.border_width = border_width;
            node.border_dash = border_dash;
            node.icons = icons;
            node.cloud = cloud;
            node.cloud_shape = cloud_shape;
            node.edge = edge;
            node.folded = false;
        }
        self.editing = None;
        self.touch();
        self.select_only(new_id);
        self.ensure_visible_pending = Some(new_id);
        self.set_status(ctx, crate::i18n::trc("已按光标拆分节点"));
        true
    }

    /// 处理直接键入与 IME 事件（T16）。
    ///
    /// - IME 组合期间（含候选确认的 Enter 所在帧）返回 true 并消费文本/IME 事件，
    ///   避免 Enter 等落入全局快捷键而创建新节点；
    /// - 普通可打印文本（排除 Ctrl/Alt 组合与纯空白）会先取 IME 提交文本，再开始编辑
    ///   当前主选节点；文本追加到原文字末尾，Esc 可取消，原有文字不变。
    fn handle_direct_typing(&mut self, ctx: &Context) -> bool {
        let (ime_active, typed) =
            ctx.input(|i| typing_events(&i.events, i.modifiers.command, i.modifiers.alt));
        let meaningful = typed.chars().any(|c| !c.is_whitespace() && !c.is_control());
        if !ime_active && !meaningful {
            return false;
        }
        if meaningful {
            self.begin_direct_typing(&typed, ctx);
        }
        // 消费本帧的文本/IME 事件，避免刚打开的 TextEdit 再次插入同一批字符。
        ctx.input_mut(|i| {
            i.events
                .retain(|e| !matches!(e, egui::Event::Text(_) | egui::Event::Ime(_)));
        });
        true
    }

    /// 在当前主选节点上按已键入文本开始内联编辑（追加到原文字末尾；T16）。
    fn begin_direct_typing(&mut self, typed: &str, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("直接键入编辑")) {
            return false;
        }
        if typed.is_empty() {
            return false;
        }
        let Some(id) = self.selected else {
            return false;
        };
        let (is_rich, current) = match self.map.find(id) {
            Some(node) => (node.rich_html.is_some(), node.text.clone()),
            None => return false,
        };
        if is_rich {
            self.set_status(
                ctx,
                crate::i18n::trc("富文本节点请用 F2 或双击进行富文本编辑"),
            );
            return false;
        }
        let buf = format!("{current}{typed}");
        let prev_dirty = self.dirty;
        self.start_edit(id, false, prev_dirty);
        if let Some(ed) = self.editing.as_mut() {
            ed.buf = buf;
        }
        self.set_status(ctx, crate::i18n::trc("直接键入编辑：Enter 确认，Esc 取消"));
        true
    }

    pub(crate) fn add_child_node(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("添加子节点")) {
            return;
        }
        let parent = self
            .selected
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(self.map.root.id);
        let prev_dirty = self.dirty;
        self.push_undo();
        if let Some(id) = self.map.add_child(parent, "", None) {
            self.touch();
            self.start_edit(id, true, prev_dirty);
            self.set_status(
                ctx,
                crate::i18n::trc("输入子节点文字，Enter 确认，Shift+Enter 换行，Esc 取消"),
            );
        }
    }

    pub(crate) fn add_sibling_node(&mut self, ctx: &Context) {
        self.add_sibling_node_at(ctx, true);
    }

    /// 在选中节点上方插入兄弟节点（T16，Shift+Enter）；根节点下等价于添加子节点。
    pub(crate) fn add_sibling_before_node(&mut self, ctx: &Context) {
        self.add_sibling_node_at(ctx, false);
    }

    fn add_sibling_node_at(&mut self, ctx: &Context, after: bool) {
        if !self.ensure_writable(ctx, crate::i18n::trc("添加兄弟节点")) {
            return;
        }
        let Some(sel) = self.selected else {
            self.add_child_node(ctx);
            return;
        };
        // T47：专注临时根在视图里等同于根节点，新增兄弟按新增子节点处理。
        if self.focus_root == Some(sel) {
            self.add_child_node(ctx);
            return;
        }
        // 若是根节点的一级子节点，新建兄弟自动继承同一侧方向
        let inherit_pos = if self.map.parent_of(sel) == Some(self.map.root.id) {
            self.map.find(sel).and_then(|n| n.position.clone())
        } else {
            None
        };
        let prev_dirty = self.dirty;
        self.push_undo();
        if let Some(id) = self.map.add_sibling(sel, "", after) {
            if let Some(pos) = inherit_pos {
                if let Some(n) = self.map.find_mut(id) {
                    n.position = Some(pos);
                }
            }
            self.touch();
            self.start_edit(id, true, prev_dirty);
            self.set_status(
                ctx,
                if after {
                    crate::i18n::trc("输入兄弟节点文字，Enter 确认，Shift+Enter 换行，Esc 取消")
                } else {
                    crate::i18n::trc("输入上方兄弟节点文字，Enter 确认，Shift+Enter 换行，Esc 取消")
                },
            );
        }
    }

    /// 在当前编辑缓冲区或主选节点文字末尾追加当前 UTC 时间（T16）。
    ///
    /// 时间格式为 `YYYY-MM-DD HH:MM:SS UTC`；编辑中只改缓冲区，Esc 可丢弃；
    /// 非编辑状态记一次撤销。界面菜单明确标注 UTC，避免误认为本地时间。
    pub(crate) fn insert_current_time(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("插入时间")) {
            return;
        }
        let stamp = format_system_time_utc(SystemTime::now());
        if let Some(ed) = self.editing.as_mut() {
            if !ed.buf.is_empty()
                && !ed
                    .buf
                    .chars()
                    .last()
                    .map(|c| c.is_whitespace())
                    .unwrap_or(true)
            {
                ed.buf.push(' ');
            }
            ed.buf.push_str(&stamp);
            self.set_status(ctx, crate::i18n::trc("已插入当前时间（UTC）"));
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            if !node.text.is_empty()
                && !node
                    .text
                    .chars()
                    .last()
                    .map(|c| c.is_whitespace())
                    .unwrap_or(true)
            {
                node.text.push(' ');
            }
            node.text.push_str(&stamp);
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已插入当前时间（UTC）"));
    }

    /// 解析当前选择应合并的节点：按文档顺序返回，第一个节点为保留节点（T17）。
    ///
    /// 单选时与下一个相邻同级合并；多选时要求全部为同一父节点下的连续同级节点。
    fn resolve_merge_run(&self) -> Result<Vec<NodeId>, String> {
        let selected = self.selected_ids();
        if selected.is_empty() {
            return Err(crate::i18n::trc("请先选择要合并的节点").into());
        }
        if selected.len() == 1 {
            let first = selected[0];
            let Some(parent) = self.map.parent_of(first) else {
                return Err(crate::i18n::trc("根节点不能合并").into());
            };
            let Some(children) = self.map.find(parent).map(|p| &p.children) else {
                return Err(crate::i18n::trc("父节点已不存在").into());
            };
            let Some(pos) = children.iter().position(|n| n.id == first) else {
                return Err(crate::i18n::trc("节点已不存在").into());
            };
            let Some(next) = children.get(pos + 1).map(|n| n.id) else {
                return Err(crate::i18n::trc("没有下一个相邻同级节点可合并").into());
            };
            return Ok(vec![first, next]);
        }
        if selected.iter().any(|id| self.map.parent_of(*id).is_none()) {
            return Err(crate::i18n::trc("根节点不能合并").into());
        }
        let Some(parent) = self.map.parent_of(selected[0]) else {
            return Err(crate::i18n::trc("根节点不能合并").into());
        };
        if selected
            .iter()
            .any(|id| self.map.parent_of(*id) != Some(parent))
        {
            return Err(crate::i18n::trc("只能合并同一父节点下的相邻同级节点").into());
        }
        let Some(children) = self.map.find(parent).map(|p| &p.children) else {
            return Err(crate::i18n::trc("父节点已不存在").into());
        };
        let mut pairs: Vec<(usize, NodeId)> = Vec::with_capacity(selected.len());
        for id in selected {
            let Some(pos) = children.iter().position(|n| n.id == id) else {
                return Err(crate::i18n::trc("节点已不存在").into());
            };
            pairs.push((pos, id));
        }
        pairs.sort_by_key(|(pos, _)| *pos);
        if pairs.windows(2).any(|w| w[1].0 != w[0].0 + 1) {
            return Err(crate::i18n::trc("只能合并同一父节点下相邻的同级节点").into());
        }
        Ok(pairs.into_iter().map(|(_, id)| id).collect())
    }

    /// 生成合并后的文本、备注、子节点计数等，并校验可无损保留的元数据（T17）。
    fn plan_merge(&self, run: &[NodeId]) -> Result<MergePlan, String> {
        if run.len() < 2 {
            return Err(crate::i18n::trc("至少需要两个相邻同级节点才能合并").into());
        }
        let survivor = run[0];
        let Some(parent) = self.map.parent_of(survivor) else {
            return Err(crate::i18n::trc("根节点不能合并").into());
        };
        let Some(children) = self.map.find(parent).map(|p| &p.children) else {
            return Err(crate::i18n::trc("父节点已不存在").into());
        };
        let mut last: Option<usize> = None;
        for id in run {
            let Some(pos) = children.iter().position(|n| n.id == *id) else {
                return Err(crate::i18n::trc("合并节点已变化，请重新选择").into());
            };
            if let Some(prev) = last {
                if pos != prev + 1 {
                    return Err(crate::i18n::trc("只能合并同一父节点下相邻的同级节点").into());
                }
            }
            last = Some(pos);
        }
        let mut nodes: Vec<&Node> = Vec::with_capacity(run.len());
        for id in run {
            let Some(node) = self.map.find(*id) else {
                return Err(crate::i18n::trc("合并节点已不存在").into());
            };
            nodes.push(node);
        }
        if nodes.iter().any(|n| n.rich_html.is_some()) {
            return Err(crate::i18n::trc("合并包含富文本节点，暂不支持；请先转为纯文本").into());
        }
        // 一个节点只能保留一个 LINK：多个不同链接会丢失信息，直接拒绝。
        let mut links: Vec<String> = Vec::new();
        for node in &nodes {
            if let Some(link) = node.link.as_deref().filter(|s| !s.is_empty()) {
                if !links.iter().any(|existing| existing == link) {
                    links.push(link.to_string());
                }
            }
        }
        if links.len() > 1 {
            return Err(crate::ui_fmt!(
                "合并节点包含多个不同链接（{} 个），无法无损保留",
                links.len()
            ));
        }
        if nodes.iter().any(|n| !n.extra_links.is_empty()) {
            return Err(
                crate::i18n::trc("合并节点包含额外链接（多链接扩展），无法无损保留").into(),
            );
        }
        // 扩展属性同名不同值无法同时写回；同名同值可去重。
        let mut extra_attrs: Vec<(String, String)> = Vec::new();
        for node in &nodes {
            for (key, value) in &node.extra_attrs {
                if let Some((_, prev)) = extra_attrs.iter().find(|(k, _)| k == key) {
                    if prev != value {
                        return Err(crate::ui_fmt!("合并节点包含冲突的扩展属性：{key}"));
                    }
                } else {
                    extra_attrs.push((key.clone(), value.clone()));
                }
            }
        }
        let note_nodes: Vec<&Node> = nodes
            .iter()
            .copied()
            .filter(|n| {
                n.note
                    .as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
            })
            .collect();
        let note_sources = note_nodes.len();
        let (note, note_html, note_formatting_lost) = if note_sources == 0 {
            (None, None, false)
        } else if note_sources == 1 {
            let source = note_nodes[0];
            (source.note.clone(), source.note_html.clone(), false)
        } else {
            let mut combined = String::new();
            let mut lost = false;
            for source in &note_nodes {
                if !combined.is_empty() {
                    combined.push_str("\n\n");
                }
                if let Some(text) = source.note.as_deref() {
                    combined.push_str(text);
                }
                if source
                    .note_html
                    .as_deref()
                    .map(crate::rich::html_body_has_formatting)
                    .unwrap_or(false)
                {
                    lost = true;
                }
            }
            (Some(combined), None, lost)
        };
        let text = merge_combined_text(&nodes);
        let children_added = nodes.iter().skip(1).map(|n| n.children.len()).sum();
        let arrows_added = nodes.iter().skip(1).map(|n| n.arrowlinks.len()).sum();
        let attributes_added = nodes.iter().skip(1).map(|n| n.attributes.len()).sum();
        let extra_attributes_added = nodes.iter().skip(1).map(|n| n.extra_attrs.len()).sum();
        let extra_xml_added = nodes.iter().skip(1).map(|n| n.extra_xml.len()).sum();
        Ok(MergePlan {
            run: run.to_vec(),
            survivor,
            text,
            note,
            note_html,
            note_sources,
            note_formatting_lost,
            children_added,
            arrows_added,
            attributes_added,
            extra_attributes_added,
            extra_xml_added,
            unique_link: links.into_iter().next(),
        })
    }

    /// 合并相邻同级节点；多个备注需要拼接时先展示预览确认（T17）。
    pub(crate) fn merge_selected_siblings(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("合并节点")) {
            return;
        }
        if self
            .focus_root
            .map(|id| self.selected_ids().contains(&id))
            .unwrap_or(false)
        {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能合并"));
            return;
        }
        if self.editing.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先结束当前编辑再合并节点"));
            return;
        }
        let run = match self.resolve_merge_run() {
            Ok(run) => run,
            Err(msg) => {
                self.set_status(ctx, msg);
                return;
            }
        };
        let plan = match self.plan_merge(&run) {
            Ok(plan) => plan,
            Err(msg) => {
                self.set_status(ctx, msg);
                return;
            }
        };
        if plan.note_sources > 1 {
            self.pending_merge = Some(plan);
            self.set_status(
                ctx,
                crate::i18n::trc("多个节点带备注：请检查合并预览后确认"),
            );
            return;
        }
        self.apply_merge_plan(&plan, ctx);
    }

    /// 确认备注冲突的合并预览（T17）。
    pub(crate) fn confirm_merge(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("确认合并")) {
            return;
        }
        let Some(pending) = self.pending_merge.take() else {
            return;
        };
        match self.plan_merge(&pending.run) {
            Ok(plan) => self.apply_merge_plan(&plan, ctx),
            Err(msg) => self.set_status(ctx, msg),
        }
    }

    /// 取消备注冲突的合并预览（T17）。
    pub(crate) fn cancel_merge(&mut self, ctx: &Context) {
        if self.pending_merge.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消合并"));
        }
    }

    /// 合并后若需要为保留节点补一个文件内 ID，则生成当前地图未使用的新 ID。
    fn unique_merge_id(&self, runtime: NodeId) -> String {
        let used: HashSet<String> = mm::all_ids(&self.map).into_values().collect();
        let base = format!("ID_{runtime}");
        let mut candidate = base.clone();
        let mut suffix = 1;
        while used.contains(&candidate) {
            candidate = format!("{base}_{suffix}");
            suffix += 1;
        }
        candidate
    }

    /// 执行合并计划：文字、备注、子树、图标、属性、箭头按原顺序并入保留节点（T17）。
    ///
    /// 被合并节点的文件内 ID 不再保留；保留节点优先沿用自身 ID，必要时接管被合并
    /// 节点的 ID，或为仍有入边箭头的无 ID 节点生成新 ID。所有仍存活节点上指向被合并
    /// 节点的箭头与 `LINK="#ID"` 重映射到保留节点，避免悬空。
    fn apply_merge_plan(&mut self, plan: &MergePlan, ctx: &Context) {
        let run = plan.run.clone();
        let survivor = plan.survivor;
        let Some(_parent) = self.map.parent_of(survivor) else {
            self.set_status(ctx, crate::i18n::trc("根节点不能合并"));
            return;
        };
        let Some(run_ok) = self.plan_merge(&run).ok() else {
            self.set_status(ctx, crate::i18n::trc("合并节点已变化，请重新选择"));
            return;
        };
        if run_ok.survivor != survivor {
            self.set_status(ctx, crate::i18n::trc("合并节点已变化，请重新选择"));
            return;
        }
        let removed_runtime: HashSet<NodeId> = run.iter().skip(1).copied().collect();
        let run_set: HashSet<NodeId> = run.iter().copied().collect();
        let run_file_ids: HashSet<String> = run
            .iter()
            .filter_map(|id| {
                self.map
                    .find(*id)
                    .and_then(|n| n.file_id.clone())
                    .filter(|s| !s.trim().is_empty())
            })
            .collect();
        let survivor_own_id = self
            .map
            .find(survivor)
            .and_then(|n| n.file_id.clone())
            .filter(|s| !s.trim().is_empty());
        let first_removed_id = run.iter().skip(1).find_map(|id| {
            self.map
                .find(*id)
                .and_then(|n| n.file_id.clone())
                .filter(|s| !s.trim().is_empty())
        });
        let mut survivor_id = survivor_own_id.or(first_removed_id);
        let mut need_id = false;
        self.map.for_each(|node| {
            for arrow in &node.arrowlinks {
                if let Some(target) = arrow.target {
                    if run_set.contains(&target) {
                        need_id = true;
                    }
                } else if run_file_ids.contains(&arrow.destination) {
                    need_id = true;
                }
            }
        });
        if need_id && survivor_id.is_none() {
            survivor_id = Some(self.unique_merge_id(survivor));
        }
        let mut removed_ids: Vec<String> = Vec::new();
        for id in &run {
            if let Some(fid) = self.map.find(*id).and_then(|n| n.file_id.clone()) {
                if fid.trim().is_empty() || Some(&fid) == survivor_id.as_ref() {
                    continue;
                }
                if !removed_ids.contains(&fid) {
                    removed_ids.push(fid);
                }
            }
        }

        self.push_undo();
        // 依次搬移被合并节点的子树、箭头、图标、属性与未知元素，保持原始顺序。
        for merged in run.iter().skip(1) {
            let Some((children, arrows, icons, attributes, extra_attrs, extra_xml)) =
                self.map.find_mut(*merged).map(|node| {
                    (
                        std::mem::take(&mut node.children),
                        std::mem::take(&mut node.arrowlinks),
                        std::mem::take(&mut node.icons),
                        std::mem::take(&mut node.attributes),
                        std::mem::take(&mut node.extra_attrs),
                        std::mem::take(&mut node.extra_xml),
                    )
                })
            else {
                continue;
            };
            let base_children = self
                .map
                .find(survivor)
                .map(|n| n.children.len())
                .unwrap_or(0);
            let mut adjusted_extra: Vec<ExtraXml> = extra_xml
                .into_iter()
                .map(|mut extra| {
                    extra.after_children = extra.after_children.saturating_add(base_children);
                    extra
                })
                .collect();
            let Some(target) = self.map.find_mut(survivor) else {
                continue;
            };
            target.children.extend(children);
            target.arrowlinks.extend(arrows);
            for icon in icons {
                if !target.icons.contains(&icon) {
                    target.icons.push(icon);
                }
            }
            target.attributes.extend(attributes);
            for (key, value) in extra_attrs {
                if !target.extra_attrs.iter().any(|(k, _)| k == &key) {
                    target.extra_attrs.push((key, value));
                }
            }
            target.extra_xml.append(&mut adjusted_extra);
        }
        if let Some(target) = self.map.find_mut(survivor) {
            target.text = plan.text.clone();
            target.note = plan.note.clone();
            target.note_html = plan.note_html.clone();
            target.link = plan.unique_link.clone();
            if let Some(id) = survivor_id.clone() {
                target.file_id = Some(id);
            }
            target.folded = false;
        }
        // 直接从父节点摘除被合并节点，其子树与箭头已搬移，不能用 remove_node 再清理。
        for merged in run.iter().skip(1) {
            let Some(id) = self.map.parent_of(*merged) else {
                continue;
            };
            if let Some(parent_node) = self.map.find_mut(id) {
                if let Some(pos) = parent_node.children.iter().position(|n| n.id == *merged) {
                    parent_node.children.remove(pos);
                }
            }
        }
        remap_merge_references(
            &mut self.map.root,
            survivor,
            &removed_runtime,
            survivor_id.as_deref(),
            &removed_ids,
        );
        self.touch();
        self.select_only(survivor);
        self.ensure_visible_pending = Some(survivor);
        self.set_status(ctx, crate::ui_fmt!("已合并 {} 个同级节点", run.len()));
    }

    /// 在选中节点与父节点之间插入新父节点，并进入命名编辑。
    pub(crate) fn insert_parent_node(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("插入父节点")) {
            return;
        }
        let targets = self.batch_top_level_selected();
        if targets.is_empty() {
            self.set_status(ctx, crate::i18n::trc("根节点不能插入父节点"));
            return;
        }
        if targets.len() == 1 {
            let id = targets[0];
            if !self.map.can_insert_parent(id) {
                self.set_status(ctx, crate::i18n::trc("根节点不能插入父节点"));
                return;
            }
            let prev_dirty = self.dirty;
            self.push_undo();
            if let Some(new_id) = self.map.insert_parent(id, "") {
                self.touch();
                self.start_edit(new_id, true, prev_dirty);
                self.set_status(
                    ctx,
                    crate::i18n::trc("输入新父节点文字，Enter 确认，Shift+Enter 换行，Esc 取消"),
                );
            } else {
                self.undo.pop();
                self.set_status(ctx, crate::i18n::trc("无法插入父节点"));
            }
            return;
        }

        // 多选：在第一个目标的原位置插入一个新父节点，再把所有顶层目标按文档顺序
        // 移入其下；节点 ID、子树、备注与引用保持不变（T21）。
        let first = targets[0];
        let Some(first_parent) = self.map.parent_of(first) else {
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点：节点已不存在"));
            return;
        };
        let Some(first_index) = self.map.index_of(first_parent, first) else {
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点：找不到节点位置"));
            return;
        };
        if targets
            .iter()
            .any(|id| self.map.find(*id).is_none() || self.map.parent_of(*id).is_none())
        {
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点：节点已不存在"));
            return;
        }
        let root_id = self.map.root.id;
        let removed_before = targets
            .iter()
            .filter(|id| {
                self.map.parent_of(**id) == Some(first_parent)
                    && self
                        .map
                        .index_of(first_parent, **id)
                        .map(|idx| idx < first_index)
                        .unwrap_or(false)
            })
            .count();
        let inherited_position = if first_parent == root_id {
            self.map.find(first).and_then(|n| n.position.clone())
        } else {
            None
        };
        let prev_dirty = self.dirty;
        self.push_undo();
        let Some(detached) = self.detach_nodes_for_move(&targets) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点"));
            return;
        };
        let insert_at = first_index.saturating_sub(removed_before);
        let Some(new_id) = self.map.add_child(first_parent, "", Some(insert_at)) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点"));
            return;
        };
        if let Some(parent_node) = self.map.find_mut(new_id) {
            parent_node.position = inherited_position;
            parent_node.children = detached;
            // 进入共同父节点后不再是根的直接子节点，清除根级分支方向。
            for child in &mut parent_node.children {
                child.position = None;
            }
        } else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点"));
            return;
        }
        let moved = targets.len();
        self.touch();
        self.start_edit(new_id, true, prev_dirty);
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已插入共同父节点（{moved} 个节点）；输入文字，Enter 确认，Shift+Enter 换行，Esc 取消"
            ),
        );
    }

    /// 将选中节点升一级（保留子树、ID、顺序与引用）。
    pub(crate) fn promote_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("升级节点")) {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能升一级"));
            return;
        }
        if !self.map.can_promote(id) {
            self.set_status(ctx, crate::i18n::trc("根节点或根的直接子节点不能升一级"));
            return;
        }
        self.push_undo();
        if self.map.promote_node(id) {
            self.touch();
            self.set_primary_selection(id);
            self.ensure_visible_pending = Some(id);
            self.set_status(ctx, crate::i18n::trc("已升一级"));
        } else {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("无法升一级"));
        }
    }

    /// 将选中节点降一级，挂到前一个同级节点下。
    pub(crate) fn demote_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("降级节点")) {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能降一级"));
            return;
        }
        if !self.map.can_demote(id) {
            self.set_status(ctx, crate::i18n::trc("根节点或第一个同级节点不能降一级"));
            return;
        }
        self.push_undo();
        if self.map.demote_node(id) {
            self.touch();
            self.set_primary_selection(id);
            self.ensure_visible_pending = Some(id);
            self.set_status(ctx, crate::i18n::trc("已降一级"));
        } else {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("无法降一级"));
        }
    }

    /// 删除当前选区（T09：多选时只删除最上层节点；根节点不可删除；一次撤销）。
    ///
    /// 选区同时包含根节点时根节点被忽略，其余可删除节点照常处理。
    pub(crate) fn delete_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除节点")) {
            return;
        }
        let selection = self.selected_ids();
        if selection.is_empty() {
            return;
        }
        let selected_set = selection.clone();
        let root = self.map.root.id;
        // 只保留非根、且没有被其它非根选中祖先的节点（最上层）
        let targets: Vec<NodeId> = selection
            .iter()
            .copied()
            .filter(|id| !self.map.is_root(*id))
            .filter(|id| self.focus_root != Some(*id))
            .filter(|id| {
                let mut cur = self.map.parent_of(*id);
                while let Some(parent) = cur {
                    if parent != root
                        && self.focus_root != Some(parent)
                        && selected_set.contains(&parent)
                    {
                        return false;
                    }
                    cur = self.map.parent_of(parent);
                }
                true
            })
            .collect();
        if targets.is_empty() {
            self.set_status(ctx, crate::i18n::trc("根节点不能删除"));
            return;
        }
        let single = selection.len() == 1;
        // 单选保持原有后继选择：下一兄弟 / 上一兄弟 / 父节点
        let single_next = if single {
            let id = targets[0];
            let parent = self.map.parent_of(id).unwrap_or(root);
            let idx = self.map.index_of(parent, id).unwrap_or(0);
            match self.map.find(parent).map(|p| &p.children) {
                Some(list) if idx + 1 < list.len() => Some(list[idx + 1].id),
                Some(list) if idx > 0 => Some(list[idx - 1].id),
                _ => Some(parent),
            }
        } else {
            None
        };
        // 多选删除后选区落在第一个被删目标的父节点（父节点不会在被删目标内）
        let batch_next = targets
            .first()
            .and_then(|id| self.map.parent_of(*id))
            .or(Some(root));
        self.push_undo();
        let mut removed = 0usize;
        for id in &targets {
            if self.map.remove_node(*id).is_some() {
                removed += 1;
            }
        }
        if removed == 0 {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("未删除任何节点"));
            return;
        }
        self.touch();
        let next = single_next.or(batch_next).or(Some(root));
        if let Some(id) = next {
            self.select_only(id);
        } else {
            self.clear_selection();
        }
        if single {
            self.set_status(ctx, crate::i18n::trc("已删除节点"));
        } else {
            self.set_status(ctx, crate::ui_fmt!("已删除 {removed} 个节点"));
        }
    }

    /// 统计“删除但保留孩子”会影响的引用（T18）。
    ///
    /// 返回（指向该节点的箭头链接数、该节点自身的箭头链接数、其它节点 `LINK="#ID"` 指向数）。
    fn keep_delete_ref_counts(&self, id: NodeId) -> (usize, usize, usize) {
        let Some(node) = self.map.find(id) else {
            return (0, 0, 0);
        };
        let outgoing = node.arrowlinks.len();
        let file_id = node
            .file_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        let mut incoming = 0usize;
        let mut link_refs = 0usize;
        self.map.for_each(|n| {
            if n.id == id {
                return;
            }
            for a in &n.arrowlinks {
                if a.target == Some(id) {
                    incoming += 1;
                } else if a.target.is_none() {
                    if let Some(fid) = file_id.as_deref() {
                        if a.destination == fid {
                            incoming += 1;
                        }
                    }
                }
            }
            if let Some(fid) = file_id.as_deref() {
                if n.link
                    .as_deref()
                    .and_then(|link| link.strip_prefix('#'))
                    .map(|rest| rest == fid)
                    .unwrap_or(false)
                {
                    link_refs += 1;
                }
            }
        });
        (incoming, outgoing, link_refs)
    }

    /// 删除当前主选节点但保留其直接孩子（T18，Shift+Delete）。
    ///
    /// 若存在受影响的箭头或本地链接，先弹出确认窗口；无引用时直接删除。
    pub(crate) fn delete_selected_keep_children(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除节点并保留孩子")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能删除"));
            return;
        }
        let Some(text) = self.map.find(id).map(|n| n.text.clone()) else {
            return;
        };
        if self.map.is_root(id) {
            self.set_status(ctx, crate::i18n::trc("根节点不能删除"));
            return;
        }
        let (incoming_arrows, outgoing_arrows, link_refs) = self.keep_delete_ref_counts(id);
        if incoming_arrows + outgoing_arrows + link_refs > 0 {
            self.pending_keep_delete = Some(PendingKeepDelete {
                id,
                text,
                incoming_arrows,
                outgoing_arrows,
                link_refs,
            });
            return;
        }
        self.perform_keep_delete(id, &text, ctx);
    }

    /// 确认“删除但保留孩子”（T18），先重新确认节点仍存在且不是根。
    pub(crate) fn confirm_keep_delete(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("确认删除")) {
            return;
        }
        let Some(pending) = self.pending_keep_delete.take() else {
            return;
        };
        if self.map.find(pending.id).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，已取消删除"));
            return;
        }
        if self.map.is_root(pending.id) {
            self.set_status(ctx, crate::i18n::trc("根节点不能删除"));
            return;
        }
        self.perform_keep_delete(pending.id, &pending.text, ctx);
    }

    /// 取消“删除但保留孩子”的引用确认（T18）。
    pub(crate) fn cancel_keep_delete(&mut self, ctx: &Context) {
        if self.pending_keep_delete.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消删除，节点与引用保持不变"));
        }
    }

    /// 真正执行“删除但保留孩子”：一次撤销、选中首个被提升的孩子或父节点（T18）。
    fn perform_keep_delete(&mut self, id: NodeId, text: &str, ctx: &Context) {
        if self.map.is_root(id) {
            self.set_status(ctx, crate::i18n::trc("根节点不能删除"));
            return;
        }
        let parent = self.map.parent_of(id);
        self.push_undo();
        let Some(promoted) = self.map.remove_node_keep_children(id) else {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("无法删除节点"));
            return;
        };
        self.touch();
        let next = promoted
            .first()
            .copied()
            .or(parent)
            .unwrap_or(self.map.root.id);
        self.select_only(next);
        self.ensure_visible_pending = Some(next);
        if promoted.is_empty() {
            self.set_status(ctx, crate::ui_fmt!("已删除节点“{text}”"));
        } else {
            self.set_status(
                ctx,
                crate::ui_fmt!("已删除节点“{text}”并保留 {} 个孩子", promoted.len()),
            );
        }
    }

    /// 排序当前主选节点的同级节点（父节点下的直接孩子；T19）。
    pub(crate) fn sort_siblings(&mut self, mode: ChildSort, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("排序同级节点")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(parent) = self.map.parent_of(id) else {
            self.set_status(
                ctx,
                crate::i18n::trc("根节点没有同级节点；请使用“排序子节点”"),
            );
            return;
        };
        self.sort_children_of(parent, mode, ctx);
    }

    /// 排序当前主选节点的直接孩子（T19）；根节点也可作为父节点。
    pub(crate) fn sort_selected_children(&mut self, mode: ChildSort, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("排序子节点")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.map.find(id).is_none() {
            return;
        }
        self.sort_children_of(id, mode, ctx);
    }

    /// 对 `parent` 的直接孩子做稳定排序；无实际变化时不留下撤销记录（T19）。
    fn sort_children_of(&mut self, parent: NodeId, mode: ChildSort, ctx: &Context) {
        let Some(child_count) = self.map.find(parent).map(|n| n.children.len()) else {
            return;
        };
        if child_count < 2 {
            self.set_status(ctx, crate::i18n::trc("子节点不足两个，无需排序"));
            return;
        }
        self.push_undo();
        if !self.map.sort_children(parent, mode) {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("同级顺序未变化"));
            return;
        }
        self.touch();
        let selected_valid = self
            .selected
            .map(|id| self.map.find(id).is_some())
            .unwrap_or(false);
        if !selected_valid {
            self.select_only(parent);
        }
        self.ensure_visible_pending = self.selected.or(Some(parent));
        self.set_status(ctx, crate::ui_fmt!("已按{}排序同级节点", mode.label()));
    }

    /// 上移或下移同级兄弟顺序（`delta < 0` 上移，`delta > 0` 下移）。
    pub(crate) fn move_selected_sibling(&mut self, ctx: &Context, delta: isize) {
        if !self.ensure_writable(ctx, crate::i18n::trc("移动节点顺序")) {
            return;
        }
        let Some(id) = self.selected else {
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能调整同级顺序"));
            return;
        }
        if self.map.is_root(id) {
            return;
        }
        self.push_undo();
        if self.map.move_sibling(id, delta) {
            self.touch();
            self.ensure_visible_pending = Some(id);
            self.set_status(
                ctx,
                if delta < 0 {
                    crate::i18n::trc("已上移节点")
                } else {
                    crate::i18n::trc("已下移节点")
                },
            );
        } else {
            self.undo.pop();
        }
    }

    /// 复制选中节点及其子树；多选时忽略根、去掉祖先已选中的后代，按文档顺序
    /// 保存全部顶层子树并写入系统剪贴板（T21）。
    pub(crate) fn copy_selected(&mut self, ctx: &Context) {
        let ids = self.copy_source_ids();
        if ids.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先选择要复制的节点"));
            return;
        }
        let mut nodes: Vec<Node> = ids
            .iter()
            .filter_map(|id| self.map.find(*id).cloned())
            .collect();
        if nodes.len() != ids.len() {
            self.set_status(ctx, crate::i18n::trc("复制失败：节点已不存在"));
            return;
        }
        // N-02：复制/剪切到剪贴板不携带 FreeMind 克隆 hook，避免粘贴后伪造克隆关系。
        for n in &mut nodes {
            crate::clone_persist::strip_clone_hooks_from_tree(n);
        }
        let text = self.forest_to_text(&ids);
        self.clipboard = nodes;
        self.clipboard_text = Some(text.clone());
        ctx.copy_text(text);
        let status = if ids.len() == 1 {
            crate::i18n::trc("已复制节点（含子树）").to_string()
        } else {
            crate::ui_fmt!("已复制 {} 个顶层节点（含子树）", ids.len())
        };
        self.set_status(ctx, status);
    }

    /// 剪切选中节点及其子树；多选时按顶层目标批量剪切，一次撤销（T21）。
    pub(crate) fn cut_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("剪切节点")) {
            return;
        }
        let ids = self.batch_top_level_selected();
        if ids.is_empty() {
            let selected = self.selected_ids();
            let root_only = !selected.is_empty() && selected.iter().all(|id| self.map.is_root(*id));
            self.set_status(
                ctx,
                if root_only {
                    crate::i18n::trc("根节点不能剪切")
                } else {
                    crate::i18n::trc("请先选择非根节点")
                },
            );
            return;
        }
        let mut nodes: Vec<Node> = ids
            .iter()
            .filter_map(|id| self.map.find(*id).cloned())
            .collect();
        if nodes.len() != ids.len() {
            self.set_status(ctx, crate::i18n::trc("剪切失败：节点已不存在；未修改文档"));
            return;
        }
        // N-02：剪切复制到剪贴板不携带 FreeMind 克隆 hook，粘贴出的副本保持独立。
        for n in &mut nodes {
            crate::clone_persist::strip_clone_hooks_from_tree(n);
        }
        let text = self.forest_to_text(&ids);
        let prev_dirty = self.dirty;
        // 单选剪切保持原有的后继选择（下一兄弟 / 上一兄弟 / 父节点）；
        // 多选剪切后选区落到第一个目标的父节点（T21）。
        let follow = if ids.len() == 1 {
            let id = ids[0];
            let parent = self.map.parent_of(id).unwrap_or(self.map.root.id);
            let idx = self.map.index_of(parent, id).unwrap_or(0);
            match self.map.find(parent).map(|p| &p.children) {
                Some(list) if idx + 1 < list.len() => list[idx + 1].id,
                Some(list) if idx > 0 => list[idx - 1].id,
                _ => parent,
            }
        } else {
            ids.first()
                .and_then(|id| self.map.parent_of(*id))
                .unwrap_or(self.map.root.id)
        };
        self.push_undo();
        for id in ids.iter().rev() {
            if self.map.remove_node(*id).is_none() {
                if let Some(prev) = self.undo.pop() {
                    self.map = prev;
                    self.dirty = prev_dirty;
                }
                self.set_status(ctx, crate::i18n::trc("剪切失败；未修改文档"));
                return;
            }
        }
        self.clipboard = nodes;
        self.clipboard_text = Some(text.clone());
        ctx.copy_text(text);
        self.touch();
        self.select_only(follow);
        let status = if ids.len() == 1 {
            crate::i18n::trc("已剪切节点（含子树）").to_string()
        } else {
            crate::ui_fmt!("已剪切 {} 个顶层节点（含子树）", ids.len())
        };
        self.set_status(ctx, status);
    }

    /// 复制当前主选节点的纯文字到系统剪贴板；不改写内部子树剪贴板（T19）。
    pub(crate) fn copy_selected_text(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(text) = self.map.find(id).map(|n| n.text.clone()) else {
            return;
        };
        ctx.copy_text(text.clone());
        // 纯文字已占据系统剪贴板：清掉内部子树剪贴板，避免随后 Ctrl+V 误粘贴旧分支；
        // 同时记录文本，便于沿用“外部文本是否等于上次复制”的判定。
        self.clipboard.clear();
        self.clipboard_text = Some(text);
        self.set_status(ctx, crate::i18n::trc("已复制节点纯文字"));
    }

    /// 快速复制当前主选分支为同级兄弟（T19，Ctrl+D）。
    ///
    /// 副本经 `insert_subtree` 重新分配运行期 ID 并清除文件内 ID/箭头链接，
    /// 不会产生重复 ID；一次撤销。
    pub(crate) fn duplicate_selected_branch(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("复制分支")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能复制为同级分支"));
            return;
        }
        if self.map.is_root(id) {
            self.set_status(ctx, crate::i18n::trc("根节点不能复制为同级分支"));
            return;
        }
        let Some(parent) = self.map.parent_of(id) else {
            return;
        };
        let Some(index) = self.map.index_of(parent, id) else {
            return;
        };
        let Some(subtree) = self.map.find(id).cloned() else {
            return;
        };
        let parent_is_root = parent == self.map.root.id;
        self.push_undo();
        if let Some(new_id) = self.map.insert_subtree(parent, subtree, Some(index + 1)) {
            if !parent_is_root {
                if let Some(node) = self.map.find_mut(new_id) {
                    node.position = None;
                }
            }
            self.touch();
            self.select_only(new_id);
            self.ensure_visible_pending = Some(new_id);
            self.set_status(ctx, crate::i18n::trc("已快速复制分支"));
        } else {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("复制分支失败"));
        }
    }

    /// 粘贴到当前选中节点下：优先检测外部剪贴板文本，若与上次内部复制一致则无损粘贴完整子树。
    pub(crate) fn paste_into_selected(&mut self, ctx: &Context, external_text: Option<&str>) {
        if !self.ensure_writable(ctx, crate::i18n::trc("粘贴节点")) {
            return;
        }
        let parent = self
            .selected
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(self.map.root.id);

        // 系统剪贴板在 Windows 上可能把换行规范化为 CRLF；比较时统一换行，
        // 避免批量复制后的 Ctrl+V 被误判为外部文本而丢失元数据（T21）。
        let normalize = |text: &str| {
            text.replace("\r\n", "\n")
                .replace('\r', "\n")
                .trim()
                .to_string()
        };
        let use_internal = match (external_text, self.clipboard_text.as_deref()) {
            (None, _) => true,
            (Some(ext), Some(saved)) => normalize(ext) == normalize(saved),
            (Some(_), None) => false,
        };

        if use_internal && !self.clipboard.is_empty() {
            let subtrees = self.clipboard.clone();
            let count = subtrees.len();
            let prev_dirty = self.dirty;
            self.push_undo();
            let mut new_ids = Vec::with_capacity(count);
            for sub in subtrees {
                if let Some(new_id) = self.map.insert_subtree(parent, sub, None) {
                    new_ids.push(new_id);
                } else {
                    if let Some(prev) = self.undo.pop() {
                        self.map = prev;
                        self.dirty = prev_dirty;
                    }
                    self.set_status(ctx, crate::i18n::trc("粘贴失败；未修改文档"));
                    return;
                }
            }
            if let Some(&first) = new_ids.first() {
                self.touch();
                self.select_group(&new_ids, first);
                self.ensure_visible_pending = Some(first);
                let status = if count == 1 {
                    crate::i18n::trc("已粘贴子树").to_string()
                } else {
                    crate::ui_fmt!("已粘贴 {count} 个顶层子树")
                };
                self.set_status(ctx, status);
                return;
            }
            // 空剪贴板不会进入此分支；保险回滚，避免留下空撤销记录。
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
        }

        if let Some(raw) = external_text {
            let forest = import::parse_outline_forest(raw);
            if !forest.is_empty() {
                self.push_undo();
                let mut last_id = None;
                for sub in forest {
                    if let Some(id) = self.map.insert_subtree(parent, sub, None) {
                        last_id = Some(id);
                    }
                }
                if let Some(id) = last_id {
                    self.touch();
                    self.select_only(id);
                    self.ensure_visible_pending = Some(id);
                    self.set_status(ctx, crate::i18n::trc("已从剪贴板粘贴为子节点"));
                    return;
                } else {
                    self.undo.pop();
                }
            }
        }

        self.set_status(
            ctx,
            crate::i18n::trc("剪贴板为空（提示：可使用 Ctrl+V 粘贴外部多行文本）"),
        );
    }

    pub(crate) fn toggle_fold(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("折叠/展开节点")) {
            return;
        }
        let Some(id) = self.selected else {
            return;
        };
        let has_children = self
            .map
            .find(id)
            .map(|n| !n.children.is_empty())
            .unwrap_or(false);
        if !has_children {
            self.set_status(ctx, crate::i18n::trc("该节点没有子节点"));
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.folded = !n.folded;
        }
        // T22：这是用户手动折叠/展开，不应在关闭搜索时被恢复逻辑覆盖。
        self.forget_search_fold(id);
        self.touch();
    }

    pub(crate) fn set_all_folded(&mut self, folded: bool, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("折叠/展开全部")) {
            return;
        }
        self.push_undo();
        fn rec(n: &mut Node, folded: bool) {
            if !n.children.is_empty() {
                n.folded = folded;
            }
            for c in &mut n.children {
                rec(c, folded);
            }
        }
        rec(&mut self.map.root, folded);
        self.map.root.folded = false;
        // T22：展开全部/折叠全部是用户明确操作，清空搜索临时展开备份。
        self.search.fold_backup.clear();
        self.touch();
        self.set_status(
            ctx,
            if folded {
                crate::i18n::trc("已折叠全部")
            } else {
                crate::i18n::trc("已展开全部")
            },
        );
    }

    pub(crate) fn balance_sides(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("均衡分配分支")) {
            return;
        }
        self.push_undo();
        for (i, c) in self.map.root.children.iter_mut().enumerate() {
            c.position = Some(if i % 2 == 0 { "right" } else { "left" }.to_string());
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已按左右均衡分配主分支"));
    }

    /// 设置根节点一级子节点的方向（`left` / `right`，E-01 多选批量）。
    ///
    /// 目标节点属于明确多选时作用于选区内全部一级节点（非一级/根节点安全跳过），
    /// 否则只作用于该节点；一次操作最多一条撤销，无变化不写撤销/时间。只读拒绝。
    pub(crate) fn set_branch_side(&mut self, id: NodeId, side: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("调整分支方向")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let root = self.map.root.id;
        let side_text = side.to_string();
        let mut updates: Vec<(NodeId, String)> = Vec::new();
        for tid in targets {
            if self.map.parent_of(tid) != Some(root) {
                continue;
            }
            let Some(n) = self.map.find(tid) else {
                continue;
            };
            if n.position.as_deref() == Some(side) {
                continue;
            }
            updates.push((tid, side_text.clone()));
        }
        if updates.is_empty() {
            return;
        }
        let changed = updates.len();
        let primary = if updates.iter().any(|(tid, _)| *tid == id) {
            id
        } else {
            updates[0].0
        };
        self.push_undo();
        for (tid, pos) in updates {
            if let Some(n) = self.map.find_mut(tid) {
                n.position = Some(pos);
            }
        }
        self.touch();
        self.ensure_visible_pending = Some(primary);
        self.set_status(
            ctx,
            if multi {
                if side == "left" {
                    crate::ui_fmt!("已将 {} 个节点移到左侧分支", changed)
                } else {
                    crate::ui_fmt!("已将 {} 个节点移到右侧分支", changed)
                }
            } else if side == "left" {
                crate::i18n::trc("已移到左侧分支").to_string()
            } else {
                crate::i18n::trc("已移到右侧分支").to_string()
            },
        );
    }

    /// 切换节点的内置图标（T36；E-01 多选批量）。
    ///
    /// 目标节点属于明确多选时作用于全部选中节点：若全部已含该图标（按规范标识/别名
    /// 归一化匹配），则从全部节点移除；否则只给缺少该图标的节点添加，使选区结果统一
    /// 为“全部含此图标”。未知图标仍只按原名精确匹配；一次撤销；只读拒绝。
    pub(crate) fn toggle_node_icon(&mut self, id: NodeId, icon: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点图标")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let valid: Vec<NodeId> = targets
            .iter()
            .copied()
            .filter(|tid| self.map.find(*tid).is_some())
            .collect();
        if valid.is_empty() {
            return;
        }
        let all_have = valid.iter().all(|tid| {
            self.map
                .find(*tid)
                .map(|n| {
                    n.icons
                        .iter()
                        .any(|code| crate::icons::same_icon(code, icon))
                })
                .unwrap_or(false)
        });
        let mut updates: Vec<(NodeId, Vec<String>)> = Vec::new();
        for tid in &valid {
            let Some(n) = self.map.find(*tid) else {
                continue;
            };
            let mut icons = n.icons.clone();
            if all_have {
                if let Some(pos) = icons
                    .iter()
                    .position(|code| crate::icons::same_icon(code, icon))
                {
                    icons.remove(pos);
                }
            } else if !icons.iter().any(|code| crate::icons::same_icon(code, icon)) {
                icons.push(icon.to_string());
            }
            if icons != n.icons {
                updates.push((*tid, icons));
            }
        }
        if updates.is_empty() {
            return;
        }
        let changed = updates.len();
        self.push_undo();
        for (tid, icons) in updates {
            if let Some(n) = self.map.find_mut(tid) {
                n.icons = icons;
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if multi {
                if all_have {
                    crate::ui_fmt!("已为 {} 个节点移除图标", changed)
                } else {
                    crate::ui_fmt!("已为 {} 个节点添加图标", changed)
                }
            } else {
                crate::i18n::trc("已更新节点图标").to_string()
            },
        );
    }

    /// 移除节点上指定下标的图标；其余图标（含未知图标）的名称与相对顺序不变。
    /// T36/T47/E-01：只读拒绝；下标越界不产生撤销或时间更新。明确多选时以传入节点
    /// 在该下标的图标标识为准，从全部选中节点中移除同名图标（缺失者安全跳过），
    /// 不会误删其它节点同下标但不同名的图标。
    pub(crate) fn remove_node_icon_at(&mut self, id: NodeId, index: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("移除节点图标")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let Some(code) = self.map.find(id).and_then(|n| n.icons.get(index).cloned()) else {
            return;
        };
        let mut updates: Vec<(NodeId, Vec<String>)> = Vec::new();
        for tid in &targets {
            let Some(n) = self.map.find(*tid) else {
                continue;
            };
            let pos = if multi {
                if *tid == id {
                    Some(index)
                } else {
                    n.icons
                        .iter()
                        .position(|icon| crate::icons::same_icon(icon, &code))
                }
            } else {
                (index < n.icons.len()).then_some(index)
            };
            let Some(pos) = pos else {
                continue;
            };
            if pos >= n.icons.len() {
                continue;
            }
            let mut icons = n.icons.clone();
            icons.remove(pos);
            updates.push((*tid, icons));
        }
        if updates.is_empty() {
            return;
        }
        let changed = updates.len();
        self.push_undo();
        for (tid, icons) in updates {
            if let Some(n) = self.map.find_mut(tid) {
                n.icons = icons;
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已从 {} 个节点移除图标", changed)
            } else {
                crate::i18n::trc("已移除节点图标").to_string()
            },
        );
    }

    /// 调整节点上图标顺序：`delta` 为 -1 左移、1 右移；未知图标同样参与排序并按原样保留。
    /// T36/T47/E-01：只读拒绝；越界移动不产生撤销或时间更新。明确多选时以传入节点
    /// 该下标的图标标识为准，在各自包含该图标的选中节点内移动；已到边缘/不含该图标的
    /// 节点安全跳过。
    pub(crate) fn move_node_icon(&mut self, id: NodeId, index: usize, delta: isize, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("调整图标顺序")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let Some(code) = self.map.find(id).and_then(|n| n.icons.get(index).cloned()) else {
            return;
        };
        let mut updates: Vec<(NodeId, Vec<String>)> = Vec::new();
        for tid in &targets {
            let Some(n) = self.map.find(*tid) else {
                continue;
            };
            let pos = if multi {
                if *tid == id {
                    Some(index)
                } else {
                    n.icons
                        .iter()
                        .position(|icon| crate::icons::same_icon(icon, &code))
                }
            } else {
                (index < n.icons.len()).then_some(index)
            };
            let Some(pos) = pos else {
                continue;
            };
            let Some(target) = pos.checked_add_signed(delta) else {
                continue;
            };
            if pos >= n.icons.len() || target >= n.icons.len() || target == pos {
                continue;
            }
            let mut icons = n.icons.clone();
            icons.swap(pos, target);
            updates.push((*tid, icons));
        }
        if updates.is_empty() {
            if multi {
                self.set_status(ctx, crate::i18n::trc("所选节点没有可移动的图标"));
            }
            return;
        }
        let changed = updates.len();
        self.push_undo();
        for (tid, icons) in updates {
            if let Some(n) = self.map.find_mut(tid) {
                n.icons = icons;
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已调整 {} 个节点的图标顺序", changed)
            } else {
                crate::i18n::trc("已调整图标顺序").to_string()
            },
        );
    }

    /// 清除节点上的全部图标（T36/T47/E-01：只读拒绝；无图标时不产生撤销/时间更新）。
    /// 明确多选时清除全部选中节点的图标（已为空的节点跳过），一次撤销。
    pub(crate) fn clear_node_icons(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("清除节点图标")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let changed: Vec<NodeId> = targets
            .iter()
            .copied()
            .filter(|tid| {
                self.map
                    .find(*tid)
                    .map(|n| !n.icons.is_empty())
                    .unwrap_or(false)
            })
            .collect();
        if changed.is_empty() {
            if multi {
                self.set_status(ctx, crate::i18n::trc("选中的节点均无图标"));
            }
            return;
        }
        let count = changed.len();
        self.push_undo();
        for tid in changed {
            if let Some(n) = self.map.find_mut(tid) {
                n.icons.clear();
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已清除 {} 个节点图标", count)
            } else {
                crate::i18n::trc("已清除节点图标").to_string()
            },
        );
    }

    /// 选择并导入一个用户自定义图标（T37）；通过文件对话框选择位图文件。
    ///
    /// 只读模式拒绝；取消选择无副作用。明确多选时导入后添加到全部缺少该图标的选中节点。
    pub(crate) fn import_custom_icon_dialog(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入自定义图标")) {
            return;
        }
        let Some(path) = crate::platform::pick_file(
            crate::i18n::trc("导入自定义图标"),
            crate::icons::CUSTOM_ICON_EXTS,
        ) else {
            return;
        };
        self.import_custom_icon_file(&path, ctx);
    }

    /// 导入自定义图标并添加到当前明确选区的节点（T37；E-01 多选批量）。
    ///
    /// - 已保存文档：校验后复制到 `<地图目录>/icons/`，不改用户原件；
    /// - 未保存文档：暂存内存，保存时写入 `icons/` 并把引用改写为 `user:<文件名>`；
    /// - 同名不同内容自动改名、不覆盖；只接受位图，拒绝 SVG/脚本/超大文件；
    /// - 只读模式拒绝；明确多选时添加到所有尚未含该图标的选中节点，一次撤销；
    ///   全部已有或没有选中节点时不产生撤销/时间更新。
    pub(crate) fn import_custom_icon_file(&mut self, path: &Path, ctx: &Context) -> Option<String> {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入自定义图标")) {
            return None;
        }
        let targets = self.selected_ids();
        if targets.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先选择要添加自定义图标的节点"));
            return None;
        }
        let multi = targets.len() > 1;
        let base = self.map_base_dir();
        match crate::icons::import_custom_icon(base.as_deref(), path) {
            Ok(imported) => {
                let code = imported.code.clone();
                let changed: Vec<NodeId> = targets
                    .iter()
                    .copied()
                    .filter(|tid| {
                        self.map
                            .find(*tid)
                            .map(|n| {
                                !n.icons
                                    .iter()
                                    .any(|existing| crate::icons::same_icon(existing, &code))
                            })
                            .unwrap_or(false)
                    })
                    .collect();
                if changed.is_empty() {
                    self.set_status(
                        ctx,
                        if multi {
                            crate::ui_fmt!(
                                "已导入自定义图标：{}（{}；选中节点均已有此图标）",
                                imported.name,
                                imported.state.label()
                            )
                        } else {
                            crate::ui_fmt!(
                                "已导入自定义图标：{}（{}；当前节点已有此图标）",
                                imported.name,
                                imported.state.label()
                            )
                        },
                    );
                    return Some(code);
                }
                let count = changed.len();
                self.push_undo();
                for tid in changed {
                    if let Some(n) = self.map.find_mut(tid) {
                        n.icons.push(code.clone());
                    }
                }
                self.touch();
                self.set_status(
                    ctx,
                    if multi {
                        crate::ui_fmt!(
                            "已导入自定义图标：{}（{}）并添加到 {} 个选中节点（可撤销）",
                            imported.name,
                            imported.state.label(),
                            count
                        )
                    } else {
                        crate::ui_fmt!(
                            "已导入自定义图标：{}（{}）并添加到当前节点（可撤销）",
                            imported.name,
                            imported.state.label()
                        )
                    },
                );
                Some(code)
            }
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("导入自定义图标失败：{e}"));
                None
            }
        }
    }

    /// 设置节点背景色（`None` 恢复主题默认）。T47 只读拒绝；颜色未变化不写撤销/时间。
    /// E-01：目标节点属于明确多选时作用于全部选中节点，一次撤销。
    pub(crate) fn set_node_background(&mut self, id: NodeId, hex: Option<&str>, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点背景")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let next = hex.map(str::to_string);
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            n.background = next.clone();
        });
        if updates.is_empty() {
            self.set_status(
                ctx,
                if multi {
                    crate::i18n::trc("所选节点背景色未变化")
                } else {
                    crate::i18n::trc("节点背景色未变化")
                },
            );
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点背景色", changed)
            } else {
                crate::i18n::trc("已更新节点背景色").to_string()
            },
        );
    }

    /// 批量设置当前选区所有节点的背景色（`None` 恢复主题默认）；一次撤销记录（T09）。
    /// T47：只读模式拒绝；只有至少一个节点真实变化时才写入撤销与时间戳（T41）。
    pub(crate) fn set_selected_background(&mut self, hex: Option<&str>, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("批量修改节点背景")) {
            return;
        }
        let ids = self.selected_ids();
        if ids.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先选择节点"));
            return;
        }
        let next = hex.map(str::to_string);
        let changed = ids.iter().any(|id| {
            self.map
                .find(*id)
                .map(|n| n.background != next)
                .unwrap_or(false)
        });
        if !changed {
            self.set_status(ctx, crate::i18n::trc("所选节点背景色未变化"));
            return;
        }
        self.push_undo();
        for id in &ids {
            if let Some(n) = self.map.find_mut(*id) {
                n.background = next.clone();
            }
        }
        self.touch();
        if ids.len() == 1 {
            self.set_status(ctx, crate::i18n::trc("已更新节点背景色"));
        } else {
            self.set_status(ctx, crate::ui_fmt!("已更新 {} 个节点背景色", ids.len()));
        }
    }

    /// 设置节点文字色（`None` 自动反色）。T47 只读拒绝；颜色未变化不写撤销/时间。
    /// E-01：目标节点属于明确多选时作用于全部选中节点，一次撤销。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口（实际面板走 update_node_look）
    pub(crate) fn set_node_color(&mut self, id: NodeId, hex: Option<&str>, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点文字颜色")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let next = hex.map(str::to_string);
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            n.color = next.clone();
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点文字色未变化"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点文字色", changed)
            } else {
                crate::i18n::trc("已更新节点文字色").to_string()
            },
        );
    }

    /// 开关或修改节点云框。T47 只读拒绝；无变化不写撤销/时间。
    /// E-01：目标节点属于明确多选时作用于全部选中节点（统一为同一云框状态），一次撤销。
    pub(crate) fn set_node_cloud(&mut self, id: NodeId, cloud: Option<String>, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点云框")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            if cloud.is_none() {
                // 关闭云框时同步清掉形状，避免残留形状在重新开启时意外生效
                n.cloud_shape = None;
            }
            n.cloud = cloud.clone();
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点云框未变化"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点云框", changed)
            } else {
                crate::i18n::trc("已更新节点云框").to_string()
            },
        );
    }

    /// 更新节点字体样式（T47 只读拒绝；样式实际未变化时不写撤销/时间）。
    /// E-01：目标节点属于明确多选时对全部选中节点应用同一闭包，一次撤销。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn update_node_font(
        &mut self,
        id: NodeId,
        mut f: impl FnMut(&mut NodeFont),
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点字体")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            let mut font = n.font.clone().unwrap_or_default();
            f(&mut font);
            n.font = if font.name.is_none() && font.size.is_none() && !font.bold && !font.italic {
                None
            } else {
                Some(font)
            };
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点字体未变化"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点的字体", changed)
            } else {
                crate::i18n::trc("已更新节点字体").to_string()
            },
        );
    }

    /// 重置节点字体样式为默认（T47 只读拒绝；已无字体时不写撤销/时间）。
    /// E-01：目标节点属于明确多选时重置全部选中节点的字体，一次撤销。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn clear_node_font(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("清除节点字体")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            n.font = None;
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点字体已是默认"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已清除 {} 个节点的字体", changed)
            } else {
                crate::i18n::trc("已恢复默认字体").to_string()
            },
        );
    }

    /// 更新节点连线样式（T47 只读拒绝；样式实际未变化时不写撤销/时间）。
    /// E-01：目标节点属于明确多选时对全部选中节点应用同一闭包，一次撤销。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn update_node_edge(
        &mut self,
        id: NodeId,
        mut f: impl FnMut(&mut EdgeStyle),
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改分支连线样式")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            let mut edge = n.edge.clone().unwrap_or_default();
            f(&mut edge);
            n.edge = if edge.color.is_none()
                && edge.style.is_none()
                && edge.width.is_none()
                && edge.dash.is_none()
            {
                None
            } else {
                Some(edge)
            };
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点连线样式未变化"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点的连线样式", changed)
            } else {
                crate::i18n::trc("已更新连线样式").to_string()
            },
        );
    }

    /// 清除节点连线样式（T47 只读拒绝；已无连线样式时不写撤销/时间）。
    /// E-01：目标节点属于明确多选时清除全部选中节点的连线样式，一次撤销。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn clear_node_edge(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("清除分支连线样式")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            n.edge = None;
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点连线样式已是默认"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已清除 {} 个节点的连线样式", changed)
            } else {
                crate::i18n::trc("已恢复默认连线样式").to_string()
            },
        );
    }

    /// 通用节点外观修改（T32/T35/T47；E-01 多选批量）：合并为一条撤销记录。
    ///
    /// 只读模式先由 `ensure_writable` 拦截；目标节点属于明确多选时对所有选中节点应用
    /// 同一闭包（一次撤销/一次 touch）。先在副本上应用修改并比较外观快照：无真实变化时
    /// 不写入撤销、不清空重做、不更新 T41 时间戳，也不触发 T23 过滤刷新。
    pub(crate) fn update_node_look(
        &mut self,
        id: NodeId,
        msg: &str,
        ctx: &Context,
        f: impl FnMut(&mut Node),
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点外观")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, f);
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点外观未变化"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点外观", changed)
            } else {
                msg.to_string()
            },
        );
    }

    /// 一键重置节点外观（T32/T47；E-01 多选批量）：清空颜色、背景、形状、字体、云框、连线、
    /// 最大宽度/折行、内边距与边框；保留文字、链接、备注、属性、图标与箭头。
    /// 只读模式拒绝；已是默认外观时不写撤销/时间。明确多选时作用于全部选中节点，一次撤销。
    pub(crate) fn reset_node_appearance(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("重置节点外观")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let changed: Vec<NodeId> = targets
            .iter()
            .copied()
            .filter(|tid| {
                self.map
                    .find(*tid)
                    .map(theme::node_has_custom_appearance)
                    .unwrap_or(false)
            })
            .collect();
        if changed.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点外观已是默认，无需重置"));
            return;
        }
        let count = changed.len();
        self.push_undo();
        for tid in changed {
            if let Some(n) = self.map.find_mut(tid) {
                theme::clear_node_appearance(n);
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已重置 {} 个节点外观", count)
            } else {
                crate::i18n::trc("已重置节点外观").to_string()
            },
        );
    }

    /// E-01：按副本差异提交批量外观更新（一次撤销、一次 touch）。
    fn commit_appearance_updates(&mut self, updates: Vec<(NodeId, NodeAppearance)>) -> usize {
        let changed = updates.len();
        if changed == 0 {
            return 0;
        }
        self.push_undo();
        for (id, appearance) in updates {
            if let Some(n) = self.map.find_mut(id) {
                let _ = appearance.apply_to(n);
            }
        }
        self.touch();
        changed
    }

    // -----------------------------------------------------------------------
    // 格式刷与按层级规则（T33）
    // -----------------------------------------------------------------------

    /// 复制指定节点的外观到格式刷（T33）。
    ///
    /// 只读取节点外观快照，不修改文档，因此只读模式下仍可复制；
    /// 不包含文字、链接、备注、图标、属性与箭头，也不会清空撤销/重做栈。
    pub(crate) fn copy_node_style(&mut self, id: NodeId, ctx: &Context) -> bool {
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未复制样式"));
            return false;
        };
        let appearance = NodeAppearance::capture(node);
        let source_depth = self.map.depth_of(id).unwrap_or(0);
        let title = node
            .text
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(16)
            .collect::<String>();
        let source_label = if title.is_empty() {
            crate::i18n::trc("（空节点）").to_string()
        } else {
            title
        };
        self.style_brush = Some(StyleBrush {
            source_label: source_label.clone(),
            source_depth,
            appearance,
        });
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已复制样式：{source_label}（选择目标节点后套用；不影响文字/链接/备注）"
            ),
        );
        true
    }

    /// 清除已复制的格式刷（T33）；不影响文档。
    pub(crate) fn clear_style_brush(&mut self, ctx: &Context) {
        // T47：只读模式阻止清除格式刷瞬态（与套用一致；退出只读后可清除）。
        if !self.ensure_writable(ctx, crate::i18n::trc("取消格式刷")) {
            return;
        }
        if self.style_brush.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消格式刷"));
        }
    }

    /// 当前格式刷可作用的目标节点（T33）。
    ///
    /// 目标严格来自当前明确选区：`level_only` 为 true 时再按来源节点所在层级筛选，
    /// 不会扩展到未选中的兄弟、后代或过滤隐藏节点。
    pub(crate) fn style_brush_targets(&self, level_only: bool) -> Vec<NodeId> {
        let Some(brush) = &self.style_brush else {
            return Vec::new();
        };
        self.selected_ids()
            .into_iter()
            .filter(|id| {
                if self.map.find(*id).is_none() {
                    return false;
                }
                !level_only || self.map.depth_of(*id) == Some(brush.source_depth)
            })
            .collect()
    }

    /// 把已复制的样式套用到当前明确选区（T33）；`level_only` 时只套用同层级。
    ///
    /// 一次操作最多产生一条撤销记录；没有真实变化时不写撤销、不更新时间戳；
    /// 只读模式由 `ensure_writable` 拦截。只修改 T32/T35 外观字段，
    /// 文字、链接、备注、富文本、属性、图标、箭头与 CREATED 均保持不变。
    pub(crate) fn apply_style_to_selected(&mut self, ctx: &Context, level_only: bool) -> usize {
        let what = if level_only {
            crate::i18n::trc("按层级套用格式刷")
        } else {
            crate::i18n::trc("套用格式刷")
        };
        if !self.ensure_writable(ctx, what) {
            return 0;
        }
        let Some(brush) = self.style_brush.clone() else {
            self.set_status(
                ctx,
                crate::i18n::trc("尚未复制样式：请先在样式面板点击“复制样式”"),
            );
            return 0;
        };
        let targets = self.style_brush_targets(level_only);
        if targets.is_empty() {
            self.set_status(
                ctx,
                if level_only {
                    crate::ui_fmt!(
                        "当前选区中没有与来源同层级（第 {} 层）的节点，未修改",
                        brush.source_depth + 1
                    )
                } else {
                    crate::i18n::trc("请先明确选中要套用样式的节点").to_string()
                },
            );
            return 0;
        }
        // 先计算真正会变化的节点：样式已一致时不产生撤销/时间戳更新。
        let mut changed: Vec<NodeId> = Vec::new();
        for id in targets {
            if let Some(node) = self.map.find(id) {
                if NodeAppearance::capture(node) != brush.appearance {
                    changed.push(id);
                }
            }
        }
        if changed.is_empty() {
            self.set_status(
                ctx,
                crate::i18n::trc("样式未变化：目标节点与格式刷样式一致"),
            );
            return 0;
        }
        self.push_undo();
        for id in &changed {
            if let Some(node) = self.map.find_mut(*id) {
                brush.appearance.apply_to(node);
            }
        }
        self.touch();
        let n = changed.len();
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已将样式套用到 {n} 个节点{}（可撤销）",
                if level_only {
                    crate::i18n::trc("（按层级）")
                } else {
                    ""
                }
            ),
        );
        n
    }

    /// 批量清除当前明确选区中所有节点的自定义外观（T33）。
    ///
    /// 只作用于当前选中的节点，不扩展到兄弟/后代或过滤隐藏节点；一次撤销；
    /// 保留文字、链接、备注、富文本、属性、图标与箭头；只读模式拒绝；没有变化时不写撤销。
    pub(crate) fn clear_selected_appearance(&mut self, ctx: &Context) -> usize {
        if !self.ensure_writable(ctx, crate::i18n::trc("批量清除节点外观")) {
            return 0;
        }
        let targets = self.selected_ids();
        if targets.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先明确选中要清除外观的节点"));
            return 0;
        }
        let changed: Vec<NodeId> = targets
            .into_iter()
            .filter(|id| {
                self.map
                    .find(*id)
                    .map(theme::node_has_custom_appearance)
                    .unwrap_or(false)
            })
            .collect();
        if changed.is_empty() {
            self.set_status(ctx, crate::i18n::trc("选中节点的外观已是默认，无需清除"));
            return 0;
        }
        self.push_undo();
        for id in &changed {
            if let Some(node) = self.map.find_mut(*id) {
                theme::clear_node_appearance(node);
            }
        }
        self.touch();
        let n = changed.len();
        self.set_status(
            ctx,
            crate::ui_fmt!("已清除 {n} 个选中节点的自定义外观（可撤销）"),
        );
        n
    }

    /// 添加一条从 `from` 指向 `to` 的跨分支箭头链接。
    pub(crate) fn add_arrowlink(&mut self, from: NodeId, to: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("创建箭头链接")) {
            return;
        }
        if from == to {
            self.set_status(ctx, crate::i18n::trc("不能将节点链接到自身"));
            return;
        }
        let exists = self
            .map
            .find(from)
            .map(|n| n.arrowlinks.iter().any(|a| a.target == Some(to)))
            .unwrap_or(false);
        if exists {
            self.set_status(ctx, crate::i18n::trc("这两个节点之间已有箭头链接"));
            return;
        }
        self.push_undo();
        // T39：目标节点需要稳定的文件内 ID；缺失时分配（保存前由 emitted_ids 保证写出）。
        let destination = self
            .map
            .ensure_file_id(to)
            .unwrap_or_else(|| format!("ID_{to}"));
        if let Some(n) = self.map.find_mut(from) {
            n.arrowlinks.push(ArrowLink {
                destination,
                target: Some(to),
                start_arrow: Some("None".to_string()),
                end_arrow: Some("Default".to_string()),
                color: None,
                extra_attrs: Vec::new(),
            });
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已添加跨分支箭头链接"));
    }

    pub(crate) fn remove_arrowlink(&mut self, from: NodeId, index: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除箭头链接")) {
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(from) {
            if index < n.arrowlinks.len() {
                n.arrowlinks.remove(index);
            }
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已删除箭头链接"));
    }

    // -----------------------------------------------------------------------
    // 自定义属性编辑（T40）
    // -----------------------------------------------------------------------

    /// 设置单个节点的属性键值（T40）。
    ///
    /// 键去除首尾空白且不能为空；值保持原样；实际发生变化才产生一次撤销。
    /// 重名策略由 `policy` 决定：覆盖（保留首处位置并合并重复项）或追加（允许重名）。
    pub(crate) fn set_node_attribute(
        &mut self,
        id: NodeId,
        key: &str,
        value: &str,
        policy: AttributeDuplicatePolicy,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未修改属性"));
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_set(&mut preview, key, value, policy) {
            self.set_status(ctx, crate::i18n::trc("属性未变化，未修改"));
            return;
        }
        if let Some(msg) = self.attribute_assignment_error(key, value) {
            self.set_status(ctx, crate::i18n::trc(msg));
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已设置属性「{key}」"));
    }

    /// 按行编辑属性（T40）：仅修改该行的键值，不合并其它同名项；失败不产生撤销。
    pub(crate) fn edit_node_attribute(
        &mut self,
        id: NodeId,
        index: usize,
        key: &str,
        value: &str,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑节点属性")) {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未修改属性"));
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_update_at(&mut preview, index, key, value) {
            self.set_status(ctx, crate::i18n::trc("属性未变化或行已不存在，未修改"));
            return;
        }
        if let Some(msg) = self.attribute_assignment_error(key, value) {
            self.set_status(ctx, crate::i18n::trc(msg));
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.attr_editor.edit_index = None;
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已更新属性「{key}」"));
    }

    /// 调整节点属性行的顺序（`delta < 0` 上移，`delta > 0` 下移；T40）。
    pub(crate) fn move_node_attribute(
        &mut self,
        id: NodeId,
        index: usize,
        delta: isize,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("调整属性顺序")) {
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未修改属性"));
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_move(&mut preview, index, delta) {
            self.set_status(ctx, crate::i18n::trc("无法移动该属性行"));
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已调整属性顺序"));
    }

    /// 删除节点的一行属性（T40；“删”按钮与属性行下标对应）。
    pub(crate) fn remove_node_attribute(&mut self, id: NodeId, index: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除节点属性")) {
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未修改属性"));
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_remove_at(&mut preview, index) {
            self.set_status(ctx, crate::i18n::trc("属性行已不存在，未修改"));
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.attr_editor.edit_index = None;
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已删除属性"));
    }

    /// 删除节点的某个属性键的全部同名行（T40；返回删除数量，不改动其它键）。
    pub(crate) fn remove_node_attributes_by_key(&mut self, id: NodeId, key: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除同名节点属性")) {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未修改属性"));
            return;
        };
        let mut preview = node.attributes.clone();
        if apply_attribute_remove_key(&mut preview, key) == 0 {
            self.set_status(ctx, crate::i18n::trc("没有同名属性可删除，未修改"));
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.attr_editor.edit_index = None;
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已删除全部同名属性「{key}」"));
    }

    /// 批量赋值：把属性键值应用到当前选区的全部节点，一次撤销（T40/T09）。
    ///
    /// 只处理明确选中的节点；按重名策略执行，未发生变化的节点不重复写入。
    pub(crate) fn assign_attribute_to_selected(
        &mut self,
        key: &str,
        value: &str,
        policy: AttributeDuplicatePolicy,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("批量赋值属性")) {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        let ids = self.selected_ids();
        if ids.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先选择要赋值的节点"));
            return;
        }
        if let Some(msg) = self.attribute_assignment_error(key, value) {
            self.set_status(ctx, crate::i18n::trc(msg));
            return;
        }
        // 先在副本上计算每个节点的新属性列表，避免部分写入或“无变化也产生撤销”。
        let mut plans: Vec<(NodeId, Vec<(String, String)>)> = Vec::new();
        let mut unchanged = 0usize;
        for id in &ids {
            let Some(node) = self.map.find(*id) else {
                continue;
            };
            let mut preview = node.attributes.clone();
            if apply_attribute_set(&mut preview, key, value, policy) {
                plans.push((*id, preview));
            } else {
                unchanged += 1;
            }
        }
        if plans.is_empty() {
            self.set_status(ctx, crate::i18n::trc("所选节点的属性均未变化，未修改"));
            return;
        }
        let changed = plans.len();
        self.push_undo();
        for (id, attributes) in plans {
            if let Some(node) = self.map.find_mut(id) {
                node.attributes = attributes;
            }
        }
        self.touch();
        let extra = if unchanged > 0 {
            crate::ui_fmt!("（{unchanged} 个节点未变化）")
        } else {
            String::new()
        };
        self.set_status(
            ctx,
            crate::ui_fmt!("已为 {changed} 个节点赋值属性「{key}」{extra}"),
        );
    }

    // -----------------------------------------------------------------------
    // 属性注册表与属性管理器（N-04）
    // -----------------------------------------------------------------------

    /// 校验属性键值是否满足注册表限制；不满足时返回中文错误说明（未修改任何内容）。
    fn attribute_assignment_error(&self, key: &str, value: &str) -> Option<&'static str> {
        let registry = &self.map.attribute_registry;
        if registry.restricted && !self.attribute_name_known(key) {
            return Some("属性名受注册表限制，未登记的名称不可使用");
        }
        if let Some(allowed) = registry.allowed_values(key) {
            if !allowed.iter().any(|v| v == value) {
                return Some("属性值不在允许值列表中，未修改");
            }
        }
        None
    }

    /// 属性名是否已登记或已出现在节点属性中（FreeMind 会在内存注册节点上的属性名）。
    fn attribute_name_known(&self, name: &str) -> bool {
        if self.map.attribute_registry.entry(name).is_some() {
            return true;
        }
        let mut found = false;
        self.map.for_each(|n| {
            if n.attributes.iter().any(|(k, _)| k == name) {
                found = true;
            }
        });
        found
    }

    /// 收集当前地图已知的属性名（注册表条目 + 节点属性名），去重排序供管理器显示。
    pub(crate) fn attribute_registry_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .map
            .attribute_registry
            .entries
            .iter()
            .map(|e| e.name.clone())
            .collect();
        self.map.for_each(|n| {
            for (k, _) in &n.attributes {
                if !names.contains(k) {
                    names.push(k.clone());
                }
            }
        });
        names.sort();
        names.dedup();
        names
    }

    /// 收集节点上某个属性名已使用的全部取值（去重排序；用于切换受限时初始化允许值）。
    fn attribute_values_in_nodes(&self, name: &str) -> Vec<String> {
        let mut values: Vec<String> = Vec::new();
        self.map.for_each(|n| {
            for (k, v) in &n.attributes {
                if k == name && !values.contains(v) {
                    values.push(v.clone());
                }
            }
        });
        values.sort();
        values
    }

    /// 打开属性管理器窗口（N-04）。
    pub(crate) fn open_attribute_manager(&mut self) {
        self.attr_editor.manager.open = true;
    }

    /// 设置节点属性表显示模式：`extended`（全部）/ `selected`（仅可见）/ `hide`。
    pub(crate) fn set_attribute_view_mode(&mut self, mode: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let mode = match mode {
            crate::model::AttributeRegistry::SHOW_ALL => crate::model::AttributeRegistry::SHOW_ALL,
            crate::model::AttributeRegistry::SHOW_SELECTED => {
                crate::model::AttributeRegistry::SHOW_SELECTED
            }
            crate::model::AttributeRegistry::SHOW_HIDE => {
                crate::model::AttributeRegistry::SHOW_HIDE
            }
            _ => return,
        };
        if self.map.attribute_registry.show_attributes == mode {
            self.set_status(ctx, crate::i18n::trc("属性表显示模式未变化"));
            return;
        }
        self.push_undo();
        self.map.attribute_registry.show_attributes = mode.to_string();
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已切换属性表显示模式"));
    }

    /// 设置属性表字号（6–24；写入 `<attribute_registry FONT_SIZE>`）。
    pub(crate) fn set_attribute_registry_font_size(&mut self, size: i32, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        if !(6..=24).contains(&size) {
            self.set_status(ctx, crate::i18n::trc("属性字号须在 6–24 之间，未修改"));
            return;
        }
        if self.map.attribute_registry.font_size == size {
            return;
        }
        self.push_undo();
        self.map.attribute_registry.font_size = size;
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已更新属性字号"));
    }

    /// 设置全局“限制属性名集合”（对应 `<attribute_registry RESTRICTED="true">`）。
    pub(crate) fn set_attribute_registry_restricted(&mut self, restricted: bool, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        if self.map.attribute_registry.restricted == restricted {
            return;
        }
        self.push_undo();
        self.map.attribute_registry.restricted = restricted;
        self.touch();
        self.set_status(
            ctx,
            if restricted {
                crate::i18n::trc("已开启属性名限制")
            } else {
                crate::i18n::trc("已关闭属性名限制")
            },
        );
    }

    /// 添加一个属性名条目（默认可见，便于在“仅可见属性”模式下使用；已有同名条目则拒绝）。
    pub(crate) fn add_attribute_registry_entry(&mut self, name: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let name = name.trim();
        if name.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        if self.map.attribute_registry.entry(name).is_some() {
            self.set_status(ctx, crate::i18n::trc("该属性名已存在"));
            return;
        }
        let values = self.attribute_values_in_nodes(name);
        self.push_undo();
        let entry = self.map.attribute_registry.ensure_entry(name);
        entry.visible = true;
        entry.values = values;
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已添加属性名"));
    }

    /// 设置某个属性名在“仅可见属性”模式下是否显示（不存在则创建条目）。
    pub(crate) fn set_attribute_entry_visible(&mut self, name: &str, visible: bool, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if self
            .map
            .attribute_registry
            .entry(name)
            .map(|e| e.visible == visible)
            .unwrap_or(false)
        {
            return;
        }
        let values = if self.map.attribute_registry.entry(name).is_none() {
            self.attribute_values_in_nodes(name)
        } else {
            Vec::new()
        };
        self.push_undo();
        let entry = self.map.attribute_registry.ensure_entry(name);
        entry.visible = visible;
        if !values.is_empty() && entry.values.is_empty() {
            entry.values = values;
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已更新属性可见性"));
    }

    /// 设置某个属性名是否限制取值集合（开启时若条目为空则用节点上已有值初始化允许值）。
    pub(crate) fn set_attribute_entry_restricted(
        &mut self,
        name: &str,
        restricted: bool,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if self
            .map
            .attribute_registry
            .entry(name)
            .map(|e| e.restricted == restricted)
            .unwrap_or(false)
        {
            return;
        }
        // FreeMind 在内存中始终把节点已有属性值登记到注册表；开启取值限制时合并节点
        // 上的已有值，避免把旧文件已使用的值误判为“不允许”。
        let values = if restricted {
            self.attribute_values_in_nodes(name)
        } else {
            Vec::new()
        };
        self.push_undo();
        let entry = self.map.attribute_registry.ensure_entry(name);
        entry.restricted = restricted;
        if restricted {
            for value in values {
                if !entry.values.contains(&value) {
                    entry.values.push(value);
                }
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if restricted {
                crate::i18n::trc("已开启允许值限制")
            } else {
                crate::i18n::trc("已关闭允许值限制")
            },
        );
    }

    /// 为某个属性名添加允许值（值去首尾空白，空值与重复值拒绝）。
    ///
    /// 与 FreeMind 一样，允许值只在属性名“限制取值”时写回文件；因此向未受限的属性名
    /// 添加允许值时会同时开启“限制值”，并合并节点上已有值，避免已有属性值被误伤。
    pub(crate) fn add_attribute_registry_value(&mut self, name: &str, value: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let name = name.trim();
        let value = value.trim();
        if name.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        if value.is_empty() {
            self.set_status(ctx, crate::i18n::trc("允许值不能为空"));
            return;
        }
        if self
            .map
            .attribute_registry
            .entry(name)
            .map(|e| e.values.iter().any(|v| v == value))
            .unwrap_or(false)
        {
            self.set_status(ctx, crate::i18n::trc("允许值已存在"));
            return;
        }
        let merge_node_values = self
            .map
            .attribute_registry
            .entry(name)
            .map(|e| !e.restricted)
            .unwrap_or(true);
        let node_values = if merge_node_values {
            self.attribute_values_in_nodes(name)
        } else {
            Vec::new()
        };
        self.push_undo();
        let entry = self.map.attribute_registry.ensure_entry(name);
        entry.restricted = true;
        for old in node_values {
            if !entry.values.contains(&old) {
                entry.values.push(old);
            }
        }
        if !entry.values.contains(&value.to_string()) {
            entry.values.push(value.to_string());
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已添加允许值"));
    }

    /// 从某个属性名的允许值列表中移除一个值（不改动节点上已写入的属性值）。
    pub(crate) fn remove_attribute_registry_value(
        &mut self,
        name: &str,
        value: &str,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let exists = self
            .map
            .attribute_registry
            .entry(name)
            .map(|e| e.values.iter().any(|v| v == value))
            .unwrap_or(false);
        if !exists {
            self.set_status(ctx, crate::i18n::trc("允许值不存在"));
            return;
        }
        self.push_undo();
        if let Some(entry) = self.map.attribute_registry.entry_mut(name) {
            entry.values.retain(|v| v != value);
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已移除允许值"));
    }

    /// 重命名属性名：同步重命名注册表条目与所有节点上的同名属性（一次撤销）。
    pub(crate) fn rename_attribute_registry_entry(&mut self, old: &str, new: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let old = old.trim();
        let new = new.trim();
        if new.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        if old == new {
            self.set_status(ctx, crate::i18n::trc("属性名未变化"));
            return;
        }
        let has_entry = self.map.attribute_registry.entry(old).is_some();
        let mut node_count = 0usize;
        let mut new_name_exists = false;
        self.map.for_each(|n| {
            for (k, _) in &n.attributes {
                if k == old {
                    node_count += 1;
                }
                if k == new {
                    new_name_exists = true;
                }
            }
        });
        if !has_entry && node_count == 0 {
            self.set_status(ctx, crate::i18n::trc("属性名不存在"));
            return;
        }
        if self.map.attribute_registry.entry(new).is_some() || new_name_exists {
            self.set_status(ctx, crate::i18n::trc("新属性名已存在，未重命名"));
            return;
        }
        self.push_undo();
        if let Some(pos) = self
            .map
            .attribute_registry
            .entries
            .iter()
            .position(|e| e.name == old)
        {
            self.map.attribute_registry.entries[pos].name = new.to_string();
        }
        fn rename_in(node: &mut Node, old: &str, new: &str) {
            for (k, _) in &mut node.attributes {
                if k == old {
                    *k = new.to_string();
                }
            }
            for c in &mut node.children {
                rename_in(c, old, new);
            }
        }
        rename_in(&mut self.map.root, old, new);
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已重命名属性名及其节点属性"));
    }

    /// 删除属性名：移除注册表条目并删除所有节点上的同名属性（匹配 FreeMind 删除属性名行为）。
    pub(crate) fn remove_attribute_registry_entry(&mut self, name: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let name = name.trim();
        if name.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        let has_entry = self.map.attribute_registry.entry(name).is_some();
        let mut node_count = 0usize;
        self.map.for_each(|n| {
            node_count += n.attributes.iter().filter(|(k, _)| k == name).count();
        });
        if !has_entry && node_count == 0 {
            self.set_status(ctx, crate::i18n::trc("属性名不存在"));
            return;
        }
        self.push_undo();
        self.map
            .attribute_registry
            .entries
            .retain(|e| e.name != name);
        fn remove_in(node: &mut Node, name: &str) {
            node.attributes.retain(|(k, _)| k != name);
            for c in &mut node.children {
                remove_in(c, name);
            }
        }
        remove_in(&mut self.map.root, name);
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已删除属性名及其节点属性"));
    }

    pub(crate) fn do_undo(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("撤销")) {
            return;
        }
        if let Some(prev) = self.undo.pop() {
            // T22：当前地图若含搜索临时展开，进入重做栈前先还原为搜索前折叠状态。
            let mut current = std::mem::replace(&mut self.map, prev);
            self.restore_search_folds_in_map(&mut current);
            let _ = current.clear_filter_visibility();
            // T70：重做栈同样保存增量快照（`current` 已还原搜索折叠并清除过滤隐藏）。
            self.redo.push_from(&current, &[]);
            // 搜索仍开启时保持当前搜索命中的临时展开显示。
            self.reapply_search_folds();
            // T41：撤销恢复旧快照时不得改写时间戳，只同步基线。
            self.touch_without_time_sync();
            self.editing = None;
            self.fix_selection();
            self.set_status(ctx, crate::i18n::trc("已撤销"));
        }
    }

    pub(crate) fn do_redo(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("重做")) {
            return;
        }
        if let Some(next) = self.redo.pop() {
            let mut current = std::mem::replace(&mut self.map, next);
            self.restore_search_folds_in_map(&mut current);
            let _ = current.clear_filter_visibility();
            // T70：撤销栈同样保存增量快照（`current` 已还原搜索折叠并清除过滤隐藏）。
            self.undo.push_from(&current, &[]);
            self.reapply_search_folds();
            self.touch_without_time_sync();
            self.editing = None;
            self.fix_selection();
            self.set_status(ctx, crate::i18n::trc("已重做"));
        }
    }

    pub(crate) fn open_note_editor(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑备注与链接")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let node = self.map.find(id);
        let note = node.and_then(|n| n.note.clone()).unwrap_or_default();
        let link = node.and_then(|n| n.link.clone()).unwrap_or_default();
        self.rich_editor = None;
        self.note_editor = Some(NoteEditor {
            id,
            buf: note,
            link,
            confirm_lossy: false,
        });
    }

    /// 判断本次备注文本改动是否会丢失备注里的富文本/列表/链接等格式（T02）。
    pub(crate) fn note_edit_loses_formatting(&self, id: NodeId, new_note: &str) -> bool {
        let Some(n) = self.map.find(id) else {
            return false;
        };
        if n.note.as_deref().unwrap_or("") == new_note {
            return false;
        }
        n.note_html
            .as_deref()
            .map(crate::rich::html_body_has_formatting)
            .unwrap_or(false)
    }

    /// 应用备注与链接编辑。
    ///
    /// 当备注文本改动会丢失富文本格式且 `allow_lossy` 为 false 时，不做任何修改并返回 false；
    /// 由界面先提示用户确认。标题富文本 `rich_html` 不会在这里被触碰（T02）。
    pub(crate) fn apply_note_edit(
        &mut self,
        id: NodeId,
        buf: &str,
        link: &str,
        allow_lossy: bool,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("保存备注与链接")) {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.note_editor = None;
            return true;
        };
        let old_note = node.note.clone().unwrap_or_default();
        let old_html = node.note_html.clone();
        let changed = buf != old_note;
        let lossy = changed
            && old_html
                .as_deref()
                .map(crate::rich::html_body_has_formatting)
                .unwrap_or(false);
        if lossy && !allow_lossy {
            return false;
        }
        // 备注已通过弹窗保存：作废常驻面板里同一节点的旧草稿，避免之后被旧内容覆盖。
        self.note_panel.drafts.remove(&id);
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            if changed {
                if buf.trim().is_empty() {
                    n.note = None;
                    n.note_html = None;
                } else {
                    n.note = Some(buf.to_string());
                    // 保留原 <head>/外框；正文按纯文本重建（用户已确认时会丢失正文格式）
                    n.note_html = old_html.as_deref().map(|raw| {
                        crate::rich::rebuild_html(Some(raw), &crate::rich::plain_to_note_body(buf))
                    });
                }
            }
            let l = link.trim().to_string();
            n.link = if l.is_empty() { None } else { Some(l) };
        }
        self.touch();
        self.note_editor = None;
        self.set_status(ctx, crate::i18n::trc("备注/链接已更新"));
        true
    }

    /// 重命名 / F2：富文本节点打开富文本对话框，普通节点走内联编辑。
    pub(crate) fn edit_node(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑节点")) {
            return;
        }
        let is_rich = self
            .map
            .find(id)
            .map(|n| n.rich_html.is_some())
            .unwrap_or(false);
        if is_rich {
            self.open_rich_editor(id, ctx);
        } else {
            let prev_dirty = self.dirty;
            self.start_edit(id, false, prev_dirty);
        }
    }

    /// 打开富文本编辑对话框。
    pub(crate) fn open_rich_editor(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑富文本")) {
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点不存在"));
            return;
        };
        if self.rich_editor.as_ref().map(|e| e.id) == Some(id) {
            return;
        }
        // 普通节点预填转义后的纯文本；富文本节点只取 <body> 内部标记
        let html = match node.rich_html.as_deref() {
            Some(h) => crate::rich::body_inner(h),
            None => crate::rich::markup_from_plain(&node.text),
        };
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        self.set_primary_selection(id);
        self.note_editor = None;
        self.rich_editor = Some(RichEditor {
            id,
            html,
            status: String::new(),
            pending_images: Vec::new(),
            link_url: String::new(),
        });
    }

    /// 应用富文本编辑器内容：有样式/列表/图片则写 `<richcontent TYPE="NODE">`，否则降级纯文本。
    pub(crate) fn apply_rich_edit(&mut self, id: NodeId, markup: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("保存富文本")) {
            return;
        }
        if self.map.find(id).is_none() {
            self.rich_editor = None;
            return;
        }
        let original = self.map.find(id).and_then(|n| n.rich_html.clone());
        let inner = crate::rich::body_inner(markup);
        let full = crate::rich::rebuild_html(original.as_deref(), &inner);
        let doc = crate::rich::parse_html(&full);
        let plain = crate::rich::html_to_plain(&full);
        // T27：有受支持格式，或正文含表格/未知片段时都保留 richcontent，
        // 不能因为解析器不认识就静默降级成纯文本。
        let has_fmt = crate::rich::has_formatting(&doc)
            || crate::rich::html_body_has_formatting(&full)
            || crate::rich::has_unknown_markup(&full);
        // 记录历史前先保留旧内容
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.text = plain;
            n.rich_html = if has_fmt { Some(full) } else { None };
        }
        self.touch();
        self.rich_editor = None;
        self.set_status(ctx, crate::i18n::trc("已保存富文本"));
    }

    /// 常驻备注面板：节点已保存备注的 `<body>` 内部标记（T28）。
    ///
    /// 有 `note_html` 时直接编辑其正文，保留 `<head>`/`<body>` 外框；
    /// 只有纯文本备注时以转义后的文本作为初始标记。
    pub(crate) fn note_panel_source(&self, id: NodeId) -> Option<String> {
        let node = self.map.find(id)?;
        Some(match node.note_html.as_deref() {
            Some(html) => crate::rich::body_inner(html),
            None => crate::rich::markup_from_plain(node.note.as_deref().unwrap_or("")),
        })
    }

    /// 常驻备注面板：当前节点的编辑缓冲（有草稿用草稿，否则为已保存内容）。
    pub(crate) fn note_panel_markup(&self, id: NodeId) -> Option<String> {
        if let Some(draft) = self.note_panel.drafts.get(&id) {
            return Some(draft.html.clone());
        }
        self.note_panel_source(id)
    }

    /// 常驻备注面板：节点是否因复杂表格或全局只读模式而只读（T28/T47）。
    pub(crate) fn note_panel_read_only(&self, id: NodeId) -> bool {
        if self.prefs.read_only {
            return true;
        }
        let markup = self.note_panel_markup(id).unwrap_or_default();
        crate::rich::html_has_complex_table(&markup)
            || self
                .map
                .find(id)
                .and_then(|n| n.note_html.as_deref())
                .map(crate::rich::html_has_complex_table)
                .unwrap_or(false)
    }

    /// 更新常驻备注面板草稿（按节点 ID 绑定，切换选区时不会串写，T28）。
    ///
    /// 草稿恢复为与已保存内容一致时移除草稿；含复杂表格的备注拒绝写入。
    pub(crate) fn set_note_panel_draft(&mut self, id: NodeId, markup: &str) -> bool {
        // T47：只读模式禁止编辑富文本备注（含插入链接/列表/图片等标记编辑）。
        if self.prefs.read_only {
            return false;
        }
        if self.map.find(id).is_none() {
            return false;
        }
        let saved_complex = self
            .map
            .find(id)
            .and_then(|n| n.note_html.as_deref())
            .map(crate::rich::html_has_complex_table)
            .unwrap_or(false);
        if saved_complex || crate::rich::html_has_complex_table(markup) {
            return false;
        }
        let source = self.note_panel_source(id).unwrap_or_default();
        if source == markup {
            self.note_panel.drafts.remove(&id);
        } else {
            self.note_panel.drafts.insert(
                id,
                NotePanelDraft {
                    html: markup.to_string(),
                    dirty: true,
                },
            );
        }
        true
    }

    /// 取消常驻备注面板中指定节点的未保存修改（恢复为节点已保存备注，T28）。
    pub(crate) fn cancel_note_panel_edit(&mut self, id: NodeId, ctx: &Context) {
        self.note_panel.drafts.remove(&id);
        self.note_panel.status = crate::i18n::trc("已取消未保存的备注修改").to_string();
        self.set_status(ctx, crate::i18n::trc("已取消未保存的备注修改"));
    }

    /// 应用常驻备注面板的富文本编辑（T28）。
    ///
    /// - 仅更新 `note`/`note_html`，不触碰标题 `rich_html` 与 `link`（T02）；
    /// - 保留原备注 `<head>`/`<body>` 外框与未知片段；
    /// - 含复杂表格（合并单元格、嵌套表格等）时只读，直接拒绝且不产生撤销；
    /// - 内容未变化时只清草稿不产生撤销；一次保存只产生一次撤销。
    pub(crate) fn apply_note_panel_edit(
        &mut self,
        id: NodeId,
        markup: &str,
        ctx: &Context,
    ) -> bool {
        // T47：只读模式禁止保存备注写入。
        if !self.ensure_writable(ctx, crate::i18n::trc("保存富文本备注")) {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.note_panel.drafts.remove(&id);
            return false;
        };
        let saved_complex = node
            .note_html
            .as_deref()
            .map(crate::rich::html_has_complex_table)
            .unwrap_or(false);
        if saved_complex || crate::rich::html_has_complex_table(markup) {
            self.note_panel.status = crate::i18n::trc("备注含复杂表格，仅支持只读显示").to_string();
            self.set_status(ctx, crate::i18n::trc("备注含复杂表格，仅支持只读显示"));
            return false;
        }
        let original = node.note_html.clone();
        let inner = crate::rich::body_inner(markup);
        let source = self.note_panel_source(id).unwrap_or_default();
        // 与已保存备注内容相同：不重写（也不产生撤销），只清草稿。
        if inner.trim() == source.trim() {
            self.note_panel.drafts.remove(&id);
            self.note_panel.status = crate::i18n::trc("备注未修改").to_string();
            return true;
        }
        let (new_note, new_html) = if inner.trim().is_empty() {
            (None, None)
        } else {
            let full = crate::rich::rebuild_html(original.as_deref(), &inner);
            // T28：用与 mm 读取备注相同的段落规则重算纯文本，写回时原文与显示一致。
            let plain = crate::mm::note_plain_from_raw(&full);
            let note = if plain.trim().is_empty() {
                None
            } else {
                Some(plain)
            };
            (note, Some(full))
        };
        if node.note == new_note && node.note_html == new_html {
            self.note_panel.drafts.remove(&id);
            self.note_panel.status = crate::i18n::trc("备注未修改").to_string();
            return true;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.note = new_note;
            n.note_html = new_html;
        }
        self.note_panel.drafts.remove(&id);
        self.note_panel.status = crate::i18n::trc("备注已更新（富文本）").to_string();
        self.touch();
        self.set_status(ctx, crate::i18n::trc("备注已更新（富文本）"));
        true
    }

    /// 收起常驻备注面板：丢弃未保存草稿，节点保持已保存内容（T28）。
    pub(crate) fn close_notes_panel(&mut self, ctx: &Context) {
        self.prefs.show_notes_panel = false;
        self.prefs.save();
        // T26/T28：常驻备注面板是全局展开状态；分屏/多标签下收起时丢弃所有文档的
        // 未保存备注草稿（含另一窗格与后台标签页），避免之后重新展开时旧草稿复活。
        for panel in std::iter::once(&mut self.note_panel)
            .chain(self.tabs.entries.iter_mut().map(|e| &mut e.doc.note_panel))
        {
            panel.drafts.clear();
            panel.status.clear();
            panel.link_url.clear();
        }
        self.set_status(
            ctx,
            crate::i18n::trc("已收起备注面板；未保存的备注修改已丢弃"),
        );
    }

    /// 显示/隐藏常驻备注面板（T28）；隐藏时丢弃未保存草稿，重新打开恢复已保存内容。
    pub(crate) fn set_notes_panel_visible(&mut self, visible: bool, ctx: &Context) {
        if self.prefs.show_notes_panel == visible {
            return;
        }
        self.prefs.show_notes_panel = visible;
        self.prefs.save();
        if visible {
            self.note_panel.status.clear();
        } else {
            // T26/T28：隐藏备注面板同样丢弃所有文档（含另一窗格/后台标签页）的草稿。
            for panel in std::iter::once(&mut self.note_panel)
                .chain(self.tabs.entries.iter_mut().map(|e| &mut e.doc.note_panel))
            {
                panel.drafts.clear();
                panel.status.clear();
                panel.link_url.clear();
            }
            self.set_status(
                ctx,
                crate::i18n::trc("已收起备注面板；未保存的备注修改已丢弃"),
            );
        }
    }

    /// 把富文本节点转为纯文本（保留文字回退）。
    pub(crate) fn convert_rich_to_plain(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("转换富文本节点")) {
            return;
        }
        let Some(node) = self.map.find(id) else {
            return;
        };
        let Some(html) = node.rich_html.clone() else {
            return;
        };
        let plain = if node.text.trim().is_empty() {
            crate::rich::html_to_plain(&html)
        } else {
            node.text.clone()
        };
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.rich_html = None;
            n.text = plain;
        }
        if self.rich_editor.as_ref().map(|e| e.id) == Some(id) {
            self.rich_editor = None;
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已转为纯文本"));
    }

    /// 当前地图目录（未命名文档返回 `None`）。
    pub(crate) fn map_base_dir(&self) -> Option<PathBuf> {
        let map_path = self.file_path.as_ref()?;
        let parent = map_path.parent()?.to_path_buf();
        Some(if parent.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            parent
        })
    }

    /// 把图片字节登记到当前文档的图片资源（T29）：
    /// - 地图已保存：写入 `<地图目录>/images/`（自动避开同名文件）并返回 `images/…` 相对路径；
    /// - 未命名地图：暂存在内存中（返回 `pending-image://…`），保存时生成相对路径。
    pub(crate) fn stage_image_bytes(&self, name: &str, bytes: Vec<u8>) -> Result<String, String> {
        if self.prefs.read_only {
            return Err(crate::i18n::trc("只读模式：已禁止插入图片或写入图片资源").to_string());
        }
        if let Some(base) = self.map_base_dir() {
            let images_dir = base.join("images");
            std::fs::create_dir_all(&images_dir)
                .map_err(|e| crate::ui_fmt!("无法创建图片目录 {}：{e}", images_dir.display()))?;
            let file_name = crate::media::unique_image_name(&images_dir, name);
            let dest = images_dir.join(&file_name);
            std::fs::write(&dest, &bytes)
                .map_err(|e| crate::ui_fmt!("写入图片到 {} 失败：{e}", dest.display()))?;
            Ok(format!("images/{file_name}"))
        } else {
            Ok(crate::media::register_pending_image(name, bytes))
        }
    }

    /// 为富文本编辑器准备图片引用：
    /// - 地图已保存：把图片复制到 `<地图目录>/images/` 并返回相对路径；
    /// - 地图未保存：暂存图片字节，返回 `pending-image://…`（保存时写入 images/ 并改写）。
    pub(crate) fn rich_image_src(&self, path: &Path) -> Result<String, String> {
        if self.prefs.read_only {
            return Err(crate::i18n::trc("只读模式：已禁止插入图片或写入图片资源").to_string());
        }
        let original = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image.png");
        if let Some(base) = self.map_base_dir() {
            let images_dir = base.join("images");
            std::fs::create_dir_all(&images_dir)
                .map_err(|e| crate::ui_fmt!("无法创建图片目录 {}：{e}", images_dir.display()))?;
            let file_name = crate::media::unique_image_name(&images_dir, original);
            let dest = images_dir.join(&file_name);
            std::fs::copy(path, &dest)
                .map_err(|e| crate::ui_fmt!("复制图片到 {} 失败：{e}", dest.display()))?;
            return Ok(format!("images/{file_name}"));
        }
        let bytes = std::fs::read(path)
            .map_err(|e| crate::ui_fmt!("读取图片 {} 失败：{e}", path.display()))?;
        Ok(crate::media::register_pending_image(original, bytes))
    }

    /// 把图片标记追加到指定节点的富文本末尾（保留原有文本与 `<head>`/外框），一次撤销。
    pub(crate) fn insert_image_markup_into_node(
        &mut self,
        id: NodeId,
        markup: &str,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("插入图片")) {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("目标节点不存在"));
            return false;
        };
        let original = node.rich_html.clone();
        let inner = match original.as_deref() {
            Some(html) => crate::rich::body_inner(html),
            None => crate::rich::markup_from_plain(&node.text),
        };
        let new_inner = format!("{inner}{markup}");
        let full = crate::rich::rebuild_html(original.as_deref(), &new_inner);
        let plain = crate::rich::html_to_plain(&full);
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.rich_html = Some(full);
            n.text = plain;
        }
        self.touch();
        true
    }

    /// 把本地图片文件插入到当前选中节点的富文本中（T29 本地选择/拖入入口）。
    pub(crate) fn insert_image_file_into_selected(&mut self, path: &Path, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("插入图片")) {
            return false;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点再插入图片"));
            return false;
        };
        let src = match self.rich_image_src(path) {
            Ok(src) => src,
            Err(e) => {
                self.set_status(ctx, e);
                return false;
            }
        };
        let dims = image::image_dimensions(path).ok();
        let markup = crate::rich::image_markup_sized(&src, dims.map(|d| d.0), dims.map(|d| d.1));
        if self.insert_image_markup_into_node(id, &markup, ctx) {
            self.set_status(ctx, crate::ui_fmt!("已插入图片 {src}"));
            true
        } else {
            false
        }
    }

    /// 把图片字节（如剪贴板截图）插入到当前选中节点的富文本中（T29 粘贴截图入口）。
    pub(crate) fn insert_image_bytes_into_selected(
        &mut self,
        name: &str,
        bytes: Vec<u8>,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("粘贴图片")) {
            return false;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点再粘贴图片"));
            return false;
        };
        let dims = crate::rich::image_dimensions(&bytes);
        let src = match self.stage_image_bytes(name, bytes) {
            Ok(src) => src,
            Err(e) => {
                self.set_status(ctx, e);
                return false;
            }
        };
        let markup = crate::rich::image_markup_sized(&src, dims.map(|d| d.0), dims.map(|d| d.1));
        if self.insert_image_markup_into_node(id, &markup, ctx) {
            self.set_status(ctx, crate::ui_fmt!("已粘贴截图 {src}"));
            true
        } else {
            false
        }
    }

    /// 尝试把系统剪贴板中的图片插入当前选中节点；没有图片时返回 false（保持文字粘贴路径）。
    pub(crate) fn try_paste_clipboard_image(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("粘贴图片")) {
            return true;
        }
        let Some(bytes) = crate::media::clipboard_image_png() else {
            return false;
        };
        self.insert_image_bytes_into_selected("screenshot.png", bytes, ctx)
    }

    /// 打开图片放大查看窗口（T30）。
    pub(crate) fn open_image_viewer(&mut self, src: &str, node: Option<NodeId>) {
        self.image_viewer = Some(ImageViewer {
            src: src.to_string(),
            node,
            zoom: 1.0,
            fit: true,
        });
    }

    /// 把图片地址 `old_src` 重新定位到用户选择的本地文件（T30）：
    /// 复制/暂存新文件后改写全图引用，不移动或删除用户选择的外部原件。
    pub(crate) fn relocate_image(&mut self, old_src: &str, new_path: &Path, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("重新定位图片引用")) {
            return false;
        }
        let referenced = crate::media::collect_image_srcs(&self.map)
            .iter()
            .any(|s| s == old_src)
            || self
                .rich_editor
                .as_ref()
                .map(|e| {
                    crate::media::html_image_srcs(&e.html)
                        .iter()
                        .any(|s| s == old_src)
                })
                .unwrap_or(false);
        if !referenced {
            self.set_status(ctx, crate::ui_fmt!("未找到要重新定位的图片引用：{old_src}"));
            return false;
        }
        let new_src = match self.rich_image_src(new_path) {
            Ok(src) => src,
            Err(e) => {
                self.set_status(ctx, e);
                return false;
            }
        };
        let mut mapping = std::collections::HashMap::new();
        mapping.insert(old_src.to_string(), new_src.clone());
        self.push_undo();
        let changed = crate::media::rewrite_map_image_srcs(&mut self.map, &mapping);
        if let Some(editor) = self.rich_editor.as_mut() {
            let (new_html, _) = crate::media::rewrite_html_image_srcs(&editor.html, &mapping);
            editor.html = new_html;
        }
        if let Some(viewer) = self.image_viewer.as_mut() {
            if viewer.src == old_src {
                viewer.src = new_src.clone();
                viewer.fit = true;
                viewer.zoom = 1.0;
            }
        }
        if changed == 0 && !referenced {
            self.undo.pop();
            return false;
        }
        self.touch();
        self.set_status(
            ctx,
            crate::ui_fmt!("已把 {old_src} 重新定位到 {new_src}（原文件未移动）"),
        );
        true
    }

    /// 弹出文件选择框并重新定位缺失/任意图片（T30）。
    pub(crate) fn relocate_image_dialog(&mut self, old_src: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("重新定位图片引用")) {
            return;
        }
        let Some(path) =
            crate::platform::pick_file(crate::i18n::trc("重新定位图片"), crate::media::IMAGE_EXTS)
        else {
            return;
        };
        self.relocate_image(old_src, &path, ctx);
    }

    /// 生成未引用资源清理预览（T31）；确认前不移动任何文件。
    pub(crate) fn preview_unused_resources(&mut self, ctx: &Context) {
        let Some(base) = self.map_base_dir() else {
            self.set_status(
                ctx,
                crate::i18n::trc("未命名文档没有地图目录；保存后才会生成 images/ 资源"),
            );
            return;
        };
        match crate::media::scan_unused_images(&self.map, &base) {
            Ok(files) if files.is_empty() => {
                self.set_status(ctx, crate::i18n::trc("images/ 目录下没有未引用资源"));
                self.pending_cleanup = None;
            }
            Ok(files) => {
                let n = files.len();
                self.pending_cleanup = Some(CleanupPreview {
                    base_dir: base,
                    files,
                });
                self.set_status(
                    ctx,
                    crate::ui_fmt!("发现 {n} 个未引用资源，请预览后确认清理"),
                );
            }
            Err(e) => self.set_status(ctx, crate::ui_fmt!("扫描未引用资源失败：{e}")),
        }
    }

    /// 确认清理预览中的未引用文件：移入备份目录，不永久删除、不触碰外部原件（T31）。
    pub(crate) fn confirm_cleanup_unused(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("清理未引用资源")) {
            return;
        }
        let Some(preview) = self.pending_cleanup.take() else {
            return;
        };
        if preview.files.is_empty() {
            self.set_status(ctx, crate::i18n::trc("没有需要清理的未引用资源"));
            return;
        }
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let backup = self
            .backup_dir()
            .join("cleaned-images")
            .join(format!("{ts}"));
        match crate::media::cleanup_unused_images(&self.map, &preview.base_dir, &backup) {
            Ok(moved) => self.set_status(
                ctx,
                crate::ui_fmt!(
                    "已把 {} 个未引用资源移入备份目录 {}（未删除外部原件）",
                    moved.len(),
                    backup.display()
                ),
            ),
            Err(e) => self.set_status(ctx, crate::ui_fmt!("清理未引用资源失败：{e}")),
        }
    }

    /// 把当前地图与引用资源打包为 ZIP（T31），不修改当前文档或磁盘上的 .mm。
    pub(crate) fn pack_current_zip(&mut self, ctx: &Context) {
        let default_name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .map(|s| format!("{s}.zip"))
            .unwrap_or_else(|| crate::i18n::trc("未命名.zip").to_string());
        let start_dir = self.map_base_dir();
        let Some(mut path) = crate::platform::save_file(
            crate::i18n::trc("ZIP 资源包"),
            &["zip"],
            &default_name,
            start_dir.as_deref(),
        ) else {
            return;
        };
        if path.extension().is_none() {
            path = path.with_extension("zip");
        }
        let mm_name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| crate::i18n::trc("未命名.mm").to_string());
        let base = self.map_base_dir();
        match crate::media::pack_map_zip(&self.map, base.as_deref(), &mm_name) {
            Ok((bytes, summary)) => match write_file_atomic(&path, &bytes) {
                Ok(()) => {
                    let mut msg = crate::ui_fmt!(
                        "已打包 {} 个文件（{} 字节）到 {}",
                        summary.entry_count,
                        summary.bytes,
                        path.display()
                    );
                    if !summary.missing.is_empty() {
                        msg.push_str(&crate::ui_fmt!(
                            "；{} 个缺失资源未纳入：{}",
                            summary.missing.len(),
                            summary.missing.join("、")
                        ));
                    }
                    self.set_status(ctx, msg);
                }
                Err(e) => self.set_status(ctx, crate::ui_fmt!("写入 ZIP 失败：{e}")),
            },
            Err(e) => self.set_status(ctx, crate::ui_fmt!("打包失败：{e}")),
        }
    }

    /// 解包用户选择的 ZIP 到新目录，并打开其中第一个 `.mm`（T31）。
    pub(crate) fn unpack_zip_dialog(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("解包 ZIP")) {
            return;
        }
        let Some(zip_path) =
            crate::platform::pick_file(crate::i18n::trc("选择要解包的 ZIP"), &["zip"])
        else {
            return;
        };
        let Some(parent) = crate::platform::pick_folder(crate::i18n::trc("选择解包位置"))
        else {
            return;
        };
        let bytes = match std::fs::read(&zip_path) {
            Ok(b) => b,
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取 ZIP 失败：{e}"));
                return;
            }
        };
        let stem = zip_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(crate::i18n::trc("解包"));
        let mut dest = parent.join(stem);
        let mut seq = 1usize;
        while dest.exists() {
            dest = parent.join(format!("{stem}-{seq}"));
            seq += 1;
        }
        match crate::media::unpack_zip_bytes(&bytes, &dest) {
            Ok(result) => {
                let mm = result
                    .mm_files
                    .iter()
                    .find(|f| !f.contains('/'))
                    .or_else(|| result.mm_files.first())
                    .cloned();
                if let Some(mm) = mm {
                    let mm_path = dest.join(mm.replace('/', std::path::MAIN_SEPARATOR_STR));
                    self.open_path_with_backup(&mm_path, ctx);
                    self.set_status(
                        ctx,
                        crate::ui_fmt!(
                            "已解包 {} 个文件到 {} 并打开 {}",
                            result.files.len(),
                            dest.display(),
                            mm_path.display()
                        ),
                    );
                } else {
                    self.set_status(
                        ctx,
                        crate::ui_fmt!(
                            "已解包 {} 个文件到 {}（未发现 .mm 地图）",
                            result.files.len(),
                            dest.display()
                        ),
                    );
                }
            }
            Err(e) => self.set_status(ctx, crate::ui_fmt!("解包失败：{e}")),
        }
    }

    // -----------------------------------------------------------------------
    // 链接导航（T38）
    // -----------------------------------------------------------------------

    /// 打开主选节点的首选链接（主链接，主链接为空时取第一条额外链接）。
    ///
    /// 图内/跨图节点直接跳转并记录导航历史；外部 URL 与本地文件/目录先进入确认状态，
    /// 确认后才真正调用系统浏览器/启动器（T38）。
    pub(crate) fn open_link(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(link) = self
            .map
            .find(id)
            .and_then(|n| n.primary_link())
            .map(str::to_string)
        else {
            self.set_status(ctx, crate::i18n::trc("当前节点没有链接（Ctrl+E 可添加）"));
            return;
        };
        self.open_link_value(&link, ctx);
    }

    /// 打开指定链接文本（T38）。不修改节点上的链接；缺失目标/危险链接只提示不删除。
    pub(crate) fn open_link_value(&mut self, raw: &str, ctx: &Context) {
        let base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf);
        match classify_link(raw, base_dir.as_deref()) {
            LinkTarget::LocalNode { file_id } => match self.map.find_by_file_id(&file_id) {
                Some(node) => self.jump_to_link_node(node, ctx),
                None => self.show_link_notice(
                    ctx,
                    crate::ui_fmt!(
                        "当前导图中找不到节点 ID「{file_id}」（链接保留；可编辑链接或补回目标节点）"
                    ),
                ),
            },
            LinkTarget::CrossMapNode { path, file_id } => {
                self.jump_cross_map(&path, &file_id, ctx);
            }
            LinkTarget::MapFile { path } => {
                if !path.exists() {
                    self.show_link_notice(
                        ctx,
                        crate::ui_fmt!("导图文件不存在：{}", path.display()),
                    );
                    return;
                }
                self.record_link_history();
                self.open_path_with_backup(&path, ctx);
            }
            LinkTarget::Url(url) => {
                if !is_safe_link(&url) {
                    self.show_link_notice(
                        ctx,
                        crate::ui_fmt!(
                            "出于安全原因，仅支持打开 http/https/mailto 链接（当前：{url}）"
                        ),
                    );
                    return;
                }
                self.pending_link_open = Some(PendingLinkOpen {
                    kind: LinkOpenKind::Url,
                    raw: raw.trim().to_string(),
                    target: url,
                    path: None,
                });
                self.set_status(
                    ctx,
                    crate::i18n::trc("打开外部链接前请确认（在确认窗口中选择“打开”）"),
                );
            }
            LinkTarget::LocalPath { path } => {
                if !path.exists() {
                    self.show_link_notice(
                        ctx,
                        crate::ui_fmt!("链接指向的资源不存在：{}", path.display()),
                    );
                    return;
                }
                self.pending_link_open = Some(PendingLinkOpen {
                    kind: LinkOpenKind::LocalPath,
                    raw: raw.trim().to_string(),
                    target: path.display().to_string(),
                    path: Some(path),
                });
                self.set_status(
                    ctx,
                    crate::i18n::trc("打开外部资源前请确认（在确认窗口中选择“打开”）"),
                );
            }
            LinkTarget::RelativeWithoutBase { raw } => self.show_link_notice(
                ctx,
                crate::ui_fmt!(
                    "当前文档尚未保存，无法解析相对路径链接「{raw}」；请先保存文档再打开"
                ),
            ),
            LinkTarget::Unsafe { raw } => self.show_link_notice(
                ctx,
                crate::ui_fmt!("不支持的链接类型或出于安全原因已阻止打开：{raw}"),
            ),
            LinkTarget::Invalid { detail } => {
                self.show_link_notice(ctx, crate::ui_fmt!("链接无效：{detail}"))
            }
        }
    }

    /// 记录“缺失目标/危险链接”等提示（弹窗 + 状态栏）；链接本身保持原样。
    fn show_link_notice(&mut self, ctx: &Context, msg: impl Into<String>) {
        let msg = msg.into();
        self.set_status(ctx, msg.clone());
        self.link_notice = Some(msg);
    }

    /// 确认打开等待中的外部资源（T38）：URL 交给系统浏览器，本地文件/目录交给系统启动器。
    pub(crate) fn confirm_link_open(&mut self, ctx: &Context) {
        let Some(pending) = self.pending_link_open.take() else {
            return;
        };
        match pending.kind {
            LinkOpenKind::Url => match webbrowser::open(&pending.target) {
                Ok(_) => self.set_status(ctx, crate::ui_fmt!("已在浏览器打开 {}", pending.target)),
                Err(e) => self.show_link_notice(ctx, crate::ui_fmt!("打开链接失败：{e}")),
            },
            LinkOpenKind::LocalPath => {
                let Some(path) = pending.path else {
                    self.show_link_notice(ctx, crate::i18n::trc("打开本地资源失败：路径缺失"));
                    return;
                };
                match crate::platform::open_local_path(&path) {
                    Ok(()) => {
                        self.set_status(ctx, crate::ui_fmt!("已交给系统打开 {}", path.display()))
                    }
                    Err(e) => self.show_link_notice(ctx, e),
                }
            }
        }
    }

    /// 取消打开外部资源（T38）。
    pub(crate) fn cancel_link_open(&mut self, ctx: &Context) {
        if self.pending_link_open.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消打开外部资源"));
        }
    }

    /// 关闭链接提示窗口（T38）。
    pub(crate) fn dismiss_link_notice(&mut self) {
        self.link_notice = None;
    }

    /// 跳转到当前导图中的目标节点：记录导航历史、展开祖先、选中并居中（T38）。
    fn jump_to_link_node(&mut self, node: NodeId, ctx: &Context) {
        self.record_link_history();
        self.focus_linked_node(node, ctx, crate::i18n::trc("已通过链接跳转"));
    }

    /// 聚焦目标节点（展开祖先 + 选中 + 居中），用于链接跳转与前进/后退（T38）。
    ///
    /// 与 T23/T46/T47 视图协同：目标被条件过滤隐藏时先清除过滤；目标位于专注或
    /// 仅路径投影之外时由 `select_only` 自动退出对应视图（不改原树）。
    fn focus_linked_node(&mut self, node: NodeId, ctx: &Context, prefix: &str) {
        if self.map.find(node).is_none() {
            self.show_link_notice(ctx, crate::i18n::trc("链接目标节点已不存在"));
            return;
        }
        let cleared_filter = self.reveal_link_target(node, ctx);
        let title = self
            .map
            .find(node)
            .map(node_title_plain)
            .unwrap_or_default();
        let brief: String = title.chars().take(24).collect();
        self.set_status(
            ctx,
            if cleared_filter {
                crate::ui_fmt!("{prefix}：{brief}（目标被条件过滤隐藏，已清除过滤）")
            } else {
                format!("{prefix}：{brief}")
            },
        );
    }

    /// 让链接目标在真实树中可见并选中：必要时清除条件过滤、展开祖先，并自动退出
    /// 专注/仅路径投影；返回是否清除了条件过滤（T23/T46/T47 协同，T38）。
    fn reveal_link_target(&mut self, node: NodeId, ctx: &Context) -> bool {
        let cleared_filter = self
            .map
            .find(node)
            .map(|n| n.filter_hidden)
            .unwrap_or(false);
        if cleared_filter {
            self.clear_filter(ctx);
        }
        self.map.expand_ancestors(node);
        self.select_only(node);
        self.ensure_visible_pending = Some(node);
        self.center_node_pending = Some(node);
        cleared_filter
    }

    /// 跳转到另一个 `.mm` 文件中的节点（T38）。
    ///
    /// 目标文件已打开时切换标签页并按文件内 ID 定位；未打开时先解析验证节点存在，
    /// 再通过现有打开流程载入，避免“先打开再报缺失”。路径解析基于当前文档目录，
    /// 因此整体移动地图目录后相对跨图链接仍然有效。
    fn jump_cross_map(&mut self, path: &Path, file_id: &str, ctx: &Context) {
        if !path.exists() {
            self.show_link_notice(
                ctx,
                crate::ui_fmt!("跨图链接目标文件不存在：{}", path.display()),
            );
            return;
        }
        if let Some(idx) = self.find_tab_by_path(path) {
            let found = if idx == self.tabs.active {
                self.map.find_by_file_id(file_id)
            } else {
                self.tabs.entries[idx].doc.map.find_by_file_id(file_id)
            };
            if found.is_none() {
                self.show_link_notice(
                    ctx,
                    crate::ui_fmt!(
                        "目标文件 {} 中找不到节点 ID「{file_id}」（链接保留）",
                        path.display()
                    ),
                );
                return;
            }
            self.record_link_history();
            if idx != self.tabs.active {
                self.switch_tab(idx, ctx);
            }
            match self.map.find_by_file_id(file_id) {
                Some(runtime) => {
                    self.focus_linked_node(runtime, ctx, crate::i18n::trc("已跨图跳转"))
                }
                None => self.show_link_notice(ctx, crate::i18n::trc("跨图目标节点已不存在")),
            }
            return;
        }
        // 尚未打开：先解析验证，避免打开新标签页后才发现目标缺失。
        let parsed = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| mm::parse(&bytes).map_err(|e| format!("{e:#}")));
        match parsed {
            Ok(map) => {
                if map.find_by_file_id(file_id).is_none() {
                    self.show_link_notice(
                        ctx,
                        crate::ui_fmt!(
                            "目标文件 {} 中找不到节点 ID「{file_id}」（链接保留）",
                            path.display()
                        ),
                    );
                    return;
                }
            }
            Err(e) => {
                self.show_link_notice(ctx, crate::ui_fmt!("跨图链接目标文件无法解析：{e}"));
                return;
            }
        }
        self.record_link_history();
        self.open_path_with_backup(path, ctx);
        match self.map.find_by_file_id(file_id) {
            Some(runtime) => self.focus_linked_node(runtime, ctx, crate::i18n::trc("已跨图跳转")),
            None => self.show_link_notice(
                ctx,
                crate::ui_fmt!("已打开 {} 但未找到节点 ID「{file_id}」", path.display()),
            ),
        }
    }

    /// 记录当前选中位置到后退栈并清空前进栈（T38；最多保留 50 条）。
    fn record_link_history(&mut self) {
        let Some(loc) = self.current_link_location() else {
            return;
        };
        if self.link_history.back.last() != Some(&loc) {
            self.link_history.back.push(loc);
            if self.link_history.back.len() > 50 {
                self.link_history.back.remove(0);
            }
        }
        self.link_history.forward.clear();
    }

    fn current_link_location(&self) -> Option<LinkLocation> {
        let id = self.selected?;
        let node = self.map.find(id)?;
        Some(LinkLocation {
            path: self.file_path.clone(),
            file_id: node.file_id.clone().filter(|s| !s.trim().is_empty()),
            runtime_id: id,
            title: node_title_plain(node),
        })
    }

    /// 链接导航后退（T38）：恢复上一个链接跳转前的位置（可跨标签页）。
    pub(crate) fn link_back(&mut self, ctx: &Context) {
        let Some(loc) = self.link_history.back.pop() else {
            self.set_status(ctx, crate::i18n::trc("没有可后退的链接导航"));
            return;
        };
        // 标准历史语义：把“当前所在位置”压入前进栈，再回到后退目标。
        let current = self.current_link_location();
        if self.resolve_link_location(&loc, ctx) {
            let brief: String = loc.title.chars().take(24).collect();
            if let Some(cur) = current {
                self.link_history.forward.push(cur);
            }
            self.set_status(ctx, crate::ui_fmt!("链接后退到：{brief}"));
        } else {
            self.link_history.back.push(loc);
            self.show_link_notice(
                ctx,
                crate::i18n::trc("后退目标已不存在（标签页已关闭或节点已删除）；历史记录已保留"),
            );
        }
    }

    /// 链接导航前进（T38）。
    pub(crate) fn link_forward(&mut self, ctx: &Context) {
        let Some(loc) = self.link_history.forward.pop() else {
            self.set_status(ctx, crate::i18n::trc("没有可前进的链接导航"));
            return;
        };
        let current = self.current_link_location();
        if self.resolve_link_location(&loc, ctx) {
            let brief: String = loc.title.chars().take(24).collect();
            if let Some(cur) = current {
                self.link_history.back.push(cur);
            }
            self.set_status(ctx, crate::ui_fmt!("链接前进到：{brief}"));
        } else {
            self.link_history.forward.push(loc);
            self.show_link_notice(
                ctx,
                crate::i18n::trc("前进目标已不存在（标签页已关闭或节点已删除）；历史记录已保留"),
            );
        }
    }

    /// 在已打开标签页中查找符合历史位置的标签页（T38）。
    ///
    /// 以文件路径匹配；未保存文档（`path=None`）也参与匹配。节点优先按文件内 ID 定位，
    /// 没有文件内 ID 时退回运行期 ID（同一文档内稳定）。
    fn find_tab_for_location(&self, loc: &LinkLocation) -> Option<usize> {
        for idx in 0..self.tabs.entries.len() {
            let (map, path) = if idx == self.tabs.active {
                (&self.map, self.file_path.as_deref())
            } else {
                (
                    &self.tabs.entries[idx].doc.map,
                    self.tabs.entries[idx].doc.file_path.as_deref(),
                )
            };
            let path_ok = match (&loc.path, path) {
                (Some(a), Some(b)) => paths_same(a, b),
                (None, None) => true,
                _ => false,
            };
            if !path_ok {
                continue;
            }
            let node_ok = match loc.file_id.as_deref() {
                Some(fid) => map.find_by_file_id(fid).is_some(),
                None => map.find(loc.runtime_id).is_some(),
            };
            if node_ok {
                return Some(idx);
            }
        }
        None
    }

    /// 跳转到一个历史位置：必要时切换标签页，优先按文件内 ID 定位（T38）。
    fn resolve_link_location(&mut self, loc: &LinkLocation, ctx: &Context) -> bool {
        let Some(idx) = self.find_tab_for_location(loc) else {
            return false;
        };
        if idx != self.tabs.active {
            self.switch_tab(idx, ctx);
        }
        let target = match loc.file_id.as_deref() {
            Some(fid) => self.map.find_by_file_id(fid),
            None => self.map.find(loc.runtime_id).map(|n| n.id),
        };
        let Some(target) = target else {
            return false;
        };
        self.reveal_link_target(target, ctx);
        true
    }

    /// 打开节点链接管理窗口（T38）。
    pub(crate) fn open_link_editor(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        }
        self.link_editor = Some(LinkEditorState {
            id,
            ..Default::default()
        });
    }

    /// 关闭链接管理窗口（T38）。
    pub(crate) fn close_link_editor(&mut self) {
        self.link_editor = None;
    }

    /// 确保节点拥有文件内 ID 并作为一次可撤销修改；返回 `(ID, 是否新分配)`（T38）。
    fn ensure_target_file_id_for_command(&mut self, id: NodeId) -> Option<(String, bool)> {
        let existing = self
            .map
            .find(id)?
            .file_id
            .clone()
            .filter(|s| !s.trim().is_empty());
        if let Some(fid) = existing {
            return Some((fid, false));
        }
        self.push_undo();
        match self.map.ensure_file_id(id) {
            Some(fid) => {
                self.touch();
                Some((fid, true))
            }
            None => {
                self.undo.pop();
                None
            }
        }
    }

    /// 复制主选节点的图内链接（`#ID`）到系统剪贴板（T38）。
    ///
    /// 目标节点没有文件内 ID 时，先分配唯一 ID（可撤销、标记未保存），保证链接保存后仍可解析。
    pub(crate) fn copy_node_link_local(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        }
        // T47：只读模式允许复制已有 ID 的链接，但禁止为目标节点补写 ID。
        let needs_id = self
            .map
            .find(id)
            .map(|n| n.file_id.as_deref().map(str::trim).unwrap_or("").is_empty())
            .unwrap_or(false);
        if needs_id
            && !self.ensure_writable(ctx, crate::i18n::trc("复制节点链接时为目标节点分配 ID"))
        {
            return;
        }
        let Some((fid, added)) = self.ensure_target_file_id_for_command(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        };
        let link = format!("#{fid}");
        self.clipboard.clear();
        self.clipboard_text = Some(link.clone());
        ctx.copy_text(link.clone());
        self.set_status(
            ctx,
            if added {
                crate::ui_fmt!("已复制节点链接 {link}（已为目标节点分配 ID）")
            } else {
                crate::ui_fmt!("已复制节点链接 {link}")
            },
        );
    }

    /// 复制主选节点的跨图相对链接（`文件名.mm#ID`）到系统剪贴板（T38）。
    ///
    /// 链接以当前导图文件名为基准，适用于同目录下的其它导图；未保存文档无法生成。
    pub(crate) fn copy_node_link_cross_map(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(path) = self.file_path.clone() else {
            self.set_status(
                ctx,
                crate::i18n::trc("当前文档尚未保存，无法生成跨图相对链接；请先保存"),
            );
            return;
        };
        let Some(fname) = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            self.set_status(ctx, crate::i18n::trc("当前文件路径无法生成跨图链接"));
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        }
        let needs_id = self
            .map
            .find(id)
            .map(|n| n.file_id.as_deref().map(str::trim).unwrap_or("").is_empty())
            .unwrap_or(false);
        if needs_id
            && !self.ensure_writable(ctx, crate::i18n::trc("复制跨图链接时为目标节点分配 ID"))
        {
            return;
        }
        let Some((fid, added)) = self.ensure_target_file_id_for_command(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        };
        let link = format!("{fname}#{fid}");
        self.clipboard.clear();
        self.clipboard_text = Some(link.clone());
        ctx.copy_text(link.clone());
        self.set_status(
            ctx,
            if added {
                crate::ui_fmt!("已复制跨图相对链接 {link}（已为目标节点分配 ID）")
            } else {
                crate::ui_fmt!("已复制跨图相对链接 {link}（相对于同目录导图）")
            },
        );
    }

    /// 向节点添加一条链接（自由文本；去重；主链接为空时写 `LINK`，否则存为额外链接，T38）。
    pub(crate) fn add_node_link(&mut self, id: NodeId, raw: &str, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("添加节点链接")) {
            return false;
        }
        let raw = raw.trim();
        if raw.is_empty() {
            self.set_status(ctx, crate::i18n::trc("链接不能为空，未修改"));
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return false;
        };
        if node.all_links().iter().any(|l| l.trim() == raw) {
            self.set_status(ctx, crate::i18n::trc("该链接已存在，未修改"));
            return false;
        }
        let primary = node.link.as_deref().map(str::trim).unwrap_or("").is_empty();
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.add_link_value(raw);
        }
        self.touch();
        self.set_status(
            ctx,
            if primary {
                crate::ui_fmt!("已添加主链接 {raw}")
            } else {
                crate::ui_fmt!(
                    "已添加额外链接 {raw}（FreeMind 只识别 LINK 主链接，本程序保存完整）"
                )
            },
        );
        true
    }

    /// 删除节点的指定链接（`0` 为主链接；删除主链接时提升第一条额外链接，T38）。
    pub(crate) fn remove_node_link(&mut self, id: NodeId, index: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除节点链接")) {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return false;
        };
        if index >= node.all_links().len() {
            self.set_status(ctx, crate::i18n::trc("链接已不存在，未修改"));
            return false;
        }
        self.push_undo();
        let removed = self
            .map
            .find_mut(id)
            .map(|n| n.remove_link_at(index))
            .unwrap_or(false);
        if !removed {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("链接已不存在，未修改"));
            return false;
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已删除链接"));
        true
    }

    /// 把节点的指定链接提升为主链接（`LINK`），T38。
    pub(crate) fn promote_node_link(&mut self, id: NodeId, index: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("设为主链接")) {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return false;
        };
        if index == 0 || index >= node.all_links().len() {
            self.set_status(
                ctx,
                crate::i18n::trc("无法提升该链接（已是主链接或不存在）"),
            );
            return false;
        }
        self.push_undo();
        let promoted = self
            .map
            .find_mut(id)
            .map(|n| n.promote_link(index))
            .unwrap_or(false);
        if !promoted {
            self.undo.pop();
            return false;
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已设为主链接（写入 FreeMind LINK）"));
        true
    }

    /// 把节点链接到当前导图中的另一个节点（目标选择，T38）。
    ///
    /// 自动确保目标拥有唯一文件内 ID，添加 `#ID` 链接；一次撤销，失败不修改文档。
    pub(crate) fn add_internal_link_to_node(
        &mut self,
        from: NodeId,
        target: NodeId,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("添加内部链接")) {
            return false;
        }
        if from == target {
            self.set_status(ctx, crate::i18n::trc("不能把节点链接到自身"));
            return false;
        }
        if self.map.find(from).is_none() || self.map.find(target).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return false;
        }
        let existing_fid = self
            .map
            .find(target)
            .and_then(|n| n.file_id.clone())
            .filter(|s| !s.trim().is_empty());
        if let Some(fid) = existing_fid.as_deref() {
            let candidate = format!("#{fid}");
            if self
                .map
                .find(from)
                .map(|n| n.all_links().iter().any(|l| l.trim() == candidate))
                .unwrap_or(false)
            {
                self.set_status(ctx, crate::i18n::trc("该节点已链接到目标节点"));
                return false;
            }
        }
        self.push_undo();
        let Some(fid) = self.map.ensure_file_id(target) else {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("目标节点已不存在"));
            return false;
        };
        let raw = format!("#{fid}");
        let added = self
            .map
            .find_mut(from)
            .map(|n| n.add_link_value(&raw))
            .unwrap_or(false);
        if !added {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
            }
            self.set_status(
                ctx,
                crate::i18n::trc("未添加链接（节点已不存在或链接已存在）"),
            );
            return false;
        }
        self.touch();
        let title = self
            .map
            .find(target)
            .map(node_title_plain)
            .unwrap_or_default();
        let brief: String = title.chars().take(24).collect();
        self.set_status(ctx, crate::ui_fmt!("已链接到节点「{brief}」"));
        true
    }

    // -----------------------------------------------------------------------
    // 箭头编辑（T39）
    // -----------------------------------------------------------------------

    /// 打开箭头编辑窗口（T39）：预填当前属性原文（保留无法解析的扩展文本，不擅自改写）。
    pub(crate) fn open_arrow_editor(&mut self, from: NodeId, index: usize, ctx: &Context) {
        let Some(arrow) = self
            .map
            .find(from)
            .and_then(|n| n.arrowlinks.get(index))
            .cloned()
        else {
            self.arrow_editor = None;
            self.set_status(ctx, crate::i18n::trc("箭头链接已不存在"));
            return;
        };
        self.arrow_editor = Some(ArrowEditorState {
            from,
            index,
            start_arrow: arrow.start_arrow.clone().unwrap_or_default(),
            end_arrow: arrow.end_arrow.clone().unwrap_or_default(),
            color: arrow.color.clone().unwrap_or_default(),
            shape: arrow.extra_value("SHAPE").unwrap_or("").to_string(),
            start_inclination: arrow
                .extra_value("STARTINCLINATION")
                .unwrap_or("")
                .to_string(),
            end_inclination: arrow
                .extra_value("ENDINCLINATION")
                .unwrap_or("")
                .to_string(),
            status: String::new(),
        });
    }

    /// 关闭箭头编辑窗口（T39）。
    pub(crate) fn close_arrow_editor(&mut self) {
        self.arrow_editor = None;
    }

    /// 校验箭头编辑表单并应用（T39）；失败时只更新窗口内提示，不修改文档/撤销栈。
    pub(crate) fn apply_arrow_editor_form(
        &mut self,
        ctx: &Context,
        state: &ArrowEditorState,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑箭头链接")) {
            if let Some(editor) = self.arrow_editor.as_mut() {
                editor.status = self.status.clone();
            }
            return false;
        }
        fn trim_opt(s: &str) -> Option<String> {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        // 读取现有箭头属性原文：未改动的文本保持原样，改动后规范化写入，避免破坏已知格式。
        let existing = self
            .map
            .find(state.from)
            .and_then(|n| n.arrowlinks.get(state.index))
            .cloned();
        let existing_color = existing.as_ref().and_then(|a| a.color.clone());
        let existing_shape = existing
            .as_ref()
            .and_then(|a| a.extra_value("SHAPE"))
            .map(str::to_string);
        let existing_start = existing
            .as_ref()
            .and_then(|a| a.extra_value("STARTINCLINATION"))
            .map(str::to_string);
        let existing_end = existing
            .as_ref()
            .and_then(|a| a.extra_value("ENDINCLINATION"))
            .map(str::to_string);

        let raw_color = trim_opt(&state.color);
        let color = match raw_color {
            Some(c) => {
                if !c.starts_with('#') || crate::theme::parse_hex(&c).is_none() {
                    return arrow_editor_invalid(
                        self,
                        ctx,
                        crate::ui_fmt!("颜色格式不合法：{c}（需要 #RGB 或 #RRGGBB，留空恢复默认）"),
                    );
                }
                if existing_color.as_deref() == Some(c.as_str()) {
                    Some(c)
                } else {
                    // 规范化成 FreeMind 常见的 #rrggbb 小写写法。
                    let col = crate::theme::parse_hex(&c).unwrap_or(Color32::BLACK);
                    Some(format!("#{:02x}{:02x}{:02x}", col.r(), col.g(), col.b()))
                }
            }
            None => None,
        };
        let shape = trim_opt(&state.shape);
        if let Some(s) = &shape {
            if s.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return arrow_editor_invalid(
                    self,
                    ctx,
                    crate::ui_fmt!(
                        "形状名称不合法：{s}（可填 CUBIC_CURVE / LINE / FLOW，留空恢复默认）"
                    ),
                );
            }
        }
        let shape = shape.map(|s| {
            if existing_shape.as_deref() == Some(s.as_str()) {
                s
            } else {
                match s.to_ascii_uppercase().as_str() {
                    "CUBIC_CURVE" | "LINE" | "FLOW" => s.to_ascii_uppercase(),
                    _ => s,
                }
            }
        });
        let raw_start_inclination = trim_opt(&state.start_inclination);
        let start_inclination = match raw_start_inclination {
            Some(s) => match parse_inclination(&s) {
                Some(p) => {
                    if existing_start.as_deref() == Some(s.as_str()) {
                        Some(s)
                    } else {
                        Some(format_inclination(p))
                    }
                }
                None => {
                    return arrow_editor_invalid(
                        self,
                        ctx,
                        crate::ui_fmt!(
                            "起点控制点格式不合法：{s}（需要 “x;y” 或 “x;y;”，留空恢复默认）"
                        ),
                    )
                }
            },
            None => None,
        };
        let raw_end_inclination = trim_opt(&state.end_inclination);
        let end_inclination = match raw_end_inclination {
            Some(s) => match parse_inclination(&s) {
                Some(p) => {
                    if existing_end.as_deref() == Some(s.as_str()) {
                        Some(s)
                    } else {
                        Some(format_inclination(p))
                    }
                }
                None => {
                    return arrow_editor_invalid(
                        self,
                        ctx,
                        crate::ui_fmt!(
                            "终点控制点格式不合法：{s}（需要 “x;y” 或 “x;y;”，留空恢复默认）"
                        ),
                    )
                }
            },
            None => None,
        };
        let edit = ArrowLinkEdit {
            start_arrow: trim_opt(&state.start_arrow),
            end_arrow: trim_opt(&state.end_arrow),
            color,
            shape,
            start_inclination,
            end_inclination,
        };
        self.apply_arrowlink_edit(state.from, state.index, &edit, ctx)
    }

    /// 应用箭头编辑（T39）：只修改方向/颜色/形状/控制点；`DESTINATION`、运行期目标与
    /// 未知扩展属性（如箭头 `ID`）原样保留。无变化不产生撤销，失败不修改文档。
    pub(crate) fn apply_arrowlink_edit(
        &mut self,
        from: NodeId,
        index: usize,
        edit: &ArrowLinkEdit,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑箭头链接")) {
            return false;
        }
        let Some(old) = self
            .map
            .find(from)
            .and_then(|n| n.arrowlinks.get(index))
            .cloned()
        else {
            self.set_status(ctx, crate::i18n::trc("箭头链接已不存在，未修改"));
            return false;
        };
        let mut preview = old.clone();
        if !edit.apply(&mut preview) {
            if let Some(editor) = self.arrow_editor.as_mut() {
                editor.status = crate::i18n::trc("箭头属性未变化").to_string();
            }
            self.set_status(ctx, crate::i18n::trc("箭头属性未变化，未修改"));
            return false;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(from) {
            if let Some(a) = n.arrowlinks.get_mut(index) {
                *a = preview;
            }
        }
        self.touch();
        self.arrow_editor = None;
        self.set_status(
            ctx,
            crate::i18n::trc("已更新箭头链接（方向/颜色/形状/控制点）"),
        );
        true
    }

    // -----------------------------------------------------------------------
    // 克隆节点（T42）
    // -----------------------------------------------------------------------

    /// 为主选节点创建克隆兄弟（Ctrl+Shift+D；与普通复制分开）。
    ///
    /// 克隆拥有完整子树与独立 ID，并与源节点双向同步；根节点、已有克隆组内的节点
    /// 或包含克隆成员的子树会被拒绝且不修改文档。保存 `.mm` 时写入 FreeMind 完整克隆
    /// hook，重开后可恢复同步（T42 / N-02）。
    pub(crate) fn clone_selected_branch(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("创建克隆节点")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        // 先预检再入撤销栈：失败不修改文档、不清空重做栈、不留下空撤销记录。
        if let Err(msg) = self.map.can_clone_node(id) {
            self.set_status(ctx, crate::ui_fmt!("无法创建克隆节点：{msg}"));
            return;
        }
        self.push_undo();
        match self.map.clone_node_after(id) {
            Ok(new_id) => {
                self.touch();
                self.select_only(new_id);
                self.ensure_visible_pending = Some(new_id);
                self.set_status(
                    ctx,
                    crate::i18n::trc("已创建克隆节点：与源节点双向同步子树；保存时写入 FreeMind 克隆 hook，重开或原版软件可继续同步"),
                );
            }
            Err(msg) => {
                // 失败不保留撤销记录、不修改文档。
                self.undo.pop();
                self.set_status(ctx, crate::ui_fmt!("无法创建克隆节点：{msg}"));
            }
        }
    }

    /// 解除主选节点的克隆关系（T42）：解除后该节点成为独立节点，其余成员继续同步。
    pub(crate) fn detach_clone_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("解除克隆关系")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.map.unsupported_clone_affects(id) {
            self.set_status(
                ctx,
                crate::i18n::trc(
                    "该节点属于不支持的 FreeMind 克隆组（children-only/嵌套），无法在 freemind-rs 中解除；请保留原样或在 FreeMind 中处理",
                ),
            );
            return;
        }
        if !self.map.is_clone_member(id) {
            self.set_status(
                ctx,
                crate::i18n::trc("当前节点不是克隆成员（克隆组内后代节点不可单独解除）"),
            );
            return;
        }
        self.push_undo();
        if !self.map.detach_clone(id) {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("当前节点不是克隆成员"));
            return;
        }
        self.touch();
        self.set_status(
            ctx,
            crate::i18n::trc("已解除克隆关系：该节点成为独立副本，其余成员继续同步"),
        );
    }

    // -----------------------------------------------------------------------
    // 搜索与节点定位
    // -----------------------------------------------------------------------

    pub(crate) fn open_search(&mut self) {
        self.open_search_bar(false);
    }

    /// `Ctrl+H`：打开搜索栏并展开替换行（T06）。
    pub(crate) fn open_replace(&mut self) {
        self.open_search_bar(true);
    }

    fn open_search_bar(&mut self, replace_open: bool) {
        let was_open = self.search.open;
        // T22：重新打开搜索前先恢复上一次搜索的临时展开状态，保证各退出/重开路径一致。
        self.restore_search_folds();
        if !was_open {
            // 从关闭状态新开：分支根跟随当前主选，而不是沿用上次搜索的旧分支。
            self.search.branch_root = None;
        }
        self.search.open = true;
        self.search.replace_open = replace_open;
        self.search.focus_input = true;
        self.search.confirm_lossy = false;
        self.refresh_search(false);
    }

    /// 关闭搜索栏并恢复搜索临时展开的折叠状态（T22）。
    ///
    /// `Esc`、搜索栏 ×、顶栏“搜索”按钮等退出路径统一调用此方法，
    /// 避免搜索的临时展开残留到用户文档状态。
    pub(crate) fn close_search(&mut self) {
        self.restore_search_folds();
        self.search.open = false;
        self.search.replace_open = false;
        self.search.confirm_lossy = false;
        self.search.error = None;
        self.search.branch_root = None;
        self.search.last_primary = self.selected;
    }

    /// 解析本次查找的分支根（T22）：仅“当前分支”范围有效，无效主选返回 `None`（回退整图）。
    ///
    /// 搜索内部跳转改变主选时保留本次搜索的分支根，避免命中列表随上下跳转漂移；
    /// 用户改变主选时（`sync_search_selection` 会清空旧分支根）则跟随新主选。
    fn resolve_search_branch_root(&self) -> Option<NodeId> {
        if self.search.range != SearchRange::Branch {
            return None;
        }
        if self.search.open && self.selected == self.search.last_primary {
            if let Some(root) = self
                .search
                .branch_root
                .filter(|id| self.map.find(*id).is_some())
            {
                return Some(root);
            }
        }
        self.selected.filter(|id| self.map.find(*id).is_some())
    }

    /// 主选变化后同步搜索（T22）：搜索开启且为“当前分支”范围时立即重新查找。
    pub(crate) fn sync_search_selection(&mut self) {
        if self.selected == self.search.last_primary {
            return;
        }
        self.search.last_primary = self.selected;
        // 主选变化意味着新的当前分支；清空旧分支根，下一次解析跟随新主选。
        self.search.branch_root = None;
        if self.search.open && self.search.range == SearchRange::Branch {
            self.refresh_search(false);
        }
    }

    /// 显示/隐藏匹配结果列表（T22）；关闭结果列表时恢复搜索临时展开的折叠状态。
    pub(crate) fn set_search_results_visible(&mut self, visible: bool) {
        if self.search.show_results == visible {
            return;
        }
        self.search.show_results = visible;
        if visible {
            if !self.search.matches.is_empty() {
                self.search.scroll_to_current = true;
            }
        } else {
            self.restore_search_folds();
        }
    }

    pub(crate) fn refresh_search(&mut self, jump: bool) {
        let query = self.search.query.trim().to_string();
        let branch_root = self.resolve_search_branch_root();
        let key = SearchKey {
            query: query.clone(),
            scope: self.search.scope,
            range: self.search.range,
            case_sensitive: self.search.case_sensitive,
            regex: self.search.regex,
            pinyin: self.search.pinyin,
            traditional: self.search.traditional,
            natural_sort: self.search.natural_sort,
            branch_root,
        };
        let criteria_changed = self.search.applied.as_ref() != Some(&key);
        if criteria_changed {
            // 查询、选项或分支变化：恢复上次搜索的临时展开，并从第一个命中重新开始。
            self.restore_search_folds();
            self.search.current = 0;
            self.search.applied = Some(key);
        }
        let options = SearchOptions {
            scope: self.search.scope,
            case_sensitive: self.search.case_sensitive,
            regex: self.search.regex,
            pinyin: self.search.pinyin,
            traditional: self.search.traditional,
            natural_sort: self.search.natural_sort,
        };
        match self.map.search_advanced(&query, options, branch_root) {
            Ok(result) => {
                self.search.error = None;
                self.search.matches = result.matches;
                self.search.occurrences = result.occurrences;
                self.search.note_only = result.note_only;
                self.search.labels = result.labels;
                self.search.branch_root = branch_root;
                if self.search.matches.is_empty() {
                    // 没有命中时不再保留临时展开，避免节点“莫名”保持展开。
                    self.search.current = 0;
                    self.restore_search_folds();
                    self.search.last_primary = self.selected;
                    return;
                }
                if self.search.current >= self.search.matches.len() {
                    self.search.current = 0;
                }
                if jump {
                    let id = self.search.matches[self.search.current];
                    self.search.scroll_to_current = true;
                    self.search_jump_to(id);
                } else {
                    self.search.last_primary = self.selected;
                }
            }
            Err(message) => {
                // 非法正则：清空旧命中/标签/计数并给出提示，不 panic、不修改文档。
                self.search.error = Some(message);
                self.search.matches.clear();
                self.search.labels.clear();
                self.search.note_only.clear();
                self.search.occurrences = 0;
                self.search.current = 0;
                self.search.branch_root = branch_root;
                self.restore_search_folds();
                self.search.last_primary = self.selected;
            }
        }
    }

    /// 恢复搜索临时展开的折叠状态（T22）。
    ///
    /// 只恢复仍由搜索展开的节点；用户手动折叠/展开过的节点已从备份移除，
    /// 不会被这里的恢复逻辑覆盖。
    pub(crate) fn restore_search_folds(&mut self) {
        if self.search.fold_backup.is_empty() {
            return;
        }
        let backup = std::mem::take(&mut self.search.fold_backup);
        let mut changed = false;
        for (id, was_folded) in backup {
            if let Some(node) = self.map.find_mut(id) {
                if was_folded && !node.folded {
                    node.folded = true;
                    changed = true;
                }
            }
        }
        if changed {
            self.map_rev += 1;
        }
    }

    /// 临时展开搜索跳转节点的折叠祖先并记录原始状态（T22）。
    fn expand_ancestors_for_search(&mut self, id: NodeId) -> bool {
        if self.map.find(id).is_none() {
            return false;
        }
        let ancestors = self.map.ancestor_ids(id);
        let mut changed = false;
        for ancestor in ancestors {
            let folded = self
                .map
                .find(ancestor)
                .map(|node| node.folded)
                .unwrap_or(false);
            if folded {
                if !self
                    .search
                    .fold_backup
                    .iter()
                    .any(|(backup_id, _)| *backup_id == ancestor)
                {
                    self.search.fold_backup.push((ancestor, true));
                }
                if let Some(node) = self.map.find_mut(ancestor) {
                    node.folded = false;
                }
                changed = true;
            }
        }
        changed
    }

    /// 搜索跳转：临时展开折叠祖先、选中并居中；不改变本次搜索的分支根（T22）。
    ///
    /// 与普通 `jump_to_node` 不同，这里不永久展开祖先，关闭/切换搜索条件时可恢复；
    /// 同时不经过 `select_only`，避免把“当前分支”范围切换到命中节点自身。
    pub(crate) fn search_jump_to(&mut self, id: NodeId) {
        if self.map.find(id).is_none() {
            return;
        }
        if self.expand_ancestors_for_search(id) {
            self.map_rev += 1;
        }
        self.selected = Some(id);
        self.multi_selected = vec![id];
        self.selection_anchor = Some(id);
        self.search.last_primary = Some(id);
        self.center_node_pending = Some(id);
    }

    /// 用户手动折叠/展开节点后，不再把该节点当作搜索临时展开来恢复（T22）。
    fn forget_search_fold(&mut self, id: NodeId) {
        self.search
            .fold_backup
            .retain(|(backup_id, _)| *backup_id != id);
    }

    /// 高级查找选项（正则/区分大小写/当前分支）启用时禁用替换（T22）。
    ///
    /// 替换规则始终是“不区分大小写的字面量、整图范围”；高级模式下若继续允许替换，
    /// 会出现按钮可用但替换内容与当前命中不一致的误导，因此直接禁用并在界面提示。
    pub(crate) fn replace_advanced_disabled(&self) -> bool {
        self.search.regex || self.search.case_sensitive || self.search.range == SearchRange::Branch
    }

    // -----------------------------------------------------------------------
    // 条件过滤（T23）
    // -----------------------------------------------------------------------

    /// 应用条件过滤：计算匹配项，并仅显示匹配项及其祖先（T23）。
    ///
    /// 只改变视图临时隐藏标记与选区；不修改文档、不更新时间、不产生撤销。
    /// 返回匹配节点数。应用后选区只保留匹配节点中的显式选择，避免批处理误作用于祖先。
    pub(crate) fn apply_filter(&mut self, ctx: &Context) -> usize {
        if self.filter.conditions.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先添加至少一个过滤条件"));
            return 0;
        }
        let now = Self::current_utc_millis();
        // V-01：选区条件在应用过滤时记录当时的选区快照，之后重算保持稳定。
        self.filter.selection = self.selected_ids();
        let matches = self.map.filter_matches_with_options(
            &self.filter.conditions,
            self.filter.logic,
            self.filter.negate,
            now,
            &self.filter.selection,
        );
        let count = matches.len();
        let visible = self.map.apply_filter_visibility_with_options(
            &matches,
            self.filter.show_descendants,
            self.filter.unfold_ancestors,
        );
        self.filter.matches = matches;
        self.filter.active = true;
        self.map_rev += 1;
        self.fit_pending = true;
        self.retain_selection_in_filter_matches();
        self.sync_search_selection();
        // T46/T47：过滤结果变化后同步校正投影/专注/仅路径目标与选区。
        self.reconcile_view_filters_with_filter();
        let total = self.map.total_nodes();
        self.set_status(
            ctx,
            crate::ui_fmt!("已应用过滤：{count} 个匹配节点，显示匹配项及祖先共 {visible}/{total}"),
        );
        count
    }

    /// 清除条件过滤并恢复完整视图（T23）；不修改文档、不产生撤销。
    pub(crate) fn clear_filter(&mut self, ctx: &Context) {
        let had_active = self.filter.active;
        let had_hidden = self.map.clear_filter_visibility();
        self.filter.active = false;
        self.filter.matches.clear();
        self.filter.selection.clear();
        if had_active || had_hidden {
            self.map_rev += 1;
            self.fit_pending = true;
            self.set_status(ctx, crate::i18n::trc("已清除过滤，恢复完整视图"));
        } else {
            self.set_status(ctx, crate::i18n::trc("当前没有生效的过滤"));
        }
        self.sync_search_selection();
        self.reconcile_view_filters_with_filter();
    }

    /// 选中当前过滤的全部匹配节点（不含仅作为祖先显示的节点；T23）。
    ///
    /// 批处理仍只作用于 `selected_ids()`；不会因为过滤而自动批量修改所有结果。
    pub(crate) fn select_all_filter_matches(&mut self, ctx: &Context) {
        if !self.filter.active {
            self.set_status(ctx, crate::i18n::trc("请先应用过滤"));
            return;
        }
        let ids: Vec<NodeId> = self
            .filter
            .matches
            .iter()
            .copied()
            .filter(|id| self.map.find(*id).is_some())
            .collect();
        let Some(&first) = ids.first() else {
            self.set_status(ctx, crate::i18n::trc("当前过滤没有匹配节点"));
            return;
        };
        let count = ids.len();
        self.selected = Some(first);
        self.selection_anchor = Some(first);
        self.multi_selected = ids;
        self.sync_search_selection();
        self.ensure_selection_in_view();
        self.refresh_view_projection();
        self.set_status(
            ctx,
            crate::ui_fmt!("已选中 {count} 个过滤匹配节点（不含仅作为祖先显示的节点）"),
        );
    }

    /// 保存当前过滤条件为命名预设（T23）；同名预设覆盖。
    pub(crate) fn save_filter_preset(&mut self, name: &str, ctx: &Context) -> bool {
        let name = name.trim();
        if name.is_empty() {
            self.set_status(ctx, crate::i18n::trc("预设名称不能为空"));
            return false;
        }
        if self.filter.conditions.is_empty() {
            self.set_status(ctx, crate::i18n::trc("没有可保存的过滤条件"));
            return false;
        }
        let mut preset = FilterPreset::new(name, self.filter.logic, self.filter.conditions.clone());
        preset.negate = self.filter.negate;
        preset.show_descendants = self.filter.show_descendants;
        preset.unfold_ancestors = self.filter.unfold_ancestors;
        let replaced = self.prefs.upsert_filter_preset(preset);
        self.prefs.save();
        self.set_status(
            ctx,
            if replaced {
                crate::ui_fmt!("已更新过滤预设「{name}」")
            } else {
                crate::ui_fmt!("已保存过滤预设「{name}」")
            },
        );
        true
    }

    /// 加载命名过滤预设并立即应用（T23）；预设不存在或无条件的版本不做修改。
    pub(crate) fn load_filter_preset(&mut self, name: &str, ctx: &Context) -> bool {
        let Some(preset) = self
            .prefs
            .filter_presets
            .iter()
            .find(|p| p.name == name)
            .cloned()
        else {
            self.set_status(ctx, crate::ui_fmt!("未找到过滤预设「{name}」"));
            return false;
        };
        if preset.conditions.is_empty() {
            self.set_status(ctx, crate::i18n::trc("该预设没有过滤条件"));
            return false;
        }
        self.filter.logic = preset.logic;
        self.filter.conditions = preset.conditions;
        self.filter.preset_name = preset.name.clone();
        self.filter.negate = preset.negate;
        self.filter.show_descendants = preset.show_descendants;
        self.filter.unfold_ancestors = preset.unfold_ancestors;
        let count = self.apply_filter(ctx);
        self.set_status(
            ctx,
            crate::ui_fmt!("已加载过滤预设「{name}」：{count} 个匹配节点"),
        );
        true
    }

    /// 删除命名过滤预设（T23）。
    pub(crate) fn delete_filter_preset(&mut self, name: &str, ctx: &Context) -> bool {
        let before = self.prefs.filter_presets.len();
        self.prefs.filter_presets.retain(|p| p.name != name);
        if self.prefs.filter_presets.len() == before {
            self.set_status(ctx, crate::ui_fmt!("未找到过滤预设「{name}」"));
            return false;
        }
        self.prefs.save();
        self.set_status(ctx, crate::ui_fmt!("已删除过滤预设「{name}」"));
        true
    }

    /// 加载 FreeMind 1.0.1 `.mmfilter` 文件到当前过滤条件并立即应用（V-01）。
    ///
    /// 文件按 UTF-8 读取，非法时回退 GB18030（FreeMind 的 FileWriter 使用平台默认编码）。
    /// 解析失败不修改当前过滤/文档；成功时选区/颜色/时间无法由 FreeMind 条件表达，
    /// 因此不会出现；多个顶层条件按 OR 载入（见 [`crate::filter::parse_mmfilter`]）。
    pub(crate) fn load_filter_mmfilter_file(&mut self, path: &Path, ctx: &Context) -> bool {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("加载 .mmfilter 失败：读取文件失败：{e}"),
                );
                return false;
            }
        };
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(e) => encoding_rs::GB18030.decode(&e.into_bytes()).0.into_owned(),
        };
        let (logic, conditions, negate) = match crate::filter::parse_mmfilter(&text) {
            Ok(parsed) => parsed,
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!(
                        "加载 .mmfilter 失败：{e}",
                        e = crate::i18n::tt(&e.to_string())
                    ),
                );
                return false;
            }
        };
        self.filter.logic = logic;
        self.filter.conditions = conditions;
        self.filter.negate = negate;
        self.filter.show_descendants = false;
        self.filter.unfold_ancestors = false;
        self.filter.preset_name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let count = self.apply_filter(ctx);
        let terms = self.filter.conditions.len();
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已加载 .mmfilter：{count} 个匹配节点，{terms} 项条件",
                count = count,
                terms = terms
            ),
        );
        true
    }

    /// 把当前过滤条件导出为 FreeMind `.mmfilter` 文件（V-01）；失败不写文件。
    pub(crate) fn save_filter_mmfilter_file(&mut self, path: &Path, ctx: &Context) -> bool {
        if self.filter.conditions.is_empty() {
            self.set_status(ctx, crate::i18n::trc("没有可导出的过滤条件"));
            return false;
        }
        let text = match crate::filter::to_mmfilter(
            &self.filter.conditions,
            self.filter.logic,
            self.filter.negate,
        ) {
            Ok(text) => text,
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!(
                        "导出 .mmfilter 失败：{e}",
                        e = crate::i18n::tt(&e.to_string())
                    ),
                );
                return false;
            }
        };
        match write_file_atomic(path, text.as_bytes()) {
            Ok(()) => {
                self.set_status(ctx, crate::ui_fmt!("已导出 .mmfilter：{}", path.display()));
                true
            }
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("导出 .mmfilter 失败：写入文件失败：{e}"),
                );
                false
            }
        }
    }

    /// UI：选择 `.mmfilter` 文件并加载（V-01）。
    pub(crate) fn load_filter_mmfilter_dialog(&mut self, ctx: &Context) {
        if let Some(path) = crate::platform::pick_file(
            crate::i18n::trc("FreeMind 过滤条件 (.mmfilter)"),
            &["mmfilter"],
        ) {
            self.load_filter_mmfilter_file(&path, ctx);
        }
    }

    /// UI：选择保存位置并导出当前过滤条件为 `.mmfilter`（V-01）。
    pub(crate) fn save_filter_mmfilter_dialog(&mut self, ctx: &Context) {
        let Some(path) = crate::platform::save_file(
            crate::i18n::trc("FreeMind 过滤条件 (.mmfilter)"),
            &["mmfilter"],
            "filter.mmfilter",
            None,
        ) else {
            return;
        };
        let path = if path.extension().is_none() {
            path.with_extension("mmfilter")
        } else {
            path
        };
        self.save_filter_mmfilter_file(&path, ctx);
    }

    /// 过滤生效时仅保留匹配节点中的选区；主选不在匹配中则改选其它匹配或清空。
    fn retain_selection_in_filter_matches(&mut self) {
        let matched: HashSet<NodeId> = self.filter.matches.iter().copied().collect();
        self.multi_selected
            .retain(|id| matched.contains(id) && self.map.find(*id).is_some());
        if let Some(selected) = self.selected {
            if !matched.contains(&selected) {
                self.selected = self.multi_selected.first().copied();
            }
        }
        if self.selected.is_none() {
            self.selected = self.multi_selected.first().copied();
        }
        if let Some(selected) = self.selected {
            if !self.multi_selected.contains(&selected) {
                self.multi_selected.insert(0, selected);
            }
        }
        if self
            .selection_anchor
            .map(|id| !self.multi_selected.contains(&id))
            .unwrap_or(false)
        {
            self.selection_anchor = self.selected;
        }
    }

    /// 过滤视图刷新后移除被隐藏节点上的选区（T23）。
    fn prune_hidden_selection(&mut self) {
        let visible: Vec<NodeId> = self
            .multi_selected
            .iter()
            .copied()
            .filter(|id| {
                self.map
                    .find(*id)
                    .map(|node| !node.filter_hidden)
                    .unwrap_or(false)
            })
            .collect();
        self.multi_selected = visible;
        if let Some(selected) = self.selected {
            if self
                .map
                .find(selected)
                .map(|node| node.filter_hidden)
                .unwrap_or(true)
            {
                self.selected = self.multi_selected.first().copied();
            }
        }
        if self.selected.is_none() {
            self.selected = self.multi_selected.first().copied();
        }
        if let Some(selected) = self.selected {
            if !self.multi_selected.contains(&selected) {
                self.multi_selected.insert(0, selected);
            }
        }
        if self
            .selection_anchor
            .map(|id| !self.multi_selected.contains(&id))
            .unwrap_or(false)
        {
            self.selection_anchor = self.selected;
        }
    }

    /// 重新计算过滤匹配与视图隐藏标记（仅视图状态，T23）。
    fn reapply_filter_visibility(&mut self) {
        if self.filter.active && !self.filter.conditions.is_empty() {
            let now = Self::current_utc_millis();
            let matches = self.map.filter_matches_with_options(
                &self.filter.conditions,
                self.filter.logic,
                self.filter.negate,
                now,
                &self.filter.selection,
            );
            self.map.apply_filter_visibility_with_options(
                &matches,
                self.filter.show_descendants,
                self.filter.unfold_ancestors,
            );
            self.filter.matches = matches;
        } else {
            let _ = self.map.clear_filter_visibility();
            if self.filter.active {
                self.filter.active = false;
            }
            self.filter.matches.clear();
        }
    }

    /// 切换/新建文档时清理视图过滤状态（预设仍保留在偏好中；T23）。
    fn reset_filter_state_for_document(&mut self) {
        let had_hidden = self.map.clear_filter_visibility();
        if had_hidden {
            // T23/T69：即使调用方未替换地图，清除隐藏标记也会改变可见集合与布局几何；
            // 推进地图版本使布局/增量布局、大纲行缓存与缩略图缓存一并失效。
            self.map_rev += 1;
        }
        self.filter.open = false;
        self.filter.active = false;
        self.filter.logic = FilterLogic::And;
        self.filter.conditions.clear();
        self.filter.matches.clear();
        self.filter.preset_name.clear();
        self.filter.negate = false;
        self.filter.show_descendants = false;
        self.filter.unfold_ancestors = false;
        self.filter.selection.clear();
    }

    /// 生成“全部替换”计划：只包含实际发生变化的字段，并统计会丢失格式的
    /// 富文本标题/备注（T02/T06）。在写入前完成全部计算，保证失败不部分执行。
    fn plan_replace_all(
        &self,
        query: &str,
        replacement: &str,
        scope: SearchScope,
    ) -> ReplaceAllPlan {
        let mut plan = ReplaceAllPlan::default();
        self.map.for_each(|node| {
            let mut field = ReplaceFieldPlan::default();
            if matches!(scope, SearchScope::Title | SearchScope::Both) {
                let old = node_title_plain(node);
                let (new, count) = replace_ci_literal(&old, query, replacement, None);
                if count > 0 && new != old {
                    field.title = Some(new);
                    field.occurrences += count;
                    field.title_lossy = node
                        .rich_html
                        .as_deref()
                        .map(crate::rich::html_body_has_formatting)
                        .unwrap_or(false);
                }
            }
            if matches!(scope, SearchScope::Note | SearchScope::Both) {
                if let Some(old) = node.note.as_deref() {
                    let (new, count) = replace_ci_literal(old, query, replacement, None);
                    if count > 0 && new != old {
                        field.note = Some(new);
                        field.occurrences += count;
                        field.note_lossy = node
                            .note_html
                            .as_deref()
                            .map(crate::rich::html_body_has_formatting)
                            .unwrap_or(false);
                    }
                }
            }
            if field.occurrences == 0 {
                return;
            }
            if field.title_lossy {
                plan.lossy_titles += 1;
            }
            if field.note_lossy {
                plan.lossy_notes += 1;
            }
            plan.occurrences += field.occurrences;
            plan.changes.push((node.id, field));
        });
        plan
    }

    /// 单个替换：仅替换当前命中节点中按范围的第一处（T06）。
    /// 若该字段含富文本格式且未确认，则不修改任何内容并请求确认（T02）。
    /// 存在活动节点编辑或有待确认对话框时拒绝替换，避免覆盖未提交的编辑。
    pub(crate) fn replace_current(&mut self, ctx: &Context, allow_lossy: bool) {
        if !self.ensure_writable(ctx, crate::i18n::trc("替换文本")) {
            return;
        }
        if self.replace_advanced_disabled() {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                crate::i18n::trc("高级查找（正则/区分大小写/当前分支）启用时不能替换；请切回“整图 + 不区分大小写 + 字面量”后重试"),
            );
            return;
        }
        if self.replace_blocked() {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                crate::i18n::trc("请先完成当前编辑或关闭对话框，再执行替换"),
            );
            return;
        }
        let query = self.search.query.trim().to_string();
        if query.is_empty() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, crate::i18n::trc("查找内容为空，未替换任何内容"));
            return;
        }
        if self.search.matches.is_empty() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, crate::i18n::trc("没有可替换的匹配"));
            return;
        }
        let current = self.search.current.min(self.search.matches.len() - 1);
        let id = self.search.matches[current];
        let Some((title, note, title_lossy, note_lossy)) = self.map.find(id).map(|node| {
            (
                node_title_plain(node),
                node.note.clone(),
                node.rich_html
                    .as_deref()
                    .map(crate::rich::html_body_has_formatting)
                    .unwrap_or(false),
                node.note_html
                    .as_deref()
                    .map(crate::rich::html_body_has_formatting)
                    .unwrap_or(false),
            )
        }) else {
            self.refresh_search(false);
            self.search.confirm_lossy = false;
            self.set_status(ctx, crate::i18n::trc("当前匹配已不存在，请重试"));
            return;
        };
        let replacement = self.search.replace.clone();
        // 同一节点同时命中标题与备注时，按“标题优先”只替换第一处（T06）。
        let title_matches = matches!(self.search.scope, SearchScope::Title | SearchScope::Both)
            && !ci_match_ranges(&title, &query).is_empty();
        let note_matches = matches!(self.search.scope, SearchScope::Note | SearchScope::Both)
            && note
                .as_deref()
                .map(|n| !ci_match_ranges(n, &query).is_empty())
                .unwrap_or(false);
        enum TargetField {
            Title,
            Note,
        }
        let (field, new_text, lossy) = if title_matches {
            let (new, count) = replace_ci_literal(&title, &query, &replacement, Some(1));
            if new == title || count == 0 {
                self.search.confirm_lossy = false;
                self.set_status(ctx, crate::i18n::trc("替换文本与原文相同，未修改"));
                return;
            }
            (TargetField::Title, new, title_lossy)
        } else if note_matches {
            let old = note.unwrap_or_default();
            let (new, count) = replace_ci_literal(&old, &query, &replacement, Some(1));
            if new == old || count == 0 {
                self.search.confirm_lossy = false;
                self.set_status(ctx, crate::i18n::trc("替换文本与原文相同，未修改"));
                return;
            }
            (TargetField::Note, new, note_lossy)
        } else {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                crate::i18n::trc("当前匹配不在所选范围或已改变，请重试"),
            );
            return;
        };
        if lossy && !allow_lossy {
            self.search.confirm_lossy = true;
            self.set_status(
                ctx,
                crate::i18n::trc(crate::i18n::trc(
                    "当前命中含富文本格式，继续替换将只保留纯文本；再次点击替换按钮确认",
                )),
            );
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            match field {
                TargetField::Title => apply_title_replacement(node, new_text),
                TargetField::Note => apply_note_replacement(node, new_text),
            }
        }
        self.touch();
        self.search.confirm_lossy = false;
        self.refresh_search(self.search.open);
        let remaining = self.search.occurrences;
        self.set_status(
            ctx,
            if remaining > 0 {
                crate::ui_fmt!("已替换 1 处，剩余 {remaining} 处")
            } else {
                crate::i18n::trc("已替换 1 处，已无匹配").to_string()
            },
        );
    }

    /// 全部替换：替换当前范围内所有节点、所有字段的全部出现，一次撤销（T06）。
    /// 需要降级富文本标题/备注格式时先确认；未确认时不写入任何内容（T02）。
    pub(crate) fn replace_all(&mut self, ctx: &Context, allow_lossy: bool) {
        if !self.ensure_writable(ctx, crate::i18n::trc("全部替换")) {
            return;
        }
        if self.replace_advanced_disabled() {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                crate::i18n::trc("高级查找（正则/区分大小写/当前分支）启用时不能替换；请切回“整图 + 不区分大小写 + 字面量”后重试"),
            );
            return;
        }
        if self.replace_blocked() {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                crate::i18n::trc("请先完成当前编辑或关闭对话框，再执行替换"),
            );
            return;
        }
        let query = self.search.query.trim().to_string();
        if query.is_empty() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, crate::i18n::trc("查找内容为空，未替换任何内容"));
            return;
        }
        let replacement = self.search.replace.clone();
        let plan = self.plan_replace_all(&query, &replacement, self.search.scope);
        if plan.occurrences == 0 {
            self.search.confirm_lossy = false;
            self.set_status(ctx, crate::i18n::trc("没有需要替换的命中，未修改"));
            return;
        }
        if !allow_lossy && (plan.lossy_titles > 0 || plan.lossy_notes > 0) {
            self.search.confirm_lossy = true;
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "有 {} 个富文本标题、{} 个带格式备注将在替换时只保留纯文本；再次点击「全部替换」确认",
                    plan.lossy_titles, plan.lossy_notes
                ),
            );
            return;
        }
        let nodes = plan.changes.len();
        let occurrences = plan.occurrences;
        self.push_undo();
        for (id, change) in plan.changes {
            if let Some(node) = self.map.find_mut(id) {
                if let Some(title) = change.title {
                    apply_title_replacement(node, title);
                }
                if let Some(note) = change.note {
                    apply_note_replacement(node, note);
                }
            }
        }
        self.touch();
        self.search.confirm_lossy = false;
        self.refresh_search(self.search.open);
        self.set_status(
            ctx,
            crate::ui_fmt!("已替换 {occurrences} 处（{nodes} 个节点）"),
        );
    }

    /// 批量替换是否应被当前活动编辑/对话框暂时阻止（T06）。
    pub(crate) fn replace_blocked(&self) -> bool {
        self.editing.is_some()
            || self.note_editor.is_some()
            || self.rich_editor.is_some()
            || self.note_panel.has_dirty_for(&self.map)
            || self.pending_save.is_some()
            || self.draft_recovery.is_some()
            || self.pending_conflict.is_some()
            || self.pending_keep_delete.is_some()
            || self.pending_merge.is_some()
            || self.history_view.is_some()
            || self.link_editor.is_some()
            || self.arrow_editor.is_some()
            || self.pending_link_open.is_some()
            || self.link_notice.is_some()
            || self.show_close_dialog
    }

    pub(crate) fn search_step(&mut self, forward: bool) {
        if self.search.matches.is_empty() {
            return;
        }
        let len = self.search.matches.len();
        self.search.current = if forward {
            (self.search.current + 1) % len
        } else {
            (self.search.current + len - 1) % len
        };
        let id = self.search.matches[self.search.current];
        self.search_jump_to(id);
        self.search.scroll_to_current = true;
    }

    /// 跳转到指定节点：自动展开其折叠祖先、选中并在下一帧居中显示。
    pub(crate) fn jump_to_node(&mut self, id: NodeId) {
        if self.map.find(id).is_none() {
            return;
        }
        if self.map.expand_ancestors(id) {
            self.map_rev += 1;
        }
        self.select_only(id);
        self.center_node_pending = Some(id);
    }

    // -----------------------------------------------------------------------
    // 视图操作与自动跟随
    // -----------------------------------------------------------------------

    pub(crate) fn fit_view(&mut self, canvas: Rect) {
        let b = self.layout.bounds;
        if !b.is_finite() || b.width() < 1.0 || b.height() < 1.0 {
            self.view = View {
                pan: Vec2::ZERO,
                zoom: 1.0,
            };
            return;
        }
        let zx = (canvas.width() - 70.0).max(80.0) / b.width();
        let zy = (canvas.height() - 70.0).max(80.0) / b.height();
        let zoom = zx.min(zy).clamp(0.2, 1.5);
        self.view.zoom = zoom;
        self.view.pan = -(b.center().to_vec2() * zoom);
    }

    /// 围绕指定画布屏幕点缩放：该点下方的世界坐标在缩放前后保持不动（双指捏合触点中心）。
    pub(crate) fn zoom_about(&mut self, pointer: Pos2, canvas: Rect, factor: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let new_zoom = (self.view.zoom * factor).clamp(0.15, 4.0);
        if (new_zoom - self.view.zoom).abs() < 1e-4 {
            return;
        }
        let world = self.view.to_world(canvas, pointer);
        self.view.zoom = new_zoom;
        self.view.pan = pointer - canvas.center() - world.to_vec2() * new_zoom;
    }

    pub(crate) fn zoom_at(&mut self, pointer: Pos2, canvas: Rect, scroll: f32) {
        let factor = (scroll * 0.0015).exp();
        self.zoom_about(pointer, canvas, factor);
    }

    pub(crate) fn zoom_by(&mut self, canvas: Rect, factor: f32) {
        let center = canvas.center();
        let world = self.view.to_world(canvas, center);
        let z = (self.view.zoom * factor).clamp(0.15, 4.0);
        self.view.zoom = z;
        self.view.pan = -world.to_vec2() * z;
    }

    /// 把目标节点居中到画布中央。
    pub(crate) fn center_on_node(&mut self, id: NodeId) {
        let Some(nb) = self.layout.boxes.get(&id) else {
            return;
        };
        self.view.pan = -(nb.rect.center().to_vec2() * self.view.zoom);
    }

    /// 若目标节点超出画布安全区域，自动平移视口使其可见（Auto-Pan）。
    pub(crate) fn ensure_node_visible(&mut self, id: NodeId, canvas: Rect) {
        if !canvas.is_finite() || canvas.width() < 80.0 || canvas.height() < 80.0 {
            return;
        }
        let Some(nb) = self.layout.boxes.get(&id) else {
            return;
        };
        let scr = self.view.rect_to_screen(canvas, nb.rect);
        let safe = canvas.shrink(48.0);
        if safe.width() <= 0.0 || safe.height() <= 0.0 {
            return;
        }
        let mut dx = 0.0f32;
        let mut dy = 0.0f32;
        if scr.left() < safe.left() {
            dx = safe.left() - scr.left();
        } else if scr.right() > safe.right() {
            dx = safe.right() - scr.right();
        }
        if scr.top() < safe.top() {
            dy = safe.top() - scr.top();
        } else if scr.bottom() > safe.bottom() {
            dy = safe.bottom() - scr.bottom();
        }
        if dx != 0.0 || dy != 0.0 {
            self.view.pan += Vec2::new(dx, dy);
        }
    }

    pub(crate) fn navigate(&mut self, dir: NavDir) {
        let Some(sel) = self.selected else {
            self.select_only(self.map.root.id);
            return;
        };
        let Some(cur) = self.layout.boxes.get(&sel) else {
            return;
        };
        let cur_c = cur.rect.center();
        let mut best: Option<(f32, NodeId)> = None;
        for (id, nb) in &self.layout.boxes {
            if *id == sel {
                continue;
            }
            let d = nb.rect.center() - cur_c;
            let (primary, secondary) = match dir {
                NavDir::Right => (d.x, d.y.abs()),
                NavDir::Left => (-d.x, d.y.abs()),
                NavDir::Down => (d.y, d.x.abs()),
                NavDir::Up => (-d.y, d.x.abs()),
            };
            if primary <= 2.0 {
                continue;
            }
            let score = primary + secondary * 2.0;
            if best.map(|(s, _)| score < s).unwrap_or(true) {
                best = Some((score, *id));
            }
        }
        if let Some((_, id)) = best {
            self.select_only(id);
            self.ensure_visible_pending = Some(id);
        }
    }

    // -----------------------------------------------------------------------
    // 三区拖拽提交
    // -----------------------------------------------------------------------

    /// 结束节点拖拽：支持多选整组移动/复制、顶层去重、按文档顺序、循环拒绝与
    /// 原子失败；一次撤销（T21）。
    pub(crate) fn finish_drag(&mut self, ctx: &Context) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let Some(drop) = self.drop_target.take() else {
            self.clear_drag_source_tracking();
            return;
        };
        // T26：拖拽源文档与当前扁平文档不同 → 跨图拖放（默认复制整棵子树，源文档不变）。
        let source_uid = self.tabs.drag_source_uid.take();
        // 拖拽启动时源窗格的专注/仅路径视图约束（T46/T47）：约束跨图复制的源节点可见性。
        let source_focus_root = self.tabs.drag_source_focus_root.take();
        let source_path_only = self.tabs.drag_source_path_only.take();
        let same_doc = source_uid
            .map(|u| u == self.current_doc_uid())
            .unwrap_or(true);
        // T47 只读：禁止任何拖动提交（同图移动/复制与跨图复制/资源写入都受保护）。
        if !self.ensure_writable(ctx, crate::i18n::trc("拖动节点")) {
            return;
        }
        if !same_doc {
            self.finish_cross_doc_drop(
                drag,
                drop,
                source_uid.unwrap_or(0),
                source_focus_root,
                source_path_only,
                ctx,
            );
            return;
        }
        let copy = drag.copy || ctx.input(|i| i.modifiers.command);
        let group = self.drag_group_for(drag.id);
        if group.is_empty() {
            return;
        }
        if group
            .iter()
            .any(|id| self.map.is_root(*id) || self.focus_root == Some(*id))
        {
            self.set_status(
                ctx,
                if copy {
                    crate::i18n::trc("根节点/专注临时根不能复制为其他分支")
                } else {
                    crate::i18n::trc("根节点/专注临时根不能移动")
                },
            );
            return;
        }
        // 组内节点不能充当落点；遇到时整次操作拒绝，避免任何部分执行。
        if group.contains(&drop.node_id) {
            return;
        }
        if !copy
            && group
                .iter()
                .any(|id| self.map.is_descendant_of(drop.node_id, *id))
        {
            self.set_status(
                ctx,
                crate::i18n::trc("不能把选中的节点移动到自己或自己的子节点下"),
            );
            return;
        }

        let view_root = self.view_root_id();
        let (new_parent, base_index, new_pos) = match drop.zone {
            DropZone::RootLeft => {
                let idx = self
                    .map
                    .find(view_root)
                    .map(|n| n.children.len())
                    .unwrap_or(0);
                let pos = if view_root == self.map.root.id {
                    Some("left".to_string())
                } else {
                    None
                };
                (view_root, idx, pos)
            }
            DropZone::RootRight => {
                let idx = self
                    .map
                    .find(view_root)
                    .map(|n| n.children.len())
                    .unwrap_or(0);
                let pos = if view_root == self.map.root.id {
                    Some("right".to_string())
                } else {
                    None
                };
                (view_root, idx, pos)
            }
            DropZone::Into => {
                let Some(node) = self.map.find(drop.node_id) else {
                    return;
                };
                let idx = node.children.len();
                (drop.node_id, idx, None)
            }
            DropZone::Before | DropZone::After => {
                let Some(parent) = self.map.parent_of(drop.node_id) else {
                    return;
                };
                let Some(target_idx) = self.map.index_of(parent, drop.node_id) else {
                    return;
                };
                let idx = if drop.zone == DropZone::Before {
                    target_idx
                } else {
                    target_idx + 1
                };
                let pos = if parent == self.map.root.id {
                    self.map.find(drop.node_id).and_then(|n| n.position.clone())
                } else {
                    None
                };
                (parent, idx, pos)
            }
        };
        // 目标父节点必须存在；移动时还不能位于任一源节点自身或子树内（阻止循环）。
        if self.map.find(new_parent).is_none() {
            return;
        }
        if !copy
            && group
                .iter()
                .any(|id| *id == new_parent || self.map.is_descendant_of(new_parent, *id))
        {
            self.set_status(
                ctx,
                crate::i18n::trc("不能把选中的节点移动到自己或自己的子节点下"),
            );
            return;
        }

        let root_id = self.map.root.id;
        let before_dirty = self.dirty;
        if copy {
            let mut subtrees = Vec::with_capacity(group.len());
            for id in &group {
                let Some(subtree) = self.map.find(*id).cloned() else {
                    return;
                };
                subtrees.push(subtree);
            }
            self.push_undo();
            let mut new_ids = Vec::with_capacity(group.len());
            for (offset, subtree) in subtrees.into_iter().enumerate() {
                let Some(new_id) =
                    self.map
                        .insert_subtree(new_parent, subtree, Some(base_index + offset))
                else {
                    if let Some(prev) = self.undo.pop() {
                        self.map = prev;
                        self.dirty = before_dirty;
                    }
                    self.set_status(ctx, crate::i18n::trc("复制失败；未修改文档"));
                    return;
                };
                if let Some(node) = self.map.find_mut(new_id) {
                    // 根级节点才保留分支方向；复制到非根层级时清除根级 POSITION。
                    node.position = if new_parent == root_id {
                        new_pos.clone()
                    } else {
                        None
                    };
                }
                new_ids.push(new_id);
            }
            let Some(&fallback) = new_ids.first() else {
                if let Some(prev) = self.undo.pop() {
                    self.map = prev;
                    self.dirty = before_dirty;
                }
                return;
            };
            let primary = group
                .iter()
                .position(|id| *id == drag.id)
                .and_then(|idx| new_ids.get(idx).copied())
                .unwrap_or(fallback);
            self.touch();
            self.select_group(&new_ids, primary);
            self.ensure_visible_pending = Some(primary);
            let status = if group.len() == 1 {
                crate::i18n::trc("已复制节点（Ctrl 拖动）").to_string()
            } else {
                crate::ui_fmt!("已复制 {} 个节点（Ctrl 拖动）", group.len())
            };
            self.set_status(ctx, status);
            return;
        }

        // 移动：先计算组内处于目标位置之前的节点数，摘除后修正插入下标。
        let removed_before = group
            .iter()
            .filter(|id| {
                self.map.parent_of(**id) == Some(new_parent)
                    && self
                        .map
                        .index_of(new_parent, **id)
                        .map(|idx| idx < base_index)
                        .unwrap_or(false)
            })
            .count();
        let insert_index = base_index.saturating_sub(removed_before);
        self.push_undo();
        let Some(detached) = self.detach_nodes_for_move(&group) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = before_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("移动失败；未修改文档"));
            return;
        };
        if let Some(parent_node) = self.map.find_mut(new_parent) {
            let at = insert_index.min(parent_node.children.len());
            parent_node.children.splice(at..at, detached);
            parent_node.folded = false;
        } else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = before_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("移动失败；未修改文档"));
            return;
        }
        for id in &group {
            if let Some(node) = self.map.find_mut(*id) {
                if new_parent == root_id {
                    if let Some(pos) = &new_pos {
                        node.position = Some(pos.clone());
                    }
                }
            }
        }
        self.touch();
        self.select_group(&group, drag.id);
        self.ensure_visible_pending = Some(drag.id);
        let status = if group.len() == 1 {
            crate::i18n::trc("已移动节点").to_string()
        } else {
            crate::ui_fmt!("已移动 {} 个节点", group.len())
        };
        self.set_status(ctx, status);
    }

    /// T26：跨图拖放结算——把源文档的拖拽组整棵子树**复制**到当前（目标）文档的落点位置。
    ///
    /// - 源文档完全不修改（不删除/不移动节点，不写文件）；只读模式（T47）下即使直接调用也会拒绝；
    /// - 源拖拽组按源文档选区与拖拽启动时源窗格的专注/仅路径视图约束计算：根节点/专注临时根拒绝，
    ///   T23 过滤隐藏或投影之外的节点不参与复制（T46/T47/T23 与分屏的隔离）；
    /// - 复制沿用既有复制规则（`MindMap::insert_subtree`）：目标分配全新运行期 ID，复制节点清除文件内 ID、
    ///   全部箭头链接与保存风险标记，并清掉源文档的 T23 过滤隐藏标记（到目标后由目标过滤重新计算）；
    /// - 落点换算与同图拖放一致：专注模式（T47）下的根区块以当前专注临时根为插入父节点；根级落点才保留分支方向；
    /// - 图片资源交给 [`crate::media::migrate_copied_resources`]（T29–T31 同一套规则）：目标已保存时复制到目标
    ///   目录并改写为相对路径（不覆盖同名不同内容、相同内容复用、缺失保留原引用、暂存图片写入目标 images/ 且
    ///   不消费源 token）；目标未保存时相对引用改写为绝对路径、暂存图片注册为新的独立 token；失败由 media
    ///   回滚本次新建文件并整体放弃，不留下半套目标修改；源文件/源图绝不修改或删除；
    /// - 根节点、源节点缺失、目标父节点无效、源标签页已关闭等失败情况不修改目标文档与撤销/重做栈。
    fn finish_cross_doc_drop(
        &mut self,
        drag: Dragging,
        drop: DropTarget,
        source_uid: u64,
        source_focus_root: Option<NodeId>,
        source_path_only: Option<NodeId>,
        ctx: &Context,
    ) {
        // T47 只读模式：直接调用也要阻止跨图复制与资源写入（finish_drag 已先给出提示）。
        if !self.ensure_writable(ctx, crate::i18n::trc("拖动节点")) {
            return;
        }
        // 源文档：正常流程中它是另一窗格的文档（临时交换后位于 split_other_idx）；兜底查找同 uid 的非活动条目。
        let Some(src_idx) = self
            .split_other_idx()
            .filter(|&i| self.tabs.entries[i].uid == source_uid)
            .or_else(|| {
                self.tabs
                    .entries
                    .iter()
                    .position(|t| t.uid == source_uid && t.uid != self.current_doc_uid())
            })
        else {
            self.set_status(
                ctx,
                crate::i18n::trc("跨图拖放失败：源标签页已关闭；文档未修改"),
            );
            return;
        };
        let (group, subtrees, source_dir) = {
            let src_doc = &self.tabs.entries[src_idx].doc;
            let group = drag_group_in_doc(src_doc, drag.id, source_focus_root, source_path_only);
            if group.is_empty() {
                self.set_status(
                    ctx,
                    crate::i18n::trc("跨图拖放失败：源节点已不存在或不在当前视图内（被过滤/专注/仅路径隐藏）；文档未修改"),
                );
                return;
            }
            if group
                .iter()
                .any(|id| src_doc.map.is_root(*id) || source_focus_root == Some(*id))
            {
                self.set_status(
                    ctx,
                    crate::i18n::trc("根节点/专注临时根不能跨图拖放；文档未修改"),
                );
                return;
            }
            let mut subtrees: Vec<Node> = group
                .iter()
                .filter_map(|id| src_doc.map.find(*id).cloned())
                .collect();
            if subtrees.len() != group.len() {
                self.set_status(
                    ctx,
                    crate::i18n::trc("跨图拖放失败：源节点已不存在；文档未修改"),
                );
                return;
            }
            // T23 过滤隐藏标记只属于源文档视图，不能随复制带到目标文档；由目标 touch 重新计算可见性。
            for node in &mut subtrees {
                clear_filter_hidden_in_subtree(node);
            }
            let source_dir = src_doc
                .file_path
                .as_ref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf());
            (group, subtrees, source_dir)
        };

        // 目标落点换算（与同图拖放一致）：专注模式下根区块插入到专注临时根下（T47），其余按真实根。
        let view_root = self.view_root_id();
        let root_id = self.map.root.id;
        let (new_parent, base_index, new_pos) = match drop.zone {
            DropZone::RootLeft | DropZone::RootRight => {
                let idx = self
                    .map
                    .find(view_root)
                    .map(|n| n.children.len())
                    .unwrap_or(0);
                let pos = if view_root == root_id {
                    Some(
                        if drop.zone == DropZone::RootLeft {
                            "left"
                        } else {
                            "right"
                        }
                        .to_string(),
                    )
                } else {
                    None
                };
                (view_root, idx, pos)
            }
            DropZone::Into => {
                let Some(node) = self.map.find(drop.node_id) else {
                    self.set_status(
                        ctx,
                        crate::i18n::trc("跨图拖放失败：目标节点不存在；文档未修改"),
                    );
                    return;
                };
                let idx = node.children.len();
                (drop.node_id, idx, None)
            }
            DropZone::Before | DropZone::After => {
                let Some(parent) = self.map.parent_of(drop.node_id) else {
                    self.set_status(
                        ctx,
                        crate::i18n::trc("跨图拖放失败：目标节点不存在；文档未修改"),
                    );
                    return;
                };
                let Some(target_idx) = self.map.index_of(parent, drop.node_id) else {
                    self.set_status(
                        ctx,
                        crate::i18n::trc("跨图拖放失败：目标节点不存在；文档未修改"),
                    );
                    return;
                };
                let idx = if drop.zone == DropZone::Before {
                    target_idx
                } else {
                    target_idx + 1
                };
                let pos = if parent == root_id {
                    self.map.find(drop.node_id).and_then(|n| n.position.clone())
                } else {
                    None
                };
                (parent, idx, pos)
            }
        };
        if self.map.find(new_parent).is_none() {
            self.set_status(
                ctx,
                crate::i18n::trc("跨图拖放失败：目标父节点不存在；文档未修改"),
            );
            return;
        }
        let target_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());

        // 1) 先在目标地图副本上完成插入（纯内存；失败直接放弃，不触碰目标文档与撤销/重做栈）。
        let mut staged = self.map.clone();
        let mut new_ids: Vec<NodeId> = Vec::with_capacity(subtrees.len());
        for (offset, subtree) in subtrees.into_iter().enumerate() {
            let Some(new_id) =
                staged.insert_subtree(new_parent, subtree, Some(base_index + offset))
            else {
                self.set_status(
                    ctx,
                    crate::i18n::trc("跨图复制失败：目标地图未能插入子树；文档未修改"),
                );
                return;
            };
            if let Some(node) = staged.find_mut(new_id) {
                // 与同图 Ctrl 复制一致：只有插入到根级时才保留分支方向，非根层级清除根级 POSITION。
                node.position = if new_parent == root_id {
                    new_pos.clone()
                } else {
                    None
                };
            }
            new_ids.push(new_id);
        }
        let Some(&primary_fallback) = new_ids.first() else {
            return;
        };

        // 2a) 自定义图标资源迁移（T37 + T26）：对齐 T31 资源迁移规则；先迁移图标，若随后
        //     图片迁移失败则删除本次已写入的图标文件，不留下半套目标修改。
        let (icon_mapping, icon_report, icon_created) = {
            let copied_nodes: Vec<&Node> =
                new_ids.iter().filter_map(|id| staged.find(*id)).collect();
            match crate::icons::migrate_copied_icons(
                &copied_nodes,
                source_dir.as_deref(),
                target_dir.as_deref(),
            ) {
                Ok(v) => v,
                Err(e) => {
                    self.set_status(ctx, crate::ui_fmt!("跨图复制失败：{e}；文档未修改"));
                    return;
                }
            }
        };
        // 2b) 图片资源迁移：复用 media.rs 的 T29–T31 规则（扫描/唯一命名/复制/改写/暂存图片/失败回滚）。
        let (mapping, report) = {
            let copied_nodes: Vec<&Node> =
                new_ids.iter().filter_map(|id| staged.find(*id)).collect();
            match crate::media::migrate_copied_resources(
                &copied_nodes,
                source_dir.as_deref(),
                target_dir.as_deref(),
            ) {
                Ok(v) => v,
                Err(e) => {
                    // 图片迁移失败：回滚本次已写入目标目录的图标文件。
                    for path in &icon_created {
                        let _ = std::fs::remove_file(path);
                    }
                    self.set_status(ctx, crate::ui_fmt!("跨图复制失败：{e}；文档未修改"));
                    return;
                }
            }
        };
        // 只改写本次复制出的新节点；目标文档原有节点的同名 src/图标引用保持不动。
        if !mapping.is_empty() {
            for &id in &new_ids {
                if let Some(node) = staged.find_mut(id) {
                    rewrite_node_img_srcs_with_mapping(node, &mapping);
                }
            }
        }
        if !icon_mapping.is_empty() {
            for &id in &new_ids {
                if let Some(node) = staged.find_mut(id) {
                    rewrite_node_icon_codes_with_mapping(node, &icon_mapping);
                }
            }
        }

        // 3) 提交：一次撤销记录（目标文档），选中新节点并保证其可见；重做栈按正常编辑清空。
        let primary = group
            .iter()
            .position(|id| *id == drag.id)
            .and_then(|idx| new_ids.get(idx).copied())
            .unwrap_or(primary_fallback);
        self.push_undo();
        self.map = staged;
        self.touch();
        self.select_group(&new_ids, primary);
        self.ensure_visible_pending = Some(primary);
        let image_note = if report.copied + report.reused == 0 && report.missing.is_empty() {
            String::new()
        } else {
            crate::ui_fmt!(
                "图片资源：复制 {}、复用/保留 {}、缺失 {}",
                report.copied,
                report.reused,
                report.missing.len()
            )
        };
        let icon_note =
            if icon_report.copied + icon_report.reused == 0 && icon_report.missing.is_empty() {
                String::new()
            } else {
                crate::ui_fmt!(
                    "自定义图标：复制 {}、复用/保留 {}、缺失 {}",
                    icon_report.copied,
                    icon_report.reused,
                    icon_report.missing.len()
                )
            };
        let resource_note = match (image_note.is_empty(), icon_note.is_empty()) {
            (true, true) => String::new(),
            (false, true) => crate::ui_fmt!("，{image_note}"),
            (true, false) => crate::ui_fmt!("，{icon_note}"),
            (false, false) => crate::ui_fmt!("，{image_note}；{icon_note}"),
        };
        let status = if new_ids.len() == 1 {
            crate::ui_fmt!("已跨图复制 1 个节点（默认复制，源图未修改）{resource_note}")
        } else {
            crate::ui_fmt!(
                "已跨图复制 {} 个顶层节点（默认复制，源图未修改）{resource_note}",
                new_ids.len()
            )
        };
        self.set_status(ctx, status);
    }

    // -----------------------------------------------------------------------
    // 快捷键与系统剪贴板事件
    // -----------------------------------------------------------------------

    pub(crate) fn handle_shortcuts(&mut self, ctx: &Context) {
        // N-01：样式模式管理窗口打开时屏蔽画布/全局快捷键，避免编辑名称时误应用样式。
        if crate::patterns::manager_is_open(ctx) {
            return;
        }
        // T61：编辑/弹窗/首选项/命令面板等模态状态阻止所有命令快捷键。
        if self.commands_modal_blocked() {
            return;
        }
        // 全局上下文命令（查找/替换、首选项、命令面板、帮助）：输入框聚焦时仍可用。
        if self.dispatch_command_shortcut(ctx, CommandContext::Global) {
            return;
        }
        // 画布上下文：输入框聚焦或帮助/关于打开时不触发，避免抢占输入。
        if ctx.wants_keyboard_input() || self.show_help || self.show_about {
            return;
        }
        // 系统剪贴板事件（真实窗口后端会把 Ctrl+C/X 转成 Copy/Cut 事件，而非按键事件）。
        if self.handle_clipboard_events(ctx) {
            return;
        }
        // 捕获系统粘贴事件（支持直接把外部多行文本/Markdown 粘贴成树）
        let paste_event = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Paste(s) => Some(s.clone()),
                _ => None,
            })
        });
        if let Some(text) = paste_event {
            // T29：文字剪贴板始终优先（不回退为图片）；只有没有文字时才尝试截图。
            let mode = crate::media::choose_clipboard_paste(Some(&text), true);
            let use_text =
                mode != "image" && (!text.trim().is_empty() || !self.clipboard.is_empty());
            if !use_text && !self.try_paste_clipboard_image(ctx) {
                self.paste_into_selected(ctx, Some(&text));
            }
            return;
        }
        // T16：直接键入/IME 事件优先于本帧的快捷键，避免候选确认 Enter 建新节点。
        if self.handle_direct_typing(ctx) {
            return;
        }
        // 画布上下文命令（FreeMind 兼容方案 + 用户覆盖）。
        self.dispatch_command_shortcut(ctx, CommandContext::Canvas);
    }

    /// T61：是否存在阻止快捷键分发的活动编辑/弹窗/面板状态。
    ///
    /// 注意：`wants_keyboard_input`（输入框聚焦）与帮助/关于窗口不在此列——
    /// 前者只阻止画布命令（全局命令仍可用），后者允许查找/帮助类全局命令。
    fn commands_modal_blocked(&self) -> bool {
        self.editing.is_some()
            || self.note_editor.is_some()
            || self.rich_editor.is_some()
            || self.pending_save.is_some()
            || self.draft_recovery.is_some()
            || self.pending_conflict.is_some()
            || self.pending_keep_delete.is_some()
            || self.pending_merge.is_some()
            || self.history_view.is_some()
            || self.show_close_dialog
            || self.tabs.pending_close.is_some()
            || self.show_preferences
            || self.palette.is_some()
    }

    /// T61：处理系统剪贴板 Copy/Cut 事件（保持文本输入聚焦时由输入控件自己处理）。
    fn handle_clipboard_events(&mut self, ctx: &Context) -> bool {
        let (copy, cut, shift) = ctx.input(|i| {
            (
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
                i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
                i.modifiers.shift,
            )
        });
        if cut {
            // 真实 Windows 后端把 Shift+Delete 也转为 Cut 事件：保留“删除但保留孩子”。
            if shift {
                self.delete_selected_keep_children(ctx);
            } else {
                self.cut_selected(ctx);
            }
            return true;
        }
        if copy {
            if shift {
                self.copy_selected_text(ctx);
            } else {
                self.copy_selected(ctx);
            }
            return true;
        }
        false
    }

    /// T61：按命令表把本帧按键事件解析为命令并执行。
    ///
    /// 返回 true 表示已处理（执行了命令或遇到冲突提示），调用方不再继续其它快捷键逻辑。
    fn dispatch_command_shortcut(&mut self, ctx: &Context, scope: CommandContext) -> bool {
        let (modifiers, keys) = ctx.input(|i| {
            let keys: Vec<Key> = i
                .events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Key {
                        key, pressed: true, ..
                    } => Some(*key),
                    _ => None,
                })
                .collect();
            (i.modifiers, keys)
        });
        if keys.is_empty() {
            return false;
        }
        let bindings = self.prefs.bindings();
        let is_mac = commands::is_macos();
        let lang = self.ui_lang();
        for key in keys {
            let combo = commands::combo_from_modifiers(&modifiers, key, is_mac);
            match commands::resolve(&bindings, combo, scope) {
                Resolve::None => continue,
                Resolve::One(id) => {
                    self.execute_command(id, ctx);
                    return true;
                }
                Resolve::Conflict(ids) => {
                    let names = ids
                        .iter()
                        .map(|id| format!("“{}”", id.label_lang(lang)))
                        .collect::<Vec<_>>()
                        .join("、");
                    self.set_status(
                        ctx,
                        crate::i18n::tr_fmt(
                            lang,
                            "快捷键冲突：{} 同时绑定到 {}，未执行任何命令；请在 首选项 → 快捷键 中修改或重置",
                            &[&combo.display_text(is_mac), &names],
                        ),
                    );
                    return true;
                }
            }
        }
        false
    }

    /// T61：执行命令表命令（菜单、快捷键、命令面板共用入口）。
    pub(crate) fn execute_command(&mut self, id: CommandId, ctx: &Context) {
        // N-01：样式模式应用槽位由命令表统一分发（菜单/快捷键/命令面板共用）。
        if let Some(slot) = crate::patterns::command_slot(id) {
            self.apply_pattern_slot(slot, ctx);
            return;
        }
        match id {
            CommandId::New => self.action_new(ctx),
            CommandId::Open => self.action_open(ctx),
            CommandId::Save => {
                // T70：命令表/快捷键/命令面板的保存同样走异步保存（不满足条件时内部回退同步）。
                self.save_document_async(ctx);
            }
            CommandId::SaveAs => {
                self.save_as(ctx);
            }
            CommandId::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            CommandId::CloseTab => self.close_active_tab(ctx),
            CommandId::ReopenTab => {
                self.reopen_closed_tab(ctx);
            }
            CommandId::NextTab => self.cycle_tab(true, ctx),
            CommandId::PrevTab => self.cycle_tab(false, ctx),
            CommandId::ExportSvg => self.open_export_dialog(ExportKind::Svg),
            CommandId::ExportPdf => self.open_export_dialog(ExportKind::Pdf),
            CommandId::ExportPng => self.open_export_dialog(ExportKind::Png),
            CommandId::ExportJpeg => self.open_export_dialog(ExportKind::Jpeg),
            CommandId::ExportOpml => self.open_export_dialog(ExportKind::Opml),
            CommandId::ExportMarkdown => self.open_export_dialog(ExportKind::Markdown),
            CommandId::ExportHtml => self.open_export_dialog(ExportKind::Html),
            CommandId::PrintPreview => self.open_print_preview(),
            CommandId::Undo => self.do_undo(ctx),
            CommandId::Redo => self.do_redo(ctx),
            CommandId::Cut => self.cut_selected(ctx),
            CommandId::Copy => self.copy_selected(ctx),
            CommandId::CopyText => self.copy_selected_text(ctx),
            CommandId::Paste => {
                // T29：没有文字时先尝试剪贴板图片（截图通常无文字），无图片再沿用内部子树粘贴。
                if !self.try_paste_clipboard_image(ctx)
                    && (!self.clipboard.is_empty() || self.clipboard_text.is_some())
                {
                    self.paste_into_selected(ctx, None);
                }
            }
            CommandId::Duplicate => self.duplicate_selected_branch(ctx),
            CommandId::CloneBranch => self.clone_selected_branch(ctx),
            CommandId::DetachClone => self.detach_clone_selected(ctx),
            CommandId::SelectAll => self.select_all_nodes(ctx),
            CommandId::SelectSiblings => self.select_siblings(ctx),
            CommandId::SelectChildren => self.select_direct_children(ctx),
            CommandId::SelectBranch => self.select_branch(ctx),
            CommandId::Find => self.open_search(),
            CommandId::Replace => self.open_replace(),
            CommandId::EditNote => self.open_note_editor(ctx),
            CommandId::OpenLink => self.open_link(ctx),
            CommandId::LinkManager => self.open_link_editor(ctx),
            CommandId::LinkBack => self.link_back(ctx),
            CommandId::LinkForward => self.link_forward(ctx),
            CommandId::CopyNodeLinkLocal => self.copy_node_link_local(ctx),
            CommandId::CopyNodeLinkCrossMap => self.copy_node_link_cross_map(ctx),
            CommandId::ArrowEditor => {
                if let Some(id) = self.selected {
                    self.open_arrow_editor(id, 0, ctx);
                }
            }
            CommandId::EditNode => {
                if let Some(id) = self.selected {
                    self.edit_node(id, ctx);
                }
            }
            CommandId::EditRich => {
                if let Some(id) = self.selected {
                    self.open_rich_editor(id, ctx);
                }
            }
            CommandId::AddChild => self.add_child_node(ctx),
            CommandId::AddSibling => self.add_sibling_node(ctx),
            CommandId::AddSiblingBefore => self.add_sibling_before_node(ctx),
            CommandId::InsertParent => self.insert_parent_node(ctx),
            CommandId::MergeSiblings => self.merge_selected_siblings(ctx),
            CommandId::Delete => self.delete_selected(ctx),
            CommandId::DeleteKeepChildren => self.delete_selected_keep_children(ctx),
            CommandId::InsertTime => self.insert_current_time(ctx),
            CommandId::ToggleFold => self.toggle_fold(ctx),
            CommandId::Cancel => {
                if self.linking_from.take().is_some() {
                    self.set_status(ctx, tr(self.ui_lang(), "已取消创建箭头链接"));
                } else if self.search.open {
                    // T22：与搜索栏 Esc/× 等退出路径一致：关闭并恢复临时折叠。
                    self.close_search();
                } else if self.focus_root.is_some() {
                    // T47：专注模式 Esc 退出并还原视图。
                    self.exit_focus(ctx);
                } else {
                    self.clear_selection();
                }
            }
            CommandId::MoveUp => self.move_selected_sibling(ctx, -1),
            CommandId::MoveDown => self.move_selected_sibling(ctx, 1),
            CommandId::Promote => self.promote_selected(ctx),
            CommandId::Demote => self.demote_selected(ctx),
            CommandId::ZoomIn => self.zoom_by(self.canvas, 1.2),
            CommandId::ZoomOut => self.zoom_by(self.canvas, 1.0 / 1.2),
            CommandId::ZoomReset => self.zoom_by(self.canvas, 1.0 / self.view.zoom.max(0.0001)),
            CommandId::FitView => self.fit_pending = true,
            CommandId::ToggleFullscreen => self.toggle_fullscreen(ctx),
            CommandId::ToggleReadOnly => self.toggle_read_only(ctx),
            CommandId::ToggleFocus => {
                if self.focus_root.is_some() {
                    self.exit_focus(ctx);
                } else {
                    self.enter_focus(ctx);
                }
            }
            // T26 + T61：分屏命令只作用于当前焦点窗格文档；F6 默认绑定“切换焦点窗格”。
            CommandId::ToggleSplitView => {
                let enabled = !self.split_enabled();
                self.set_split_enabled(enabled, ctx);
            }
            CommandId::SwitchPaneFocus => self.toggle_focus_pane(ctx),
            CommandId::FocusLeftPane => self.focus_pane(PaneSide::Left, ctx),
            CommandId::FocusRightPane => self.focus_pane(PaneSide::Right, ctx),
            CommandId::ToggleNotesPanel => {
                let visible = !self.prefs.show_notes_panel;
                self.set_notes_panel_visible(visible, ctx);
            }
            CommandId::ToggleOutlineMode => {
                let enabled = !self.outline_mode;
                self.set_outline_mode(enabled, ctx);
            }
            CommandId::ToggleOutline => {
                self.prefs.show_outline = !self.prefs.show_outline;
                let shown = self.prefs.show_outline;
                self.prefs.save();
                self.set_status(
                    ctx,
                    if shown {
                        tr(self.ui_lang(), "已显示左侧大纲面板")
                    } else {
                        tr(self.ui_lang(), "已隐藏左侧大纲面板")
                    },
                );
            }
            CommandId::ToggleInspector => {
                self.prefs.show_inspector = !self.prefs.show_inspector;
                let shown = self.prefs.show_inspector;
                self.prefs.save();
                self.set_status(
                    ctx,
                    if shown {
                        tr(self.ui_lang(), "已显示右侧样式属性面板")
                    } else {
                        tr(self.ui_lang(), "已隐藏右侧样式属性面板")
                    },
                );
            }
            CommandId::ToggleMinimap => {
                self.prefs.show_minimap = !self.prefs.show_minimap;
                let shown = self.prefs.show_minimap;
                self.prefs.save();
                self.set_status(
                    ctx,
                    if shown {
                        tr(self.ui_lang(), "已显示右下角缩略图")
                    } else {
                        tr(self.ui_lang(), "已隐藏右下角缩略图")
                    },
                );
            }
            CommandId::ToggleWrap => self.toggle_auto_wrap(ctx),
            CommandId::ThemeLight => self.set_theme(ctx, ThemeMode::Light),
            CommandId::ThemeDark => self.set_theme(ctx, ThemeMode::Dark),
            CommandId::LayoutMindMap => self.set_layout_mode(ctx, LayoutMode::MindMap),
            CommandId::LayoutLogic => self.set_layout_mode(ctx, LayoutMode::LogicRight),
            CommandId::NavigateUp => self.navigate(NavDir::Up),
            CommandId::NavigateDown => self.navigate(NavDir::Down),
            CommandId::NavigateLeft => self.navigate(NavDir::Left),
            CommandId::NavigateRight => self.navigate(NavDir::Right),
            CommandId::GoHome => self.go_home(ctx),
            CommandId::MapThemeClassic => self.set_map_theme(ctx, MapTheme::Classic),
            CommandId::MapThemeBusiness => self.set_map_theme(ctx, MapTheme::Business),
            CommandId::MapThemeColorful => self.set_map_theme(ctx, MapTheme::Colorful),
            CommandId::MapThemePrint => self.set_map_theme(ctx, MapTheme::Print),
            CommandId::MapThemeCustom => self.set_map_theme(ctx, MapTheme::Custom),
            CommandId::NewTemplateMeeting => {
                self.action_new_from_template(TemplateKind::Meeting, ctx)
            }
            CommandId::NewTemplateProject => {
                self.action_new_from_template(TemplateKind::Project, ctx)
            }
            CommandId::NewTemplateStudy => self.action_new_from_template(TemplateKind::Study, ctx),
            CommandId::NewTemplateSwot => self.action_new_from_template(TemplateKind::Swot, ctx),
            CommandId::StyleBrushCopy => {
                if let Some(id) = self.selected {
                    self.copy_node_style(id, ctx);
                }
            }
            CommandId::StyleBrushApply => {
                self.apply_style_to_selected(ctx, false);
            }
            CommandId::StyleBrushApplyLevel => {
                self.apply_style_to_selected(ctx, true);
            }
            CommandId::StyleBrushCancel => self.clear_style_brush(ctx),
            CommandId::ImportCustomIcon => self.import_custom_icon_dialog(ctx),
            CommandId::ShowIconPicker => self.show_icon_picker = !self.show_icon_picker,
            CommandId::LanguageSystem => {
                self.set_ui_language(Language::System);
                self.prefs.save();
            }
            CommandId::LanguageZhCn => {
                self.set_ui_language(Language::ZhCn);
                self.prefs.save();
            }
            CommandId::LanguageEn => {
                self.set_ui_language(Language::En);
                self.prefs.save();
            }
            CommandId::OpenPreferences => self.open_preferences(),
            CommandId::OpenPalette => self.open_command_palette(),
            CommandId::Help => self.show_help = true,
            CommandId::About => self.show_about = true,
            // N-01：样式模式槽位已在函数入口按命令表分发。
            CommandId::ApplyPattern(_) => {}
        }
    }

    /// T62：命令当前不可用的原因；None 表示可用（命令面板禁用项显示该原因）。
    pub(crate) fn command_disabled_reason(&self, id: CommandId) -> Option<String> {
        let lang = self.ui_lang();
        // T47：只读模式禁止修改/撤销重做/保存；命令面板禁用项显示原因，执行入口仍有守卫。
        if self.prefs.read_only && commands::is_mutating(id) {
            return Some(
                tr(
                    lang,
                    "只读模式：已禁止修改、撤销重做与保存（可在 视图 → 专注与只读 关闭）",
                )
                .to_string(),
            );
        }
        let has_sel = self.selected.is_some();
        let not_root = self
            .selected
            .map(|id| !self.map.is_root(id))
            .unwrap_or(false);
        let can_delete = self.selected_ids().iter().any(|id| !self.map.is_root(*id));
        // N-01：样式模式应用需要选中节点（库缺失/槽位未定义在命令执行时提示）。
        if crate::patterns::command_slot(id).is_some() && !has_sel {
            return Some(tr(lang, "未选择节点").to_string());
        }
        match id {
            CommandId::Undo => self
                .undo
                .is_empty()
                .then(|| tr(lang, "没有可撤销的操作").to_string()),
            CommandId::Redo => self
                .redo
                .is_empty()
                .then(|| tr(lang, "没有可重做的操作").to_string()),
            CommandId::ReopenTab => self
                .tabs
                .closed
                .is_empty()
                .then(|| tr(lang, "没有可恢复的关闭标签页").to_string()),
            CommandId::NextTab | CommandId::PrevTab => {
                (self.tabs.entries.len() <= 1).then(|| tr(lang, "只有一个标签页").to_string())
            }
            CommandId::Cut | CommandId::Copy | CommandId::CopyText => {
                (!has_sel).then(|| tr(lang, "未选择节点").to_string())
            }
            CommandId::Duplicate => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if !not_root {
                    Some(tr(lang, "根节点不能快速复制分支").to_string())
                } else {
                    None
                }
            }
            CommandId::Paste => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if self.clipboard.is_empty() && self.clipboard_text.is_none() {
                    Some(tr(lang, "剪贴板为空（外部文本请直接用系统粘贴）").to_string())
                } else {
                    None
                }
            }
            CommandId::SelectSiblings => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if !not_root {
                    Some(tr(lang, "根节点没有同级兄弟").to_string())
                } else {
                    None
                }
            }
            CommandId::SelectChildren
            | CommandId::SelectBranch
            | CommandId::AddChild
            | CommandId::AddSibling
            | CommandId::AddSiblingBefore
            | CommandId::EditNote
            | CommandId::EditRich
            | CommandId::InsertTime
            | CommandId::ToggleFold => (!has_sel).then(|| tr(lang, "未选择节点").to_string()),
            CommandId::EditNode => (!has_sel).then(|| tr(lang, "未选择节点").to_string()),
            CommandId::OpenLink => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else {
                    let has_link = self
                        .selected
                        .and_then(|id| self.map.find(id))
                        .and_then(|n| n.link.as_deref())
                        .map(|l| !l.trim().is_empty())
                        .unwrap_or(false);
                    (!has_link).then(|| {
                        tr(lang, "当前节点没有链接（可用“编辑备注与链接”添加）").to_string()
                    })
                }
            }
            CommandId::CloneBranch => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else {
                    match self.selected.map(|id| self.map.can_clone_node(id)) {
                        Some(Err(msg)) => {
                            Some(crate::i18n::tr_fmt(lang, "无法创建克隆节点：{}", &[&msg]))
                        }
                        _ => None,
                    }
                }
            }
            CommandId::DetachClone => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if self
                    .selected
                    .map(|id| !self.map.is_clone_member(id))
                    .unwrap_or(true)
                {
                    Some(tr(lang, "当前节点不是克隆成员").to_string())
                } else {
                    None
                }
            }
            CommandId::LinkManager => (!has_sel).then(|| tr(lang, "未选择节点").to_string()),
            CommandId::LinkBack => self
                .link_history
                .back
                .is_empty()
                .then(|| tr(lang, "没有可后退的链接导航").to_string()),
            CommandId::LinkForward => self
                .link_history
                .forward
                .is_empty()
                .then(|| tr(lang, "没有可前进的链接导航").to_string()),
            CommandId::CopyNodeLinkLocal => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else {
                    let missing_id = self
                        .selected
                        .and_then(|id| self.map.find(id))
                        .map(|n| n.file_id.as_deref().map(str::trim).unwrap_or("").is_empty())
                        .unwrap_or(false);
                    (missing_id && self.prefs.read_only).then(|| {
                        tr(lang, "只读模式：目标节点尚未分配链接 ID，无法复制节点链接").to_string()
                    })
                }
            }
            CommandId::CopyNodeLinkCrossMap => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if self.file_path.is_none() {
                    Some(tr(lang, "当前文档尚未保存，无法生成跨图相对链接").to_string())
                } else {
                    None
                }
            }
            CommandId::ArrowEditor => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if self
                    .selected
                    .and_then(|id| self.map.find(id))
                    .map(|n| n.arrowlinks.is_empty())
                    .unwrap_or(true)
                {
                    Some(tr(lang, "当前节点没有可编辑的箭头").to_string())
                } else {
                    None
                }
            }
            CommandId::Delete => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if !can_delete {
                    Some(tr(lang, "根节点不可删除").to_string())
                } else {
                    None
                }
            }
            CommandId::DeleteKeepChildren => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if !not_root {
                    Some(tr(lang, "根节点不可删除").to_string())
                } else {
                    None
                }
            }
            CommandId::MoveUp | CommandId::MoveDown => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if !not_root {
                    Some(tr(lang, "根节点不能移动").to_string())
                } else {
                    None
                }
            }
            CommandId::Promote => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if self
                    .selected
                    .map(|id| !self.map.can_promote(id))
                    .unwrap_or(true)
                {
                    Some(tr(lang, "当前节点无法升级（已是根的子节点）").to_string())
                } else {
                    None
                }
            }
            CommandId::Demote => {
                if !has_sel {
                    Some(tr(lang, "未选择节点").to_string())
                } else if self
                    .selected
                    .map(|id| !self.map.can_demote(id))
                    .unwrap_or(true)
                {
                    Some(tr(lang, "当前节点无法降级（前面没有同级节点可作父节点）").to_string())
                } else {
                    None
                }
            }
            CommandId::InsertParent => self
                .batch_top_level_selected()
                .is_empty()
                .then(|| tr(lang, "没有可归组的选中节点").to_string()),
            CommandId::MergeSiblings => (!has_sel).then(|| tr(lang, "未选择节点").to_string()),
            CommandId::Replace => self
                .replace_blocked()
                .then(|| tr(lang, "请先结束节点编辑或关闭确认窗口").to_string()),
            CommandId::StyleBrushCopy => (!has_sel).then(|| tr(lang, "未选择节点").to_string()),
            CommandId::StyleBrushApply => {
                if self.style_brush.is_none() {
                    Some(
                        tr(
                            lang,
                            "尚未复制节点样式（请先使用“格式刷：复制选中节点样式”）",
                        )
                        .to_string(),
                    )
                } else if self.style_brush_targets(false).is_empty() {
                    Some(tr(lang, "当前选区没有可套用的目标节点").to_string())
                } else {
                    None
                }
            }
            CommandId::StyleBrushApplyLevel => {
                if self.style_brush.is_none() {
                    Some(
                        tr(
                            lang,
                            "尚未复制节点样式（请先使用“格式刷：复制选中节点样式”）",
                        )
                        .to_string(),
                    )
                } else if self.style_brush_targets(true).is_empty() {
                    Some(tr(lang, "当前选区没有与来源同层级的节点").to_string())
                } else {
                    None
                }
            }
            CommandId::StyleBrushCancel => self
                .style_brush
                .is_none()
                .then(|| tr(lang, "当前没有活动的格式刷").to_string()),
            _ => None,
        }
    }

    /// T62：打开首选项窗口（复制当前偏好作为草稿；取消不写入）。
    pub(crate) fn open_preferences(&mut self) {
        if !self.show_preferences {
            self.prefs_edit = Some(self.prefs.clone());
            self.prefs_msg.clear();
            self.prefs_shortcut_input.clear();
            self.prefs_shortcut_target = CommandId::OpenPreferences;
        }
        self.show_preferences = true;
    }

    /// T62：应用首选项草稿：写回配置项、刷新样式/主题/界面字号并持久化。
    ///
    /// 只覆盖可配置项，不触碰最近文件、收藏与过滤预设等用户数据。
    pub(crate) fn apply_prefs_draft(&mut self, ctx: &Context, draft: AppPrefs) {
        self.prefs.theme = draft.theme;
        self.prefs.layout_mode = draft.layout_mode;
        self.prefs.auto_wrap = draft.auto_wrap;
        self.prefs.show_outline = draft.show_outline;
        self.prefs.show_inspector = draft.show_inspector;
        self.prefs.show_minimap = draft.show_minimap;
        self.prefs.show_notes_panel = draft.show_notes_panel;
        self.prefs.read_only = draft.read_only;
        // T33/T34：首选项草稿与主题/模板键兼容，应用时不覆盖这些新键。
        self.prefs.map_theme = draft.map_theme;
        self.prefs.custom_map_theme = draft.custom_map_theme.clone();
        // T73：界面语言仅影响后续界面渲染，不改写文档与快捷键绑定。
        self.prefs.language = draft.language;
        self.prefs.history_interval_secs = draft.history_interval_secs;
        self.prefs.history_limit = draft.history_limit;
        self.prefs.key_bindings = draft.key_bindings;
        self.prefs.node_font_size = draft.node_font_size;
        self.prefs.ui_font_size = draft.ui_font_size;
        self.prefs.wrap_width = draft.wrap_width;
        self.prefs.autosave_interval_secs = draft.autosave_interval_secs;
        self.refresh_style_from_prefs();
        apply_visuals(ctx, self.prefs.theme);
        apply_ui_font(ctx, self.prefs.ui_font_size);
        self.prefs.save();
        // 已应用新配置：旧加载问题不再提示（用户显式保存了新值）。
        self.prefs_issues.clear();
        self.prefs_edit = None;
        self.show_preferences = false;
        self.set_status(ctx, tr(self.ui_lang(), "首选项已保存并应用"));
    }

    /// T62：打开命令面板。
    pub(crate) fn open_command_palette(&mut self) {
        self.palette = Some(PaletteState::default());
    }

    // -----------------------------------------------------------------------
    // 多文档标签页与会话（T24/T25）
    // -----------------------------------------------------------------------

    /// 把活动标签页的扁平状态整体移入 `tabs.entries[active].doc`（移动，不克隆地图）。
    fn stow_active_doc(&mut self) {
        let doc = self.take_active_doc();
        self.tabs.entries[self.tabs.active].doc = doc;
    }

    /// 从扁平字段取出当前文档状态，并把扁平字段重置为空白占位值。
    fn take_active_doc(&mut self) -> Document {
        Document {
            map: std::mem::take(&mut self.map),
            layout: std::mem::take(&mut self.layout),
            layout_cache: std::mem::take(&mut self.layout_cache),
            layout_rev: std::mem::replace(&mut self.layout_rev, 0),
            map_rev: std::mem::replace(&mut self.map_rev, 1),
            layout_editing: self.layout_editing.take(),
            layout_font_epoch: std::mem::replace(&mut self.layout_font_epoch, 0),
            minimap_cache: self.minimap_cache.take(),
            outline_cache: self.outline_cache.take(),
            view: std::mem::replace(
                &mut self.view,
                View {
                    pan: Vec2::ZERO,
                    zoom: 1.0,
                },
            ),
            selected: self.selected.take(),
            multi_selected: std::mem::take(&mut self.multi_selected),
            selection_anchor: self.selection_anchor.take(),
            editing: self.editing.take(),
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            file_path: self.file_path.take(),
            dirty: std::mem::replace(&mut self.dirty, false),
            note_editor: self.note_editor.take(),
            rich_editor: self.rich_editor.take(),
            image_viewer: self.image_viewer.take(),
            show_resources: std::mem::replace(&mut self.show_resources, false),
            pending_cleanup: self.pending_cleanup.take(),
            note_panel: std::mem::take(&mut self.note_panel),
            pending_save: self.pending_save.take(),
            disk_state: self.disk_state.take(),
            doc_lock: self.doc_lock.take(),
            other_instance: std::mem::replace(&mut self.other_instance, false),
            pending_conflict: self.pending_conflict.take(),
            pending_keep_delete: self.pending_keep_delete.take(),
            pending_merge: self.pending_merge.take(),
            history_view: self.history_view.take(),
            search: std::mem::take(&mut self.search),
            attr_editor: std::mem::take(&mut self.attr_editor),
            time_baseline: std::mem::take(&mut self.time_baseline),
            filter: std::mem::take(&mut self.filter),
            color_inputs: std::mem::take(&mut self.color_inputs),
            link_editor: self.link_editor.take(),
            pending_link_open: self.pending_link_open.take(),
            link_notice: self.link_notice.take(),
            arrow_editor: self.arrow_editor.take(),
            clone_notice: self.clone_notice.take(),
            fit_pending: std::mem::replace(&mut self.fit_pending, false),
            ensure_visible_pending: self.ensure_visible_pending.take(),
            center_node_pending: self.center_node_pending.take(),
            cached_total_nodes: std::mem::replace(&mut self.cached_total_nodes, 1),
            cached_visible_nodes: std::mem::replace(&mut self.cached_visible_nodes, 1),
            last_autosave_time: std::mem::replace(&mut self.last_autosave_time, 0.0),
            last_autosave_rev: std::mem::replace(&mut self.last_autosave_rev, 1),
            last_history_time: std::mem::replace(&mut self.last_history_time, 0.0),
            last_history_rev: std::mem::replace(&mut self.last_history_rev, 1),
        }
    }

    /// 把给定文档状态写入扁平字段（覆盖当前占位值）。
    fn put_active_doc(&mut self, doc: Document) {
        // T55：切换/载入其他文档时关闭导出设置窗口，避免对话框继续引用旧文档的范围与选区。
        self.export_dialog = None;
        // T59/T60：切换标签页时同样关闭打印预览窗口（打印任务在后台独立继续）。
        self.print_dialog = None;
        let Document {
            map,
            layout,
            layout_cache,
            layout_rev,
            map_rev,
            layout_editing,
            layout_font_epoch,
            minimap_cache,
            outline_cache,
            view,
            selected,
            multi_selected,
            selection_anchor,
            editing,
            undo,
            redo,
            file_path,
            dirty,
            note_editor,
            rich_editor,
            image_viewer,
            show_resources,
            pending_cleanup,
            note_panel,
            pending_save,
            disk_state,
            doc_lock,
            other_instance,
            pending_conflict,
            pending_keep_delete,
            pending_merge,
            history_view,
            search,
            attr_editor,
            time_baseline,
            filter,
            color_inputs,
            link_editor,
            pending_link_open,
            link_notice,
            arrow_editor,
            clone_notice,
            fit_pending,
            ensure_visible_pending,
            center_node_pending,
            cached_total_nodes,
            cached_visible_nodes,
            last_autosave_time,
            last_autosave_rev,
            last_history_time,
            last_history_rev,
        } = doc;
        self.map = map;
        self.layout = layout;
        self.layout_cache = layout_cache;
        self.layout_rev = layout_rev;
        self.map_rev = map_rev;
        self.layout_editing = layout_editing;
        self.layout_font_epoch = layout_font_epoch;
        self.minimap_cache = minimap_cache;
        self.outline_cache = outline_cache;
        self.view = view;
        self.selected = selected;
        self.multi_selected = multi_selected;
        self.selection_anchor = selection_anchor;
        self.editing = editing;
        self.undo = undo;
        self.redo = redo;
        self.file_path = file_path;
        self.dirty = dirty;
        self.note_editor = note_editor;
        self.rich_editor = rich_editor;
        self.image_viewer = image_viewer;
        self.show_resources = show_resources;
        self.pending_cleanup = pending_cleanup;
        self.note_panel = note_panel;
        self.pending_save = pending_save;
        self.disk_state = disk_state;
        self.doc_lock = doc_lock;
        self.other_instance = other_instance;
        self.pending_conflict = pending_conflict;
        self.pending_keep_delete = pending_keep_delete;
        self.pending_merge = pending_merge;
        self.history_view = history_view;
        self.search = search;
        self.attr_editor = attr_editor;
        self.time_baseline = time_baseline;
        self.filter = filter;
        self.color_inputs = color_inputs;
        self.link_editor = link_editor;
        self.pending_link_open = pending_link_open;
        self.link_notice = link_notice;
        self.arrow_editor = arrow_editor;
        self.clone_notice = clone_notice;
        self.fit_pending = fit_pending;
        self.ensure_visible_pending = ensure_visible_pending;
        self.center_node_pending = center_node_pending;
        self.cached_total_nodes = cached_total_nodes;
        self.cached_visible_nodes = cached_visible_nodes;
        self.last_autosave_time = last_autosave_time;
        self.last_autosave_rev = last_autosave_rev;
        self.last_history_time = last_history_time;
        self.last_history_rev = last_history_rev;
    }

    /// 从 `tabs.entries[active].doc` 载入活动标签页（调用前须已正确 stow 或切换 active）。
    fn load_active_doc(&mut self) {
        let doc = std::mem::take(&mut self.tabs.entries[self.tabs.active].doc);
        self.put_active_doc(doc);
    }

    /// 清除只属于当前交互的瞬态（拖动、框选、连线起点），避免切换标签页后串到另一张图。
    fn clear_interaction_transient(&mut self) {
        self.drag = None;
        self.clear_drag_source_tracking();
        self.marquee = None;
        self.drop_target = None;
        self.linking_from = None;
        // T33：格式刷不跨标签页/文档复用，切换标签即清除已复制的样式。
        self.style_brush = None;
        self.touch_gesture_suppress = false;
        self.clear_view_modes_transient();
        // 链接/箭头编辑窗口、待确认外部打开、链接/克隆提示已按文档存入 Document
        // （T38/T39/T42 + T26）：切焦点/换入换出时随文档保存恢复，不在此清除。
    }

    /// 标签页对应的磁盘路径（活动标签页读取扁平字段，其余读取快照）。
    pub(crate) fn tab_path(&self, idx: usize) -> Option<&Path> {
        if idx >= self.tabs.entries.len() {
            return None;
        }
        if idx == self.tabs.active {
            self.file_path.as_deref()
        } else {
            self.tabs.entries[idx].doc.file_path.as_deref()
        }
    }

    /// 标签页是否有未保存修改（活动标签页读取扁平字段）。
    pub(crate) fn tab_dirty(&self, idx: usize) -> bool {
        if idx >= self.tabs.entries.len() {
            return false;
        }
        if idx == self.tabs.active {
            self.dirty
        } else {
            self.tabs.entries[idx].doc.dirty
        }
    }

    /// 标签页显示名：文件名，未命名时显示“未命名”。
    pub(crate) fn tab_display_name(&self, idx: usize) -> String {
        self.tab_path(idx)
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| crate::i18n::trc("未命名").to_string())
    }

    /// 标签页悬浮提示：完整路径与未保存状态。
    pub(crate) fn tab_tooltip(&self, idx: usize) -> String {
        match self.tab_path(idx) {
            Some(p) => crate::ui_fmt!(
                "{}{}",
                p.display(),
                if self.tab_dirty(idx) {
                    crate::i18n::trc("（有未保存修改）")
                } else {
                    ""
                }
            ),
            None => crate::i18n::trc("未命名文档（尚未保存到文件）").to_string(),
        }
    }

    /// 当前标签页是否是尚未使用的空白未命名文档（新建/打开时可直接复用该标签页）。
    fn current_tab_is_pristine_blank(&self) -> bool {
        self.file_path.is_none()
            && !self.dirty
            && self.undo.is_empty()
            && self.redo.is_empty()
            && self.editing.is_none()
            && self.pending_save.is_none()
            && self.pending_conflict.is_none()
    }

    /// 查找已打开指定路径的标签页（同路径再次打开时切换到已有标签页）。
    fn find_tab_by_path(&self, path: &Path) -> Option<usize> {
        (0..self.tabs.entries.len()).find(|&i| {
            self.tab_path(i)
                .map(|p| paths_same(p, path))
                .unwrap_or(false)
        })
    }

    // -----------------------------------------------------------------------
    // 分屏窗格（T26）：两窗格各自显示不同标签页文档，焦点窗格文档在扁平字段
    // -----------------------------------------------------------------------

    /// 清空拖拽源元数据（源文档 uid 与启动时的专注/仅路径视图约束）。
    fn clear_drag_source_tracking(&mut self) {
        self.tabs.drag_source_uid = None;
        self.tabs.drag_source_focus_root = None;
        self.tabs.drag_source_path_only = None;
    }

    /// 收起分屏但保留当前焦点文档作为单窗格焦点（大纲编辑等独占模式进入前使用）。
    fn collapse_split_keeping_focus(&mut self) {
        if self.tabs.split.take().is_none() {
            return;
        }
        self.tabs.pending_pane_focus = None;
        self.clear_interaction_transient();
        self.cached_title.clear();
        self.tabs.session_dirty = true;
    }

    /// 非焦点窗格对应的标签页索引；未分屏或 uid 失效时返回 None。
    pub(crate) fn split_other_idx(&self) -> Option<usize> {
        let split = self.tabs.split.as_ref()?;
        self.tabs
            .entries
            .iter()
            .position(|t| t.uid == split.other_uid)
            .filter(|&i| i != self.tabs.active)
    }

    /// 是否处于左右分屏状态。
    pub(crate) fn split_enabled(&self) -> bool {
        self.split_other_idx().is_some()
    }

    /// 当前焦点窗格（未分屏时视为左侧单窗格）。
    pub(crate) fn focused_pane(&self) -> PaneSide {
        if self.split_enabled()
            && self
                .tabs
                .split
                .as_ref()
                .map(|s| s.focus_right)
                .unwrap_or(false)
        {
            PaneSide::Right
        } else {
            PaneSide::Left
        }
    }

    /// 当前扁平字段所代表的文档 uid（分屏渲染另一窗格时被临时交换为该窗格文档）。
    pub(crate) fn current_doc_uid(&self) -> u64 {
        self.tabs.entries[self.tabs.active].uid
    }

    /// 当前扁平字段文档所在的物理窗格 id（未分屏恒为左侧；临时换入另一窗格渲染时，
    /// swap 会同时翻转 active 与 focus_right，故仍与 focused_pane() 的物理侧一致）。
    fn current_pane_key(&self) -> &'static str {
        if self.split_enabled() && self.focused_pane() == PaneSide::Right {
            "pane-right"
        } else {
            "pane-left"
        }
    }

    /// 请求在帧末把焦点切换到指定窗格（由非焦点窗格内的指针按下触发）。
    pub(crate) fn request_pane_focus(&mut self, side: PaneSide) {
        // 注意：非焦点窗格渲染期间焦点被临时交换到该窗格，因此这里不能与 `focused_pane()`
        // 比较（那时看起来“已经是焦点”）；只在分屏仍有效时登记，帧末由
        // `apply_pending_pane_focus` 与实际焦点比较后决定是否切换。
        if self.split_enabled() {
            self.tabs.pending_pane_focus = Some(side);
        }
    }

    /// 交换焦点窗格（底层）：把焦点文档与另一窗格文档在扁平字段/条目间对调，两侧显示的文档原地不动。
    ///
    /// - `mark_session`：false 表示仅用于同一帧内临时渲染另一窗格（不改会话状态）；
    /// - `clear_transient`：true 表示显式切换焦点，清理未完成的拖动/框选/连线起点。
    fn swap_focus_raw(&mut self, mark_session: bool, clear_transient: bool) {
        let Some(other_idx) = self.split_other_idx() else {
            return;
        };
        let old_active = self.tabs.active;
        // 先把焦点文档的实时状态写入其条目，再让另一窗格条目成为活动条目并载入扁平字段。
        self.stow_active_doc();
        let old_uid = self.tabs.entries[old_active].uid;
        self.tabs.active = other_idx;
        if let Some(split) = self.tabs.split.as_mut() {
            split.other_uid = old_uid;
            split.focus_right = !split.focus_right;
        }
        self.load_active_doc();
        // 显式切换焦点文档时按既有标签切换契约清理 T46–T48 视图模式瞬态；
        // 临时渲染另一窗格（mark_session=false）由调用方快照/让出，不在此清。
        if mark_session {
            self.clear_view_modes_transient();
            // T33：格式刷属于当前文档的临时交互状态，显式切换焦点/文档时清除，
            // 绝不能把原文档复制的样式套用到另一窗格/另一文档。
            self.style_brush = None;
        }
        if clear_transient {
            self.clear_interaction_transient();
        }
        if mark_session {
            self.tabs.session_dirty = true;
        }
    }

    /// 显式切换焦点窗格（菜单 / F6）：提交当前行内编辑后交换焦点，两侧文档保持原位。
    pub(crate) fn focus_pane(&mut self, side: PaneSide, ctx: &Context) {
        if !self.split_enabled() || side == self.focused_pane() {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        // 切换前提交焦点文档的行内编辑，避免编辑缓冲留在失焦文档里。
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        // 导入/解码确认对话框绑定焦点文档：切换焦点前关闭，避免确认后替换到另一份文档。
        self.clear_import_dialogs(ctx);
        self.tabs.pending_pane_focus = None;
        self.swap_focus_raw(true, true);
        self.cached_title.clear();
        let label = self.tab_display_name(self.tabs.active);
        self.set_status(
            ctx,
            crate::ui_fmt!("焦点已切换到{}窗格：{label}", self.focused_pane().label()),
        );
        ctx.request_repaint();
    }

    /// 在左右窗格间切换焦点（F6 / 菜单）；未分屏时无操作。
    pub(crate) fn toggle_focus_pane(&mut self, ctx: &Context) {
        if !self.split_enabled() {
            return;
        }
        self.focus_pane(self.focused_pane().opposite(), ctx);
    }

    /// 应用帧内来自非焦点窗格的焦点请求（两侧窗格都渲染完成后调用）。
    fn apply_pending_pane_focus(&mut self, ctx: &Context) {
        let Some(side) = self.tabs.pending_pane_focus.take() else {
            return;
        };
        if self.tabs.pending_close.is_some() || self.show_close_dialog {
            return;
        }
        if !self.split_enabled() || side == self.focused_pane() {
            return;
        }
        // 旧焦点文档若在编辑先提交；新焦点文档里刚开始的拖动/框选/编辑保留。
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        self.clear_import_dialogs(ctx);
        // 连线起点属于旧焦点文档，避免跨窗格误连。
        self.linking_from = None;
        self.swap_focus_raw(true, false);
        self.cached_title.clear();
        if self.drag.is_none() && self.marquee.is_none() {
            let label = self.tab_display_name(self.tabs.active);
            self.set_status(
                ctx,
                crate::ui_fmt!("焦点已切换到{}窗格：{label}", self.focused_pane().label()),
            );
        }
        ctx.request_repaint();
    }

    /// 把指定标签页设为焦点文档（关闭流程/保存全部使用）：若它在另一窗格则交换焦点而不是重复打开。
    fn focus_tab_index(&mut self, idx: usize, ctx: &Context) {
        if idx >= self.tabs.entries.len() || idx == self.tabs.active {
            return;
        }
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        if self.split_other_idx() == Some(idx) {
            self.swap_focus_raw(true, false);
            self.cached_title.clear();
        } else {
            self.activate_tab_index(idx);
        }
    }

    /// 左右窗格当前显示的文档标题（左侧，右侧）；未分屏返回 None。
    pub(crate) fn split_pane_titles(&self) -> Option<(String, String)> {
        let other = self.split_other_idx()?;
        let focus_right = self.tabs.split.as_ref()?.focus_right;
        let focused_name = self.tab_display_name(self.tabs.active);
        let other_name = self.tab_display_name(other);
        Some(if focus_right {
            (other_name, focused_name)
        } else {
            (focused_name, other_name)
        })
    }

    /// 开启/关闭左右分屏（T26，视图菜单与按钮入口）。
    pub(crate) fn set_split_enabled(&mut self, enabled: bool, ctx: &Context) {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        if enabled {
            if self.split_enabled() {
                return;
            }
            // T48/T26：大纲编辑（独占中央区）与分屏互斥，开启分屏前先退出大纲编辑并清理大纲瞬态。
            self.clear_outline_ui_state(ctx);
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.clear_import_dialogs(ctx);
            // 另一窗格优先显示下一个标签页；只有当前一个标签页时新开一个空白未命名标签页放在另一窗格。
            let other_uid = if self.tabs.entries.len() >= 2 {
                let cur = self.tabs.active;
                let next = (cur + 1) % self.tabs.entries.len();
                self.tabs.entries[next].uid
            } else {
                let uid = self.tabs.alloc_uid();
                self.tabs.entries.push(TabEntry {
                    uid,
                    pinned: false,
                    doc: Document::fresh(),
                });
                uid
            };
            self.tabs.split = Some(SplitView {
                other_uid,
                focus_right: false,
            });
            self.tabs.pending_pane_focus = None;
            self.clear_interaction_transient();
            self.tabs.session_dirty = true;
            let (left, right) = self.split_pane_titles().unwrap_or_default();
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "已开启左右分屏：左侧 {left}，右侧 {right}（点击窗格或按 F6 切换焦点）"
                ),
            );
        } else {
            let Some(split) = self.tabs.split.take() else {
                return;
            };
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.clear_import_dialogs(ctx);
            self.tabs.pending_pane_focus = None;
            if split.focus_right {
                // 焦点在右侧时左侧显示另一窗格文档：先把焦点换回左侧，再收起分屏，
                // 保证左侧文档留在单窗格。swap_focus_raw 依赖 split 在场，故先放回再交换。
                self.tabs.split = Some(split);
                self.swap_focus_raw(true, false);
                self.tabs.split = None;
            }
            self.clear_interaction_transient();
            self.cached_title.clear();
            self.tabs.session_dirty = true;
            let label = self.tab_display_name(self.tabs.active);
            self.set_status(ctx, crate::ui_fmt!("已关闭分屏，单窗格显示：{label}"));
        }
    }

    /// 把指定标签页放到另一窗格显示（标签页右键菜单）：不改变焦点文档、不移动文档内容。
    pub(crate) fn set_split_other_tab(&mut self, idx: usize, ctx: &Context) {
        if idx >= self.tabs.entries.len() || idx == self.tabs.active {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        if self.split_other_idx() == Some(idx) {
            return;
        }
        self.clear_import_dialogs(ctx);
        let uid = self.tabs.entries[idx].uid;
        let name = self.tab_display_name(idx);
        match self.tabs.split.as_mut() {
            Some(split) => split.other_uid = uid,
            None => {
                // T48/T26：从单窗格进入分屏时退出独占大纲编辑瞬态。
                self.clear_outline_ui_state(ctx);
                self.tabs.split = Some(SplitView {
                    other_uid: uid,
                    focus_right: false,
                });
            }
        }
        self.tabs.pending_pane_focus = None;
        self.tabs.session_dirty = true;
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已在{}窗格显示：{name}",
                self.focused_pane().opposite().label()
            ),
        );
    }

    /// 底层标签页切换：不提交编辑、不改状态栏、不标会话脏（供会话恢复复用）。
    fn activate_tab_index(&mut self, idx: usize) {
        if idx >= self.tabs.entries.len() {
            return;
        }
        self.stow_active_doc();
        self.tabs.active = idx;
        self.load_active_doc();
        self.clear_interaction_transient();
        self.cached_title.clear();
    }

    /// 切换到指定标签页：各文档的路径、脏标记、撤销栈、选区、搜索与视图保持独立（T24）。
    pub(crate) fn switch_tab(&mut self, idx: usize, ctx: &Context) {
        if idx >= self.tabs.entries.len() || idx == self.tabs.active {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        // 导入对话框绑定当前文档：切换标签前关闭，避免确认后替换到另一份文档。
        self.clear_import_dialogs(ctx);
        // 切换前提交正在进行的行内编辑，避免编辑缓冲丢失或写错文档。
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        // T26：该标签页正显示在另一窗格时，切换焦点到那一窗格（两侧文档原地不动，不重复打开）。
        if self.split_other_idx() == Some(idx) {
            self.swap_focus_raw(true, true);
            self.cached_title.clear();
            let label = self.tab_display_name(idx);
            self.set_status(
                ctx,
                crate::ui_fmt!("焦点已切换到{}窗格：{label}", self.focused_pane().label()),
            );
            ctx.request_repaint();
            return;
        }
        self.activate_tab_index(idx);
        let label = self.tab_display_name(idx);
        self.set_status(ctx, crate::ui_fmt!("已切换到标签页：{label}"));
        self.tabs.session_dirty = true;
        ctx.request_repaint();
    }

    /// 在当前标签页后追加一个空白标签页并切换过去，返回新标签页索引。
    fn append_fresh_tab(&mut self, pinned: bool) -> usize {
        self.stow_active_doc();
        self.clear_interaction_transient();
        let uid = self.tabs.alloc_uid();
        self.tabs.entries.push(TabEntry {
            uid,
            pinned,
            doc: Document::fresh(),
        });
        self.tabs.active = self.tabs.entries.len() - 1;
        self.load_active_doc();
        self.clear_interaction_transient();
        self.cached_title.clear();
        self.tabs.session_dirty = true;
        self.tabs.active
    }

    /// 放弃刚追加的空白活动标签页并切回 `fallback`（仅用于打开失败后的回退）。
    fn drop_fresh_active_tab(&mut self, fallback: usize) {
        if self.tabs.entries.len() <= 1 {
            return;
        }
        let idx = self.tabs.active;
        // T70：丢弃空白标签页时同时取消它名下的后台任务，旧结果不再处理。
        let removed_uid = self.tabs.entries[idx].uid;
        self.async_tasks.cancel_for_tab(removed_uid);
        self.tabs.entries.remove(idx);
        self.tabs.active = fallback.min(self.tabs.entries.len() - 1);
        self.load_active_doc();
        self.clear_interaction_transient();
        self.cached_title.clear();
    }

    /// 请求关闭指定标签页（T25）：固定标签页拒绝关闭；脏标签页先弹出保存确认。
    pub(crate) fn close_tab_request(&mut self, idx: usize, ctx: &Context) {
        if idx >= self.tabs.entries.len() {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        if self.tabs.entries[idx].pinned {
            self.set_status(ctx, crate::i18n::trc("标签页已固定，请先取消固定再关闭"));
            return;
        }
        // 关闭标签前丢弃未确认的导入对话框，避免之后落到已切换的活动文档上。
        self.clear_import_dialogs(ctx);
        if idx != self.tabs.active {
            if self.tab_dirty(idx) {
                // 切到有未保存修改的标签页再确认，使保存/备份作用在该文档上。
                if self.editing.is_some() {
                    self.commit_edit(ctx);
                }
                self.focus_tab_index(idx, ctx);
                self.tabs.session_dirty = true;
            } else {
                self.close_tab_now(idx);
                self.set_status(ctx, crate::i18n::trc("已关闭标签页"));
                return;
            }
        }
        if self.dirty {
            let uid = self.tabs.entries[self.tabs.active].uid;
            self.tabs.pending_close = Some(uid);
            ctx.request_repaint();
        } else {
            self.close_tab_now(self.tabs.active);
            self.set_status(ctx, crate::i18n::trc("已关闭标签页"));
        }
    }

    /// 关闭当前活动标签页（Ctrl+W / 菜单入口）。
    pub(crate) fn close_active_tab(&mut self, ctx: &Context) {
        let idx = self.tabs.active;
        self.close_tab_request(idx, ctx);
    }

    /// 等待确认关闭的标签页索引；uid 失效或不再是活动标签页时返回 None。
    pub(crate) fn pending_close_tab_index(&self) -> Option<usize> {
        let uid = self.tabs.pending_close?;
        self.tabs.entries.iter().position(|t| t.uid == uid)
    }

    /// 关闭确认窗口“保存并关闭”：保存成功才关闭；保存失败/取消时保留窗口与脏状态。
    pub(crate) fn confirm_close_tab_save(&mut self, ctx: &Context) -> bool {
        let Some(idx) = self.pending_close_tab_index() else {
            self.tabs.pending_close = None;
            return false;
        };
        self.clear_import_dialogs(ctx);
        if idx != self.tabs.active {
            self.tabs.pending_close = None;
            return false;
        }
        if !self.save_document(ctx) {
            return false;
        }
        self.tabs.pending_close = None;
        self.close_tab_now(idx);
        self.set_status(ctx, crate::i18n::trc("已保存并关闭标签页"));
        true
    }

    /// 关闭确认窗口“不保存并关闭”：先尽力备份未保存内容，再关闭；关闭后可 Ctrl+Shift+T 恢复。
    pub(crate) fn confirm_close_tab_discard(&mut self, ctx: &Context) {
        let Some(idx) = self.pending_close_tab_index() else {
            self.tabs.pending_close = None;
            return;
        };
        if idx != self.tabs.active {
            self.tabs.pending_close = None;
            return;
        }
        self.clear_import_dialogs(ctx);
        let backup = self.backup_current(ctx);
        self.tabs.pending_close = None;
        self.close_tab_now(idx);
        let msg = match backup {
            Some(p) => crate::ui_fmt!("已关闭标签页，未保存内容已备份到 {}", p.display()),
            None => crate::i18n::trc("已关闭标签页（未保存修改已丢弃）").to_string(),
        };
        self.set_status(ctx, msg);
    }

    /// 关闭确认窗口“取消”：标签页、内容与脏状态保持不变。
    pub(crate) fn cancel_close_tab(&mut self, ctx: &Context) {
        if self.tabs.pending_close.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消关闭标签页，未保存修改仍在"));
        }
    }

    /// 立即移除标签页（不弹确认）：保存恢复快照、释放编辑锁，并在必要时切换活动标签页。
    ///
    /// T26：分屏时保持两个窗格互不相同——关闭焦点窗格标签页会在剩余标签页中为焦点窗格
    /// 另选一个（跳过另一窗格）；若只剩另一窗格的标签页则收起分屏并聚焦它。
    /// 关闭另一窗格的标签页会为另一窗格另选一个标签页；没有候选时收起分屏。
    fn close_tab_now(&mut self, idx: usize) {
        if idx >= self.tabs.entries.len() {
            return;
        }
        // T70：关闭标签页时取消它名下的全部后台任务（打开/保存/导出），
        // 旧任务结果不会再处理，也不会写入已关闭的文档或当前活动文档。
        let closing_uid = self.tabs.entries[idx].uid;
        self.async_tasks.cancel_for_tab(closing_uid);
        // T55：关闭标签页（含关闭非活动标签页）时收起导出设置窗口，避免停留在已变化的标签页集合上。
        self.export_dialog = None;
        // T59/T60：关闭标签页时收起打印窗口；该标签页名下的打印任务已在上方取消。
        self.print_dialog = None;
        let was_active = idx == self.tabs.active;
        let removed_uid = self.tabs.entries[idx].uid;
        let other_uid = self.tabs.split.as_ref().map(|s| s.other_uid);
        if was_active {
            // 先把活动标签页的实时状态写入条目，再移除，确保恢复快照是最新内容。
            self.stow_active_doc();
        }
        let mut entry = self.tabs.entries.remove(idx);
        // 关闭即释放该文档的跨实例编辑锁，避免占用其它实例的编辑机会。
        entry.doc.doc_lock = None;
        entry.doc.other_instance = false;
        self.tabs.closed.push(ClosedTab { doc: entry.doc });
        if self.tabs.closed.len() > 10 {
            self.tabs.closed.remove(0);
        }
        if self.tabs.entries.is_empty() {
            let uid = self.tabs.alloc_uid();
            self.tabs.entries.push(TabEntry {
                uid,
                pinned: false,
                doc: Document::fresh(),
            });
        }
        self.tabs.pending_pane_focus = None;
        if was_active {
            // 为焦点窗格另选一个标签页（跳过另一窗格）；只剩另一窗格的标签页时收起分屏。
            let other_idx =
                other_uid.and_then(|u| self.tabs.entries.iter().position(|t| t.uid == u));
            let n = self.tabs.entries.len();
            let start = idx.min(n - 1);
            let candidate = (start..n)
                .chain((0..start).rev())
                .find(|&i| Some(i) != other_idx);
            match candidate {
                Some(target) => self.tabs.active = target,
                None => {
                    self.tabs.split = None;
                    self.tabs.active = other_idx.unwrap_or(0);
                }
            }
            self.load_active_doc();
            self.clear_interaction_transient();
            self.cached_title.clear();
        } else {
            if idx < self.tabs.active {
                self.tabs.active -= 1;
            }
            // 关闭的是另一窗格标签页：为它另选一个标签页，无候选时收起分屏。
            if other_uid == Some(removed_uid) {
                let active = self.tabs.active;
                let n = self.tabs.entries.len();
                let chosen = (0..n)
                    .map(|step| (idx + step) % n)
                    .find(|&i| i != active)
                    .map(|i| self.tabs.entries[i].uid);
                match chosen {
                    Some(uid) => {
                        if let Some(split) = self.tabs.split.as_mut() {
                            split.other_uid = uid;
                        }
                    }
                    None => self.tabs.split = None,
                }
            }
        }
        self.tabs.session_dirty = true;
    }

    /// 恢复最近关闭的标签页（Ctrl+Shift+T / 菜单入口，T25）。
    pub(crate) fn reopen_closed_tab(&mut self, ctx: &Context) -> bool {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return false;
        }
        // 恢复标签页会改变活动文档：先丢弃未确认的导入对话框。
        self.clear_import_dialogs(ctx);
        let Some(closed) = self.tabs.closed.pop() else {
            self.set_status(ctx, crate::i18n::trc("没有可恢复的已关闭标签页"));
            return false;
        };
        let label = closed
            .doc
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| crate::i18n::trc("未命名").to_string());
        // 干净的已保存文档优先从磁盘重新读取最新内容；失败则回退为内存快照。
        if !closed.doc.dirty {
            if let Some(path) = closed.doc.file_path.clone() {
                if let Some(existing) = self.find_tab_by_path(&path) {
                    self.switch_tab(existing, ctx);
                    self.set_status(ctx, crate::ui_fmt!("{label} 已在标签页中打开"));
                    return true;
                }
                if path.is_file() {
                    if self.editing.is_some() {
                        self.commit_edit(ctx);
                    }
                    let view = closed.doc.view;
                    let prev = self.tabs.active;
                    self.append_fresh_tab(false);
                    if self.load_file(&path, ctx) {
                        self.view = view;
                        self.fit_pending = false;
                        self.tabs.session_dirty = true;
                        self.set_status(ctx, crate::ui_fmt!("已恢复关闭的标签页：{label}"));
                        return true;
                    }
                    self.drop_fresh_active_tab(prev);
                }
            }
        }
        // 未保存或未命名文档：直接恢复内存快照（内容、撤销栈、选区与视图均保留）。
        self.stow_active_doc();
        self.clear_interaction_transient();
        let uid = self.tabs.alloc_uid();
        self.tabs.entries.push(TabEntry {
            uid,
            pinned: false,
            doc: closed.doc,
        });
        self.tabs.active = self.tabs.entries.len() - 1;
        self.load_active_doc();
        self.clear_interaction_transient();
        self.cached_title.clear();
        self.tabs.session_dirty = true;
        self.set_status(ctx, crate::ui_fmt!("已恢复关闭的标签页：{label}"));
        true
    }

    /// 设置标签页固定状态（T25）：固定标签页排到最前、禁止 Ctrl+W 关闭，只能在固定组内排序。
    pub(crate) fn set_tab_pinned(&mut self, idx: usize, pinned: bool, ctx: &Context) {
        if idx >= self.tabs.entries.len() {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        if self.tabs.entries[idx].pinned == pinned {
            return;
        }
        let name = self.tab_display_name(idx);
        let active_uid = self.tabs.entries[self.tabs.active].uid;
        let was_active = idx == self.tabs.active;
        if was_active {
            // 先把活动标签页实时状态写入条目，避免移动时带走过期快照。
            self.stow_active_doc();
        }
        let mut entry = self.tabs.entries.remove(idx);
        entry.pinned = pinned;
        // 固定组始终在前：固定的插到固定组末尾，取消固定的插到普通组开头。
        let pinned_count = self.tabs.entries.iter().filter(|t| t.pinned).count();
        self.tabs.entries.insert(pinned_count, entry);
        self.tabs.active = self
            .tabs
            .entries
            .iter()
            .position(|t| t.uid == active_uid)
            .unwrap_or(0);
        if was_active {
            // stow 后扁平字段已是占位值：从移动后的条目重新载入活动文档。
            self.load_active_doc();
            self.clear_interaction_transient();
            self.cached_title.clear();
        }
        self.tabs.session_dirty = true;
        self.set_status(
            ctx,
            if pinned {
                crate::ui_fmt!("已固定标签页：{name}")
            } else {
                crate::ui_fmt!("已取消固定标签页：{name}")
            },
        );
    }

    /// 固定/取消固定当前标签页（菜单与右键入口）。
    pub(crate) fn toggle_pin_active_tab(&mut self, ctx: &Context) {
        let idx = self.tabs.active;
        let pinned = self
            .tabs
            .entries
            .get(idx)
            .map(|t| t.pinned)
            .unwrap_or(false);
        self.set_tab_pinned(idx, !pinned, ctx);
    }

    /// 拖动排序标签页（T25）：`after` 为 true 时插入到 `to` 之后。
    ///
    /// 固定标签页只能在固定组内移动，普通标签页不能插到固定组之前，保证固定组始终在前。
    pub(crate) fn move_tab(&mut self, from: usize, to: usize, after: bool, ctx: &Context) {
        let n = self.tabs.entries.len();
        if from >= n || to >= n || from == to {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        let pinned = self.tabs.entries[from].pinned;
        let pinned_count = self.tabs.entries.iter().filter(|t| t.pinned).count();
        // 先把“插到 to 之前/之后”换算成移除 from 后的插入位置。
        let mut dest = if after { to + 1 } else { to };
        if from < dest {
            dest -= 1;
        }
        let (lo, hi) = if pinned {
            (0, pinned_count.saturating_sub(1))
        } else {
            (pinned_count, n - 1)
        };
        let dest = dest.clamp(lo, hi);
        if dest == from {
            return;
        }
        let active_uid = self.tabs.entries[self.tabs.active].uid;
        let entry = self.tabs.entries.remove(from);
        self.tabs.entries.insert(dest, entry);
        self.tabs.active = self
            .tabs
            .entries
            .iter()
            .position(|t| t.uid == active_uid)
            .unwrap_or(0);
        self.tabs.session_dirty = true;
        self.set_status(ctx, crate::i18n::trc("已调整标签页顺序"));
    }

    /// Ctrl+Tab / Ctrl+Shift+Tab 循环切换标签页。
    pub(crate) fn cycle_tab(&mut self, forward: bool, ctx: &Context) {
        let n = self.tabs.entries.len();
        if n <= 1 || self.tabs.pending_close.is_some() {
            return;
        }
        let next = if forward {
            (self.tabs.active + 1) % n
        } else {
            (self.tabs.active + n - 1) % n
        };
        self.switch_tab(next, ctx);
    }

    /// 有未保存修改的标签页名称列表（退出确认窗口展示）。
    pub(crate) fn dirty_tab_names(&self) -> Vec<String> {
        (0..self.tabs.entries.len())
            .filter(|&i| self.tab_dirty(i))
            .map(|i| self.tab_display_name(i))
            .collect()
    }

    /// 收藏/取消收藏当前已命名文件并给出状态提示（T25）。
    pub(crate) fn toggle_favorite_current(&mut self, ctx: &Context) {
        let Some(path) = self.file_path.clone() else {
            self.set_status(
                ctx,
                crate::i18n::trc("当前文档尚未保存到文件，保存后才能收藏"),
            );
            return;
        };
        let now_favorite = self.prefs.toggle_favorite(&path);
        self.prefs.save();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        self.set_status(
            ctx,
            if now_favorite {
                crate::ui_fmt!("已收藏 {name}")
            } else {
                crate::ui_fmt!("已取消收藏 {name}")
            },
        );
    }

    /// 退出确认“不保存退出”：保存会话后允许关闭窗口（不写任何文档文件）。
    pub(crate) fn discard_and_close(&mut self) {
        self.tabs.pending_close = None;
        self.save_session();
        self.allow_close = true;
        self.show_close_dialog = false;
    }

    /// 会话文件路径（优先测试覆盖，其次用户配置目录）。
    fn session_path(&self) -> Option<PathBuf> {
        self.tabs
            .session_path_override
            .clone()
            .or_else(AppPrefs::session_path)
    }

    /// 会话签名：标签页顺序、固定状态、路径、活动标签页与各页视图。用于判断是否需要落盘。
    fn session_signature(&self) -> String {
        let mut sig = format!("active={};", self.tabs.active);
        // T26：分屏状态（另一窗格文档 uid 与焦点所在侧）也纳入会话签名。
        if let Some(other_idx) = self.split_other_idx() {
            let focus_right = self
                .tabs
                .split
                .as_ref()
                .map(|s| s.focus_right)
                .unwrap_or(false);
            sig.push_str(&format!(
                "split={}|{};",
                self.tabs.entries[other_idx].uid,
                u8::from(focus_right)
            ));
        }
        for (i, t) in self.tabs.entries.iter().enumerate() {
            let (path, view) = if i == self.tabs.active {
                (&self.file_path, self.view)
            } else {
                (&t.doc.file_path, t.doc.view)
            };
            sig.push_str(&format!(
                "{}|{}|{}|{:.4}|{:.3}|{:.3};",
                t.uid,
                u8::from(t.pinned),
                path.as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                view.zoom,
                view.pan.x,
                view.pan.y
            ));
        }
        sig
    }

    /// 保存会话（标签页顺序、固定状态、活动标签页与各页缩放/平移；T25）。
    pub(crate) fn save_session(&mut self) {
        // 截图/无头验证运行不改写用户真实会话文件（测试可用 session_path_override 显式指定）。
        if self.tabs.session_path_override.is_none()
            && std::env::var_os("EFRAME_SCREENSHOT_TO").is_some()
        {
            return;
        }
        let Some(path) = self.session_path() else {
            return;
        };
        let mut items = Vec::new();
        for (i, t) in self.tabs.entries.iter().enumerate() {
            let (file_path, view) = if i == self.tabs.active {
                (&self.file_path, self.view)
            } else {
                (&t.doc.file_path, t.doc.view)
            };
            items.push(serde_json::json!({
                "path": file_path.as_ref().map(|p| p.display().to_string()),
                "pinned": t.pinned,
                "zoom": view.zoom,
                "pan": [view.pan.x, view.pan.y],
            }));
        }
        let doc = serde_json::json!({
            "version": 1,
            "active": self.tabs.active,
            "tabs": items,
            // T26：分屏状态（另一窗格在标签页顺序中的下标与焦点所在侧）；旧会话无此字段。
            "split": self.split_other_idx().map(|other_idx| serde_json::json!({
                "other": other_idx,
                "focus_right": self.tabs.split.as_ref().map(|s| s.focus_right).unwrap_or(false),
            })),
        });
        let Ok(text) = serde_json::to_string_pretty(&doc) else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if write_file_atomic(&path, text.as_bytes()).is_ok() {
            self.tabs.session_dirty = false;
            self.tabs.last_session_sig = self.session_signature();
        }
    }

    /// 视图/标签页布局变化且指针空闲时把会话落盘（拖动过程中延后，避免逐帧写文件）。
    fn maybe_save_session(&mut self, ctx: &Context) {
        let sig = self.session_signature();
        if sig == self.tabs.last_session_sig {
            self.tabs.session_dirty = false;
            return;
        }
        if ctx.input(|i| i.pointer.any_down() || i.pointer.any_pressed()) {
            return;
        }
        self.save_session();
    }

    /// 从会话文件还原上次的标签页顺序、固定状态与各页视图（T25）。
    ///
    /// 缺失或损坏的文件跳过并在状态栏提示，不会把坏文件静默还原成空白图；
    /// 未命名标签页按原位置还原为空白未命名标签页（未保存内容依赖草稿恢复）。
    pub(crate) fn restore_session(&mut self, ctx: &Context) -> bool {
        self.clear_import_dialogs(ctx);
        let Some(path) = self.session_path() else {
            return false;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return false;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return false;
        };
        let Some(items) = value.get("tabs").and_then(|v| v.as_array()) else {
            return false;
        };
        if items.is_empty() {
            return false;
        }
        struct SavedTab {
            path: Option<PathBuf>,
            pinned: bool,
            view: View,
        }
        let mut saved: Vec<SavedTab> = Vec::new();
        // 每个有效条目在原始会话 tabs 数组中的下标（缺失/损坏被跳过后用于映射分屏另一窗格）
        let mut saved_orig: Vec<usize> = Vec::new();
        let mut skipped = 0usize;
        for (orig_idx, item) in items.iter().enumerate() {
            let path = item
                .get("path")
                .and_then(|p| p.as_str())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            if let Some(p) = &path {
                // 预校验：读取并解析成功才还原；损坏或缺失的文件不生成空标签页。
                match std::fs::read(p).map(|bytes| mm::parse(&bytes)) {
                    Ok(Ok(_)) => {}
                    _ => {
                        skipped += 1;
                        continue;
                    }
                }
            }
            let zoom = item
                .get("zoom")
                .and_then(|z| z.as_f64())
                .filter(|z| z.is_finite() && *z > 0.0)
                .map(|z| z as f32)
                .unwrap_or(1.0)
                .clamp(0.15, 4.0);
            let pan = item
                .get("pan")
                .and_then(|p| p.as_array())
                .filter(|a| a.len() == 2)
                .map(|a| {
                    Vec2::new(
                        a[0].as_f64().unwrap_or(0.0) as f32,
                        a[1].as_f64().unwrap_or(0.0) as f32,
                    )
                })
                .unwrap_or(Vec2::ZERO);
            saved.push(SavedTab {
                path,
                pinned: item
                    .get("pinned")
                    .and_then(|p| p.as_bool())
                    .unwrap_or(false),
                view: View { pan, zoom },
            });
            saved_orig.push(orig_idx);
        }
        if saved.is_empty() {
            return false;
        }
        let saved_active = value.get("active").and_then(|a| a.as_u64()).unwrap_or(0) as usize;
        let saved_active = saved_active.min(saved.len() - 1);
        // 固定组在前（稳定排序），并同步追踪活动标签页的新位置。
        let mut order: Vec<usize> = (0..saved.len()).collect();
        order.sort_by_key(|&i| !saved[i].pinned);
        let active_idx = order.iter().position(|&i| i == saved_active).unwrap_or(0);
        let ordered: Vec<SavedTab> = order
            .iter()
            .map(|&i| SavedTab {
                path: saved[i].path.clone(),
                pinned: saved[i].pinned,
                view: saved[i].view,
            })
            .collect();
        // T26：还原分屏状态（映射到重建后的标签页下标；另一窗格不能与焦点窗格相同）。
        let saved_split = value.get("split").and_then(|s| {
            if s.is_null() {
                return None;
            }
            let other = s.get("other").and_then(|o| o.as_u64())? as usize;
            let focus_right = s
                .get("focus_right")
                .and_then(|f| f.as_bool())
                .unwrap_or(false);
            Some((other, focus_right))
        });
        let split_info = saved_split.and_then(|(saved_other, focus_right)| {
            let saved_idx = saved_orig.iter().position(|&orig| orig == saved_other)?;
            let ordered_idx = order.iter().position(|&orig| orig == saved_idx)?;
            Some((ordered_idx, focus_right))
        });

        // 重建标签页容器：当前空白文档被替换为第 0 个恢复标签页。
        self.tabs.entries.clear();
        self.tabs.closed.clear();
        self.tabs.pending_close = None;
        self.tabs.split = None;
        self.tabs.pending_pane_focus = None;
        self.tabs.drag_source_uid = None;
        self.tabs.drag_source_focus_root = None;
        self.tabs.drag_source_path_only = None;
        let uid = self.tabs.alloc_uid();
        let first_pinned = ordered[0].pinned;
        self.tabs.entries.push(TabEntry {
            uid,
            pinned: first_pinned,
            doc: Document::fresh(),
        });
        self.tabs.active = 0;
        self.put_active_doc(Document::fresh());
        self.clear_interaction_transient();
        self.cached_title.clear();
        for (i, s) in ordered.iter().enumerate() {
            if i > 0 {
                self.stow_active_doc();
                let uid = self.tabs.alloc_uid();
                self.tabs.entries.push(TabEntry {
                    uid,
                    pinned: s.pinned,
                    doc: Document::fresh(),
                });
                self.tabs.active = i;
                self.load_active_doc();
                self.clear_interaction_transient();
            }
            if let Some(p) = &s.path {
                let _ = self.load_file(p, ctx);
            }
            self.view = s.view;
            self.fit_pending = false;
        }
        // 最后一个载入的标签页先入栈，再切回会话保存时的活动标签页。
        self.stow_active_doc();
        self.tabs.active = active_idx.min(self.tabs.entries.len() - 1);
        self.load_active_doc();
        self.clear_interaction_transient();
        self.cached_title.clear();
        // T26：恢复分屏（另一窗格文档此时已在其条目中；索引有效且不同才启用）。
        self.tabs.split = match split_info {
            Some((other_idx, focus_right))
                if other_idx < self.tabs.entries.len() && other_idx != self.tabs.active =>
            {
                Some(SplitView {
                    other_uid: self.tabs.entries[other_idx].uid,
                    focus_right,
                })
            }
            _ => None,
        };
        self.tabs.session_dirty = false;
        self.tabs.last_session_sig = self.session_signature();
        let count = self.tabs.entries.len();
        let msg = if skipped > 0 {
            crate::ui_fmt!("已还原上次的 {count} 个标签页（{skipped} 个文件缺失或损坏已跳过）")
        } else {
            crate::ui_fmt!("已还原上次的 {count} 个标签页")
        };
        self.set_status(ctx, msg);
        true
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
                Ok(_) => self.set_status(ctx, crate::ui_fmt!("已导出 PNG：{}", path.display())),
                Err(e) => self.set_status(ctx, crate::ui_fmt!("导出 PNG 失败：{e}")),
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
                // 干净退出或用户已确认：保存会话（标签页顺序、固定与视图）。
                self.save_session();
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
        // T25：视图/标签页布局变化且指针空闲时把会话落盘；截图/无头验证不覆盖用户真实会话。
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

/// 应用主题视觉设置。
fn apply_visuals(ctx: &Context, mode: ThemeMode) {
    match mode {
        ThemeMode::Light => ctx.set_visuals(egui::Visuals::light()),
        ThemeMode::Dark => ctx.set_visuals(egui::Visuals::dark()),
    }
}

/// T62：应用界面字号偏好（以 egui 默认样式为基准缩放全部文本样式，避免重复调用叠加缩放）。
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
