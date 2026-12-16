//! 应用核心状态、命令逻辑、剪贴板、搜索、偏好持久化与文件操作。
//!
//! 界面拆分结构：
//! - `app.rs`：状态与领域命令（撤销、剪贴板、搜索、文件/导入导出、样式编辑）
//! - `canvas.rs`：画布渲染、三区拖拽、右键菜单、内联编辑、箭头连线拾取与缩略图
//! - `ui.rs`：菜单栏、工具栏、搜索条、左侧大纲面板、右侧样式面板、状态栏与弹窗

use crate::export;
use crate::export::{
    BitmapFormat, BitmapOptions, BitmapSize, ExportFold, ExportOptions, ExportScope,
};
use crate::i18n::{self, Language, UiLocale};
use crate::import;
use crate::layout::{Layout, LayoutMode, LayoutStyle};
use crate::mm;
use crate::model::{
    apply_attribute_move, apply_attribute_remove_at, apply_attribute_remove_key,
    apply_attribute_set, apply_attribute_update_at, ci_match_ranges, format_inclination,
    node_title_plain, parse_inclination, parse_node_timestamp, ArrowLink, ArrowLinkEdit,
    AttributeDuplicatePolicy, ChildSort, EdgeStyle, ExtraXml, FilterCondition, FilterLogic,
    FilterPreset, MindMap, Node, NodeFont, NodeId, SaveRisk, SearchOptions, SearchRange,
    SearchScope,
};
use crate::templates::{self, TemplateKind};
use crate::text;
use crate::theme::{self, CustomMapTheme, MapTheme, NodeAppearance, ThemeMode};
use eframe::egui::{self, Color32, Context, Key, Pos2, Rect, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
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
                .unwrap_or_else(|| "已命名文件".to_string()),
            DraftSource::Unnamed => "未命名文档".to_string(),
            DraftSource::Unknown => "来源未知".to_string(),
        }
    }

    /// 详情中的完整来源说明。
    pub(crate) fn detail_label(&self) -> String {
        match self {
            DraftSource::Named(p) => format!("来源：{}", p.display()),
            DraftSource::Unnamed => "来源：未命名文档".to_string(),
            DraftSource::Unknown => "来源：未知（旧备份，无来源信息）".to_string(),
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
            HistoryKind::Added => "新增",
            HistoryKind::Deleted => "删除",
            HistoryKind::Modified => "修改",
            HistoryKind::Moved => "移动",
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
    Opml,
    Markdown,
    Html,
}

/// 导出类型对应的保存对话框标题、扩展名与默认文件名（T55/T56）。
fn export_kind_meta(kind: ExportKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        ExportKind::Svg => ("SVG 矢量图", "svg", "思维导图.svg"),
        ExportKind::Opml => ("OPML 大纲", "opml", "思维导图.opml"),
        ExportKind::Markdown => ("Markdown 文档", "md", "思维导图.md"),
        ExportKind::Png => ("PNG 图片", "png", "思维导图.png"),
        ExportKind::Jpeg => ("JPEG 图片", "jpg", "思维导图.jpg"),
        ExportKind::Html => ("离线 HTML 网页", "html", "思维导图.html"),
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

    pub(crate) fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        match std::fs::read_to_string(path) {
            Ok(content) => Self::from_text(&content),
            Err(_) => Self::default(),
        }
    }

    /// 从偏好文本解析；未知键忽略，越界的历史配置钳制到允许范围（T14）。
    fn from_text(content: &str) -> Self {
        let mut prefs = Self::default();
        for line in content.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k.trim() {
                "theme" => {
                    prefs.theme = if v.trim() == "dark" {
                        ThemeMode::Dark
                    } else {
                        ThemeMode::Light
                    }
                }
                "map_theme" => {
                    if let Some(theme) = MapTheme::from_id(v) {
                        prefs.map_theme = theme;
                    }
                }
                "map_custom_bg" => {
                    if let Some(hex) = theme::normalize_color_input(v) {
                        prefs.custom_map_theme.background = hex;
                    }
                }
                "map_custom_root" => {
                    if let Some(hex) = theme::normalize_color_input(v) {
                        prefs.custom_map_theme.root_fill = hex;
                    }
                }
                "map_custom_accent" => {
                    if let Some(hex) = theme::normalize_color_input(v) {
                        prefs.custom_map_theme.accent = hex;
                    }
                }
                "layout" => {
                    prefs.layout_mode = if v.trim() == "logic" {
                        LayoutMode::LogicRight
                    } else {
                        LayoutMode::MindMap
                    }
                }
                "auto_wrap" => prefs.auto_wrap = v.trim() != "false",
                "show_outline" => prefs.show_outline = v.trim() == "true",
                "show_inspector" => prefs.show_inspector = v.trim() == "true",
                "show_minimap" => prefs.show_minimap = v.trim() != "false",
                "read_only" => prefs.read_only = v.trim() == "true",
                "show_notes_panel" => prefs.show_notes_panel = v.trim() == "true",
                "language" => prefs.language = Language::parse(v.trim()),
                "history_interval_secs" => {
                    if let Ok(secs) = v.trim().parse::<u64>() {
                        prefs.history_interval_secs = secs.clamp(1, 86_400);
                    }
                }
                "history_limit" => {
                    if let Ok(limit) = v.trim().parse::<usize>() {
                        prefs.history_limit = limit.clamp(1, 200);
                    }
                }
                "recent" => {
                    let p = PathBuf::from(v.trim());
                    if !v.trim().is_empty() && !prefs.recent_files.contains(&p) {
                        prefs.recent_files.push(p);
                    }
                }
                "favorite" => {
                    let p = PathBuf::from(v.trim());
                    if !v.trim().is_empty() && !prefs.favorite_files.contains(&p) {
                        prefs.favorite_files.push(p);
                    }
                }
                "filter_preset" => {
                    // T23：单行 JSON 预设；损坏/旧格式行忽略，不影响其它偏好。
                    if let Some(preset) = FilterPreset::from_json(v.trim()) {
                        if let Some(existing) = prefs
                            .filter_presets
                            .iter_mut()
                            .find(|p| p.name == preset.name)
                        {
                            *existing = preset;
                        } else {
                            prefs.filter_presets.push(preset);
                        }
                    }
                }
                _ => {}
            }
        }
        prefs.recent_files.truncate(10);
        prefs.favorite_files.truncate(20);
        prefs
    }

    pub(crate) fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = write_file_atomic(&path, self.to_text().as_bytes());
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
        out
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
    pub(crate) layout_rev: u64,
    pub(crate) map_rev: u64,
    pub(crate) layout_editing: Option<NodeId>,
    pub(crate) view: View,
    pub(crate) selected: Option<NodeId>,
    pub(crate) multi_selected: Vec<NodeId>,
    pub(crate) selection_anchor: Option<NodeId>,
    pub(crate) editing: Option<Editing>,
    pub(crate) undo: Vec<MindMap>,
    pub(crate) redo: Vec<MindMap>,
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
            layout_rev: 0,
            map_rev: 1,
            layout_editing: None,
            view: View {
                pan: Vec2::ZERO,
                zoom: 1.0,
            },
            selected: Some(root),
            multi_selected: vec![root],
            selection_anchor: Some(root),
            editing: None,
            undo: Vec::new(),
            redo: Vec::new(),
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
    /// 布局对应的地图版本号
    pub(crate) layout_rev: u64,
    /// 地图内容版本号（每次修改 +1，用于触发重新布局）
    pub(crate) map_rev: u64,
    /// 布局时正在编辑的节点
    pub(crate) layout_editing: Option<NodeId>,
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
    pub(crate) undo: Vec<MindMap>,
    pub(crate) redo: Vec<MindMap>,
    pub(crate) file_path: Option<PathBuf>,
    pub(crate) dirty: bool,
    pub(crate) status: String,
    pub(crate) status_until: f64,
    pub(crate) show_help: bool,
    pub(crate) show_about: bool,
    pub(crate) show_close_dialog: bool,
    pub(crate) allow_close: bool,
    /// 导出设置窗口状态（T55/T56）；None 表示未打开。替换旧版直接弹出保存框的流程。
    pub(crate) export_dialog: Option<ExportDialogState>,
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

/// 节点外观签名（T32/T41）：仅覆盖外观字段，用于判断样式修改是否真实发生。
///
/// 不包含文字、链接、备注、属性、图标、箭头与 CREATED/MODIFIED，避免内容或时间
/// 变化被误判为外观修改，也避免外观无变化时误触发撤销与时间戳更新。
fn node_look_signature(n: &Node) -> String {
    format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        n.style,
        n.color,
        n.background,
        n.max_width,
        n.wrap,
        n.padding_x,
        n.padding_y,
        n.border_color,
        n.border_width,
        n.border_dash,
        n.font,
        n.cloud,
        n.cloud_shape,
        n.edge
    )
}

/// 节点是否存在可被“一键重置外观”清除的自定义外观字段（T32）。
fn node_has_custom_appearance(n: &Node) -> bool {
    n.style.is_some()
        || n.color.is_some()
        || n.background.is_some()
        || n.max_width.is_some()
        || n.wrap.is_some()
        || n.padding_x.is_some()
        || n.padding_y.is_some()
        || n.border_color.is_some()
        || n.border_width.is_some()
        || n.border_dash.is_some()
        || n.font.is_some()
        || n.cloud.is_some()
        || n.cloud_shape.is_some()
        || n.edge.is_some()
}

impl FreemindApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_path: Option<PathBuf>) -> Self {
        let prefs = AppPrefs::load();
        apply_visuals(&cc.egui_ctx, prefs.theme);
        let font_loaded = text::install_fonts(&cc.egui_ctx);
        let now = cc.egui_ctx.input(|i| i.time);
        let (status, status_until) = if font_loaded.is_none() {
            (
                "警告：未找到系统中文字体，中文可能显示为方块".to_string(),
                now + 12.0,
            )
        } else {
            (String::new(), 0.0)
        };
        let map = MindMap::new();
        let cached_total_nodes = map.total_nodes();
        let cached_visible_nodes = map.visible_nodes();
        let time_baseline = map.clone();
        let style = LayoutStyle {
            mode: prefs.layout_mode,
            max_text_w: if prefs.auto_wrap { Some(280.0) } else { None },
            map_theme: prefs.map_theme,
            custom_map_theme: prefs.custom_map_theme.clone(),
            ..Default::default()
        };
        Self {
            map,
            style,
            layout: Layout::default(),
            layout_rev: 0,
            map_rev: 1,
            layout_editing: None,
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
            undo: Vec::new(),
            redo: Vec::new(),
            file_path: None,
            dirty: false,
            status,
            status_until,
            show_help: false,
            show_about: false,
            show_close_dialog: false,
            allow_close: false,
            export_dialog: None,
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
        self.prefs.language.resolve(i18n::system_locale())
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

    pub(crate) fn push_undo(&mut self) {
        // T22：撤销快照不应包含搜索临时展开的折叠状态，否则关闭搜索后再撤销
        // 会把临时展开永久带回文档。
        let snapshot = self.map_snapshot_without_search_folds();
        self.undo.push(snapshot);
        if self.undo.len() > 120 {
            self.undo.remove(0);
        }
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
        if !self.prefs.read_only {
            return true;
        }
        self.set_status(
            ctx,
            format!("只读模式：已禁止{what}（可在「视图 → 只读模式」关闭）"),
        );
        false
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
            self.drop_target = None;
            self.linking_from = None;
            self.set_status(ctx, "已开启只读模式：禁止修改、撤销重做与保存");
        } else {
            self.set_status(ctx, "已关闭只读模式：可以继续编辑");
        }
    }

    /// 切换全屏（T47）；状态用于菜单勾选与测试核对。
    pub(crate) fn toggle_fullscreen(&mut self, ctx: &Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        self.set_status(
            ctx,
            if self.fullscreen {
                "已进入全屏（F11 退出）"
            } else {
                "已退出全屏"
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
            self.set_status(ctx, "请先选择一个节点再专注");
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, "节点已不存在");
            return;
        }
        if id == self.map.root.id {
            self.set_status(ctx, "根节点即全图视图；请选择非根节点专注");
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
        self.set_status(ctx, "已专注当前节点（临时根）；Esc /「全图」退出");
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
                "已刷新专注视图".to_string()
            } else {
                format!("专注临时根：{}", self.node_display_label(id))
            },
        );
    }

    /// 专注模式“上级”：临时根切换到父节点；父节点是真实根时退出专注回到全图。
    pub(crate) fn focus_to_parent(&mut self, ctx: &Context) {
        let Some(current) = self.focus_root else {
            self.set_status(ctx, "当前未处于专注模式");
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
            self.set_status(ctx, "当前未处于专注模式");
            return;
        }
        if let Some(backup) = self.focus_view_backup.take() {
            self.view = backup.view;
        }
        self.path_only = None;
        self.invalidate_view_projection();
        self.fit_pending = false;
        self.set_status(ctx, "已退出专注，恢复全图视图");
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
                "已回到根节点并退出专注（Home）"
            } else {
                "已回到根节点（Home）"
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
            "（空节点）".to_string()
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
        if !self.ensure_writable(ctx, "修改折叠层级") {
            return;
        }
        let levels = levels.clamp(1, 32);
        let folds_before = self.map.collect_fold_states();
        let path_before = self.path_only;
        let mut candidate = self.map.clone();
        let changed = candidate.fold_to_level(levels);
        if changed == 0 {
            self.set_status(ctx, format!("已处于展开至 {levels} 层的状态"));
            return;
        }
        self.remember_fold_state(folds_before, path_before);
        self.push_undo();
        self.map = candidate;
        self.path_only = None;
        self.invalidate_view_projection();
        self.touch();
        self.set_status(ctx, format!("已展开至 {levels} 层"));
    }

    /// T46 “递归展开当前”：展开主选节点及其全部后代。
    pub(crate) fn expand_current_recursive(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "展开当前分支") {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        let folds_before = self.map.collect_fold_states();
        let path_before = self.path_only;
        let mut candidate = self.map.clone();
        let changed = candidate.expand_subtree(id);
        if changed == 0 {
            self.set_status(ctx, "当前分支已全部展开");
            return;
        }
        self.remember_fold_state(folds_before, path_before);
        self.push_undo();
        self.map = candidate;
        self.touch();
        self.set_status(ctx, format!("已递归展开当前分支（{changed} 处）"));
    }

    /// T46 “折叠其他”：保留根到当前节点的路径与当前子树展开，其余分支折叠。
    pub(crate) fn fold_others_cmd(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "折叠其他分支") {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点");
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
            self.set_status(ctx, "其他分支已折叠");
            return;
        }
        self.remember_fold_state(folds_before, path_before);
        self.push_undo();
        self.map = candidate;
        self.path_only = None;
        self.invalidate_view_projection();
        self.touch();
        self.set_status(ctx, "已折叠其他分支（保留当前分支与路径）");
    }

    /// T46 “仅显示路径”：只显示根到主选节点的路径，隐藏节点仍在原树中。
    /// 这是视图过滤，不修改折叠状态/脏标记，也不产生撤销记录。
    pub(crate) fn show_only_path_cmd(&mut self, ctx: &Context) {
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点");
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
            "仅显示当前路径（隐藏节点仍保留在文档中）；「恢复原状态」可还原",
        );
    }

    /// T46 “恢复原状态”：还原最近层级折叠命令前的折叠状态、路径过滤与视图。
    pub(crate) fn restore_fold_state_cmd(&mut self, ctx: &Context) {
        let Some(backup) = self.fold_restore.take() else {
            if self.path_only.take().is_some() {
                self.invalidate_view_projection();
                self.fit_pending = false;
                self.set_status(ctx, "已恢复原视图状态");
            } else {
                self.set_status(ctx, "没有可恢复的折叠状态");
            }
            return;
        };
        let mut candidate = self.map.clone();
        let changed = candidate.apply_fold_states(&backup.folds);
        if changed > 0 && !self.ensure_writable(ctx, "恢复折叠状态") {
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
                "已恢复折叠前状态"
            } else {
                "已恢复原视图状态"
            },
        );
    }

    // -----------------------------------------------------------------------
    // 独占大纲编辑与批量操作（T48/T49）
    // -----------------------------------------------------------------------

    /// 大纲当前可见行（文档顺序）：遵循与画布相同的折叠状态，折叠节点的后代不列出。
    /// T23：条件过滤隐藏的节点（`filter_hidden`）同样跳过，保持与画布/侧栏大纲同步。
    pub(crate) fn outline_visible_ids(&self) -> Vec<(NodeId, usize)> {
        fn rec(n: &Node, depth: usize, out: &mut Vec<(NodeId, usize)>) {
            if n.filter_hidden {
                return;
            }
            out.push((n.id, depth));
            if !n.folded {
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
                "独占大纲编辑：双击/F2 行内改名，Enter 新增，Tab 降级，Shift+Tab 升级，Ctrl+多选"
            } else {
                "已返回画布：Tab 仍可添加子节点"
            },
        );
    }

    /// 大纲行内改名入口（T48）：选中目标节点并进入编辑，下一帧聚焦输入框。
    pub(crate) fn outline_begin_edit(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, "修改节点文字") {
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
        if !self.ensure_writable(ctx, "新增节点") {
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
                "降级节点"
            } else {
                "升级节点"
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
            self.set_status(ctx, "请先选择一个节点");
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
        if !self.ensure_writable(ctx, "粘贴大纲") {
            return;
        }
        if text.trim().is_empty() {
            self.set_status(ctx, "剪贴板为空");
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
        if !self.ensure_writable(ctx, "拖动排序") {
            return false;
        }
        let Some(target_parent) = self.map.parent_of(target) else {
            self.set_status(ctx, "不能拖动到根节点位置");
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
            self.set_status(ctx, "没有可移动的节点");
            return false;
        }
        if moving.contains(&target) {
            self.set_status(ctx, "不能把节点拖动到自身位置");
            return false;
        }
        if moving
            .iter()
            .any(|id| target_parent == *id || self.map.is_descendant_of(target_parent, *id))
        {
            self.set_status(ctx, "不能把节点移动到自己的子节点内");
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
            self.set_status(ctx, "拖动排序失败；未修改文档");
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
            self.set_status(ctx, "拖动排序失败；未修改文档");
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
                self.set_status(ctx, "顺序未变化");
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
            "已拖动排序节点".to_string()
        } else {
            format!("已拖动排序 {} 个节点", moving.len())
        };
        self.set_status(ctx, status);
        true
    }

    /// 批量设置备注（T49）：一次撤销覆盖全部目标节点；已有富文本备注保留外框并重建纯文本正文。
    pub(crate) fn apply_batch_note(&mut self, ids: &[NodeId], text: &str, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, "批量编辑备注") {
            return false;
        }
        let mut targets: Vec<NodeId> = Vec::new();
        for id in ids {
            if self.map.find(*id).is_some() && !targets.contains(id) {
                targets.push(*id);
            }
        }
        if targets.is_empty() {
            self.set_status(ctx, "请先选择要设置备注的节点");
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
            self.set_status(ctx, "所选节点的备注未变化");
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
        self.set_status(ctx, format!("已为 {count} 个节点设置备注"));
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
            format!("已选择全部 {} 个节点（含根）", self.multi_selected.len()),
        );
    }

    /// 选择主选节点的全部同级兄弟（同一父节点、按文档顺序；T20）。
    pub(crate) fn select_siblings(&mut self, ctx: &Context) {
        let Some(primary) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        let Some(parent) = self.map.parent_of(primary) else {
            self.set_status(ctx, "根节点没有同级节点");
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
            self.set_status(ctx, "没有同级节点");
            return;
        }
        self.selected = Some(primary);
        self.multi_selected = siblings;
        self.selection_anchor = Some(primary);
        self.set_status(
            ctx,
            format!("已选择 {} 个同级节点", self.multi_selected.len()),
        );
    }

    /// 只选择主选节点的直接孩子（不含孙级；T20）。主选落到第一个孩子。
    pub(crate) fn select_direct_children(&mut self, ctx: &Context) {
        let Some(primary) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点");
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
            self.set_status(ctx, "当前节点没有直接孩子");
            return;
        };
        self.selected = Some(first);
        self.multi_selected = children;
        self.selection_anchor = Some(first);
        self.sync_search_selection();
        self.set_status(
            ctx,
            format!(
                "已选择 {} 个直接孩子（仅下一层）",
                self.multi_selected.len()
            ),
        );
    }

    /// 选择主选节点的整条分支（当前节点及全部后代；T20）。
    pub(crate) fn select_branch(&mut self, ctx: &Context) {
        let Some(primary) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        let ids = self.subtree_ids(primary);
        self.selected = Some(primary);
        self.selection_anchor = Some(primary);
        let count = ids.len();
        self.multi_selected = ids;
        self.set_status(
            ctx,
            format!("已选择整分支 {count} 个节点（含自身及全部后代）"),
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
                self.set_status(ctx, "框选未命中节点；已保留原选区");
            } else {
                self.clear_selection();
                self.set_status(ctx, "框选未命中节点");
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
                format!(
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
            self.set_status(ctx, format!("框选了 {} 个节点", self.multi_selected.len()));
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

    pub(crate) fn reset_transient_state(&mut self) {
        // T22：切换/新建文档前关闭搜索并恢复临时展开，避免旧分支状态套用到新文档。
        self.close_search();
        // T55：当前文档被加载/新建/替换时关闭导出设置窗口，避免对话框引用旧文档。
        self.export_dialog = None;
        // T23：视图过滤属于当前文档；切换/新建文档时关闭并清空条件（已保存预设仍保留）。
        self.reset_filter_state_for_document();
        // T40：属性编辑器行内编辑草稿属于旧文档，替换内容时清空。
        self.attr_editor = AttributeEditor::default();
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
        self.drop_target = None;
        self.linking_from = None;
        self.image_viewer = None;
        self.show_resources = false;
        self.pending_cleanup = None;
        // T33：格式刷快照属于当前文档交互，替换文档时清除，避免把旧图样式套到新图。
        self.style_brush = None;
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
                    "已切换到深色主题"
                } else {
                    "已切换到浅色主题"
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
        self.set_status(ctx, format!("已切换导图主题：{}", map_theme.label()));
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
        self.set_status(ctx, "已更新自定义导图主题颜色");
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
                    LayoutMode::MindMap => "已切换到双向思维导图布局",
                    LayoutMode::LogicRight => "已切换到向右逻辑图布局",
                },
            );
        }
    }

    pub(crate) fn toggle_auto_wrap(&mut self, ctx: &Context) {
        self.prefs.auto_wrap = !self.prefs.auto_wrap;
        self.style.max_text_w = if self.prefs.auto_wrap {
            Some(280.0)
        } else {
            None
        };
        self.layout_rev = self.layout_rev.wrapping_sub(1);
        self.prefs.save();
        self.set_status(
            ctx,
            if self.prefs.auto_wrap {
                "已开启长文本自动折行"
            } else {
                "已关闭长文本自动折行"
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
        if now - self.last_autosave_time < 120.0 {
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
                    Err(e) => (format!("无法解析：{e}"), 0, false),
                },
                Err(e) => (format!("无法读取：{e}"), 0, false),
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

    /// 历史版本目录：`<备份目录>/history`，与草稿/自动备份分开。
    fn history_dir(&self) -> PathBuf {
        self.backup_dir().join("history")
    }

    /// 列出属于指定来源、且带本应用 `kind=history` 元数据的快照（新→旧）。
    fn history_entries_for_source(&self, source: &Path) -> Vec<(PathBuf, SystemTime)> {
        let dir = self.history_dir();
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
        let limit = limit.max(1);
        let mut removed = 0usize;
        for (path, _) in self
            .history_entries_for_source(source)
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
        let xml = mm::to_xml_with_all_ids(&snapshot).ok()?;
        let entries = self.history_entries_for_source(&source);
        if let Some((latest, _)) = entries.first() {
            if std::fs::read(latest)
                .map(|bytes| bytes == xml.as_bytes())
                .unwrap_or(false)
            {
                return None;
            }
        }
        let dir = self.history_dir();
        std::fs::create_dir_all(&dir).ok()?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let key = lock_key(&source);
        let mut path = dir.join(format!("history-{key:016x}-{ts}.mm"));
        let mut seq = 1;
        while path.exists() {
            path = dir.join(format!("history-{key:016x}-{ts}-{seq}.mm"));
            seq += 1;
        }
        write_file_atomic(&path, xml.as_bytes()).ok()?;
        if !write_history_meta(&path, &source) {
            let _ = std::fs::remove_file(&path);
            return None;
        }
        let _ = self.prune_history_for_source(&source, self.prefs.history_limit);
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
            "当前文档尚未保存到文件：历史快照仅对已命名文件启用，可先保存。".to_string()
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
                    message = "该历史版本无法解析，未计算对比".to_string();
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
            Err("该历史版本无法解析，未计算对比".to_string())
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
        let bytes = std::fs::read(version_path).map_err(|e| format!("读取历史版本失败：{e}"))?;
        let old_map = mm::parse(&bytes).map_err(|e| format!("解析历史版本失败：{e}"))?;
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
        if !self.ensure_writable(ctx, "恢复历史分支") {
            return Err("只读模式：已禁止恢复历史分支".to_string());
        }
        let bytes = std::fs::read(version_path).map_err(|e| format!("读取历史版本失败：{e}"))?;
        let old_map = mm::parse(&bytes).map_err(|e| format!("解析历史版本失败：{e}"))?;
        let old_ids = mm::all_ids(&old_map);
        let old_runtime = old_ids
            .iter()
            .find_map(|(runtime, file_id)| (file_id == id).then_some(*runtime))
            .ok_or_else(|| "历史版本中没有该节点".to_string())?;
        if old_runtime == old_map.root.id {
            return Err("根节点（整图）不支持按分支恢复".to_string());
        }
        let old_node = old_map
            .find(old_runtime)
            .ok_or_else(|| "历史版本节点不存在".to_string())?;
        let old_parent_runtime = old_map
            .parent_of(old_runtime)
            .ok_or_else(|| "根节点不支持按分支恢复".to_string())?;
        let old_parent_id = old_ids
            .get(&old_parent_runtime)
            .cloned()
            .ok_or_else(|| "历史版本旧父节点没有稳定 ID".to_string())?;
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
                return Err("根节点（整图）不支持按分支恢复".to_string());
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
            return Err(format!(
                "恢复冲突：ID {} 在当前文档的其他分支中仍被使用，已取消恢复",
                shown
            ));
        }
        let Some(old_parent_current) = current_runtime_by_id.get(&old_parent_id).copied() else {
            return Err("旧父节点在当前文档中不存在，无法只恢复该分支".to_string());
        };
        if removed_set.contains(&old_parent_current) {
            return Err("旧父节点位于将被替换的子树内，无法安全恢复".to_string());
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
            return Err("旧父节点在当前文档中不存在，已取消恢复".to_string());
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
        self.set_status(ctx, format!("已恢复历史分支：{}（可撤销）", old_node.text));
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
        if !self.ensure_writable(ctx, "恢复草稿") {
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
                self.draft_fail(ctx, format!("无法读取草稿：{e}；备份文件保留"));
                return false;
            }
        };
        let map = match mm::parse(&bytes) {
            Ok(m) => m,
            Err(e) => {
                self.draft_fail(ctx, format!("草稿无法解析：{e}；备份文件保留"));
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
                        "当前文档有未保存修改且无法备份，已取消恢复；请先保存当前文档".to_string(),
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
        let mut msg = format!(
            "已按副本恢复草稿（{}）；原文件与备份均未改动，请另存为新文件",
            entry.source_label()
        );
        if let Some(p) = safety_backup {
            msg.push_str(&format!("；恢复前的未保存修改已备份到 {}", p.display()));
        }
        self.set_status(ctx, msg);
        true
    }

    pub(crate) fn action_new(&mut self, ctx: &Context) {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, "请先处理标签页关闭确认");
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
            self.set_status(ctx, "已新建思维导图");
        } else {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.append_fresh_tab(false);
            self.set_status(ctx, "已新建思维导图（新标签页）");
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
            self.set_status(ctx, "请先处理标签页关闭确认");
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
            format!("已从模板新建：{}（副本未保存，可另存为 .mm）", kind.label()),
        );
        self.tabs.session_dirty = true;
    }

    pub(crate) fn action_open(&mut self, ctx: &Context) {
        self.clear_import_dialogs(ctx);
        if let Some(path) = crate::platform::pick_file(
            "思维导图与大纲",
            &["mm", "mindmap", "opml", "md", "markdown"],
        ) {
            self.open_path_with_backup(&path, ctx);
        }
    }

    /// 打开外部文件（自动识别 `.mm` / `.opml` / `.md`），覆盖前自动备份。
    pub(crate) fn open_path_with_backup(&mut self, path: &Path, ctx: &Context) {
        self.clear_import_dialogs(ctx);
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, "请先处理标签页关闭确认");
            return;
        }
        // T12/T25：文件已在某个标签页中打开时切换到该标签页并沿用当前文档，
        // 避免重复加载/误覆盖未保存修改。
        if let Some(idx) = self.find_tab_by_path(path) {
            if idx != self.tabs.active {
                self.switch_tab(idx, ctx);
            }
            self.set_status(ctx, format!("{} 已打开，沿用当前文档", path.display()));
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
            let mut msg = format!("已打开 {}", path.display());
            if let Some(p) = backup {
                msg.push_str(&format!("（旧内容备份到 {}）", p.display()));
            }
            if self.other_instance {
                msg.push_str("；另一实例正在编辑，保存时将提示冲突");
            }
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
                        self.set_status(
                            ctx,
                            format!(
                                "已打开 {}（另一实例正在编辑；保存时将提示冲突）",
                                path.display()
                            ),
                        );
                    } else {
                        self.set_status(ctx, format!("已打开 {}", path.display()));
                    }
                    true
                }
                Err(e) => {
                    self.set_status(ctx, format!("不是有效的 FreeMind 文件：{e}"));
                    false
                }
            },
            Err(e) => {
                self.set_status(ctx, format!("读取文件失败：{e}"));
                false
            }
        }
    }

    pub(crate) fn action_import(&mut self, ctx: &Context, kind: ImportKind) {
        if !self.ensure_writable(ctx, "导入文件") {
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
            ImportKind::Markdown => ("Markdown 大纲", &["md", "markdown", "txt"]),
            ImportKind::Opml => ("OPML 大纲", &["opml", "xml"]),
            ImportKind::Json => ("JSON 数据", &["json"]),
            ImportKind::Csv => ("CSV 表格数据", &["csv"]),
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
                    format!("已导入 {}（旧内容备份到 {}）", path.display(), p.display()),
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
                        format!("已导入 OPML：{}（请另存为 .mm）", path.display()),
                    );
                    true
                }
                Err(e) => {
                    self.set_status(ctx, format!("导入 OPML 失败：{e}"));
                    false
                }
            },
            Err(e) => {
                self.set_status(ctx, format!("读取文件失败：{e}"));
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
                    .unwrap_or("导入的大纲");
                let map = import::from_markdown(&text, stem);
                self.apply_imported_map(map);
                self.set_status(
                    ctx,
                    format!("已导入 Markdown：{}（请另存为 .mm）", path.display()),
                );
                true
            }
            Err(e) => {
                self.set_status(ctx, format!("读取文件失败：{e}"));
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
                    .unwrap_or("导入的大纲");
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
                            format!("已导入 {label}：{}（请另存为 .mm）", path.display()),
                        );
                        true
                    }
                    Err(e) => {
                        self.set_status(ctx, format!("导入 {label} 失败：{e}"));
                        false
                    }
                }
            }
            Err(e) => {
                self.set_status(ctx, format!("读取文件失败：{e}"));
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
            ImportKind::Txt => ("TXT 缩进大纲", &["txt"]),
            ImportKind::Html => ("结构化 HTML", &["html", "htm"]),
            _ => return,
        };
        let Some(path) = crate::platform::pick_file(title, exts) else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => self.start_text_import(path, bytes, kind, ctx),
            Err(e) => self.set_status(ctx, format!("读取文件失败：{e}")),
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
                    format!("无法识别文本编码：{reason}（当前导图未改动，请选择取消或强制导入）"),
                );
            }
        }
    }

    /// 解析并应用文本/HTML 导入；成功前不触碰当前导图，成功后替换并记录备份。
    fn finish_text_import(&mut self, path: &Path, text: &str, kind: TextImportKind, ctx: &Context) {
        if !self.ensure_writable(ctx, "导入文本/HTML") {
            return;
        }
        self.set_pending_text_decode(ctx, None);
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("导入的大纲");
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
                let mut msg = format!("已导入 {label}：{}（请另存为 .mm）", path.display());
                if let Some(p) = backup {
                    msg.push_str(&format!("；旧内容备份到 {}", p.display()));
                }
                self.set_status(ctx, msg);
            }
            Err(e) => {
                self.set_status(ctx, format!("导入 {label} 失败：{e}（当前导图未改动）"));
            }
        }
    }

    /// T52：取消编码失败后的待处理导入；当前导图不变。
    pub(crate) fn cancel_pending_text_decode(&mut self, ctx: &Context) {
        if import_ctx_take::<PendingTextDecode>(ctx, TEXT_DECODE_DIALOG_KEY).is_some() {
            self.set_status(ctx, "已取消导入（当前导图未改动）");
        }
    }

    /// T52：用户确认按指定编码有损强制导入。解析失败时仍不改动当前导图。
    pub(crate) fn force_pending_text_decode(
        &mut self,
        encoding: import::TextEncoding,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, "强制导入文本/HTML") {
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
                let msg = format!(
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
            Err(e) => self.set_status(ctx, format!("扫描目录失败：{e}")),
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
                self.set_status(ctx, format!("已刷新目录预览：{count} 个节点"));
            }
            Err(e) => {
                self.set_dir_import_dialog(
                    ctx,
                    Some(DirImportDialog {
                        error: Some(format!("扫描目录失败：{e}")),
                        ..dialog
                    }),
                );
            }
        }
    }

    /// T52：确认目录树预览后导入；替换前备份旧内容，失败时当前导图不变。
    pub(crate) fn confirm_dir_import(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "导入目录树") {
            return;
        }
        let Some(dialog) = import_ctx_take::<DirImportDialog>(ctx, DIR_IMPORT_DIALOG_KEY) else {
            return;
        };
        let fallback = dialog
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("目录树");
        let node_count = dialog.plan.total_nodes();
        match dialog.plan.to_mind_map(fallback) {
            Ok(map) => {
                let backup = self.backup_current(ctx);
                self.apply_imported_map(map);
                let mut msg = format!(
                    "已导入目录树：{}（{} 个节点，请另存为 .mm）",
                    dialog.path.display(),
                    node_count
                );
                if let Some(p) = backup {
                    msg.push_str(&format!("；旧内容备份到 {}", p.display()));
                }
                self.set_status(ctx, msg);
            }
            Err(e) => {
                self.set_status(ctx, format!("导入目录树失败：{e}（当前导图未改动）"));
            }
        }
    }

    /// T52：取消目录树导入；当前导图不变。
    pub(crate) fn cancel_dir_import(&mut self, ctx: &Context) {
        if import_ctx_take::<DirImportDialog>(ctx, DIR_IMPORT_DIALOG_KEY).is_some() {
            self.set_status(ctx, "已取消目录树导入（当前导图未改动）");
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
        let Some(path) = crate::platform::pick_file("XMind 文件", &["xmind"]) else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => self.start_xmind_import(path, bytes, ctx),
            Err(e) => self.set_status(ctx, format!("读取文件失败：{e}")),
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
                    format!(
                        "XMind 画布：{}（共 {count} 个画布；选择并预览，确认前不会修改当前导图）",
                        path.display()
                    ),
                );
            }
            Err(e) => {
                self.set_status(ctx, format!("读取 XMind 失败：{e}（当前导图未改动）"));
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
                dialog.error = Some(format!("导入 XMind 画布失败：{e}"));
            }
        }
        self.set_xmind_dialog(ctx, Some(dialog));
    }

    /// T54：用户确认预览后替换当前导图；替换前备份旧内容，成功后清空对话框。
    pub(crate) fn confirm_xmind_import(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "导入 XMind") {
            return;
        }
        let Some(mut dialog) = import_ctx_take::<XmindDialog>(ctx, XMIND_DIALOG_KEY) else {
            return;
        };
        let Some(preview) = dialog.preview.take() else {
            // 没有预览时不应确认；保持当前导图不变。
            self.set_status(ctx, "XMind 导入尚未生成预览（当前导图未改动）");
            return;
        };
        let backup = self.backup_current(ctx);
        let report = preview.report;
        self.apply_imported_map(preview.map);
        let mut msg = format!(
            "已导入 XMind：{}（{} 个节点，请另存为 .mm）",
            dialog.path.display(),
            report.node_count
        );
        if let Some(p) = backup {
            msg.push_str(&format!("；旧内容备份到 {}", p.display()));
        }
        if !report.unsupported.is_empty() {
            msg.push_str(&format!(
                "；未映射内容 {} 项（详见导入预览报告）",
                report.unsupported.len()
            ));
        }
        self.set_status(ctx, msg);
    }

    /// T54：取消 XMind 导入；当前导图与撤销栈不变。
    pub(crate) fn cancel_xmind_import(&mut self, ctx: &Context) {
        if import_ctx_take::<XmindDialog>(ctx, XMIND_DIALOG_KEY).is_some() {
            self.set_status(ctx, "已取消 XMind 导入（当前导图未改动）");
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
        if !self.ensure_writable(ctx, "保存文档") {
            return false;
        }
        if self.pending_save.is_some() {
            self.set_status(ctx, "请先处理保存风险提示");
            return false;
        }
        if self.pending_conflict.is_some() {
            self.set_status(ctx, "请先处理保存冲突提示");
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
        if !self.ensure_writable(ctx, "另存为") {
            return false;
        }
        if self.pending_save.is_some() {
            self.set_status(ctx, "请先处理保存风险提示");
            return false;
        }
        if self.pending_conflict.is_some() {
            self.set_status(ctx, "请先处理保存冲突提示");
            return false;
        }
        let default_name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "未命名.mm".to_string());
        let Some(path) = crate::platform::save_file(
            "FreeMind 思维导图",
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
        self.set_status(ctx, "检测到可能丢失的内容，请先确认保存方式");
        true
    }

    /// 用户在风险提示中明确选择“仍然保存”：写回目标路径，并清理解析阶段的保留风险。
    pub(crate) fn confirm_pending_save(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, "确认保存") {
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
                format!(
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
            self.set_status(ctx, "请选择与原文件不同的路径，或使用“仍然保存”");
            return false;
        }
        if self.write_file(path, ctx) {
            self.prefs.record_recent(path);
            self.set_status(
                ctx,
                format!("已另存副本 {}；原文件保持不变", path.display()),
            );
            true
        } else {
            false
        }
    }

    /// 取消待确认保存：不写文件，原文件与未保存状态保持不变。
    pub(crate) fn cancel_pending_save(&mut self, ctx: &Context) {
        if self.pending_save.take().is_some() {
            self.set_status(ctx, "已取消保存，原文件未改动");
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
        if let Some((locked_path, _)) = &self.doc_lock {
            if !self.other_instance && paths_same(locked_path, path) {
                return;
            }
        }
        self.doc_lock = None;
        self.other_instance = false;
        let lock_dir = self.backup_dir().join("locks");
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
                self.doc_lock = Some((path.to_path_buf(), file));
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                self.other_instance = true;
            }
            Err(std::fs::TryLockError::Error(_)) => {
                // 系统不支持或权限异常：不把普通保存误判为冲突，内容指纹仍生效
            }
        }
    }

    /// 记录刚打开/保存成功文件的内容指纹，并刷新编辑锁（T12）。
    fn remember_disk_state(&mut self, path: &Path, bytes: &[u8]) {
        self.disk_state = Some(DiskState {
            path: path.to_path_buf(),
            hash: content_hash(bytes),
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
                "检测到文件外部变化或其它实例编辑，保存已暂停；原文件未覆盖",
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
            self.set_status(ctx, "已取消保存，外部文件未被覆盖");
        }
    }

    /// 冲突窗口“重新加载”：先备份当前未保存修改，再从磁盘重载（T12）。
    pub(crate) fn reload_conflicted_file(&mut self, ctx: &Context) -> bool {
        let Some(conflict) = self.pending_conflict.clone() else {
            return false;
        };
        if conflict.deleted {
            self.set_status(ctx, "文件已被外部删除或移走，无法重新加载；请另存为");
            return false;
        }
        let backup = if self.dirty {
            match self.backup_current(ctx) {
                Some(p) => Some(p),
                None => {
                    self.set_status(ctx, "当前未保存修改无法备份，已取消重新加载");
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
        let mut msg = format!("已重新加载外部修改后的 {}", conflict.path.display());
        if let Some(p) = backup {
            msg.push_str(&format!("；重载前的未保存修改已备份到 {}", p.display()));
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
                self.set_status(ctx, format!("准备图片资源失败，未写入：{e}"));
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
                    }
                    // 记录本次写入内容作为后续外部修改检测基线，并刷新跨实例锁（T12）
                    self.remember_disk_state(path, xml.as_bytes());
                    // 保存成功后记录一版历史快照（内容未变时自动跳过；T14）
                    self.capture_history_version();
                    let mut msg = format!("已保存 {}", path.display());
                    if resource_report.copied > 0 || resource_report.reused > 0 {
                        msg.push_str(&format!(
                            "（图片资源：复制/写入 {} 个，复用 {} 个）",
                            resource_report.copied, resource_report.reused
                        ));
                    }
                    if !resource_report.missing.is_empty() {
                        msg.push_str(&format!(
                            "；{} 个图片引用缺失未复制",
                            resource_report.missing.len()
                        ));
                    }
                    if resource_report.icons_copied > 0 || resource_report.icons_reused > 0 {
                        msg.push_str(&format!(
                            "（自定义图标：复制/写入 {} 个，复用 {} 个）",
                            resource_report.icons_copied, resource_report.icons_reused
                        ));
                    }
                    if !resource_report.icons_missing.is_empty() {
                        msg.push_str(&format!(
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
                    self.set_status(ctx, format!("写入失败：{e}（原文件未改动，可重试）"));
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
                self.set_status(ctx, format!("序列化失败：{e}"));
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

    /// 按导出设置执行导出：选择保存路径后写出文件（T55/T56）。
    ///
    /// 只读取当前文档并导出派生副本，不修改地图、撤销栈、选中、脏标记与路径；
    /// SVG/位图按统一选项（范围/折叠/备注）在离屏上下文中测量布局，位图为离屏整图渲染，
    /// 与窗口大小和当前视图无关。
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
            self.set_status(ctx, "请先选择要导出的分支节点");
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
        let content = self.export_dialog_bytes(&state, base_dir.as_deref());
        match content
            .and_then(|bytes| write_file_atomic(&path, &bytes).map_err(|e| anyhow::anyhow!("{e}")))
        {
            Ok(()) => self.set_status(ctx, format!("已导出 {}", path.display())),
            Err(e) => self.set_status(ctx, format!("导出失败：{e}")),
        }
    }

    /// 按导出设置生成文件字节（不选择路径、不修改文档；分支选项按当前主选解析）。
    ///
    /// 供 [`Self::confirm_export_dialog`] 与自动测试复用，覆盖全部导出格式与范围/折叠/备注/位图选项。
    pub(crate) fn export_dialog_bytes(
        &self,
        state: &ExportDialogState,
        base_dir: Option<&Path>,
    ) -> anyhow::Result<Vec<u8>> {
        let scope = if state.branch_only {
            match self.selected.filter(|id| self.map.find(*id).is_some()) {
                Some(id) => ExportScope::Branch(id),
                None => anyhow::bail!("请先选择要导出的分支节点"),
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
                export::export_svg_with_options(&self.map, &self.style, base_dir, &options)
                    .map(String::into_bytes)
            }
            ExportKind::Opml => {
                export::to_opml_with_options(&self.map, &options).map(String::into_bytes)
            }
            ExportKind::Markdown => {
                export::to_markdown_with_options(&self.map, &options).map(String::into_bytes)
            }
            ExportKind::Html => {
                export::to_html_with_options(&self.map, &options).map(String::into_bytes)
            }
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
                export::export_bitmap_bytes(
                    &self.map,
                    &self.style,
                    base_dir,
                    &options,
                    &bitmap,
                    format,
                )
            }
        }
    }

    /// T55：把当前主选分支另存为独立 `.mm` 文件。
    ///
    /// 不修改当前文档（地图、路径、脏标记、撤销栈、选中均保持不变），只读取并克隆分支；
    /// 分支保留全部后代（含折叠隐藏的节点）、备注与分支内部箭头链接，指向分支外的箭头链接会被清理。
    pub(crate) fn export_selected_branch_mm(&mut self, ctx: &Context) {
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择要另存的分支节点");
            return;
        };
        let title = self
            .map
            .find(id)
            .map(|n| n.text.clone())
            .unwrap_or_default();
        let default_name = format!("{}.mm", safe_branch_file_stem(&title));
        let Some(path) = crate::platform::save_file("FreeMind 分支", &["mm"], &default_name, None)
        else {
            return;
        };
        let path = if path.extension().is_none() {
            path.with_extension("mm")
        } else {
            path
        };
        let written = self.export_branch_mm_to_path(id, &path);
        match written {
            Ok(()) => self.set_status(
                ctx,
                format!("已另存分支：{}（当前文档未改动）", path.display()),
            ),
            Err(e) => self.set_status(ctx, format!("另存分支失败：{e}")),
        }
    }

    /// T55：把主选分支的 `.mm` 文本写入指定路径（不修改当前文档状态）。供“分支另存”与测试复用。
    pub(crate) fn export_branch_mm_to_path(&self, id: NodeId, path: &Path) -> anyhow::Result<()> {
        let xml = export::branch_to_mm(&self.map, id)?;
        write_file_atomic(path, xml.as_bytes()).map_err(|e| anyhow::anyhow!("{e}"))
    }

    /// T55：把另一个 `.mm` 文件作为子树插入当前导图（仅修改当前目标图，可一步撤销）。
    pub(crate) fn insert_map_dialog(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "插入导图") {
            return;
        }
        let Some(path) = crate::platform::pick_file("插入导图（.mm）", &["mm"]) else {
            return;
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.set_status(ctx, format!("读取 {} 失败：{e}", path.display()));
                return;
            }
        };
        let external = match mm::parse(&bytes) {
            Ok(m) => m,
            Err(e) => {
                self.set_status(ctx, format!("插入导图失败：不是有效的 .mm 文件：{e}"));
                return;
            }
        };
        let count = external.total_nodes();
        if self.insert_external_map(external).is_some() {
            self.set_status(
                ctx,
                format!(
                    "已插入导图：{}（{count} 个节点，可一步撤销）",
                    path.display()
                ),
            );
        } else {
            self.set_status(ctx, "插入导图失败，未修改文档");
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
        ctx.memory_mut(|m| {
            m.surrender_focus(egui::Id::new(("inline_node_editor", ed.id)));
        });
        if self.prefs.read_only {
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
            self.set_status(ctx, "已修改节点文字");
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
        ctx.memory_mut(|m| {
            m.surrender_focus(egui::Id::new(("inline_node_editor", ed.id)));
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
        if !self.ensure_writable(ctx, "拆分节点") {
            return false;
        }
        let Some(ed) = self.editing.as_ref() else {
            self.set_status(ctx, "请先进入节点编辑再按光标拆分");
            return false;
        };
        let id = ed.id;
        let buf = ed.buf.clone();
        let Some(parent) = self.map.parent_of(id) else {
            self.set_status(ctx, "根节点不支持拆分");
            return false;
        };
        if self
            .map
            .find(id)
            .map(|n| n.rich_html.is_some())
            .unwrap_or(false)
        {
            self.set_status(ctx, "富文本节点不支持按光标拆分");
            return false;
        }
        let Some(boundary) = grapheme_safe_split_index(&buf, char_index) else {
            self.set_status(ctx, "请把光标放在文字中间再拆分");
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
                self.set_status(ctx, "节点已不存在");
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
            self.set_status(ctx, "无法插入拆分后的兄弟节点");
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
        self.set_status(ctx, "已按光标拆分节点");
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
        if !self.ensure_writable(ctx, "直接键入编辑") {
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
            self.set_status(ctx, "富文本节点请用 F2 或双击进行富文本编辑");
            return false;
        }
        let buf = format!("{current}{typed}");
        let prev_dirty = self.dirty;
        self.start_edit(id, false, prev_dirty);
        if let Some(ed) = self.editing.as_mut() {
            ed.buf = buf;
        }
        self.set_status(ctx, "直接键入编辑：Enter 确认，Esc 取消");
        true
    }

    pub(crate) fn add_child_node(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "添加子节点") {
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
                "输入子节点文字，Enter 确认，Shift+Enter 换行，Esc 取消",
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
        if !self.ensure_writable(ctx, "添加兄弟节点") {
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
                    "输入兄弟节点文字，Enter 确认，Shift+Enter 换行，Esc 取消"
                } else {
                    "输入上方兄弟节点文字，Enter 确认，Shift+Enter 换行，Esc 取消"
                },
            );
        }
    }

    /// 在当前编辑缓冲区或主选节点文字末尾追加当前 UTC 时间（T16）。
    ///
    /// 时间格式为 `YYYY-MM-DD HH:MM:SS UTC`；编辑中只改缓冲区，Esc 可丢弃；
    /// 非编辑状态记一次撤销。界面菜单明确标注 UTC，避免误认为本地时间。
    pub(crate) fn insert_current_time(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "插入时间") {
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
            self.set_status(ctx, "已插入当前时间（UTC）");
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点");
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
        self.set_status(ctx, "已插入当前时间（UTC）");
    }

    /// 解析当前选择应合并的节点：按文档顺序返回，第一个节点为保留节点（T17）。
    ///
    /// 单选时与下一个相邻同级合并；多选时要求全部为同一父节点下的连续同级节点。
    fn resolve_merge_run(&self) -> Result<Vec<NodeId>, String> {
        let selected = self.selected_ids();
        if selected.is_empty() {
            return Err("请先选择要合并的节点".into());
        }
        if selected.len() == 1 {
            let first = selected[0];
            let Some(parent) = self.map.parent_of(first) else {
                return Err("根节点不能合并".into());
            };
            let Some(children) = self.map.find(parent).map(|p| &p.children) else {
                return Err("父节点已不存在".into());
            };
            let Some(pos) = children.iter().position(|n| n.id == first) else {
                return Err("节点已不存在".into());
            };
            let Some(next) = children.get(pos + 1).map(|n| n.id) else {
                return Err("没有下一个相邻同级节点可合并".into());
            };
            return Ok(vec![first, next]);
        }
        if selected.iter().any(|id| self.map.parent_of(*id).is_none()) {
            return Err("根节点不能合并".into());
        }
        let Some(parent) = self.map.parent_of(selected[0]) else {
            return Err("根节点不能合并".into());
        };
        if selected
            .iter()
            .any(|id| self.map.parent_of(*id) != Some(parent))
        {
            return Err("只能合并同一父节点下的相邻同级节点".into());
        }
        let Some(children) = self.map.find(parent).map(|p| &p.children) else {
            return Err("父节点已不存在".into());
        };
        let mut pairs: Vec<(usize, NodeId)> = Vec::with_capacity(selected.len());
        for id in selected {
            let Some(pos) = children.iter().position(|n| n.id == id) else {
                return Err("节点已不存在".into());
            };
            pairs.push((pos, id));
        }
        pairs.sort_by_key(|(pos, _)| *pos);
        if pairs.windows(2).any(|w| w[1].0 != w[0].0 + 1) {
            return Err("只能合并同一父节点下相邻的同级节点".into());
        }
        Ok(pairs.into_iter().map(|(_, id)| id).collect())
    }

    /// 生成合并后的文本、备注、子节点计数等，并校验可无损保留的元数据（T17）。
    fn plan_merge(&self, run: &[NodeId]) -> Result<MergePlan, String> {
        if run.len() < 2 {
            return Err("至少需要两个相邻同级节点才能合并".into());
        }
        let survivor = run[0];
        let Some(parent) = self.map.parent_of(survivor) else {
            return Err("根节点不能合并".into());
        };
        let Some(children) = self.map.find(parent).map(|p| &p.children) else {
            return Err("父节点已不存在".into());
        };
        let mut last: Option<usize> = None;
        for id in run {
            let Some(pos) = children.iter().position(|n| n.id == *id) else {
                return Err("合并节点已变化，请重新选择".into());
            };
            if let Some(prev) = last {
                if pos != prev + 1 {
                    return Err("只能合并同一父节点下相邻的同级节点".into());
                }
            }
            last = Some(pos);
        }
        let mut nodes: Vec<&Node> = Vec::with_capacity(run.len());
        for id in run {
            let Some(node) = self.map.find(*id) else {
                return Err("合并节点已不存在".into());
            };
            nodes.push(node);
        }
        if nodes.iter().any(|n| n.rich_html.is_some()) {
            return Err("合并包含富文本节点，暂不支持；请先转为纯文本".into());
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
            return Err(format!(
                "合并节点包含多个不同链接（{} 个），无法无损保留",
                links.len()
            ));
        }
        if nodes.iter().any(|n| !n.extra_links.is_empty()) {
            return Err("合并节点包含额外链接（多链接扩展），无法无损保留".into());
        }
        // 扩展属性同名不同值无法同时写回；同名同值可去重。
        let mut extra_attrs: Vec<(String, String)> = Vec::new();
        for node in &nodes {
            for (key, value) in &node.extra_attrs {
                if let Some((_, prev)) = extra_attrs.iter().find(|(k, _)| k == key) {
                    if prev != value {
                        return Err(format!("合并节点包含冲突的扩展属性：{key}"));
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
        if !self.ensure_writable(ctx, "合并节点") {
            return;
        }
        if self
            .focus_root
            .map(|id| self.selected_ids().contains(&id))
            .unwrap_or(false)
        {
            self.set_status(ctx, "专注临时根节点不能合并");
            return;
        }
        if self.editing.is_some() {
            self.set_status(ctx, "请先结束当前编辑再合并节点");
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
            self.set_status(ctx, "多个节点带备注：请检查合并预览后确认");
            return;
        }
        self.apply_merge_plan(&plan, ctx);
    }

    /// 确认备注冲突的合并预览（T17）。
    pub(crate) fn confirm_merge(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "确认合并") {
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
            self.set_status(ctx, "已取消合并");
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
            self.set_status(ctx, "根节点不能合并");
            return;
        };
        let Some(run_ok) = self.plan_merge(&run).ok() else {
            self.set_status(ctx, "合并节点已变化，请重新选择");
            return;
        };
        if run_ok.survivor != survivor {
            self.set_status(ctx, "合并节点已变化，请重新选择");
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
        self.set_status(ctx, format!("已合并 {} 个同级节点", run.len()));
    }

    /// 在选中节点与父节点之间插入新父节点，并进入命名编辑。
    pub(crate) fn insert_parent_node(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "插入父节点") {
            return;
        }
        let targets = self.batch_top_level_selected();
        if targets.is_empty() {
            self.set_status(ctx, "根节点不能插入父节点");
            return;
        }
        if targets.len() == 1 {
            let id = targets[0];
            if !self.map.can_insert_parent(id) {
                self.set_status(ctx, "根节点不能插入父节点");
                return;
            }
            let prev_dirty = self.dirty;
            self.push_undo();
            if let Some(new_id) = self.map.insert_parent(id, "") {
                self.touch();
                self.start_edit(new_id, true, prev_dirty);
                self.set_status(
                    ctx,
                    "输入新父节点文字，Enter 确认，Shift+Enter 换行，Esc 取消",
                );
            } else {
                self.undo.pop();
                self.set_status(ctx, "无法插入父节点");
            }
            return;
        }

        // 多选：在第一个目标的原位置插入一个新父节点，再把所有顶层目标按文档顺序
        // 移入其下；节点 ID、子树、备注与引用保持不变（T21）。
        let first = targets[0];
        let Some(first_parent) = self.map.parent_of(first) else {
            self.set_status(ctx, "无法插入共同父节点：节点已不存在");
            return;
        };
        let Some(first_index) = self.map.index_of(first_parent, first) else {
            self.set_status(ctx, "无法插入共同父节点：找不到节点位置");
            return;
        };
        if targets
            .iter()
            .any(|id| self.map.find(*id).is_none() || self.map.parent_of(*id).is_none())
        {
            self.set_status(ctx, "无法插入共同父节点：节点已不存在");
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
            self.set_status(ctx, "无法插入共同父节点");
            return;
        };
        let insert_at = first_index.saturating_sub(removed_before);
        let Some(new_id) = self.map.add_child(first_parent, "", Some(insert_at)) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
            self.set_status(ctx, "无法插入共同父节点");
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
            self.set_status(ctx, "无法插入共同父节点");
            return;
        }
        let moved = targets.len();
        self.touch();
        self.start_edit(new_id, true, prev_dirty);
        self.set_status(
            ctx,
            format!(
                "已插入共同父节点（{moved} 个节点）；输入文字，Enter 确认，Shift+Enter 换行，Esc 取消"
            ),
        );
    }

    /// 将选中节点升一级（保留子树、ID、顺序与引用）。
    pub(crate) fn promote_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "升级节点") {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, "专注临时根节点不能升一级");
            return;
        }
        if !self.map.can_promote(id) {
            self.set_status(ctx, "根节点或根的直接子节点不能升一级");
            return;
        }
        self.push_undo();
        if self.map.promote_node(id) {
            self.touch();
            self.set_primary_selection(id);
            self.ensure_visible_pending = Some(id);
            self.set_status(ctx, "已升一级");
        } else {
            self.undo.pop();
            self.set_status(ctx, "无法升一级");
        }
    }

    /// 将选中节点降一级，挂到前一个同级节点下。
    pub(crate) fn demote_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "降级节点") {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, "专注临时根节点不能降一级");
            return;
        }
        if !self.map.can_demote(id) {
            self.set_status(ctx, "根节点或第一个同级节点不能降一级");
            return;
        }
        self.push_undo();
        if self.map.demote_node(id) {
            self.touch();
            self.set_primary_selection(id);
            self.ensure_visible_pending = Some(id);
            self.set_status(ctx, "已降一级");
        } else {
            self.undo.pop();
            self.set_status(ctx, "无法降一级");
        }
    }

    /// 删除当前选区（T09：多选时只删除最上层节点；根节点不可删除；一次撤销）。
    ///
    /// 选区同时包含根节点时根节点被忽略，其余可删除节点照常处理。
    pub(crate) fn delete_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "删除节点") {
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
            self.set_status(ctx, "根节点不能删除");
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
            self.set_status(ctx, "未删除任何节点");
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
            self.set_status(ctx, "已删除节点");
        } else {
            self.set_status(ctx, format!("已删除 {removed} 个节点"));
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
        if !self.ensure_writable(ctx, "删除节点并保留孩子") {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, "专注临时根节点不能删除");
            return;
        }
        let Some(text) = self.map.find(id).map(|n| n.text.clone()) else {
            return;
        };
        if self.map.is_root(id) {
            self.set_status(ctx, "根节点不能删除");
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
        if !self.ensure_writable(ctx, "确认删除") {
            return;
        }
        let Some(pending) = self.pending_keep_delete.take() else {
            return;
        };
        if self.map.find(pending.id).is_none() {
            self.set_status(ctx, "节点已不存在，已取消删除");
            return;
        }
        if self.map.is_root(pending.id) {
            self.set_status(ctx, "根节点不能删除");
            return;
        }
        self.perform_keep_delete(pending.id, &pending.text, ctx);
    }

    /// 取消“删除但保留孩子”的引用确认（T18）。
    pub(crate) fn cancel_keep_delete(&mut self, ctx: &Context) {
        if self.pending_keep_delete.take().is_some() {
            self.set_status(ctx, "已取消删除，节点与引用保持不变");
        }
    }

    /// 真正执行“删除但保留孩子”：一次撤销、选中首个被提升的孩子或父节点（T18）。
    fn perform_keep_delete(&mut self, id: NodeId, text: &str, ctx: &Context) {
        if self.map.is_root(id) {
            self.set_status(ctx, "根节点不能删除");
            return;
        }
        let parent = self.map.parent_of(id);
        self.push_undo();
        let Some(promoted) = self.map.remove_node_keep_children(id) else {
            self.undo.pop();
            self.set_status(ctx, "无法删除节点");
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
            self.set_status(ctx, format!("已删除节点“{text}”"));
        } else {
            self.set_status(
                ctx,
                format!("已删除节点“{text}”并保留 {} 个孩子", promoted.len()),
            );
        }
    }

    /// 排序当前主选节点的同级节点（父节点下的直接孩子；T19）。
    pub(crate) fn sort_siblings(&mut self, mode: ChildSort, ctx: &Context) {
        if !self.ensure_writable(ctx, "排序同级节点") {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        let Some(parent) = self.map.parent_of(id) else {
            self.set_status(ctx, "根节点没有同级节点；请使用“排序子节点”");
            return;
        };
        self.sort_children_of(parent, mode, ctx);
    }

    /// 排序当前主选节点的直接孩子（T19）；根节点也可作为父节点。
    pub(crate) fn sort_selected_children(&mut self, mode: ChildSort, ctx: &Context) {
        if !self.ensure_writable(ctx, "排序子节点") {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, "请先选择一个节点");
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
            self.set_status(ctx, "子节点不足两个，无需排序");
            return;
        }
        self.push_undo();
        if !self.map.sort_children(parent, mode) {
            self.undo.pop();
            self.set_status(ctx, "同级顺序未变化");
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
        self.set_status(ctx, format!("已按{}排序同级节点", mode.label()));
    }

    /// 上移或下移同级兄弟顺序（`delta < 0` 上移，`delta > 0` 下移）。
    pub(crate) fn move_selected_sibling(&mut self, ctx: &Context, delta: isize) {
        if !self.ensure_writable(ctx, "移动节点顺序") {
            return;
        }
        let Some(id) = self.selected else {
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, "专注临时根节点不能调整同级顺序");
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
                    "已上移节点"
                } else {
                    "已下移节点"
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
            self.set_status(ctx, "请先选择要复制的节点");
            return;
        }
        let nodes: Vec<Node> = ids
            .iter()
            .filter_map(|id| self.map.find(*id).cloned())
            .collect();
        if nodes.len() != ids.len() {
            self.set_status(ctx, "复制失败：节点已不存在");
            return;
        }
        let text = self.forest_to_text(&ids);
        self.clipboard = nodes;
        self.clipboard_text = Some(text.clone());
        ctx.copy_text(text);
        let status = if ids.len() == 1 {
            "已复制节点（含子树）".to_string()
        } else {
            format!("已复制 {} 个顶层节点（含子树）", ids.len())
        };
        self.set_status(ctx, status);
    }

    /// 剪切选中节点及其子树；多选时按顶层目标批量剪切，一次撤销（T21）。
    pub(crate) fn cut_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "剪切节点") {
            return;
        }
        let ids = self.batch_top_level_selected();
        if ids.is_empty() {
            let selected = self.selected_ids();
            let root_only = !selected.is_empty() && selected.iter().all(|id| self.map.is_root(*id));
            self.set_status(
                ctx,
                if root_only {
                    "根节点不能剪切"
                } else {
                    "请先选择非根节点"
                },
            );
            return;
        }
        let nodes: Vec<Node> = ids
            .iter()
            .filter_map(|id| self.map.find(*id).cloned())
            .collect();
        if nodes.len() != ids.len() {
            self.set_status(ctx, "剪切失败：节点已不存在；未修改文档");
            return;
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
                self.set_status(ctx, "剪切失败；未修改文档");
                return;
            }
        }
        self.clipboard = nodes;
        self.clipboard_text = Some(text.clone());
        ctx.copy_text(text);
        self.touch();
        self.select_only(follow);
        let status = if ids.len() == 1 {
            "已剪切节点（含子树）".to_string()
        } else {
            format!("已剪切 {} 个顶层节点（含子树）", ids.len())
        };
        self.set_status(ctx, status);
    }

    /// 复制当前主选节点的纯文字到系统剪贴板；不改写内部子树剪贴板（T19）。
    pub(crate) fn copy_selected_text(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, "请先选择一个节点");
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
        self.set_status(ctx, "已复制节点纯文字");
    }

    /// 快速复制当前主选分支为同级兄弟（T19，Ctrl+D）。
    ///
    /// 副本经 `insert_subtree` 重新分配运行期 ID 并清除文件内 ID/箭头链接，
    /// 不会产生重复 ID；一次撤销。
    pub(crate) fn duplicate_selected_branch(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "复制分支") {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, "专注临时根节点不能复制为同级分支");
            return;
        }
        if self.map.is_root(id) {
            self.set_status(ctx, "根节点不能复制为同级分支");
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
            self.set_status(ctx, "已快速复制分支");
        } else {
            self.undo.pop();
            self.set_status(ctx, "复制分支失败");
        }
    }

    /// 粘贴到当前选中节点下：优先检测外部剪贴板文本，若与上次内部复制一致则无损粘贴完整子树。
    pub(crate) fn paste_into_selected(&mut self, ctx: &Context, external_text: Option<&str>) {
        if !self.ensure_writable(ctx, "粘贴节点") {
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
                    self.set_status(ctx, "粘贴失败；未修改文档");
                    return;
                }
            }
            if let Some(&first) = new_ids.first() {
                self.touch();
                self.select_group(&new_ids, first);
                self.ensure_visible_pending = Some(first);
                let status = if count == 1 {
                    "已粘贴子树".to_string()
                } else {
                    format!("已粘贴 {count} 个顶层子树")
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
                    self.set_status(ctx, "已从剪贴板粘贴为子节点");
                    return;
                } else {
                    self.undo.pop();
                }
            }
        }

        self.set_status(ctx, "剪贴板为空（提示：可使用 Ctrl+V 粘贴外部多行文本）");
    }

    pub(crate) fn toggle_fold(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "折叠/展开节点") {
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
            self.set_status(ctx, "该节点没有子节点");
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
        if !self.ensure_writable(ctx, "折叠/展开全部") {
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
                "已折叠全部"
            } else {
                "已展开全部"
            },
        );
    }

    pub(crate) fn balance_sides(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "均衡分配分支") {
            return;
        }
        self.push_undo();
        for (i, c) in self.map.root.children.iter_mut().enumerate() {
            c.position = Some(if i % 2 == 0 { "right" } else { "left" }.to_string());
        }
        self.touch();
        self.set_status(ctx, "已按左右均衡分配主分支");
    }

    /// 设置根节点一级子节点的方向（`left` / `right`）。
    pub(crate) fn set_branch_side(&mut self, id: NodeId, side: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, "调整分支方向") {
            return;
        }
        if self.map.parent_of(id) != Some(self.map.root.id) {
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.position = Some(side.to_string());
        }
        self.touch();
        self.ensure_visible_pending = Some(id);
        self.set_status(
            ctx,
            if side == "left" {
                "已移到左侧分支"
            } else {
                "已移到右侧分支"
            },
        );
    }

    /// 切换节点的内置图标（T36：按规范标识/别名判断是否已选；未知图标只按原名匹配）。
    pub(crate) fn toggle_node_icon(&mut self, id: NodeId, icon: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, "修改节点图标") {
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            if let Some(pos) = n
                .icons
                .iter()
                .position(|x| crate::icons::same_icon(x, icon))
            {
                n.icons.remove(pos);
            } else {
                n.icons.push(icon.to_string());
            }
        }
        self.touch();
        self.set_status(ctx, "已更新节点图标");
    }

    /// 移除节点上指定下标的图标；其余图标（含未知图标）的名称与相对顺序不变。
    /// T36/T47：只读模式拒绝写入；下标越界不产生撤销或时间更新。
    pub(crate) fn remove_node_icon_at(&mut self, id: NodeId, index: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, "移除节点图标") {
            return;
        }
        let valid = self
            .map
            .find(id)
            .map(|n| index < n.icons.len())
            .unwrap_or(false);
        if !valid {
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.icons.remove(index);
        }
        self.touch();
        self.set_status(ctx, "已移除节点图标");
    }

    /// 调整节点上图标顺序：`delta` 为 -1 左移、1 右移；未知图标同样参与排序并按原样保留。
    /// T36/T47：只读模式拒绝写入；越界移动不产生撤销或时间更新。
    pub(crate) fn move_node_icon(&mut self, id: NodeId, index: usize, delta: isize, ctx: &Context) {
        if !self.ensure_writable(ctx, "调整图标顺序") {
            return;
        }
        let valid = self.map.find(id).and_then(|n| {
            let target = index.checked_add_signed(delta)?;
            (index < n.icons.len() && target < n.icons.len() && target != index)
                .then_some((index, target))
        });
        let Some((from, to)) = valid else {
            return;
        };
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.icons.swap(from, to);
        }
        self.touch();
        self.set_status(ctx, "已调整图标顺序");
    }

    /// 清除节点上的全部图标（T36/T47：只读拒绝；无图标时不产生撤销/时间更新）。
    pub(crate) fn clear_node_icons(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, "清除节点图标") {
            return;
        }
        let has_icons = self
            .map
            .find(id)
            .map(|n| !n.icons.is_empty())
            .unwrap_or(false);
        if !has_icons {
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.icons.clear();
        }
        self.touch();
        self.set_status(ctx, "已清除节点图标");
    }

    /// 选择并导入一个用户自定义图标（T37）；通过文件对话框选择位图文件。
    ///
    /// 只读模式拒绝；取消选择无副作用。
    pub(crate) fn import_custom_icon_dialog(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "导入自定义图标") {
            return;
        }
        let Some(path) =
            crate::platform::pick_file("导入自定义图标", crate::icons::CUSTOM_ICON_EXTS)
        else {
            return;
        };
        self.import_custom_icon_file(&path, ctx);
    }

    /// 导入自定义图标并添加到当前选中节点（T37）。
    ///
    /// - 已保存文档：校验后复制到 `<地图目录>/icons/`，不改用户原件；
    /// - 未保存文档：暂存内存，保存时写入 `icons/` 并把引用改写为 `user:<文件名>`；
    /// - 同名不同内容自动改名、不覆盖；只接受位图，拒绝 SVG/脚本/超大文件；
    /// - 只在导入成功且节点尚未有该图标时产生一次撤销并更新 MODIFIED；只读模式拒绝。
    pub(crate) fn import_custom_icon_file(&mut self, path: &Path, ctx: &Context) -> Option<String> {
        if !self.ensure_writable(ctx, "导入自定义图标") {
            return None;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择要添加自定义图标的节点");
            return None;
        };
        let base = self.map_base_dir();
        match crate::icons::import_custom_icon(base.as_deref(), path) {
            Ok(imported) => {
                let code = imported.code.clone();
                let already = self
                    .map
                    .find(id)
                    .map(|n| n.icons.contains(&code))
                    .unwrap_or(false);
                if already {
                    self.set_status(
                        ctx,
                        format!(
                            "已导入自定义图标：{}（{}；当前节点已有此图标）",
                            imported.name,
                            imported.state.label()
                        ),
                    );
                    return Some(code);
                }
                self.push_undo();
                if let Some(n) = self.map.find_mut(id) {
                    n.icons.push(code.clone());
                }
                self.touch();
                self.set_status(
                    ctx,
                    format!(
                        "已导入自定义图标：{}（{}）并添加到当前节点（可撤销）",
                        imported.name,
                        imported.state.label()
                    ),
                );
                Some(code)
            }
            Err(e) => {
                self.set_status(ctx, format!("导入自定义图标失败：{e}"));
                None
            }
        }
    }

    /// 设置节点背景色（`None` 恢复主题默认）。T47 只读拒绝；颜色未变化不写撤销/时间。
    pub(crate) fn set_node_background(&mut self, id: NodeId, hex: Option<&str>, ctx: &Context) {
        if !self.ensure_writable(ctx, "修改节点背景") {
            return;
        }
        let next = hex.map(str::to_string);
        let same = self
            .map
            .find(id)
            .map(|n| n.background == next)
            .unwrap_or(true);
        if same {
            self.set_status(ctx, "节点背景色未变化");
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.background = next;
        }
        self.touch();
        self.set_status(ctx, "已更新节点背景色");
    }

    /// 批量设置当前选区所有节点的背景色（`None` 恢复主题默认）；一次撤销记录（T09）。
    /// T47：只读模式拒绝；只有至少一个节点真实变化时才写入撤销与时间戳（T41）。
    pub(crate) fn set_selected_background(&mut self, hex: Option<&str>, ctx: &Context) {
        if !self.ensure_writable(ctx, "批量修改节点背景") {
            return;
        }
        let ids = self.selected_ids();
        if ids.is_empty() {
            self.set_status(ctx, "请先选择节点");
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
            self.set_status(ctx, "所选节点背景色未变化");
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
            self.set_status(ctx, "已更新节点背景色");
        } else {
            self.set_status(ctx, format!("已更新 {} 个节点背景色", ids.len()));
        }
    }

    /// 设置节点文字色（`None` 自动反色）。T47 只读拒绝；颜色未变化不写撤销/时间。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口（实际面板走 update_node_look）
    pub(crate) fn set_node_color(&mut self, id: NodeId, hex: Option<&str>, ctx: &Context) {
        if !self.ensure_writable(ctx, "修改节点文字颜色") {
            return;
        }
        let next = hex.map(str::to_string);
        let same = self.map.find(id).map(|n| n.color == next).unwrap_or(true);
        if same {
            self.set_status(ctx, "节点文字色未变化");
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.color = next;
        }
        self.touch();
        self.set_status(ctx, "已更新节点文字色");
    }

    /// 开关或修改节点云框。T47 只读拒绝；无变化不写撤销/时间。
    pub(crate) fn set_node_cloud(&mut self, id: NodeId, cloud: Option<String>, ctx: &Context) {
        if !self.ensure_writable(ctx, "修改节点云框") {
            return;
        }
        let same = self
            .map
            .find(id)
            .map(|n| n.cloud == cloud && (cloud.is_some() || n.cloud_shape.is_none()))
            .unwrap_or(true);
        if same {
            self.set_status(ctx, "节点云框未变化");
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            if cloud.is_none() {
                // 关闭云框时同步清掉形状，避免残留形状在重新开启时意外生效
                n.cloud_shape = None;
            }
            n.cloud = cloud;
        }
        self.touch();
        self.set_status(ctx, "已更新节点云框");
    }

    /// 更新节点字体样式（T47 只读拒绝；样式实际未变化时不写撤销/时间）。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn update_node_font(
        &mut self,
        id: NodeId,
        f: impl FnOnce(&mut NodeFont),
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, "修改节点字体") {
            return;
        }
        let Some(current) = self.map.find(id).cloned() else {
            return;
        };
        let before = current.font.clone().unwrap_or_default();
        let mut next = before.clone();
        f(&mut next);
        if next == before {
            // 字体原本为空且闭包未写入（或写回相同值）：不创建空 <font/>、不写撤销
            self.set_status(ctx, "节点字体未变化");
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            if next.name.is_none() && next.size.is_none() && !next.bold && !next.italic {
                n.font = None;
            } else {
                n.font = Some(next);
            }
        }
        self.touch();
        self.set_status(ctx, "已更新节点字体");
    }

    /// 重置节点字体样式为默认（T47 只读拒绝；已无字体时不写撤销/时间）。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn clear_node_font(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, "清除节点字体") {
            return;
        }
        if !self.map.find(id).map(|n| n.font.is_some()).unwrap_or(false) {
            self.set_status(ctx, "节点字体已是默认");
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.font = None;
        }
        self.touch();
        self.set_status(ctx, "已恢复默认字体");
    }

    /// 更新节点连线样式（T47 只读拒绝；样式实际未变化时不写撤销/时间）。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn update_node_edge(
        &mut self,
        id: NodeId,
        f: impl FnOnce(&mut EdgeStyle),
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, "修改分支连线样式") {
            return;
        }
        let Some(current) = self.map.find(id).cloned() else {
            return;
        };
        let before = current.edge.clone().unwrap_or_default();
        let mut next = before.clone();
        f(&mut next);
        if next == before {
            self.set_status(ctx, "节点连线样式未变化");
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            if next.color.is_none()
                && next.style.is_none()
                && next.width.is_none()
                && next.dash.is_none()
            {
                n.edge = None;
            } else {
                n.edge = Some(next);
            }
        }
        self.touch();
        self.set_status(ctx, "已更新连线样式");
    }

    /// 清除节点连线样式（T47 只读拒绝；已无连线样式时不写撤销/时间）。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn clear_node_edge(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, "清除分支连线样式") {
            return;
        }
        if !self.map.find(id).map(|n| n.edge.is_some()).unwrap_or(false) {
            self.set_status(ctx, "节点连线样式已是默认");
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.edge = None;
        }
        self.touch();
        self.set_status(ctx, "已恢复默认连线样式");
    }

    /// 通用节点外观修改（T32/T35/T47）：合并为一条撤销记录。
    ///
    /// 只读模式先由 `ensure_writable` 拦截；随后在副本上应用修改并比较外观签名：
    /// 无真实变化时不写入撤销、不清空重做、不更新 T41 时间戳，也不触发 T23 过滤刷新。
    pub(crate) fn update_node_look(
        &mut self,
        id: NodeId,
        msg: &str,
        ctx: &Context,
        f: impl FnOnce(&mut Node),
    ) {
        if !self.ensure_writable(ctx, "修改节点外观") {
            return;
        }
        let Some(current) = self.map.find(id).cloned() else {
            return;
        };
        let before = node_look_signature(&current);
        let mut preview = current;
        f(&mut preview);
        if node_look_signature(&preview) == before {
            self.set_status(ctx, "节点外观未变化");
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            *n = preview;
        }
        self.touch();
        self.set_status(ctx, msg);
    }

    /// 一键重置节点外观（T32/T47）：清空颜色、背景、形状、字体、云框、连线、
    /// 最大宽度/折行、内边距与边框；保留文字、链接、备注、属性、图标与箭头。
    /// 只读模式拒绝；已是默认外观时不写撤销/时间。
    pub(crate) fn reset_node_appearance(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, "重置节点外观") {
            return;
        }
        let Some(node) = self.map.find(id) else {
            return;
        };
        if !node_has_custom_appearance(node) {
            self.set_status(ctx, "节点外观已是默认，无需重置");
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            theme::clear_node_appearance(n);
        }
        self.touch();
        self.set_status(ctx, "已重置节点外观");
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
            self.set_status(ctx, "节点已不存在，未复制样式");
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
            "（空节点）".to_string()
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
            format!("已复制样式：{source_label}（选择目标节点后套用；不影响文字/链接/备注）"),
        );
        true
    }

    /// 清除已复制的格式刷（T33）；不影响文档。
    pub(crate) fn clear_style_brush(&mut self, ctx: &Context) {
        if self.style_brush.take().is_some() {
            self.set_status(ctx, "已取消格式刷");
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
            "按层级套用格式刷"
        } else {
            "套用格式刷"
        };
        if !self.ensure_writable(ctx, what) {
            return 0;
        }
        let Some(brush) = self.style_brush.clone() else {
            self.set_status(ctx, "尚未复制样式：请先在样式面板点击“复制样式”");
            return 0;
        };
        let targets = self.style_brush_targets(level_only);
        if targets.is_empty() {
            self.set_status(
                ctx,
                if level_only {
                    format!(
                        "当前选区中没有与来源同层级（第 {} 层）的节点，未修改",
                        brush.source_depth + 1
                    )
                } else {
                    "请先明确选中要套用样式的节点".to_string()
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
            self.set_status(ctx, "样式未变化：目标节点与格式刷样式一致");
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
            format!(
                "已将样式套用到 {n} 个节点{}（可撤销）",
                if level_only { "（按层级）" } else { "" }
            ),
        );
        n
    }

    /// 批量清除当前明确选区中所有节点的自定义外观（T33）。
    ///
    /// 只作用于当前选中的节点，不扩展到兄弟/后代或过滤隐藏节点；一次撤销；
    /// 保留文字、链接、备注、富文本、属性、图标与箭头；只读模式拒绝；没有变化时不写撤销。
    pub(crate) fn clear_selected_appearance(&mut self, ctx: &Context) -> usize {
        if !self.ensure_writable(ctx, "批量清除节点外观") {
            return 0;
        }
        let targets = self.selected_ids();
        if targets.is_empty() {
            self.set_status(ctx, "请先明确选中要清除外观的节点");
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
            self.set_status(ctx, "选中节点的外观已是默认，无需清除");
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
        self.set_status(ctx, format!("已清除 {n} 个选中节点的自定义外观（可撤销）"));
        n
    }

    /// 添加一条从 `from` 指向 `to` 的跨分支箭头链接。
    pub(crate) fn add_arrowlink(&mut self, from: NodeId, to: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, "创建箭头链接") {
            return;
        }
        if from == to {
            self.set_status(ctx, "不能将节点链接到自身");
            return;
        }
        let exists = self
            .map
            .find(from)
            .map(|n| n.arrowlinks.iter().any(|a| a.target == Some(to)))
            .unwrap_or(false);
        if exists {
            self.set_status(ctx, "这两个节点之间已有箭头链接");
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
        self.set_status(ctx, "已添加跨分支箭头链接");
    }

    pub(crate) fn remove_arrowlink(&mut self, from: NodeId, index: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, "删除箭头链接") {
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(from) {
            if index < n.arrowlinks.len() {
                n.arrowlinks.remove(index);
            }
        }
        self.touch();
        self.set_status(ctx, "已删除箭头链接");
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
        if !self.ensure_writable(ctx, "修改节点属性") {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, "属性名不能为空，未修改");
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, "节点已不存在，未修改属性");
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_set(&mut preview, key, value, policy) {
            self.set_status(ctx, "属性未变化，未修改");
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.touch();
        self.set_status(ctx, format!("已设置属性「{key}」"));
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
        if !self.ensure_writable(ctx, "编辑节点属性") {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, "属性名不能为空，未修改");
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, "节点已不存在，未修改属性");
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_update_at(&mut preview, index, key, value) {
            self.set_status(ctx, "属性未变化或行已不存在，未修改");
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.attr_editor.edit_index = None;
        self.touch();
        self.set_status(ctx, format!("已更新属性「{key}」"));
    }

    /// 调整节点属性行的顺序（`delta < 0` 上移，`delta > 0` 下移；T40）。
    pub(crate) fn move_node_attribute(
        &mut self,
        id: NodeId,
        index: usize,
        delta: isize,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, "调整属性顺序") {
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, "节点已不存在，未修改属性");
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_move(&mut preview, index, delta) {
            self.set_status(ctx, "无法移动该属性行");
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.touch();
        self.set_status(ctx, "已调整属性顺序");
    }

    /// 删除节点的一行属性（T40；“删”按钮与属性行下标对应）。
    pub(crate) fn remove_node_attribute(&mut self, id: NodeId, index: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, "删除节点属性") {
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, "节点已不存在，未修改属性");
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_remove_at(&mut preview, index) {
            self.set_status(ctx, "属性行已不存在，未修改");
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.attr_editor.edit_index = None;
        self.touch();
        self.set_status(ctx, "已删除属性");
    }

    /// 删除节点的某个属性键的全部同名行（T40；返回删除数量，不改动其它键）。
    pub(crate) fn remove_node_attributes_by_key(&mut self, id: NodeId, key: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, "删除同名节点属性") {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, "属性名不能为空，未修改");
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, "节点已不存在，未修改属性");
            return;
        };
        let mut preview = node.attributes.clone();
        if apply_attribute_remove_key(&mut preview, key) == 0 {
            self.set_status(ctx, "没有同名属性可删除，未修改");
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.attr_editor.edit_index = None;
        self.touch();
        self.set_status(ctx, format!("已删除全部同名属性「{key}」"));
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
        if !self.ensure_writable(ctx, "批量赋值属性") {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, "属性名不能为空，未修改");
            return;
        }
        let ids = self.selected_ids();
        if ids.is_empty() {
            self.set_status(ctx, "请先选择要赋值的节点");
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
            self.set_status(ctx, "所选节点的属性均未变化，未修改");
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
            format!("（{unchanged} 个节点未变化）")
        } else {
            String::new()
        };
        self.set_status(
            ctx,
            format!("已为 {changed} 个节点赋值属性「{key}」{extra}"),
        );
    }

    pub(crate) fn do_undo(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "撤销") {
            return;
        }
        if let Some(prev) = self.undo.pop() {
            // T22：当前地图若含搜索临时展开，进入重做栈前先还原为搜索前折叠状态。
            let mut current = std::mem::replace(&mut self.map, prev);
            self.restore_search_folds_in_map(&mut current);
            let _ = current.clear_filter_visibility();
            self.redo.push(current);
            // 搜索仍开启时保持当前搜索命中的临时展开显示。
            self.reapply_search_folds();
            // T41：撤销恢复旧快照时不得改写时间戳，只同步基线。
            self.touch_without_time_sync();
            self.editing = None;
            self.fix_selection();
            self.set_status(ctx, "已撤销");
        }
    }

    pub(crate) fn do_redo(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "重做") {
            return;
        }
        if let Some(next) = self.redo.pop() {
            let mut current = std::mem::replace(&mut self.map, next);
            self.restore_search_folds_in_map(&mut current);
            let _ = current.clear_filter_visibility();
            self.undo.push(current);
            self.reapply_search_folds();
            self.touch_without_time_sync();
            self.editing = None;
            self.fix_selection();
            self.set_status(ctx, "已重做");
        }
    }

    pub(crate) fn open_note_editor(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "编辑备注与链接") {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, "请先选择一个节点");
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
        if !self.ensure_writable(ctx, "保存备注与链接") {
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
        self.set_status(ctx, "备注/链接已更新");
        true
    }

    /// 重命名 / F2：富文本节点打开富文本对话框，普通节点走内联编辑。
    pub(crate) fn edit_node(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, "编辑节点") {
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
        if !self.ensure_writable(ctx, "编辑富文本") {
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, "节点不存在");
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
        if !self.ensure_writable(ctx, "保存富文本") {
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
        self.set_status(ctx, "已保存富文本");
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
        self.note_panel.status = "已取消未保存的备注修改".to_string();
        self.set_status(ctx, "已取消未保存的备注修改");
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
        if !self.ensure_writable(ctx, "保存富文本备注") {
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
            self.note_panel.status = "备注含复杂表格，仅支持只读显示".to_string();
            self.set_status(ctx, "备注含复杂表格，仅支持只读显示");
            return false;
        }
        let original = node.note_html.clone();
        let inner = crate::rich::body_inner(markup);
        let source = self.note_panel_source(id).unwrap_or_default();
        // 与已保存备注内容相同：不重写（也不产生撤销），只清草稿。
        if inner.trim() == source.trim() {
            self.note_panel.drafts.remove(&id);
            self.note_panel.status = "备注未修改".to_string();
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
            self.note_panel.status = "备注未修改".to_string();
            return true;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.note = new_note;
            n.note_html = new_html;
        }
        self.note_panel.drafts.remove(&id);
        self.note_panel.status = "备注已更新（富文本）".to_string();
        self.touch();
        self.set_status(ctx, "备注已更新（富文本）");
        true
    }

    /// 收起常驻备注面板：丢弃未保存草稿，节点保持已保存内容（T28）。
    pub(crate) fn close_notes_panel(&mut self, ctx: &Context) {
        self.prefs.show_notes_panel = false;
        self.prefs.save();
        self.note_panel.drafts.clear();
        self.note_panel.status.clear();
        self.note_panel.link_url.clear();
        self.set_status(ctx, "已收起备注面板；未保存的备注修改已丢弃");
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
            self.note_panel.drafts.clear();
            self.note_panel.status.clear();
            self.note_panel.link_url.clear();
            self.set_status(ctx, "已收起备注面板；未保存的备注修改已丢弃");
        }
    }

    /// 把富文本节点转为纯文本（保留文字回退）。
    pub(crate) fn convert_rich_to_plain(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, "转换富文本节点") {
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
        self.set_status(ctx, "已转为纯文本");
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
            return Err("只读模式：已禁止插入图片或写入图片资源".to_string());
        }
        if let Some(base) = self.map_base_dir() {
            let images_dir = base.join("images");
            std::fs::create_dir_all(&images_dir)
                .map_err(|e| format!("无法创建图片目录 {}：{e}", images_dir.display()))?;
            let file_name = crate::media::unique_image_name(&images_dir, name);
            let dest = images_dir.join(&file_name);
            std::fs::write(&dest, &bytes)
                .map_err(|e| format!("写入图片到 {} 失败：{e}", dest.display()))?;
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
            return Err("只读模式：已禁止插入图片或写入图片资源".to_string());
        }
        let original = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image.png");
        if let Some(base) = self.map_base_dir() {
            let images_dir = base.join("images");
            std::fs::create_dir_all(&images_dir)
                .map_err(|e| format!("无法创建图片目录 {}：{e}", images_dir.display()))?;
            let file_name = crate::media::unique_image_name(&images_dir, original);
            let dest = images_dir.join(&file_name);
            std::fs::copy(path, &dest)
                .map_err(|e| format!("复制图片到 {} 失败：{e}", dest.display()))?;
            return Ok(format!("images/{file_name}"));
        }
        let bytes =
            std::fs::read(path).map_err(|e| format!("读取图片 {} 失败：{e}", path.display()))?;
        Ok(crate::media::register_pending_image(original, bytes))
    }

    /// 把图片标记追加到指定节点的富文本末尾（保留原有文本与 `<head>`/外框），一次撤销。
    pub(crate) fn insert_image_markup_into_node(
        &mut self,
        id: NodeId,
        markup: &str,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, "插入图片") {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, "目标节点不存在");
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
        if !self.ensure_writable(ctx, "插入图片") {
            return false;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点再插入图片");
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
            self.set_status(ctx, format!("已插入图片 {src}"));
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
        if !self.ensure_writable(ctx, "粘贴图片") {
            return false;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, "请先选择一个节点再粘贴图片");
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
            self.set_status(ctx, format!("已粘贴截图 {src}"));
            true
        } else {
            false
        }
    }

    /// 尝试把系统剪贴板中的图片插入当前选中节点；没有图片时返回 false（保持文字粘贴路径）。
    pub(crate) fn try_paste_clipboard_image(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, "粘贴图片") {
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
        if !self.ensure_writable(ctx, "重新定位图片引用") {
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
            self.set_status(ctx, format!("未找到要重新定位的图片引用：{old_src}"));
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
            format!("已把 {old_src} 重新定位到 {new_src}（原文件未移动）"),
        );
        true
    }

    /// 弹出文件选择框并重新定位缺失/任意图片（T30）。
    pub(crate) fn relocate_image_dialog(&mut self, old_src: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, "重新定位图片引用") {
            return;
        }
        let Some(path) = crate::platform::pick_file("重新定位图片", crate::media::IMAGE_EXTS)
        else {
            return;
        };
        self.relocate_image(old_src, &path, ctx);
    }

    /// 生成未引用资源清理预览（T31）；确认前不移动任何文件。
    pub(crate) fn preview_unused_resources(&mut self, ctx: &Context) {
        let Some(base) = self.map_base_dir() else {
            self.set_status(ctx, "未命名文档没有地图目录；保存后才会生成 images/ 资源");
            return;
        };
        match crate::media::scan_unused_images(&self.map, &base) {
            Ok(files) if files.is_empty() => {
                self.set_status(ctx, "images/ 目录下没有未引用资源");
                self.pending_cleanup = None;
            }
            Ok(files) => {
                let n = files.len();
                self.pending_cleanup = Some(CleanupPreview {
                    base_dir: base,
                    files,
                });
                self.set_status(ctx, format!("发现 {n} 个未引用资源，请预览后确认清理"));
            }
            Err(e) => self.set_status(ctx, format!("扫描未引用资源失败：{e}")),
        }
    }

    /// 确认清理预览中的未引用文件：移入备份目录，不永久删除、不触碰外部原件（T31）。
    pub(crate) fn confirm_cleanup_unused(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "清理未引用资源") {
            return;
        }
        let Some(preview) = self.pending_cleanup.take() else {
            return;
        };
        if preview.files.is_empty() {
            self.set_status(ctx, "没有需要清理的未引用资源");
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
                format!(
                    "已把 {} 个未引用资源移入备份目录 {}（未删除外部原件）",
                    moved.len(),
                    backup.display()
                ),
            ),
            Err(e) => self.set_status(ctx, format!("清理未引用资源失败：{e}")),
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
            .unwrap_or_else(|| "未命名.zip".to_string());
        let start_dir = self.map_base_dir();
        let Some(mut path) =
            crate::platform::save_file("ZIP 资源包", &["zip"], &default_name, start_dir.as_deref())
        else {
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
            .unwrap_or_else(|| "未命名.mm".to_string());
        let base = self.map_base_dir();
        match crate::media::pack_map_zip(&self.map, base.as_deref(), &mm_name) {
            Ok((bytes, summary)) => match write_file_atomic(&path, &bytes) {
                Ok(()) => {
                    let mut msg = format!(
                        "已打包 {} 个文件（{} 字节）到 {}",
                        summary.entry_count,
                        summary.bytes,
                        path.display()
                    );
                    if !summary.missing.is_empty() {
                        msg.push_str(&format!(
                            "；{} 个缺失资源未纳入：{}",
                            summary.missing.len(),
                            summary.missing.join("、")
                        ));
                    }
                    self.set_status(ctx, msg);
                }
                Err(e) => self.set_status(ctx, format!("写入 ZIP 失败：{e}")),
            },
            Err(e) => self.set_status(ctx, format!("打包失败：{e}")),
        }
    }

    /// 解包用户选择的 ZIP 到新目录，并打开其中第一个 `.mm`（T31）。
    pub(crate) fn unpack_zip_dialog(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "解包 ZIP") {
            return;
        }
        let Some(zip_path) = crate::platform::pick_file("选择要解包的 ZIP", &["zip"]) else {
            return;
        };
        let Some(parent) = crate::platform::pick_folder("选择解包位置") else {
            return;
        };
        let bytes = match std::fs::read(&zip_path) {
            Ok(b) => b,
            Err(e) => {
                self.set_status(ctx, format!("读取 ZIP 失败：{e}"));
                return;
            }
        };
        let stem = zip_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("解包");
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
                        format!(
                            "已解包 {} 个文件到 {} 并打开 {}",
                            result.files.len(),
                            dest.display(),
                            mm_path.display()
                        ),
                    );
                } else {
                    self.set_status(
                        ctx,
                        format!(
                            "已解包 {} 个文件到 {}（未发现 .mm 地图）",
                            result.files.len(),
                            dest.display()
                        ),
                    );
                }
            }
            Err(e) => self.set_status(ctx, format!("解包失败：{e}")),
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
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        let Some(link) = self
            .map
            .find(id)
            .and_then(|n| n.primary_link())
            .map(str::to_string)
        else {
            self.set_status(ctx, "当前节点没有链接（Ctrl+E 可添加）");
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
                    format!(
                        "当前导图中找不到节点 ID「{file_id}」（链接保留；可编辑链接或补回目标节点）"
                    ),
                ),
            },
            LinkTarget::CrossMapNode { path, file_id } => {
                self.jump_cross_map(&path, &file_id, ctx);
            }
            LinkTarget::MapFile { path } => {
                if !path.exists() {
                    self.show_link_notice(ctx, format!("导图文件不存在：{}", path.display()));
                    return;
                }
                self.record_link_history();
                self.open_path_with_backup(&path, ctx);
            }
            LinkTarget::Url(url) => {
                if !is_safe_link(&url) {
                    self.show_link_notice(
                        ctx,
                        format!("出于安全原因，仅支持打开 http/https/mailto 链接（当前：{url}）"),
                    );
                    return;
                }
                self.pending_link_open = Some(PendingLinkOpen {
                    kind: LinkOpenKind::Url,
                    raw: raw.trim().to_string(),
                    target: url,
                    path: None,
                });
                self.set_status(ctx, "打开外部链接前请确认（在确认窗口中选择“打开”）");
            }
            LinkTarget::LocalPath { path } => {
                if !path.exists() {
                    self.show_link_notice(ctx, format!("链接指向的资源不存在：{}", path.display()));
                    return;
                }
                self.pending_link_open = Some(PendingLinkOpen {
                    kind: LinkOpenKind::LocalPath,
                    raw: raw.trim().to_string(),
                    target: path.display().to_string(),
                    path: Some(path),
                });
                self.set_status(ctx, "打开外部资源前请确认（在确认窗口中选择“打开”）");
            }
            LinkTarget::RelativeWithoutBase { raw } => self.show_link_notice(
                ctx,
                format!("当前文档尚未保存，无法解析相对路径链接「{raw}」；请先保存文档再打开"),
            ),
            LinkTarget::Unsafe { raw } => self.show_link_notice(
                ctx,
                format!("不支持的链接类型或出于安全原因已阻止打开：{raw}"),
            ),
            LinkTarget::Invalid { detail } => {
                self.show_link_notice(ctx, format!("链接无效：{detail}"))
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
                Ok(_) => self.set_status(ctx, format!("已在浏览器打开 {}", pending.target)),
                Err(e) => self.show_link_notice(ctx, format!("打开链接失败：{e}")),
            },
            LinkOpenKind::LocalPath => {
                let Some(path) = pending.path else {
                    self.show_link_notice(ctx, "打开本地资源失败：路径缺失");
                    return;
                };
                match crate::platform::open_local_path(&path) {
                    Ok(()) => self.set_status(ctx, format!("已交给系统打开 {}", path.display())),
                    Err(e) => self.show_link_notice(ctx, e),
                }
            }
        }
    }

    /// 取消打开外部资源（T38）。
    pub(crate) fn cancel_link_open(&mut self, ctx: &Context) {
        if self.pending_link_open.take().is_some() {
            self.set_status(ctx, "已取消打开外部资源");
        }
    }

    /// 关闭链接提示窗口（T38）。
    pub(crate) fn dismiss_link_notice(&mut self) {
        self.link_notice = None;
    }

    /// 跳转到当前导图中的目标节点：记录导航历史、展开祖先、选中并居中（T38）。
    fn jump_to_link_node(&mut self, node: NodeId, ctx: &Context) {
        self.record_link_history();
        self.focus_linked_node(node, ctx, "已通过链接跳转");
    }

    /// 聚焦目标节点（展开祖先 + 选中 + 居中），用于链接跳转与前进/后退（T38）。
    ///
    /// 与 T23/T46/T47 视图协同：目标被条件过滤隐藏时先清除过滤；目标位于专注或
    /// 仅路径投影之外时由 `select_only` 自动退出对应视图（不改原树）。
    fn focus_linked_node(&mut self, node: NodeId, ctx: &Context, prefix: &str) {
        if self.map.find(node).is_none() {
            self.show_link_notice(ctx, "链接目标节点已不存在");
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
                format!("{prefix}：{brief}（目标被条件过滤隐藏，已清除过滤）")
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
            self.show_link_notice(ctx, format!("跨图链接目标文件不存在：{}", path.display()));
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
                    format!(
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
                Some(runtime) => self.focus_linked_node(runtime, ctx, "已跨图跳转"),
                None => self.show_link_notice(ctx, "跨图目标节点已不存在"),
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
                        format!(
                            "目标文件 {} 中找不到节点 ID「{file_id}」（链接保留）",
                            path.display()
                        ),
                    );
                    return;
                }
            }
            Err(e) => {
                self.show_link_notice(ctx, format!("跨图链接目标文件无法解析：{e}"));
                return;
            }
        }
        self.record_link_history();
        self.open_path_with_backup(path, ctx);
        match self.map.find_by_file_id(file_id) {
            Some(runtime) => self.focus_linked_node(runtime, ctx, "已跨图跳转"),
            None => self.show_link_notice(
                ctx,
                format!("已打开 {} 但未找到节点 ID「{file_id}」", path.display()),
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
            self.set_status(ctx, "没有可后退的链接导航");
            return;
        };
        // 标准历史语义：把“当前所在位置”压入前进栈，再回到后退目标。
        let current = self.current_link_location();
        if self.resolve_link_location(&loc, ctx) {
            let brief: String = loc.title.chars().take(24).collect();
            if let Some(cur) = current {
                self.link_history.forward.push(cur);
            }
            self.set_status(ctx, format!("链接后退到：{brief}"));
        } else {
            self.link_history.back.push(loc);
            self.show_link_notice(
                ctx,
                "后退目标已不存在（标签页已关闭或节点已删除）；历史记录已保留",
            );
        }
    }

    /// 链接导航前进（T38）。
    pub(crate) fn link_forward(&mut self, ctx: &Context) {
        let Some(loc) = self.link_history.forward.pop() else {
            self.set_status(ctx, "没有可前进的链接导航");
            return;
        };
        let current = self.current_link_location();
        if self.resolve_link_location(&loc, ctx) {
            let brief: String = loc.title.chars().take(24).collect();
            if let Some(cur) = current {
                self.link_history.back.push(cur);
            }
            self.set_status(ctx, format!("链接前进到：{brief}"));
        } else {
            self.link_history.forward.push(loc);
            self.show_link_notice(
                ctx,
                "前进目标已不存在（标签页已关闭或节点已删除）；历史记录已保留",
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
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, "节点已不存在");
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
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, "节点已不存在");
            return;
        }
        // T47：只读模式允许复制已有 ID 的链接，但禁止为目标节点补写 ID。
        let needs_id = self
            .map
            .find(id)
            .map(|n| n.file_id.as_deref().map(str::trim).unwrap_or("").is_empty())
            .unwrap_or(false);
        if needs_id && !self.ensure_writable(ctx, "复制节点链接时为目标节点分配 ID") {
            return;
        }
        let Some((fid, added)) = self.ensure_target_file_id_for_command(id) else {
            self.set_status(ctx, "节点已不存在");
            return;
        };
        let link = format!("#{fid}");
        self.clipboard.clear();
        self.clipboard_text = Some(link.clone());
        ctx.copy_text(link.clone());
        self.set_status(
            ctx,
            if added {
                format!("已复制节点链接 {link}（已为目标节点分配 ID）")
            } else {
                format!("已复制节点链接 {link}")
            },
        );
    }

    /// 复制主选节点的跨图相对链接（`文件名.mm#ID`）到系统剪贴板（T38）。
    ///
    /// 链接以当前导图文件名为基准，适用于同目录下的其它导图；未保存文档无法生成。
    pub(crate) fn copy_node_link_cross_map(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        let Some(path) = self.file_path.clone() else {
            self.set_status(ctx, "当前文档尚未保存，无法生成跨图相对链接；请先保存");
            return;
        };
        let Some(fname) = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            self.set_status(ctx, "当前文件路径无法生成跨图链接");
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, "节点已不存在");
            return;
        }
        let needs_id = self
            .map
            .find(id)
            .map(|n| n.file_id.as_deref().map(str::trim).unwrap_or("").is_empty())
            .unwrap_or(false);
        if needs_id && !self.ensure_writable(ctx, "复制跨图链接时为目标节点分配 ID") {
            return;
        }
        let Some((fid, added)) = self.ensure_target_file_id_for_command(id) else {
            self.set_status(ctx, "节点已不存在");
            return;
        };
        let link = format!("{fname}#{fid}");
        self.clipboard.clear();
        self.clipboard_text = Some(link.clone());
        ctx.copy_text(link.clone());
        self.set_status(
            ctx,
            if added {
                format!("已复制跨图相对链接 {link}（已为目标节点分配 ID）")
            } else {
                format!("已复制跨图相对链接 {link}（相对于同目录导图）")
            },
        );
    }

    /// 向节点添加一条链接（自由文本；去重；主链接为空时写 `LINK`，否则存为额外链接，T38）。
    pub(crate) fn add_node_link(&mut self, id: NodeId, raw: &str, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, "添加节点链接") {
            return false;
        }
        let raw = raw.trim();
        if raw.is_empty() {
            self.set_status(ctx, "链接不能为空，未修改");
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, "节点已不存在");
            return false;
        };
        if node.all_links().iter().any(|l| l.trim() == raw) {
            self.set_status(ctx, "该链接已存在，未修改");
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
                format!("已添加主链接 {raw}")
            } else {
                format!("已添加额外链接 {raw}（FreeMind 只识别 LINK 主链接，本程序保存完整）")
            },
        );
        true
    }

    /// 删除节点的指定链接（`0` 为主链接；删除主链接时提升第一条额外链接，T38）。
    pub(crate) fn remove_node_link(&mut self, id: NodeId, index: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, "删除节点链接") {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, "节点已不存在");
            return false;
        };
        if index >= node.all_links().len() {
            self.set_status(ctx, "链接已不存在，未修改");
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
            self.set_status(ctx, "链接已不存在，未修改");
            return false;
        }
        self.touch();
        self.set_status(ctx, "已删除链接");
        true
    }

    /// 把节点的指定链接提升为主链接（`LINK`），T38。
    pub(crate) fn promote_node_link(&mut self, id: NodeId, index: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, "设为主链接") {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, "节点已不存在");
            return false;
        };
        if index == 0 || index >= node.all_links().len() {
            self.set_status(ctx, "无法提升该链接（已是主链接或不存在）");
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
        self.set_status(ctx, "已设为主链接（写入 FreeMind LINK）");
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
        if !self.ensure_writable(ctx, "添加内部链接") {
            return false;
        }
        if from == target {
            self.set_status(ctx, "不能把节点链接到自身");
            return false;
        }
        if self.map.find(from).is_none() || self.map.find(target).is_none() {
            self.set_status(ctx, "节点已不存在");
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
                self.set_status(ctx, "该节点已链接到目标节点");
                return false;
            }
        }
        self.push_undo();
        let Some(fid) = self.map.ensure_file_id(target) else {
            self.undo.pop();
            self.set_status(ctx, "目标节点已不存在");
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
            self.set_status(ctx, "未添加链接（节点已不存在或链接已存在）");
            return false;
        }
        self.touch();
        let title = self
            .map
            .find(target)
            .map(node_title_plain)
            .unwrap_or_default();
        let brief: String = title.chars().take(24).collect();
        self.set_status(ctx, format!("已链接到节点「{brief}」"));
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
            self.set_status(ctx, "箭头链接已不存在");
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
        if !self.ensure_writable(ctx, "编辑箭头链接") {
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
                        format!("颜色格式不合法：{c}（需要 #RGB 或 #RRGGBB，留空恢复默认）"),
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
                    format!("形状名称不合法：{s}（可填 CUBIC_CURVE / LINE / FLOW，留空恢复默认）"),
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
                        format!("起点控制点格式不合法：{s}（需要 “x;y” 或 “x;y;”，留空恢复默认）"),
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
                        format!("终点控制点格式不合法：{s}（需要 “x;y” 或 “x;y;”，留空恢复默认）"),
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
        if !self.ensure_writable(ctx, "编辑箭头链接") {
            return false;
        }
        let Some(old) = self
            .map
            .find(from)
            .and_then(|n| n.arrowlinks.get(index))
            .cloned()
        else {
            self.set_status(ctx, "箭头链接已不存在，未修改");
            return false;
        };
        let mut preview = old.clone();
        if !edit.apply(&mut preview) {
            if let Some(editor) = self.arrow_editor.as_mut() {
                editor.status = "箭头属性未变化".to_string();
            }
            self.set_status(ctx, "箭头属性未变化，未修改");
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
        self.set_status(ctx, "已更新箭头链接（方向/颜色/形状/控制点）");
        true
    }

    // -----------------------------------------------------------------------
    // 克隆节点（T42）
    // -----------------------------------------------------------------------

    /// 为主选节点创建克隆兄弟（Ctrl+Shift+D；与普通复制分开）。
    ///
    /// 克隆拥有完整子树与独立 ID，并与源节点双向同步；根节点、已有克隆组内的节点
    /// 或包含克隆成员的子树会被拒绝且不修改文档。同步关系仅存在于当前会话（T42）。
    pub(crate) fn clone_selected_branch(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "创建克隆节点") {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        // 先预检再入撤销栈：失败不修改文档、不清空重做栈、不留下空撤销记录。
        if let Err(msg) = self.map.can_clone_node(id) {
            self.set_status(ctx, format!("无法创建克隆节点：{msg}"));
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
                    "已创建克隆节点：与源节点双向同步子树；同步关系仅在当前会话有效（保存后各节点保留完整数据，重开为独立节点）",
                );
            }
            Err(msg) => {
                // 失败不保留撤销记录、不修改文档。
                self.undo.pop();
                self.set_status(ctx, format!("无法创建克隆节点：{msg}"));
            }
        }
    }

    /// 解除主选节点的克隆关系（T42）：解除后该节点成为独立节点，其余成员继续同步。
    pub(crate) fn detach_clone_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, "解除克隆关系") {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        if !self.map.is_clone_member(id) {
            self.set_status(ctx, "当前节点不是克隆成员（克隆组内后代节点不可单独解除）");
            return;
        }
        self.push_undo();
        if !self.map.detach_clone(id) {
            self.undo.pop();
            self.set_status(ctx, "当前节点不是克隆成员");
            return;
        }
        self.touch();
        self.set_status(ctx, "已解除克隆关系：该节点成为独立副本，其余成员继续同步");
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
            self.set_status(ctx, "请先添加至少一个过滤条件");
            return 0;
        }
        let now = Self::current_utc_millis();
        let matches = self
            .map
            .filter_matches(&self.filter.conditions, self.filter.logic, now);
        let count = matches.len();
        let visible = self.map.apply_filter_visibility(&matches);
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
            format!("已应用过滤：{count} 个匹配节点，显示匹配项及祖先共 {visible}/{total}"),
        );
        count
    }

    /// 清除条件过滤并恢复完整视图（T23）；不修改文档、不产生撤销。
    pub(crate) fn clear_filter(&mut self, ctx: &Context) {
        let had_active = self.filter.active;
        let had_hidden = self.map.clear_filter_visibility();
        self.filter.active = false;
        self.filter.matches.clear();
        if had_active || had_hidden {
            self.map_rev += 1;
            self.fit_pending = true;
            self.set_status(ctx, "已清除过滤，恢复完整视图");
        } else {
            self.set_status(ctx, "当前没有生效的过滤");
        }
        self.sync_search_selection();
        self.reconcile_view_filters_with_filter();
    }

    /// 选中当前过滤的全部匹配节点（不含仅作为祖先显示的节点；T23）。
    ///
    /// 批处理仍只作用于 `selected_ids()`；不会因为过滤而自动批量修改所有结果。
    pub(crate) fn select_all_filter_matches(&mut self, ctx: &Context) {
        if !self.filter.active {
            self.set_status(ctx, "请先应用过滤");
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
            self.set_status(ctx, "当前过滤没有匹配节点");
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
            format!("已选中 {count} 个过滤匹配节点（不含仅作为祖先显示的节点）"),
        );
    }

    /// 保存当前过滤条件为命名预设（T23）；同名预设覆盖。
    pub(crate) fn save_filter_preset(&mut self, name: &str, ctx: &Context) -> bool {
        let name = name.trim();
        if name.is_empty() {
            self.set_status(ctx, "预设名称不能为空");
            return false;
        }
        if self.filter.conditions.is_empty() {
            self.set_status(ctx, "没有可保存的过滤条件");
            return false;
        }
        let preset = FilterPreset::new(name, self.filter.logic, self.filter.conditions.clone());
        let replaced = self.prefs.upsert_filter_preset(preset);
        self.prefs.save();
        self.set_status(
            ctx,
            if replaced {
                format!("已更新过滤预设「{name}」")
            } else {
                format!("已保存过滤预设「{name}」")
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
            self.set_status(ctx, format!("未找到过滤预设「{name}」"));
            return false;
        };
        if preset.conditions.is_empty() {
            self.set_status(ctx, "该预设没有过滤条件");
            return false;
        }
        self.filter.logic = preset.logic;
        self.filter.conditions = preset.conditions;
        self.filter.preset_name = preset.name.clone();
        let count = self.apply_filter(ctx);
        self.set_status(ctx, format!("已加载过滤预设「{name}」：{count} 个匹配节点"));
        true
    }

    /// 删除命名过滤预设（T23）。
    pub(crate) fn delete_filter_preset(&mut self, name: &str, ctx: &Context) -> bool {
        let before = self.prefs.filter_presets.len();
        self.prefs.filter_presets.retain(|p| p.name != name);
        if self.prefs.filter_presets.len() == before {
            self.set_status(ctx, format!("未找到过滤预设「{name}」"));
            return false;
        }
        self.prefs.save();
        self.set_status(ctx, format!("已删除过滤预设「{name}」"));
        true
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
            let matches = self
                .map
                .filter_matches(&self.filter.conditions, self.filter.logic, now);
            self.map.apply_filter_visibility(&matches);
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
        let _ = self.map.clear_filter_visibility();
        self.filter.open = false;
        self.filter.active = false;
        self.filter.logic = FilterLogic::And;
        self.filter.conditions.clear();
        self.filter.matches.clear();
        self.filter.preset_name.clear();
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
        if !self.ensure_writable(ctx, "替换文本") {
            return;
        }
        if self.replace_advanced_disabled() {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                "高级查找（正则/区分大小写/当前分支）启用时不能替换；请切回“整图 + 不区分大小写 + 字面量”后重试",
            );
            return;
        }
        if self.replace_blocked() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, "请先完成当前编辑或关闭对话框，再执行替换");
            return;
        }
        let query = self.search.query.trim().to_string();
        if query.is_empty() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, "查找内容为空，未替换任何内容");
            return;
        }
        if self.search.matches.is_empty() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, "没有可替换的匹配");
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
            self.set_status(ctx, "当前匹配已不存在，请重试");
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
                self.set_status(ctx, "替换文本与原文相同，未修改");
                return;
            }
            (TargetField::Title, new, title_lossy)
        } else if note_matches {
            let old = note.unwrap_or_default();
            let (new, count) = replace_ci_literal(&old, &query, &replacement, Some(1));
            if new == old || count == 0 {
                self.search.confirm_lossy = false;
                self.set_status(ctx, "替换文本与原文相同，未修改");
                return;
            }
            (TargetField::Note, new, note_lossy)
        } else {
            self.search.confirm_lossy = false;
            self.set_status(ctx, "当前匹配不在所选范围或已改变，请重试");
            return;
        };
        if lossy && !allow_lossy {
            self.search.confirm_lossy = true;
            self.set_status(
                ctx,
                "当前命中含富文本格式，继续替换将只保留纯文本；再次点击替换按钮确认",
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
                format!("已替换 1 处，剩余 {remaining} 处")
            } else {
                "已替换 1 处，已无匹配".to_string()
            },
        );
    }

    /// 全部替换：替换当前范围内所有节点、所有字段的全部出现，一次撤销（T06）。
    /// 需要降级富文本标题/备注格式时先确认；未确认时不写入任何内容（T02）。
    pub(crate) fn replace_all(&mut self, ctx: &Context, allow_lossy: bool) {
        if !self.ensure_writable(ctx, "全部替换") {
            return;
        }
        if self.replace_advanced_disabled() {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                "高级查找（正则/区分大小写/当前分支）启用时不能替换；请切回“整图 + 不区分大小写 + 字面量”后重试",
            );
            return;
        }
        if self.replace_blocked() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, "请先完成当前编辑或关闭对话框，再执行替换");
            return;
        }
        let query = self.search.query.trim().to_string();
        if query.is_empty() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, "查找内容为空，未替换任何内容");
            return;
        }
        let replacement = self.search.replace.clone();
        let plan = self.plan_replace_all(&query, &replacement, self.search.scope);
        if plan.occurrences == 0 {
            self.search.confirm_lossy = false;
            self.set_status(ctx, "没有需要替换的命中，未修改");
            return;
        }
        if !allow_lossy && (plan.lossy_titles > 0 || plan.lossy_notes > 0) {
            self.search.confirm_lossy = true;
            self.set_status(
                ctx,
                format!(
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
        self.set_status(ctx, format!("已替换 {occurrences} 处（{nodes} 个节点）"));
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
            return;
        };
        if !self.ensure_writable(ctx, "拖动节点") {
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
                    "根节点/专注临时根不能复制为其他分支"
                } else {
                    "根节点/专注临时根不能移动"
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
            self.set_status(ctx, "不能把选中的节点移动到自己或自己的子节点下");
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
            self.set_status(ctx, "不能把选中的节点移动到自己或自己的子节点下");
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
                    self.set_status(ctx, "复制失败；未修改文档");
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
                "已复制节点（Ctrl 拖动）".to_string()
            } else {
                format!("已复制 {} 个节点（Ctrl 拖动）", group.len())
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
            self.set_status(ctx, "移动失败；未修改文档");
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
            self.set_status(ctx, "移动失败；未修改文档");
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
            "已移动节点".to_string()
        } else {
            format!("已移动 {} 个节点", group.len())
        };
        self.set_status(ctx, status);
    }

    // -----------------------------------------------------------------------
    // 快捷键与系统剪贴板事件
    // -----------------------------------------------------------------------

    pub(crate) fn handle_shortcuts(&mut self, ctx: &Context) {
        // 允许在没有节点编辑/弹窗时用 Ctrl+F 查找、Ctrl+H 查找替换（T06）
        let search_shortcut = ctx.input(|i| {
            i.modifiers.command
                && !i.modifiers.shift
                && (i.key_pressed(Key::F) || i.key_pressed(Key::H))
        });
        if search_shortcut
            && self.editing.is_none()
            && self.note_editor.is_none()
            && self.rich_editor.is_none()
            && self.pending_save.is_none()
            && self.draft_recovery.is_none()
            && self.pending_conflict.is_none()
            && self.pending_keep_delete.is_none()
            && self.pending_merge.is_none()
            && self.history_view.is_none()
            && !self.show_close_dialog
            && self.tabs.pending_close.is_none()
        {
            if ctx.input(|i| i.key_pressed(Key::H)) {
                self.open_replace();
            } else {
                self.open_search();
            }
            return;
        }

        // 节点编辑、备注弹窗、确认弹窗、帮助/关于或任意输入框聚焦时屏蔽画布全局快捷键
        if self.editing.is_some()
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
            || self.show_help
            || self.show_about
            || ctx.wants_keyboard_input()
        {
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
        // 没有外部文字粘贴事件时：Ctrl+V 先尝试剪贴板图片（截图通常无文字），
        // 没有图片则沿用内部子树粘贴/空剪贴板提示。
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::V)) {
            if !self.try_paste_clipboard_image(ctx)
                && (!self.clipboard.is_empty() || self.clipboard_text.is_some())
            {
                self.paste_into_selected(ctx, None);
            }
            return;
        }

        // T16：直接键入/IME 事件优先于本帧的全局快捷键，避免候选确认 Enter 建新节点。
        if self.handle_direct_typing(ctx) {
            return;
        }

        let ctrl = ctx.input(|i| i.modifiers.command);
        let shift = ctx.input(|i| i.modifiers.shift);
        let alt = ctx.input(|i| i.modifiers.alt);
        let kp = |k: Key| ctx.input(|i| i.key_pressed(k));

        if ctrl {
            // T25：标签页快捷键。Ctrl+Tab / Ctrl+Shift+Tab 循环切换，Ctrl+W 关闭，
            // Ctrl+Shift+T 恢复最近关闭的标签页。
            if kp(Key::Tab) {
                self.cycle_tab(!shift, ctx);
            } else if kp(Key::W) {
                self.close_active_tab(ctx);
            } else if kp(Key::T) && shift {
                self.reopen_closed_tab(ctx);
            } else if kp(Key::ArrowLeft) && shift {
                // T38：链接导航后退（跨标签页历史）。
                self.link_back(ctx);
            } else if kp(Key::ArrowRight) && shift {
                // T38：链接导航前进。
                self.link_forward(ctx);
            } else if kp(Key::A) && !shift {
                self.select_all_nodes(ctx);
            } else if kp(Key::N) {
                self.action_new(ctx);
            } else if kp(Key::O) {
                self.action_open(ctx);
            } else if kp(Key::S) {
                if shift {
                    self.save_as(ctx);
                } else {
                    self.save_document(ctx);
                }
            } else if kp(Key::Z) {
                if shift {
                    self.do_redo(ctx);
                } else {
                    self.do_undo(ctx);
                }
            } else if kp(Key::Y) {
                self.do_redo(ctx);
            } else if kp(Key::C) {
                if shift {
                    self.copy_selected_text(ctx);
                } else {
                    self.copy_selected(ctx);
                }
            } else if kp(Key::D) {
                if shift {
                    // T42：与普通复制分开的克隆节点。
                    self.clone_selected_branch(ctx);
                } else {
                    self.duplicate_selected_branch(ctx);
                }
            } else if kp(Key::X) {
                self.cut_selected(ctx);
            } else if kp(Key::E) {
                self.open_note_editor(ctx);
            } else if kp(Key::F) {
                // T16：F 让位给直接键入，适应窗口改用 Ctrl+Shift+F
                self.fit_pending = true;
            } else if kp(Key::Enter) {
                self.open_link(ctx);
            } else if kp(Key::Equals) || kp(Key::Plus) {
                self.zoom_by(self.canvas, 1.2);
            } else if kp(Key::Minus) {
                self.zoom_by(self.canvas, 1.0 / 1.2);
            } else if kp(Key::Num0) {
                self.zoom_by(self.canvas, 1.0 / self.view.zoom.max(0.0001));
            }
            return;
        }

        if alt {
            if kp(Key::ArrowUp) {
                self.move_selected_sibling(ctx, -1);
            } else if kp(Key::ArrowDown) {
                self.move_selected_sibling(ctx, 1);
            } else if kp(Key::ArrowLeft) {
                self.promote_selected(ctx);
            } else if kp(Key::ArrowRight) {
                self.demote_selected(ctx);
            }
            return;
        }

        if kp(Key::F11) {
            self.toggle_fullscreen(ctx);
            return;
        }
        if kp(Key::Home) {
            self.go_home(ctx);
            return;
        }

        if kp(Key::Tab) || kp(Key::Insert) {
            self.add_child_node(ctx);
        } else if kp(Key::Enter) {
            if shift {
                self.add_sibling_before_node(ctx);
            } else {
                self.add_sibling_node(ctx);
            }
        } else if kp(Key::Delete) {
            if shift {
                self.delete_selected_keep_children(ctx);
            } else {
                self.delete_selected(ctx);
            }
        } else if kp(Key::F2) {
            if let Some(id) = self.selected {
                self.edit_node(id, ctx);
            }
        } else if kp(Key::F5) {
            self.insert_current_time(ctx);
        } else if kp(Key::Space) {
            self.toggle_fold(ctx);
        } else if kp(Key::Escape) {
            if self.linking_from.take().is_some() {
                self.set_status(ctx, "已取消创建箭头链接");
            } else if self.search.open {
                // T22：与搜索栏 Esc/× 等退出路径一致：关闭并恢复临时折叠。
                self.close_search();
            } else if self.focus_root.is_some() {
                // T47：专注模式 Esc 退出并还原视图。
                self.exit_focus(ctx);
            } else {
                self.clear_selection();
            }
        } else if kp(Key::ArrowUp) {
            self.navigate(NavDir::Up);
        } else if kp(Key::ArrowDown) {
            self.navigate(NavDir::Down);
        } else if kp(Key::ArrowLeft) {
            self.navigate(NavDir::Left);
        } else if kp(Key::ArrowRight) {
            self.navigate(NavDir::Right);
        }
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
            layout_rev: std::mem::replace(&mut self.layout_rev, 0),
            map_rev: std::mem::replace(&mut self.map_rev, 1),
            layout_editing: self.layout_editing.take(),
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
        let Document {
            map,
            layout,
            layout_rev,
            map_rev,
            layout_editing,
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
        self.layout_rev = layout_rev;
        self.map_rev = map_rev;
        self.layout_editing = layout_editing;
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
        self.marquee = None;
        self.drop_target = None;
        self.linking_from = None;
        // T33：格式刷不跨标签页/文档复用，切换标签即清除已复制的样式。
        self.style_brush = None;
        self.touch_gesture_suppress = false;
        self.clear_view_modes_transient();
        // 链接/箭头编辑窗口、外部打开确认与提示都绑定当前文档节点，切标签前清理（T38/T39）。
        self.link_editor = None;
        self.arrow_editor = None;
        self.pending_link_open = None;
        self.link_notice = None;
        // 克隆同步提示只属于当前文档的最近一次编辑，切标签时清理，避免串到另一张图。
        self.clone_notice = None;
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
            .unwrap_or_else(|| "未命名".to_string())
    }

    /// 标签页悬浮提示：完整路径与未保存状态。
    pub(crate) fn tab_tooltip(&self, idx: usize) -> String {
        match self.tab_path(idx) {
            Some(p) => format!(
                "{}{}",
                p.display(),
                if self.tab_dirty(idx) {
                    "（有未保存修改）"
                } else {
                    ""
                }
            ),
            None => "未命名文档（尚未保存到文件）".to_string(),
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
            self.set_status(ctx, "请先处理标签页关闭确认");
            return;
        }
        // 导入对话框绑定当前文档：切换标签前关闭，避免确认后替换到另一份文档。
        self.clear_import_dialogs(ctx);
        // 切换前提交正在进行的行内编辑，避免编辑缓冲丢失或写错文档。
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        self.activate_tab_index(idx);
        let label = self.tab_display_name(idx);
        self.set_status(ctx, format!("已切换到标签页：{label}"));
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
            self.set_status(ctx, "请先处理标签页关闭确认");
            return;
        }
        if self.tabs.entries[idx].pinned {
            self.set_status(ctx, "标签页已固定，请先取消固定再关闭");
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
                self.activate_tab_index(idx);
                self.tabs.session_dirty = true;
            } else {
                self.close_tab_now(idx);
                self.set_status(ctx, "已关闭标签页");
                return;
            }
        }
        if self.dirty {
            let uid = self.tabs.entries[self.tabs.active].uid;
            self.tabs.pending_close = Some(uid);
            ctx.request_repaint();
        } else {
            self.close_tab_now(self.tabs.active);
            self.set_status(ctx, "已关闭标签页");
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
        self.set_status(ctx, "已保存并关闭标签页");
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
            Some(p) => format!("已关闭标签页，未保存内容已备份到 {}", p.display()),
            None => "已关闭标签页（未保存修改已丢弃）".to_string(),
        };
        self.set_status(ctx, msg);
    }

    /// 关闭确认窗口“取消”：标签页、内容与脏状态保持不变。
    pub(crate) fn cancel_close_tab(&mut self, ctx: &Context) {
        if self.tabs.pending_close.take().is_some() {
            self.set_status(ctx, "已取消关闭标签页，未保存修改仍在");
        }
    }

    /// 立即移除标签页（不弹确认）：保存恢复快照、释放编辑锁，并在必要时切换活动标签页。
    fn close_tab_now(&mut self, idx: usize) {
        if idx >= self.tabs.entries.len() {
            return;
        }
        // T55：关闭标签页（含关闭非活动标签页）时收起导出设置窗口，避免停留在已变化的标签页集合上。
        self.export_dialog = None;
        let was_active = idx == self.tabs.active;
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
        if was_active {
            self.tabs.active = idx.min(self.tabs.entries.len() - 1);
            self.load_active_doc();
            self.clear_interaction_transient();
            self.cached_title.clear();
        } else if idx < self.tabs.active {
            self.tabs.active -= 1;
        }
        self.tabs.session_dirty = true;
    }

    /// 恢复最近关闭的标签页（Ctrl+Shift+T / 菜单入口，T25）。
    pub(crate) fn reopen_closed_tab(&mut self, ctx: &Context) -> bool {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, "请先处理标签页关闭确认");
            return false;
        }
        // 恢复标签页会改变活动文档：先丢弃未确认的导入对话框。
        self.clear_import_dialogs(ctx);
        let Some(closed) = self.tabs.closed.pop() else {
            self.set_status(ctx, "没有可恢复的已关闭标签页");
            return false;
        };
        let label = closed
            .doc
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "未命名".to_string());
        // 干净的已保存文档优先从磁盘重新读取最新内容；失败则回退为内存快照。
        if !closed.doc.dirty {
            if let Some(path) = closed.doc.file_path.clone() {
                if let Some(existing) = self.find_tab_by_path(&path) {
                    self.switch_tab(existing, ctx);
                    self.set_status(ctx, format!("{label} 已在标签页中打开"));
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
                        self.set_status(ctx, format!("已恢复关闭的标签页：{label}"));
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
        self.set_status(ctx, format!("已恢复关闭的标签页：{label}"));
        true
    }

    /// 设置标签页固定状态（T25）：固定标签页排到最前、禁止 Ctrl+W 关闭，只能在固定组内排序。
    pub(crate) fn set_tab_pinned(&mut self, idx: usize, pinned: bool, ctx: &Context) {
        if idx >= self.tabs.entries.len() {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, "请先处理标签页关闭确认");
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
                format!("已固定标签页：{name}")
            } else {
                format!("已取消固定标签页：{name}")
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
            self.set_status(ctx, "请先处理标签页关闭确认");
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
        self.set_status(ctx, "已调整标签页顺序");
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
            self.set_status(ctx, "当前文档尚未保存到文件，保存后才能收藏");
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
                format!("已收藏 {name}")
            } else {
                format!("已取消收藏 {name}")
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
        let mut skipped = 0usize;
        for item in items {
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

        // 重建标签页容器：当前空白文档被替换为第 0 个恢复标签页。
        self.tabs.entries.clear();
        self.tabs.closed.clear();
        self.tabs.pending_close = None;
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
        self.tabs.session_dirty = false;
        self.tabs.last_session_sig = self.session_signature();
        let count = self.tabs.entries.len();
        let msg = if skipped > 0 {
            format!("已还原上次的 {count} 个标签页（{skipped} 个文件缺失或损坏已跳过）")
        } else {
            format!("已还原上次的 {count} 个标签页")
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
                Ok(_) => self.set_status(ctx, format!("已导出 PNG：{}", path.display())),
                Err(e) => self.set_status(ctx, format!("导出 PNG 失败：{e}")),
            }
        }
    }

    /// 退出确认中点击“取消”或关闭确认窗口：保持当前未保存修改与窗口打开（T15）。
    pub(crate) fn cancel_close_dialog(&mut self, ctx: &Context) {
        if self.show_close_dialog {
            self.show_close_dialog = false;
            self.set_status(ctx, "已取消退出，未保存修改仍在");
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
                if self.editing.is_some() {
                    self.commit_edit(ctx);
                }
                self.activate_tab_index(i);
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

    fn update_title(&mut self, ctx: &Context) {
        let name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "未命名".to_string());
        let title = format!("{}{} - 思维导图", name, if self.dirty { " *" } else { "" });
        if title != self.cached_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.cached_title = title;
        }
    }
}

impl eframe::App for FreemindApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if std::env::var_os("EFRAME_SCREENSHOT_TO").is_some() {
            ctx.request_repaint();
        }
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
                .unwrap_or_else(|| PathBuf::from("外部修改.mm"));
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
            let _ = self.map.add_child(root, "截图新增节点", None);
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
                            node.note = Some(format!("合并备注 {}", index + 1));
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
                self.open_path_with_backup(&path, ctx);
            }
        }
        // 截图验证辅助：右侧样式面板与指定节点（T32/T35/T36）。
        // 设置 FREEMIND_SCREENSHOT_STYLE=1 打开样式面板；可选 FREEMIND_SCREENSHOT_SELECT_TEXT
        // 按文字片段选中首个匹配节点，便于截图核对面板与画布/导出是否一致。
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_STYLE").is_some() && !self.prefs.show_inspector {
            self.prefs.show_inspector = true;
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
                if self.outline_mode {
                    self.outline_editor_ui(ui, ctx);
                } else {
                    self.canvas_ui(ui, ctx);
                }
            });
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
            detail: "链接为空".to_string(),
        };
    }
    if s.chars().any(|c| c.is_control()) {
        return LinkTarget::Invalid {
            detail: "链接包含控制字符".to_string(),
        };
    }
    if let Some(rest) = s.strip_prefix('#') {
        let id = rest.trim();
        if id.is_empty() {
            return LinkTarget::Invalid {
                detail: "内部链接缺少节点 ID".to_string(),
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
                detail: "链接格式不合法".to_string(),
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
                    detail: "file 链接缺少路径".to_string(),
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
        return "分支".to_string();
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
        None | Some("") => "未记录".to_string(),
        Some(text) => match parse_node_timestamp(text) {
            Some(ms) => format_epoch_millis_utc(ms),
            None => format!("无法解析（{text}）"),
        },
    }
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
        None => "（根）".to_string(),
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
                detail: "当前文档新增；旧版本中不存在，无法从历史恢复".to_string(),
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
                detail: "节点内容或属性发生变化".to_string(),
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
                "同父节点下相对顺序变化".to_string()
            } else {
                format!(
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
            detail: "旧版本中的节点，当前文档已删除".to_string(),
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
        "（空）".to_string()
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
mod tests {
    use super::*;

    fn test_app() -> FreemindApp {
        let map = MindMap::with_root_text("根");
        let total = map.total_nodes();
        let visible = map.visible_nodes();
        FreemindApp {
            time_baseline: map.clone(),
            map,
            style: LayoutStyle::default(),
            layout: Layout::default(),
            layout_rev: 0,
            map_rev: 1,
            layout_editing: None,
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
            undo: Vec::new(),
            redo: Vec::new(),
            file_path: None,
            dirty: false,
            status: String::new(),
            status_until: 0.0,
            show_help: false,
            show_about: false,
            show_close_dialog: false,
            allow_close: false,
            export_dialog: None,
            pending_png: None,
            png_need_frame: false,
            note_editor: None,
            rich_editor: None,
            attr_editor: AttributeEditor::default(),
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
            prefs: AppPrefs::default(),
            color_inputs: StyleColorInputs::default(),
            style_brush: None,
            canvas: Rect::NOTHING,
            fit_pending: false,
            ensure_visible_pending: None,
            center_node_pending: None,
            font_loaded: None,
            cached_title: String::new(),
            cached_total_nodes: total,
            cached_visible_nodes: visible,
            last_autosave_time: 0.0,
            last_autosave_rev: 1,
            last_history_time: 0.0,
            last_history_rev: 1,
            // 测试默认把会话文件写到 target 目录，避免覆盖真实用户会话。
            tabs: Tabs {
                session_path_override: Some(
                    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("target")
                        .join(format!("session-test-{}.json", std::process::id())),
                ),
                ..Tabs::default()
            },
            initial_path: None,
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

    #[test]
    fn 围绕触点的缩放保持交点并限幅() {
        use eframe::egui::{pos2, vec2};

        let mut app = test_app();
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        app.view = View {
            pan: vec2(37.0, -19.0),
            zoom: 1.0,
        };
        let pointer = pos2(610.0, 140.0);
        let before = app.view.to_world(canvas, pointer);
        app.zoom_about(pointer, canvas, 1.5);
        assert!((app.view.zoom - 1.5).abs() < 1e-5);
        let after = app.view.to_world(canvas, pointer);
        assert!(
            (after - before).length() < 1e-3,
            "缩放应围绕双指中心保持世界坐标不动：before={before:?} after={after:?}"
        );

        // 缩放上下限与非法倍率不应破坏视图。
        app.zoom_about(pointer, canvas, 100.0);
        assert!((app.view.zoom - 4.0).abs() < 1e-5);
        app.zoom_about(pointer, canvas, 0.001);
        assert!((app.view.zoom - 0.15).abs() < 1e-5);
        let zoom = app.view.zoom;
        let pan = app.view.pan;
        app.zoom_about(pointer, canvas, f32::NAN);
        app.zoom_about(pointer, canvas, 0.0);
        app.zoom_about(pointer, canvas, -1.0);
        assert_eq!(app.view.zoom, zoom);
        assert_eq!(app.view.pan, pan);
    }

    #[test]
    fn 富文本保存与降级为纯文本() {
        let ctx = Context::default();
        let mut app = test_app();
        let id = app.map.root.id;
        app.apply_rich_edit(
            id,
            "<b>粗体</b> 和 <font color=\"#ff0000\">红字</font>",
            &ctx,
        );
        let n = app.map.find(id).unwrap();
        assert_eq!(n.text, "粗体 和 红字");
        let html = n.rich_html.as_deref().unwrap();
        assert!(html.starts_with("<html><head></head><body>"));
        assert!(html.contains("<b>粗体</b>"));
        assert_eq!(app.undo.len(), 1);
        assert!(app.dirty);
        // 无格式内容应降级为纯文本
        app.apply_rich_edit(id, "普通文字", &ctx);
        let n = app.map.find(id).unwrap();
        assert_eq!(n.text, "普通文字");
        assert!(n.rich_html.is_none());
        assert_eq!(app.undo.len(), 2);
        // 已经是纯文本时转为纯文本不应新增撤销
        app.convert_rich_to_plain(id, &ctx);
        assert_eq!(app.undo.len(), 2);
    }

    #[test]
    fn 插入富文本图片会复制到images目录() {
        let mut app = test_app();
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("rich-copy-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let map_dir = base.join("map");
        std::fs::create_dir_all(&map_dir).unwrap();
        let src = base.join("photo.png");
        std::fs::write(&src, b"fake-png-bytes").unwrap();
        // 未保存的地图（T29）：图片暂存在内存，返回待保存引用（保存时生成相对路径）
        let abs = app.rich_image_src(&src).unwrap();
        assert!(abs.starts_with(crate::media::PENDING_PREFIX));
        assert!(crate::media::pending_image_bytes(&abs).is_some());
        // 已保存的地图：复制到 images/ 并返回相对路径
        app.file_path = Some(map_dir.join("demo.mm"));
        let rel = app.rich_image_src(&src).unwrap();
        assert_eq!(rel, "images/photo.png");
        assert_eq!(
            std::fs::read(map_dir.join("images/photo.png")).unwrap(),
            b"fake-png-bytes"
        );
        // 重名自动加序号
        let rel2 = app.rich_image_src(&src).unwrap();
        assert_eq!(rel2, "images/photo-1.png");
        assert!(map_dir.join("images/photo-1.png").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn t02_备注编辑需确认且不覆盖标题富文本() {
        let ctx = Context::default();
        let mut app = test_app();
        let id = app.map.root.id;
        app.map.root.text = "标题".into();
        app.map.root.rich_html = Some(
            "<html><head><style>p { color: red; }</style></head><body class=\"b\"><p><b>标题</b></p></body></html>"
                .into(),
        );
        app.map.root.note = Some("第一条".into());
        app.map.root.note_html = Some(
            "<html><head><style>p{color:red}</style></head><body><ul><li>第一条</li></ul></body></html>"
                .into(),
        );
        assert!(app.note_edit_loses_formatting(id, "改后的备注"));
        assert!(!app.note_edit_loses_formatting(id, "第一条"));
        // 未确认：不修改任何内容，也不产生撤销记录
        assert!(!app.apply_note_edit(id, "改后的备注", "https://example.com", false, &ctx));
        assert_eq!(app.map.root.note.as_deref(), Some("第一条"));
        assert!(app.map.root.note_html.as_deref().unwrap().contains("<ul>"));
        assert!(app
            .map
            .root
            .rich_html
            .as_deref()
            .unwrap()
            .contains("<b>标题</b>"));
        assert_eq!(app.undo.len(), 0);
        // 确认后：备注更新，保留 head，正文重新生成；标题富文本不受影响
        assert!(app.apply_note_edit(id, "改后的备注", "https://example.com", true, &ctx));
        let n = app.map.find(id).unwrap();
        assert_eq!(n.note.as_deref(), Some("改后的备注"));
        let note_html = n.note_html.as_deref().unwrap();
        assert!(note_html.contains("<style>p{color:red}</style>"));
        assert!(note_html.contains("<p>改后的备注</p>"));
        assert!(!note_html.contains("<ul>"));
        assert_eq!(n.link.as_deref(), Some("https://example.com"));
        assert!(n.rich_html.as_deref().unwrap().contains("<b>标题</b>"));
        assert_eq!(app.undo.len(), 1);
        // 改标题富文本：保留 head，不动备注
        app.apply_rich_edit(id, "<p><i>新标题</i></p>", &ctx);
        let n = app.map.find(id).unwrap();
        let node_html = n.rich_html.as_deref().unwrap();
        assert!(node_html.contains("<style>p { color: red; }</style>"));
        assert!(node_html.contains("<body class=\"b\">"));
        assert!(node_html.contains("<i>新标题</i>"));
        assert_eq!(n.note.as_deref(), Some("改后的备注"));
        assert!(n
            .note_html
            .as_deref()
            .unwrap()
            .contains("<p>改后的备注</p>"));
    }

    #[test]
    fn t04_有损保存默认拦截且可取消或另存副本() {
        let ctx = Context::default();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("save-risk-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("demo.mm");
        let risky_xml = r####"<map version="1.0.1"><node TEXT="根"><font COLOR="#ff0000"/><arrowlink DESTINATION="ID_missing"/></node></map>"####;
        let mut app = test_app();
        app.map = mm::parse(risky_xml.as_bytes()).unwrap();
        app.selected = Some(app.map.root.id);
        app.file_path = Some(path.clone());
        std::fs::write(&path, b"ORIGINAL").unwrap();
        app.dirty = true;

        // 有风险：进入待确认，不写文件，脏状态不变
        assert!(!app.save_document(&ctx));
        assert!(app.pending_save.is_some());
        assert_eq!(app.pending_save.as_ref().unwrap().risks.len(), 2);
        assert_eq!(std::fs::read(&path).unwrap(), b"ORIGINAL");
        assert!(app.dirty);
        // 取消：原文件字节不变，脏状态保留
        app.cancel_pending_save(&ctx);
        assert!(app.pending_save.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"ORIGINAL");
        assert!(app.dirty);
        // 另存副本：原文件不动，当前文档切换到副本
        assert!(!app.save_document(&ctx));
        let copy = dir.join("copy.mm");
        // 不允许把“副本”写回同一路径（应保留待确认状态）
        assert!(!app.confirm_pending_save_as(&path, &ctx));
        assert!(app.pending_save.is_some());
        assert!(app.confirm_pending_save_as(&copy, &ctx));
        assert_eq!(std::fs::read(&path).unwrap(), b"ORIGINAL");
        let copy_text = std::fs::read_to_string(&copy).unwrap();
        assert!(copy_text.contains("TEXT=\"根\""));
        assert!(copy_text.contains("<arrowlink DESTINATION=\"ID_missing\""));
        assert_eq!(app.file_path.as_deref(), Some(copy.as_path()));
        assert!(!app.dirty);
        // 无法解析的箭头仍会提示；解析阶段的 font 未知属性风险已随写入清除
        let risks = app.map.save_risks();
        assert!(!risks.iter().any(|r| r.what.contains("font 的未知属性")));
        assert!(risks
            .iter()
            .any(|r| r.what.contains("无法解析目标的 arrowlink")));
        // 明确确认覆盖：写入副本路径
        assert!(!app.save_document(&ctx));
        assert!(app.pending_save.is_some());
        assert!(app.confirm_pending_save(&ctx));
        assert!(app.pending_save.is_none());
        // 无风险文件照常直接保存
        let clean_xml = r#"<map version="1.0.1"><node TEXT="干净"/></map>"#;
        app.map = mm::parse(clean_xml.as_bytes()).unwrap();
        app.file_path = Some(path.clone());
        app.dirty = true;
        std::fs::write(&path, b"OLD").unwrap();
        assert!(app.save_document(&ctx));
        assert!(app.pending_save.is_none());
        assert!(std::fs::read_to_string(&path).unwrap().contains("干净"));
        assert!(!app.dirty);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 链接协议白名单校验() {
        assert!(is_safe_link("https://example.com/path?a=1"));
        assert!(is_safe_link("HTTP://example.com"));
        assert!(is_safe_link("mailto:user@example.com"));
        assert!(!is_safe_link("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_safe_link("calc.exe"));
        assert!(!is_safe_link("javascript:alert(1)"));
        assert!(!is_safe_link("https://example.com\nfoo"));
        assert!(!is_safe_link("   "));
    }

    #[test]
    fn 新建节点提交只产生一条撤销记录且取消不污染状态() {
        let ctx = Context::default();
        let mut app = test_app();

        app.add_child_node(&ctx);
        assert_eq!(app.map.total_nodes(), 2);
        assert_eq!(app.undo.len(), 1);
        app.cancel_edit(&ctx);
        assert_eq!(app.map.total_nodes(), 1);
        assert_eq!(app.undo.len(), 0);
        assert!(!app.dirty);

        app.add_child_node(&ctx);
        if let Some(ed) = app.editing.as_mut() {
            ed.buf = "新节点".to_string();
        }
        app.commit_edit(&ctx);
        assert_eq!(app.map.total_nodes(), 2);
        assert_eq!(app.undo.len(), 1);
        assert!(app.dirty);

        app.do_undo(&ctx);
        assert_eq!(app.map.total_nodes(), 1);
        assert_eq!(app.undo.len(), 0);
    }

    #[test]
    fn 兄弟排序与子树粘贴和搜索跳转() {
        let ctx = Context::default();
        let mut app = test_app();
        let a = app.map.add_child(1, "甲", None).unwrap();
        let b = app.map.add_child(1, "乙", None).unwrap();
        let a1 = app.map.add_child(a, "关键子项", None).unwrap();
        app.map.find_mut(a).unwrap().folded = true;

        // 兄弟上移：乙 -> 甲 之前
        app.selected = Some(b);
        app.move_selected_sibling(&ctx, -1);
        let order: Vec<&str> = app
            .map
            .root
            .children
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        assert_eq!(order, vec!["乙", "甲"]);

        // 内部复制子树并粘贴到乙下面
        app.selected = Some(a);
        app.copy_selected(&ctx);
        app.selected = Some(b);
        app.paste_into_selected(&ctx, None);
        assert_eq!(app.map.find(b).unwrap().children.len(), 1);
        assert_eq!(
            app.map.find(b).unwrap().children[0].children[0].text,
            "关键子项"
        );

        // 外部缩进大纲粘贴
        app.selected = Some(b);
        app.paste_into_selected(&ctx, Some("- 外来1\n  - 外来1.1"));
        assert_eq!(app.map.find(b).unwrap().children.len(), 2);

        // 搜索并跳转展开折叠祖先
        app.search.query = "关键".into();
        app.refresh_search(true);
        assert!(!app.search.matches.is_empty());
        app.jump_to_node(a1);
        assert!(!app.map.find(a).unwrap().folded);
        assert_eq!(app.selected, Some(a1));
    }

    #[test]
    fn 原子写文件覆盖成功且不留临时文件() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("test-atomic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("test.mm");
        write_file_atomic(&file, b"v1").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"v1");
        write_file_atomic(&file, b"v2-updated").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"v2-updated");
        let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(entries.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t07_层级命令产生单次撤销且无效操作不产生撤销() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        app.map.find_mut(b).unwrap().file_id = Some("ID_b".into());
        let before = mm::to_xml(&app.map).unwrap();

        // 根节点上的三个层级命令都无效，不产生撤销
        app.selected = Some(root);
        app.promote_selected(&ctx);
        app.demote_selected(&ctx);
        app.insert_parent_node(&ctx);
        assert!(app.undo.is_empty());
        assert!(app.editing.is_none());
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);

        // 根的直接子节点不能升一级
        app.selected = Some(a);
        app.promote_selected(&ctx);
        assert!(app.undo.is_empty());

        // 降一级：B 挂到 A 下；一次撤销恢复
        app.selected = Some(b);
        app.demote_selected(&ctx);
        assert_eq!(app.undo.len(), 1);
        assert_eq!(app.map.root.children.len(), 1);
        assert_eq!(app.map.root.children[0].children.len(), 1);
        assert_eq!(app.map.find(b).unwrap().file_id.as_deref(), Some("ID_b"));
        app.do_undo(&ctx);
        assert!(app.undo.is_empty());
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);

        // 升一级：B1 成为根的兄弟（排在父节点 B 之后）
        app.selected = Some(b1);
        app.promote_selected(&ctx);
        assert_eq!(app.undo.len(), 1);
        assert!(app.map.find(b).unwrap().children.is_empty());
        assert_eq!(app.map.parent_of(b1), Some(root));
        app.do_undo(&ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);

        // 插入父节点：提交编辑后只占一条撤销；节点 ID 保留
        app.selected = Some(b);
        app.undo.clear();
        app.redo.clear();
        app.dirty = false;
        app.insert_parent_node(&ctx);
        assert_eq!(app.undo.len(), 1);
        assert!(app.editing.is_some());
        let wrapper_id = app.editing.as_ref().unwrap().id;
        assert_eq!(app.map.parent_of(b), Some(wrapper_id));
        assert_eq!(app.map.find(wrapper_id).unwrap().text, "");
        app.editing.as_mut().unwrap().buf = "新父".into();
        app.commit_edit(&ctx);
        assert!(app.editing.is_none());
        assert_eq!(app.map.find(wrapper_id).unwrap().text, "新父");
        assert_eq!(app.map.find(b).unwrap().file_id.as_deref(), Some("ID_b"));
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    }

    #[test]
    fn t07_插入父节点取消编辑回滚且不污染状态() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let before = mm::to_xml(&app.map).unwrap();
        let dirty_before = app.dirty;
        app.selected = Some(a);
        app.insert_parent_node(&ctx);
        assert!(app.editing.is_some());
        assert_eq!(app.undo.len(), 1);
        assert!(app.dirty);
        app.cancel_edit(&ctx);
        assert!(app.editing.is_none());
        assert!(app.undo.is_empty());
        assert_eq!(app.dirty, dirty_before);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert_eq!(app.selected, Some(root));
        assert_eq!(app.map.root.children.len(), 1);
        assert_eq!(app.map.root.children[0].id, a);
    }

    /// 测试辅助：给节点设置显式文件内 ID（历史对比/复制/保序测试共用）。
    fn set_file_id(app: &mut FreemindApp, id: crate::model::NodeId, file_id: &str) {
        app.map.find_mut(id).unwrap().file_id = Some(file_id.to_string());
    }

    /// 测试辅助：构造单键按下事件（T16 快捷键测试）。
    fn key_event(key: eframe::egui::Key) -> eframe::egui::Event {
        eframe::egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: eframe::egui::Modifiers::default(),
        }
    }

    /// 测试辅助：注入一帧输入事件并调用全局快捷键处理（T16）。
    fn run_shortcuts(
        app: &mut FreemindApp,
        ctx: &Context,
        events: Vec<eframe::egui::Event>,
        modifiers: eframe::egui::Modifiers,
    ) {
        let raw = eframe::egui::RawInput {
            events,
            modifiers,
            focused: true,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| app.handle_shortcuts(ctx));
    }

    fn t15_dir(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t15-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 列出测试备份目录下的 .mm 文件（忽略 locks 子目录与 .meta 元数据）。
    fn backup_mm_files(dir: &std::path::Path) -> Vec<PathBuf> {
        let Ok(rd) = std::fs::read_dir(dir.join("backups")) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("mm"))
            .collect();
        files.sort();
        files
    }

    #[test]
    fn t15_替换失败保留旧内容并清理临时文件() {
        let dir = t15_dir("replace-fail");
        let target = dir.join("demo.mm");
        // 目标位置被目录占据时 rename 一定失败，用来模拟“替换失败”。
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("keep.txt"), b"old-content").unwrap();
        assert!(write_file_atomic(&target, b"NEW").is_err());
        assert!(target.is_dir());
        assert_eq!(
            std::fs::read(target.join("keep.txt")).unwrap(),
            b"old-content"
        );
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "失败后应清理临时文件"
        );
        std::fs::remove_dir_all(&target).unwrap();
        write_file_atomic(&target, b"NEW").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"NEW");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn t15_替换权限被占用时旧文件不被直接覆盖且可重试() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_WRITE: u32 = 0x2;
        let dir = t15_dir("replace-locked");
        let target = dir.join("demo.mm");
        write_file_atomic(&target, b"OLD").unwrap();
        // 打开的句柄允许读写但不允许删除/改名，使 rename 替换失败。
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&target)
            .unwrap();
        let res = write_file_atomic(&target, b"NEW");
        assert!(res.is_err(), "目标被占用时替换应失败");
        drop(held);
        assert_eq!(std::fs::read(&target).unwrap(), b"OLD");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "失败后应清理临时文件"
        );
        write_file_atomic(&target, b"NEW").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"NEW");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[allow(clippy::permissions_set_readonly_false)] // Windows 测试中用于恢复只读属性，不涉及 Unix 权限放宽
    #[test]
    fn t15_只读目标失败后保持原文件且可重试() {
        let dir = t15_dir("readonly");
        let target = dir.join("demo.mm");
        write_file_atomic(&target, b"OLD").unwrap();
        let mut perms = std::fs::metadata(&target).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&target, perms).unwrap();
        let res = write_file_atomic(&target, b"NEW");
        assert!(res.is_err(), "只读目标应替换失败");
        assert_eq!(std::fs::read(&target).unwrap(), b"OLD");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "失败后应清理临时文件"
        );
        let mut perms = std::fs::metadata(&target).unwrap().permissions();
        perms.set_readonly(false);
        std::fs::set_permissions(&target, perms).unwrap();
        write_file_atomic(&target, b"NEW").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"NEW");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t15_写入失败保持脏状态并可重试() {
        let ctx = Context::default();
        let dir = t15_dir("save-fail");
        let mut app = test_app();
        let missing = dir.join("不存在的目录").join("demo.mm");
        app.file_path = Some(missing.clone());
        app.map.root.text = "待保存内容".into();
        app.dirty = true;
        assert!(!app.save_document(&ctx));
        assert!(app.dirty, "写入失败后必须保持未保存状态");
        assert!(app.pending_save.is_none());
        assert!(app.status.contains("写入失败"));
        assert!(!missing.exists());
        let ok_path = dir.join("demo.mm");
        app.file_path = Some(ok_path.clone());
        assert!(app.save_document(&ctx));
        assert!(!app.dirty);
        assert!(app.status.contains("已保存"));
        let saved = std::fs::read_to_string(&ok_path).unwrap();
        assert!(saved.contains("待保存内容"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t15_切换文件保留旧文件并加载新文件() {
        let ctx = Context::default();
        let dir = t15_dir("switch");
        let a = dir.join("a.mm");
        let b = dir.join("b.mm");
        let a_xml = r#"<map version="1.0.1"><node TEXT="旧文件"/></map>"#;
        let b_xml = r#"<map version="1.0.1"><node TEXT="新文件"/></map>"#;
        write_file_atomic(&a, a_xml.as_bytes()).unwrap();
        write_file_atomic(&b, b_xml.as_bytes()).unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.file_path = Some(a.clone());
        app.map.root.text = "未保存修改".into();
        app.dirty = true;
        app.open_path_with_backup(&b, &ctx);
        // 切换文件不修改两个磁盘文件；新文件加载成功
        assert_eq!(std::fs::read_to_string(&a).unwrap(), a_xml);
        assert_eq!(std::fs::read_to_string(&b).unwrap(), b_xml);
        assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
        assert_eq!(app.map.root.text, "新文件");
        assert!(!app.dirty);
        // 切换前备份未保存内容；备份目录通过 backup_root 指向可写测试目录
        let marker = "旧内容备份到 ";
        let start = app.status.find(marker).expect("切换时应提示旧内容备份路径") + marker.len();
        let backup_path = PathBuf::from(app.status[start..].trim_end_matches('）'));
        assert!(backup_path.starts_with(dir.join("backups")));
        let backup_xml = std::fs::read_to_string(&backup_path).expect("备份文件应可读");
        assert!(backup_xml.contains("未保存修改"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t15_临时文件名可识别() {
        let dir = t15_dir("temp-name");
        let target = dir.join("demo.mm");
        let tmp = atomic_temp_path(&target);
        let name = tmp
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        assert_eq!(tmp.parent(), Some(dir.as_path()));
        assert!(
            name.starts_with(".demo.mm.tmp-"),
            "临时文件名应可识别：{name}"
        );
        assert!(
            name.contains(&format!("-{}-", std::process::id())),
            "临时文件名应带进程号：{name}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t15_关闭取消与保存失败都不会关闭窗口() {
        let ctx = Context::default();
        let dir = t15_dir("close-cancel");
        let path = dir.join("demo.mm");
        let original = r#"<map version="1.0.1"><node TEXT="磁盘原内容"/></map>"#;
        write_file_atomic(&path, original.as_bytes()).unwrap();
        let mut app = test_app();
        app.file_path = Some(path.clone());
        app.map.root.text = "未保存修改".into();
        app.dirty = true;

        // 取消退出：窗口保持打开，脏状态与磁盘文件不变
        app.show_close_dialog = true;
        app.cancel_close_dialog(&ctx);
        assert!(!app.show_close_dialog);
        assert!(!app.allow_close);
        assert!(app.dirty);
        assert_eq!(app.status, "已取消退出，未保存修改仍在");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);

        // 保存并退出但写入失败：窗口不关闭，仍保持脏状态
        app.file_path = Some(dir.join("不存在的目录").join("demo.mm"));
        app.show_close_dialog = true;
        assert!(!app.close_after_save(&ctx));
        assert!(!app.allow_close);
        assert!(app.show_close_dialog);
        assert!(app.dirty);
        assert!(app.status.contains("写入失败"));

        // 改到有效路径后保存并退出成功
        app.file_path = Some(path.clone());
        assert!(app.close_after_save(&ctx));
        assert!(app.allow_close);
        assert!(!app.show_close_dialog);
        assert!(!app.dirty);
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("未保存修改"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t13_时间格式化为utc() {
        let at = |secs: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        assert_eq!(format_system_time_utc(at(0)), "1970-01-01 00:00:00 UTC");
        assert_eq!(
            format_system_time_utc(at(1_700_000_000)),
            "2023-11-14 22:13:20 UTC"
        );
        assert_eq!(
            format_system_time_utc(at(1_709_164_800)),
            "2024-02-29 00:00:00 UTC"
        );
    }

    #[test]
    fn t13_草稿扫描区分已命名未命名与旧备份() {
        let ctx = Context::default();
        let dir = t15_dir("draft-sources");
        let backups = dir.join("backups");
        let named_path = dir.join("named.mm");
        let mut writer = test_app();
        writer.backup_root = Some(backups.clone());
        writer.file_path = Some(named_path.clone());
        writer.map.root.text = "命名草稿根".into();
        writer.dirty = true;
        let named_backup = writer.backup_current(&ctx).unwrap();

        let mut unnamed = test_app();
        unnamed.backup_root = Some(backups.clone());
        unnamed.map.root.text = "未命名草稿根".into();
        unnamed.dirty = true;
        let unnamed_backup = unnamed.backup_current(&ctx).unwrap();
        assert_ne!(named_backup, unnamed_backup);

        // 旧版备份没有元数据，仍应被列出，来源标记为未知
        let legacy = backups.join("autosave.mm");
        std::fs::write(
            &legacy,
            r#"<map version="1.0.1"><node TEXT="旧备份根"/></map>"#,
        )
        .unwrap();

        let entries = writer.scan_drafts();
        assert_eq!(entries.len(), 3);
        let named_entry = entries
            .iter()
            .find(|e| e.path == named_backup)
            .expect("应列出已命名文档草稿");
        assert_eq!(named_entry.source, DraftSource::Named(named_path.clone()));
        assert_eq!(named_entry.source.short_label(), "named.mm");
        assert!(named_entry.source_label().contains("named.mm"));
        assert!(named_entry.preview.contains("命名草稿根"));
        assert!(named_entry.valid);
        assert_eq!(named_entry.nodes, 1);
        assert!(named_entry.modified_label.ends_with("UTC"));
        let unnamed_entry = entries
            .iter()
            .find(|e| e.path == unnamed_backup)
            .expect("应列出未命名文档草稿");
        assert_eq!(unnamed_entry.source, DraftSource::Unnamed);
        assert_eq!(unnamed_entry.source.short_label(), "未命名文档");
        assert!(unnamed_entry.preview.contains("未命名草稿根"));
        let legacy_entry = entries
            .iter()
            .find(|e| e.path == legacy)
            .expect("应列出旧备份");
        assert_eq!(legacy_entry.source, DraftSource::Unknown);
        assert!(legacy_entry.source.detail_label().contains("旧备份"));
        assert!(legacy_entry.preview.contains("旧备份根"));
        // 元数据文件本身不会作为草稿被列出
        assert!(backup_meta_path(&named_backup).exists());
        assert_eq!(entries.iter().filter(|e| e.valid).count(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t13_启动列出草稿并按副本恢复不覆盖原文件() {
        let ctx = Context::default();
        let dir = t15_dir("draft-restore");
        let backups = dir.join("backups");
        let original = dir.join("original.mm");
        let original_xml = r#"<map version="1.0.1"><node TEXT="原文件内容" ID="ID_root"/></map>"#;
        write_file_atomic(&original, original_xml.as_bytes()).unwrap();

        let mut writer = test_app();
        writer.backup_root = Some(backups.clone());
        writer.file_path = Some(original.clone());
        writer.map.root.text = "未保存草稿根".into();
        writer.dirty = true;
        let draft = writer.backup_current(&ctx).unwrap();
        let draft_before = std::fs::read(&draft).unwrap();
        let original_before = std::fs::read(&original).unwrap();

        // 模拟重启：新实例启动时扫描备份目录并列出草稿
        let mut app = test_app();
        app.backup_root = Some(backups.clone());
        assert!(app.draft_recovery.is_none());
        app.check_startup_drafts();
        {
            let rec = app.draft_recovery.as_ref().expect("启动时应发现草稿");
            assert_eq!(rec.entries.len(), 1);
            assert_eq!(rec.selected, 0);
            let entry = &rec.entries[0];
            assert_eq!(entry.path, draft);
            assert_eq!(entry.source, DraftSource::Named(original.clone()));
            assert!(entry.valid);
            assert!(entry.preview.contains("未保存草稿根"));
            assert!(entry.modified_label.ends_with("UTC"));
            assert_eq!(entry.nodes, 1);
        }
        assert!(app.restore_draft(0, &ctx));
        assert!(app.draft_recovery.is_none());
        assert!(app.dirty, "恢复副本应为未保存状态");
        assert!(app.file_path.is_none(), "恢复副本不应绑定原文件路径");
        assert_eq!(app.map.root.text, "未保存草稿根");
        assert_eq!(app.selected, Some(app.map.root.id));
        assert!(app.status.contains("按副本恢复"));
        // 原文件与草稿文件均未被修改
        assert_eq!(std::fs::read(&original).unwrap(), original_before);
        assert_eq!(std::fs::read(&draft).unwrap(), draft_before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t13_损坏草稿拒绝恢复且不删除备份() {
        let ctx = Context::default();
        let dir = t15_dir("draft-corrupt");
        let backups = dir.join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        let bad = backups.join("backup-bad.mm");
        std::fs::write(&bad, b"<map version=\"1.0.1\"><node TEXT=\"broken").unwrap();
        let mut app = test_app();
        app.backup_root = Some(backups.clone());
        let before_map = mm::to_xml(&app.map).unwrap();
        app.check_startup_drafts();
        {
            let rec = app.draft_recovery.as_ref().expect("损坏备份也应列出");
            assert_eq!(rec.entries.len(), 1);
            assert!(!rec.entries[0].valid);
            assert!(rec.entries[0].preview.contains("无法解析"));
        }
        assert!(!app.restore_draft(0, &ctx));
        assert!(app.draft_recovery.is_some(), "失败后恢复窗口应保留");
        assert!(app.status.contains("备份文件保留"));
        assert!(bad.exists(), "拒绝恢复不得删除备份文件");
        assert_eq!(mm::to_xml(&app.map).unwrap(), before_map);
        app.dismiss_draft_recovery();
        assert!(app.draft_recovery.is_none());
        assert!(bad.exists(), "稍后处理不得删除备份文件");
        // 本进程内已扫描过，关闭窗口后不会再次弹出
        app.check_startup_drafts();
        assert!(app.draft_recovery.is_none());
        // 用户可手动从“文件 → 恢复草稿…”重新打开恢复窗口
        assert!(app.reopen_draft_recovery());
        assert!(app.draft_recovery.is_some());
        app.dismiss_draft_recovery();
        assert!(bad.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t13_恢复前备份当前未保存修改() {
        let ctx = Context::default();
        let dir = t15_dir("draft-safety");
        let backups = dir.join("backups");
        let mut writer = test_app();
        writer.backup_root = Some(backups.clone());
        writer.map.root.text = "草稿内容".into();
        writer.dirty = true;
        let draft = writer.backup_current(&ctx).unwrap();
        let draft_before = std::fs::read(&draft).unwrap();

        let mut app = test_app();
        app.backup_root = Some(backups.clone());
        let current = dir.join("current.mm");
        app.file_path = Some(current.clone());
        app.map.root.text = "当前未保存修改".into();
        app.dirty = true;
        app.check_startup_drafts();
        assert!(app.draft_recovery.is_some());
        let mm_count_before = std::fs::read_dir(&backups)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("mm"))
            .count();
        assert!(app.restore_draft(0, &ctx));
        let mm_files: Vec<_> = std::fs::read_dir(&backups)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("mm"))
            .collect();
        assert_eq!(mm_files.len(), mm_count_before + 1);
        let safety = mm_files
            .iter()
            .find(|p| **p != draft)
            .expect("应生成恢复前的安全备份");
        let safety_xml = std::fs::read_to_string(safety).unwrap();
        assert!(safety_xml.contains("当前未保存修改"));
        assert!(app.status.contains("恢复前的未保存修改已备份到"));
        assert_eq!(app.map.root.text, "草稿内容");
        assert!(!current.exists(), "安全备份不应写入原文档路径");
        assert_eq!(std::fs::read(&draft).unwrap(), draft_before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t12_外部改写时保存被拦截并可重新加载() {
        let ctx = Context::default();
        let dir = t15_dir("t12-changed");
        let path = dir.join("demo.mm");
        let original = r#"<map version="1.0.1"><node TEXT="原始内容" ID="ID_root"/></map>"#;
        write_file_atomic(&path, original.as_bytes()).unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        assert!(app.load_file(&path, &ctx));
        assert!(!app.dirty);
        assert!(app.disk_state.is_some());
        assert!(app.doc_lock.is_some());
        assert!(!app.other_instance);

        // 当前文档有未保存修改；同时外部把文件改写成新内容
        app.map.root.text = "我的未保存修改".into();
        app.dirty = true;
        let external = r#"<map version="1.0.1"><node TEXT="外部新内容" ID="ID_root"/></map>"#;
        write_file_atomic(&path, external.as_bytes()).unwrap();

        // 保存被拦截，外部文件不被覆盖
        assert!(!app.save_document(&ctx));
        assert!(app.pending_save.is_none());
        {
            let conflict = app.pending_conflict.as_ref().expect("应进入保存冲突状态");
            assert!(conflict.changed, "应检测到内容变化");
            assert!(!conflict.deleted);
            assert!(!conflict.other_instance);
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
        assert!(app.dirty);

        // 取消：不写入、脏状态保留
        app.cancel_conflict(&ctx);
        assert!(app.pending_conflict.is_none());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), external);
        assert!(app.dirty);

        // 再次保存仍被拦截；选择重新加载：先备份未保存修改，再载入外部内容
        assert!(!app.save_document(&ctx));
        assert!(app.pending_conflict.is_some());
        let backups_before = backup_mm_files(&dir).len();
        assert!(app.reload_conflicted_file(&ctx));
        let backups_after = backup_mm_files(&dir);
        assert_eq!(backups_after.len(), backups_before + 1);
        assert!(app.pending_conflict.is_none());
        assert!(!app.dirty);
        assert_eq!(app.map.root.text, "外部新内容");
        assert!(app.status.contains("重载前的未保存修改已备份到"));
        let backup = backups_after.last().unwrap();
        assert!(std::fs::read_to_string(backup)
            .unwrap()
            .contains("我的未保存修改"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), external);

        // 重载后基线更新，再次编辑保存成功
        app.map.root.text = "重载后修改".into();
        app.dirty = true;
        assert!(app.save_document(&ctx));
        assert!(!app.dirty);
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("重载后修改"));
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t12_外部删除时保存被拦截且不重建() {
        let ctx = Context::default();
        let dir = t15_dir("t12-deleted");
        let path = dir.join("demo.mm");
        let original = r#"<map version="1.0.1"><node TEXT="原始内容"/></map>"#;
        write_file_atomic(&path, original.as_bytes()).unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        assert!(app.load_file(&path, &ctx));
        app.map.root.text = "未保存修改".into();
        app.dirty = true;
        std::fs::remove_file(&path).unwrap();

        assert!(!app.save_document(&ctx));
        {
            let conflict = app.pending_conflict.as_ref().expect("应进入保存冲突状态");
            assert!(conflict.deleted);
            assert!(!conflict.changed);
            assert!(!conflict.other_instance);
        }
        assert!(!path.exists(), "确认前不得重建原文件");
        assert!(app.dirty);

        // 删除场景不能重新加载，冲突窗口与当前文档保留
        assert!(!app.reload_conflicted_file(&ctx));
        assert!(app.pending_conflict.is_some());
        assert!(!path.exists());
        app.cancel_conflict(&ctx);
        assert!(!path.exists());

        // 模拟冲突窗口“另存为…”选中新路径后的写入：新文件成功，原路径保持删除
        let copy = dir.join("copy.mm");
        assert!(app.save_as_path(&copy, &ctx));
        assert!(std::fs::read_to_string(&copy)
            .unwrap()
            .contains("未保存修改"));
        assert!(!path.exists());
        assert_eq!(app.file_path.as_deref(), Some(copy.as_path()));
        assert!(!app.dirty);
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t12_第二实例编辑时拦截且释放锁后可保存() {
        let ctx = Context::default();
        let dir = t15_dir("t12-lock");
        let backup_root = dir.join("backups");
        let path = dir.join("demo.mm");
        let xml = r#"<map version="1.0.1"><node TEXT="原始内容"/></map>"#;
        write_file_atomic(&path, xml.as_bytes()).unwrap();

        let mut first = test_app();
        first.backup_root = Some(backup_root.clone());
        assert!(first.load_file(&path, &ctx));
        assert!(first.doc_lock.is_some());
        assert!(!first.other_instance);

        let mut second = test_app();
        second.backup_root = Some(backup_root.clone());
        assert!(second.load_file(&path, &ctx));
        assert!(second.other_instance, "第二实例应检测到文件被占用");
        assert!(second.doc_lock.is_none());
        assert!(second.status.contains("另一实例正在编辑"));

        second.map.root.text = "第二实例修改".into();
        second.dirty = true;
        assert!(!second.save_document(&ctx));
        {
            let conflict = second
                .pending_conflict
                .as_ref()
                .expect("应进入保存冲突状态");
            assert!(conflict.other_instance);
            assert!(!conflict.changed);
            assert!(!conflict.deleted);
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), xml);
        assert!(second.dirty);
        second.cancel_conflict(&ctx);

        // 第一实例仍持有锁 → 再次保存仍被拦截
        assert!(!second.save_document(&ctx));
        assert!(second.pending_conflict.is_some());
        second.cancel_conflict(&ctx);

        // 第一实例退出释放锁：第二实例重新获取锁并成功保存
        first.reset_transient_state();
        assert!(second.save_document(&ctx));
        assert!(second.doc_lock.is_some());
        assert!(!second.other_instance);
        assert!(!second.dirty);
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("第二实例修改"));
        second.reset_transient_state();
        drop(first);
        drop(second);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t12_同路径再次打开沿用当前文档() {
        let ctx = Context::default();
        let dir = t15_dir("t12-reuse");
        let path = dir.join("demo.mm");
        let xml = r#"<map version="1.0.1"><node TEXT="磁盘内容"/></map>"#;
        write_file_atomic(&path, xml.as_bytes()).unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        assert!(app.load_file(&path, &ctx));
        app.map.root.text = "我的修改".into();
        app.dirty = true;
        let before = backup_mm_files(&dir).len();
        app.open_path_with_backup(&path, &ctx);
        assert_eq!(app.map.root.text, "我的修改", "同路径打开应沿用当前文档");
        assert!(app.dirty);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), xml);
        assert_eq!(backup_mm_files(&dir).len(), before);
        assert!(app.status.contains("沿用当前文档"));
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t08_ctrl点选与shift同父连续选择及单选恢复() {
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        let d = app.map.add_child(root, "D", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();

        app.select_only(b);
        assert_eq!(app.selected_ids(), vec![b]);

        // Ctrl 增加/移除；新增节点成为主选区
        app.toggle_select_node(d);
        let ids = app.selected_ids();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&b) && ids.contains(&d));
        assert_eq!(app.selected, Some(d));
        app.toggle_select_node(b);
        assert_eq!(app.selected_ids(), vec![d]);

        // Ctrl 移除主选区后，剩余选区节点成为主选区
        app.toggle_select_node(a);
        assert_eq!(app.selected, Some(a));
        app.toggle_select_node(a);
        assert_eq!(app.selected_ids(), vec![d]);
        assert_eq!(app.selected, Some(d));

        // Ctrl 取消最后一个节点后选区为空
        app.toggle_select_node(d);
        assert!(app.selected_ids().is_empty());
        assert!(app.selected.is_none());

        // Shift 选择同父连续节点
        app.select_only(b);
        app.select_range_to(d);
        let ids = app.selected_ids();
        assert_eq!(app.selected, Some(d));
        assert_eq!(ids.len(), 3);
        assert!(ids.contains(&b) && ids.contains(&c) && ids.contains(&d));

        // 同一锚点继续 Shift，范围收缩为 A..B
        app.select_range_to(a);
        let ids = app.selected_ids();
        assert_eq!(app.selected, Some(a));
        assert!(ids.contains(&a) && ids.contains(&b) && !ids.contains(&d));
        assert_eq!(ids.len(), 2);

        // Shift 跨父节点退化为单选
        app.select_only(b);
        app.select_range_to(a1);
        assert_eq!(app.selected_ids(), vec![a1]);

        // 根节点没有同父兄弟，Shift 到根也退化为单选
        app.select_only(root);
        app.select_range_to(b);
        assert_eq!(app.selected_ids(), vec![b]);
    }

    #[test]
    fn t08_多选时普通编辑仍作用于主选区() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        app.select_only(a);
        app.toggle_select_node(b); // 多选，主选区 B
        assert_eq!(app.selected_ids().len(), 2);
        app.edit_node(b, &ctx);
        assert_eq!(app.editing.as_ref().map(|e| e.id), Some(b));
        assert_eq!(app.selected, Some(b));
        assert_eq!(app.selected_ids().len(), 2, "编辑主节点不应破坏多选");
        app.cancel_edit(&ctx);
        assert_eq!(app.selected_ids().len(), 2);
        assert_eq!(app.selected, Some(b));

        // Tab 新建子节点仍作用于主选区，并自然转到新节点单选
        app.add_child_node(&ctx);
        let new_id = app.editing.as_ref().expect("应进入新节点编辑").id;
        assert_eq!(app.map.parent_of(new_id), Some(b));
        app.editing.as_mut().unwrap().buf = "新子".into();
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(new_id).unwrap().text, "新子");
        assert_eq!(app.selected_ids(), vec![new_id]);
    }

    #[test]
    fn t09_批量删除只删最上层且只产生一次撤销() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let _b1 = app.map.add_child(b, "B1", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        let d = app.map.add_child(root, "D", None).unwrap();

        // 只选根节点时无删除、无撤销
        app.select_only(root);
        app.delete_selected(&ctx);
        assert!(app.undo.is_empty());
        assert!(app.map.find(root).is_some());
        assert!(app.status.contains("根节点不能删除"));

        // 根 + A + A1 + B + C：根忽略，A1 被祖先 A 覆盖，只删除 A/B/C
        app.select_only(a);
        app.toggle_select_node(a1);
        app.toggle_select_node(b);
        app.toggle_select_node(c);
        app.toggle_select_node(root);
        app.delete_selected(&ctx);
        assert_eq!(app.undo.len(), 1, "批量删除只应产生一次撤销记录");
        assert!(app.map.find(root).is_some(), "根节点不能被删除");
        assert_eq!(app.map.root.children.len(), 1);
        assert_eq!(app.map.root.children[0].id, d);
        assert!(app.map.find(a).is_none());
        assert!(app.map.find(a1).is_none());
        assert!(app.map.find(b).is_none());
        assert!(app.map.find(c).is_none());
        assert!(app.status.contains("已删除 3 个节点"));

        // 一次撤销恢复整棵树
        app.do_undo(&ctx);
        assert!(app.undo.is_empty());
        assert_eq!(app.map.root.children.len(), 4);
        assert!(app.map.find(a1).is_some());
        assert!(app.map.find(b).is_some());
    }

    #[test]
    fn t09_批量改色只产生一次撤销并保留其他节点() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        app.map.find_mut(c).unwrap().background = Some("#123456".into());
        app.select_only(a);
        app.toggle_select_node(b);
        app.set_selected_background(Some("#ffcc00"), &ctx);
        assert_eq!(
            app.map.find(a).unwrap().background.as_deref(),
            Some("#ffcc00")
        );
        assert_eq!(
            app.map.find(b).unwrap().background.as_deref(),
            Some("#ffcc00")
        );
        assert_eq!(
            app.map.find(c).unwrap().background.as_deref(),
            Some("#123456")
        );
        assert_eq!(app.undo.len(), 1);
        assert_eq!(app.selected_ids().len(), 2, "批量改色应保留多选");
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().background, None);
        assert_eq!(app.map.find(b).unwrap().background, None);
        assert_eq!(
            app.map.find(c).unwrap().background.as_deref(),
            Some("#123456")
        );
        assert!(app.undo.is_empty());
    }

    #[test]
    fn t32_节点外观修改与一键重置可撤销() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        {
            let node = app.map.find_mut(a).unwrap();
            node.icons = vec!["idea".into(), "custom-x".into()];
            node.link = Some("https://example.com".into());
            node.note = Some("备注".into());
            node.attributes.push(("k".into(), "v".into()));
        }
        app.update_node_look(a, "测试外观", &ctx, |n| {
            n.style = Some("bubble".into());
            n.color = Some("#112233".into());
            n.background = Some("#eef2ff".into());
            n.max_width = Some(160.0);
            n.wrap = Some(false);
            n.padding_x = Some(18.0);
            n.padding_y = Some(9.0);
            n.border_color = Some("#ff0000".into());
            n.border_width = Some(2.5);
            n.border_dash = Some("DASHES".into());
            n.font = Some(crate::model::NodeFont {
                name: Some("Microsoft YaHei".into()),
                size: Some(16.0),
                bold: true,
                italic: true,
            });
            n.cloud = Some("#60a5fa".into());
            n.cloud_shape = Some("STAR".into());
            n.edge = Some(crate::model::EdgeStyle {
                color: Some("#00aa00".into()),
                style: Some("horizontal".into()),
                width: Some(3.0),
                dash: Some("DASHES".into()),
            });
        });
        assert_eq!(app.undo.len(), 1, "同一帧外观修改合并为一条撤销记录");
        app.reset_node_appearance(a, &ctx);
        assert_eq!(app.undo.len(), 2);
        {
            let n = app.map.find(a).unwrap();
            assert_eq!(n.style, None);
            assert_eq!(n.color, None);
            assert_eq!(n.background, None);
            assert_eq!(n.max_width, None);
            assert_eq!(n.wrap, None);
            assert_eq!(n.padding_x, None);
            assert_eq!(n.padding_y, None);
            assert_eq!(n.border_color, None);
            assert_eq!(n.border_width, None);
            assert_eq!(n.border_dash, None);
            assert_eq!(n.font, None);
            assert_eq!(n.cloud, None);
            assert_eq!(n.cloud_shape, None);
            assert_eq!(n.edge, None);
            // 一键重置只清外观，不动内容、链接、备注、属性、图标与顺序
            assert_eq!(n.text, "A");
            assert_eq!(n.link.as_deref(), Some("https://example.com"));
            assert_eq!(n.note.as_deref(), Some("备注"));
            assert_eq!(n.attributes, vec![("k".to_string(), "v".to_string())]);
            assert_eq!(n.icons, vec!["idea".to_string(), "custom-x".to_string()]);
        }
        // 撤销恢复全部外观字段；重做再次清空
        app.do_undo(&ctx);
        {
            let n = app.map.find(a).unwrap();
            assert_eq!(n.style.as_deref(), Some("bubble"));
            assert_eq!(n.max_width, Some(160.0));
            assert_eq!(n.wrap, Some(false));
            assert_eq!(n.padding_x, Some(18.0));
            assert_eq!(n.padding_y, Some(9.0));
            assert_eq!(n.border_color.as_deref(), Some("#ff0000"));
            assert_eq!(n.border_width, Some(2.5));
            assert_eq!(n.border_dash.as_deref(), Some("DASHES"));
            assert_eq!(
                n.font.as_ref().and_then(|f| f.name.as_deref()),
                Some("Microsoft YaHei")
            );
            assert_eq!(n.cloud.as_deref(), Some("#60a5fa"));
            assert_eq!(n.cloud_shape.as_deref(), Some("STAR"));
            assert_eq!(
                n.edge.as_ref().and_then(|e| e.style.as_deref()),
                Some("horizontal")
            );
            assert_eq!(
                n.edge.as_ref().and_then(|e| e.dash.as_deref()),
                Some("DASHES")
            );
        }
        app.do_redo(&ctx);
        assert_eq!(app.map.find(a).unwrap().style, None);
    }

    /// 构造带完整外观与内容字段的节点，供 T33 格式刷测试使用。
    fn styled_style_node(app: &mut FreemindApp, id: NodeId) {
        let node = app.map.find_mut(id).unwrap();
        node.style = Some("bubble".into());
        node.color = Some("#112233".into());
        node.background = Some("#eef2ff".into());
        node.max_width = Some(160.0);
        node.wrap = Some(false);
        node.padding_x = Some(18.0);
        node.padding_y = Some(9.0);
        node.border_color = Some("#ff0000".into());
        node.border_width = Some(2.5);
        node.border_dash = Some("DASHES".into());
        node.font = Some(NodeFont {
            name: Some("Microsoft YaHei".into()),
            size: Some(16.0),
            bold: true,
            italic: true,
        });
        node.cloud = Some("#60a5fa".into());
        node.cloud_shape = Some("STAR".into());
        node.edge = Some(EdgeStyle {
            color: Some("#00aa00".into()),
            style: Some("horizontal".into()),
            width: Some(3.0),
            dash: Some("DASHES".into()),
        });
    }

    #[test]
    fn t33_格式刷复制套用按层级与批量清除均一步撤销且不改内容() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "来源", None).unwrap();
        let b = app.map.add_child(root, "目标B", None).unwrap();
        let c = app.map.add_child(root, "目标C", None).unwrap();
        let a1 = app.map.add_child(a, "来源子节点", None).unwrap();
        let b1 = app.map.add_child(b, "目标B子节点", None).unwrap();
        styled_style_node(&mut app, a);
        app.map.find_mut(b).unwrap().background = Some("#ffffff".into());
        app.map.find_mut(c).unwrap().text = "保留文字".into();
        app.map.find_mut(c).unwrap().link = Some("https://example.com/c".into());
        app.map.find_mut(c).unwrap().note = Some("保留备注".into());
        app.map.find_mut(c).unwrap().note_html = Some("<html><body>保留备注</body></html>".into());
        app.map.find_mut(c).unwrap().icons = vec!["idea".into(), "custom-x".into()];
        app.map.find_mut(c).unwrap().attributes = vec![("键".into(), "值".into())];
        app.time_baseline = app.map.clone();
        // 来源与未选中节点使用旧时间戳，便于验证只更新时间戳真正变化的节点。
        for id in [root, a, b, c, a1, b1] {
            if let Some(n) = app.map.find_mut(id) {
                n.created = Some("100".into());
                n.modified = Some("200".into());
            }
        }
        app.time_baseline = app.map.clone();

        // 1) 复制样式：不修改文档、不产生撤销；只读下也允许。
        app.prefs.read_only = true;
        app.select_only(a);
        assert!(app.copy_node_style(a, &ctx));
        assert!(app.style_brush.is_some());
        assert!(app.undo.is_empty());
        app.prefs.read_only = false;
        assert_eq!(app.style_brush_targets(false), vec![a]);

        // 2) 套用到明确选区（b、c），一次撤销；a 自己未被修改。
        app.select_only(b);
        app.toggle_select_node(c);
        // 选区不含来源 a，也不含未选中的 a1/b1/root。
        let mut targets = app.style_brush_targets(false);
        targets.sort();
        assert_eq!(targets, vec![b, c]);
        assert_eq!(app.apply_style_to_selected(&ctx, false), 2);
        assert_eq!(app.undo.len(), 1, "一次批量套用只产生一条撤销记录");
        let source_appearance = NodeAppearance::capture(app.map.find(a).unwrap());
        for id in [b, c] {
            assert_eq!(
                NodeAppearance::capture(app.map.find(id).unwrap()),
                source_appearance,
                "目标节点外观应与来源完全一致（包括覆盖旧样式）"
            );
        }
        // 内容、链接、备注、富文本、属性、图标、创建时间不变；修改时间更新。
        {
            let n = app.map.find(c).unwrap();
            assert_eq!(n.text, "保留文字");
            assert_eq!(n.link.as_deref(), Some("https://example.com/c"));
            assert_eq!(n.note.as_deref(), Some("保留备注"));
            assert_eq!(
                n.note_html.as_deref(),
                Some("<html><body>保留备注</body></html>")
            );
            assert_eq!(n.attributes, vec![("键".to_string(), "值".to_string())]);
            assert_eq!(n.icons, vec!["idea".to_string(), "custom-x".to_string()]);
            assert_eq!(n.created.as_deref(), Some("100"));
            assert_ne!(
                n.modified.as_deref(),
                Some("200"),
                "外观修改应更新 MODIFIED"
            );
        }
        // 未选中节点与来源的时间戳/外观保持不变。
        for id in [root, a, a1, b1] {
            let n = app.map.find(id).unwrap();
            assert_eq!(n.modified.as_deref(), Some("200"), "未编辑节点不应更新时间");
        }
        assert_eq!(app.map.find(a1).unwrap().background, None);
        assert_eq!(app.map.find(b1).unwrap().background, None);
        // 撤销恢复 b/c 的旧外观与时间戳；来源不变。
        app.do_undo(&ctx);
        assert_eq!(
            app.map.find(b).unwrap().background.as_deref(),
            Some("#ffffff")
        );
        assert_eq!(app.map.find(c).unwrap().style, None);
        assert_eq!(app.map.find(c).unwrap().modified.as_deref(), Some("200"));
        assert_eq!(app.map.find(b).unwrap().modified.as_deref(), Some("200"));
        app.do_redo(&ctx);
        assert_eq!(app.map.find(b).unwrap().style.as_deref(), Some("bubble"));

        // 3) 按层级套用：只作用于选中节点中与来源同层（depth=1）的节点。
        app.select_only(root);
        app.toggle_select_node(c);
        app.toggle_select_node(b1);
        // root=0、c=1、b1=2；来源 a 为第 1 层（depth=1）。
        assert_eq!(app.style_brush_targets(true), vec![c]);
        let undo_before = app.undo.len();
        // c 已与来源一致，因此没有真实变化：不写撤销、不改时间。
        assert_eq!(app.apply_style_to_selected(&ctx, true), 0);
        assert_eq!(app.undo.len(), undo_before);
        // 让 c 的外观不同再测试真实变化。
        app.map.find_mut(c).unwrap().background = Some("#123456".into());
        let c_before = NodeAppearance::capture(app.map.find(c).unwrap());
        app.time_baseline = app.map.clone();
        app.select_only(root);
        app.toggle_select_node(c);
        app.toggle_select_node(b1);
        assert_eq!(app.apply_style_to_selected(&ctx, true), 1);
        assert_eq!(app.undo.len(), undo_before + 1);
        assert_ne!(NodeAppearance::capture(app.map.find(c).unwrap()), c_before);
        assert_eq!(
            NodeAppearance::capture(app.map.find(c).unwrap()),
            source_appearance
        );
        assert_eq!(
            app.map.find(root).unwrap().style,
            None,
            "根节点层级不同不应被套用"
        );
        assert_eq!(
            app.map.find(b1).unwrap().style,
            None,
            "后代层级不同不应被套用"
        );

        // 4) 批量清除选中外观：只清选中节点，保留内容；一步撤销。
        app.map.find_mut(c).unwrap().link = Some("https://example.com/keep".into());
        app.select_only(b);
        app.toggle_select_node(c);
        let undo_before = app.undo.len();
        assert_eq!(app.clear_selected_appearance(&ctx), 2);
        assert_eq!(app.undo.len(), undo_before + 1);
        for id in [b, c] {
            assert_eq!(
                NodeAppearance::capture(app.map.find(id).unwrap()),
                NodeAppearance::default()
            );
        }
        assert_eq!(app.map.find(c).unwrap().text, "保留文字");
        assert_eq!(
            app.map.find(c).unwrap().link.as_deref(),
            Some("https://example.com/keep")
        );
        assert_eq!(
            app.map.find(c).unwrap().icons,
            vec!["idea".to_string(), "custom-x".to_string()]
        );
        assert_eq!(app.map.find(a).unwrap().style.as_deref(), Some("bubble"));
        app.do_undo(&ctx);
        assert_eq!(app.map.find(b).unwrap().style.as_deref(), Some("bubble"));
        assert_eq!(
            app.map.find(c).unwrap().background.as_deref(),
            Some("#eef2ff")
        );

        // 5) 已清理后再次清除：无变化不写撤销。
        app.select_only(b);
        app.toggle_select_node(c);
        app.clear_selected_appearance(&ctx);
        let undo_before = app.undo.len();
        assert_eq!(app.clear_selected_appearance(&ctx), 0);
        assert_eq!(app.undo.len(), undo_before);
    }

    #[test]
    fn t33_只读阻止格式刷与批量清除且取消格式刷不改文档() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        styled_style_node(&mut app, a);
        app.select_only(a);
        assert!(app.copy_node_style(a, &ctx));
        app.prefs.read_only = true;
        app.select_only(b);
        let before = mm::to_xml(&app.map).unwrap();
        assert_eq!(app.apply_style_to_selected(&ctx, false), 0);
        assert_eq!(app.apply_style_to_selected(&ctx, true), 0);
        assert_eq!(app.clear_selected_appearance(&ctx), 0);
        assert!(app.undo.is_empty(), "只读拒绝不应产生撤销记录");
        assert_eq!(mm::to_xml(&app.map).unwrap(), before, "只读拒绝不应改文档");
        assert!(
            app.status.contains("只读模式"),
            "应告知只读拦截：{}",
            app.status
        );
        // 取消格式刷只清临时状态，不改文档、不产生撤销。
        app.prefs.read_only = false;
        app.clear_style_brush(&ctx);
        assert!(app.style_brush.is_none());
        assert!(app.undo.is_empty());
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        // 无格式刷时套用：提示且不改文档。
        assert_eq!(app.apply_style_to_selected(&ctx, false), 0);
        assert!(app.undo.is_empty());
        // 批量清除没有选中节点时同样不写撤销。
        app.clear_selection();
        assert_eq!(app.clear_selected_appearance(&ctx), 0);
        assert!(app.undo.is_empty());
    }

    #[test]
    fn t34_界面深浅与导图主题分离且自定义主题持久化() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "分支", None).unwrap();
        let _a1 = app.map.add_child(a, "子节点", None).unwrap();
        app.map.find_mut(a).unwrap().created = Some("100".into());
        app.map.find_mut(a).unwrap().modified = Some("200".into());
        app.time_baseline = app.map.clone();
        let before = mm::to_xml(&app.map).unwrap();
        assert!(!app.dirty);
        assert!(app.undo.is_empty());
        let classic = app.style.map_palette();
        // 界面深浅独立：切换界面深浅不改变导图主题调色板。
        app.prefs.theme = ThemeMode::Dark;
        assert_eq!(app.style.map_palette(), classic);
        assert_eq!(app.style.map_theme, MapTheme::Classic);
        app.prefs.theme = ThemeMode::Light;
        assert_eq!(app.style.map_palette(), classic);

        // 切换导图主题：不改文档、不产生撤销、不标记脏、不更新时间戳。
        app.set_map_theme(&ctx, MapTheme::Business);
        assert_eq!(app.style.map_theme, MapTheme::Business);
        assert_eq!(app.prefs.map_theme, MapTheme::Business);
        let business = app.style.map_palette();
        assert_ne!(business, classic);
        assert_eq!(
            business.canvas_bg,
            egui::Color32::from_rgb(0xF8, 0xFA, 0xFC)
        );
        assert_eq!(
            business.branch_color(0),
            egui::Color32::from_rgb(0x2B, 0x6C, 0xB0)
        );
        assert!(app.undo.is_empty());
        assert!(!app.dirty);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert_eq!(app.map.find(a).unwrap().modified.as_deref(), Some("200"));
        // 界面深浅改变后导图主题仍保持不变。
        app.prefs.theme = ThemeMode::Dark;
        assert_eq!(app.style.map_palette(), business);
        app.prefs.theme = ThemeMode::Light;
        assert_eq!(app.style.map_palette(), business);

        // 只读模式下切换导图主题（视图/偏好）允许，且仍不改文档。
        app.prefs.read_only = true;
        app.set_map_theme(&ctx, MapTheme::Print);
        assert_eq!(app.style.map_theme, MapTheme::Print);
        assert_eq!(
            app.style.map_palette().canvas_bg,
            egui::Color32::WHITE,
            "打印主题应为白底"
        );
        assert!(app.undo.is_empty());
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        app.prefs.read_only = false;

        // 自定义主题：背景/根节点/主色进入调色板；其余分支色由主色派生且互不相同。
        app.set_custom_map_colors(
            &ctx,
            egui::Color32::from_rgb(0x10, 0x20, 0x30),
            egui::Color32::from_rgb(0x40, 0x50, 0x60),
            egui::Color32::from_rgb(0xFF, 0x88, 0x00),
        );
        assert_eq!(app.style.map_theme, MapTheme::Custom);
        assert_eq!(app.prefs.map_theme, MapTheme::Custom);
        let custom = app.style.map_palette();
        assert_eq!(custom.canvas_bg, egui::Color32::from_rgb(0x10, 0x20, 0x30));
        assert_eq!(custom.root_fill, egui::Color32::from_rgb(0x40, 0x50, 0x60));
        assert_eq!(
            custom.branch_color(0),
            egui::Color32::from_rgb(0xFF, 0x88, 0x00)
        );
        assert!(custom.dark);
        for i in 1..8 {
            assert_ne!(
                custom.branch_color(i),
                custom.branch_color(0),
                "派生分支色应不同"
            );
        }
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        // 偏好往返保留主题与自定义颜色。
        let text = app.prefs.to_text();
        let back = AppPrefs::from_text(&text);
        assert_eq!(back.map_theme, MapTheme::Custom);
        assert_eq!(back.custom_map_theme, app.prefs.custom_map_theme);
        assert_eq!(back.custom_map_theme.background, "#102030");
        assert_eq!(back.custom_map_theme.root_fill, "#405060");
        assert_eq!(back.custom_map_theme.accent, "#ff8800");
        assert_eq!(back.theme, ThemeMode::Light);

        // 非法/缺失配置回退默认；合法 RGB/HEX 输入规范化。
        let bad = AppPrefs::from_text(
            "map_theme=weird\nmap_custom_bg=not-a-color\nmap_custom_root=#12\nmap_custom_accent=rgb(999,0,0)\n",
        );
        assert_eq!(bad.map_theme, MapTheme::Classic);
        assert_eq!(bad.custom_map_theme, CustomMapTheme::default());
        let good = AppPrefs::from_text(
            "map_theme=custom\nmap_custom_bg=rgb(10, 20, 30)\nmap_custom_root=#abc\nmap_custom_accent=#FF8800\ntheme=dark\n",
        );
        assert_eq!(good.map_theme, MapTheme::Custom);
        assert_eq!(good.theme, ThemeMode::Dark);
        assert_eq!(good.custom_map_theme.background, "#0a141e");
        assert_eq!(good.custom_map_theme.root_fill, "#aabbcc");
        assert_eq!(good.custom_map_theme.accent, "#ff8800");
        // 自定义主题的非法颜色在调色板中回退经典默认，不 panic。
        let fallback = theme::map_palette(
            MapTheme::Custom,
            &CustomMapTheme {
                background: "not-a-color".into(),
                root_fill: "not-a-color".into(),
                accent: "not-a-color".into(),
            },
        );
        assert_eq!(fallback.canvas_bg, theme::CANVAS_BG);
        assert_eq!(fallback.root_fill, theme::ROOT_FILL);
        assert_eq!(fallback.branch_color(0), theme::BRANCH_COLORS[0]);
    }

    #[test]
    fn t34_从模板新建副本不改模板且保留其它标签页() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        // 当前文档有内容修改，不能被模板覆盖。
        let own = app.map.add_child(root, "原有事项", None).unwrap();
        app.map.find_mut(own).unwrap().note = Some("原备注".into());
        app.dirty = true;
        // 从会议模板新建：当前不是空白页，应新开标签页。
        app.action_new_from_template(TemplateKind::Meeting, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.map.root.text, "会议纪要");
        assert!(app.dirty, "模板内容未保存，应标记未保存");
        assert!(app.file_path.is_none());
        assert!(app.undo.is_empty());
        assert!(app.status.contains("会议纪要"), "{}", app.status);
        assert!(app.tabs.entries[0]
            .doc
            .map
            .find(own)
            .is_some_and(|n| n.note.as_deref() == Some("原备注")));
        assert_eq!(app.tabs.entries[0].doc.map.root.text, "根");
        // 编辑当前副本：再建项目模板时不得复用被改过的副本内容。
        app.map.root.text = "被我改过的会议副本".into();
        app.action_new_from_template(TemplateKind::Project, &ctx);
        assert_eq!(app.tabs.entries.len(), 3);
        assert_eq!(app.map.root.text, "项目计划");
        assert_eq!(
            app.tabs.entries[1].doc.map.root.text, "被我改过的会议副本",
            "上一标签页的编辑应保留"
        );
        // 模板定义本身不受用户修改影响（重新构建仍是原始结构）。
        let fresh = templates::build(TemplateKind::Meeting);
        assert_eq!(fresh.root.text, "会议纪要");
        assert!(fresh.root.children.iter().any(|c| c.text == "会议信息"));
        // 新建后撤销栈为空（模板副本是全新文档）。
        assert!(app.undo.is_empty());
        // 空白未命名标签页可直接复用，不额外开标签页。
        let mut blank = test_app();
        blank.action_new_from_template(TemplateKind::Swot, &ctx);
        assert_eq!(blank.tabs.entries.len(), 1);
        assert_eq!(blank.map.root.text, "SWOT 分析");
        assert!(blank
            .map
            .root
            .children
            .iter()
            .any(|c| c.text.contains("Strengths")));
        assert!(blank.dirty);
        assert!(blank.file_path.is_none());
    }

    fn t37_png_fixture(color: [u8; 3], size: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(
            size,
            size,
            image::Rgba([color[0], color[1], color[2], 255]),
        );
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn t37_自定义图标导入保存迁移缺失回退与打包() {
        let ctx = Context::default();
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t37-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("a");
        std::fs::create_dir_all(&dir).unwrap();
        let src = base.join("badge.png");
        std::fs::write(&src, t37_png_fixture([10, 20, 30], 8)).unwrap();

        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        app.select_only(a);
        app.file_path = Some(dir.join("map.mm"));
        app.map.find_mut(a).unwrap().created = Some("100".into());
        app.map.find_mut(a).unwrap().modified = Some("200".into());
        app.time_baseline = app.map.clone();
        let code = app
            .import_custom_icon_file(&src, &ctx)
            .expect("导入自定义图标应成功");
        assert_eq!(code, "user:badge.png");
        assert_eq!(app.map.find(a).unwrap().icons, vec![code.clone()]);
        assert!(
            dir.join("icons/badge.png").is_file(),
            "已保存地图应写入 icons/"
        );
        assert!(src.is_file(), "不移动/删除用户原件");
        assert_eq!(app.undo.len(), 1, "导入并附加图标只产生一次撤销");
        {
            let n = app.map.find(a).unwrap();
            assert_eq!(n.text, "A");
            assert_eq!(n.created.as_deref(), Some("100"));
            assert_ne!(
                n.modified.as_deref(),
                Some("200"),
                "新增图标应更新 MODIFIED"
            );
        }
        // 只读模式拒绝导入：不改图标/撤销/文档。
        app.prefs.read_only = true;
        let before = mm::to_xml(&app.map).unwrap();
        assert!(app.import_custom_icon_file(&src, &ctx).is_none());
        assert_eq!(app.undo.len(), 1);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.status.contains("只读模式"), "{}", app.status);
        app.prefs.read_only = false;

        // 保存到地图目录：图标代码与顺序写回，重新解析仍保留。
        let map_path = dir.join("map.mm");
        assert!(app.save_as_path(&map_path, &ctx));
        let parsed = mm::parse(&std::fs::read(&map_path).unwrap()).unwrap();
        assert_eq!(parsed.root.children[0].icons, vec![code.clone()]);

        // 缺失图标 + 未知图标：另存到新目录时迁移已有图标、保留缺失引用与原顺序，不阻塞保存。
        let dir2 = base.join("b");
        std::fs::create_dir_all(&dir2).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        app.map.find_mut(b).unwrap().icons = vec![
            "user:gone.png".into(),
            "idea".into(),
            "custom-unknown".into(),
        ];
        app.select_only(b);
        let map2_path = dir2.join("map2.mm");
        assert!(app.save_as_path(&map2_path, &ctx));
        assert!(
            dir2.join("icons/badge.png").is_file(),
            "另存应复制自定义图标"
        );
        assert!(!dir2.join("icons/gone.png").exists());
        assert!(
            app.status.contains("自定义图标缺失"),
            "保存状态应提示缺失图标：{}",
            app.status
        );
        let parsed2 = mm::parse(&std::fs::read(&map2_path).unwrap()).unwrap();
        let b2 = parsed2
            .root
            .children
            .iter()
            .find(|n| n.text == "B")
            .unwrap();
        assert_eq!(
            b2.icons,
            vec![
                "user:gone.png".to_string(),
                "idea".to_string(),
                "custom-unknown".to_string()
            ],
            "缺失自定义图标与未知图标保留名称与顺序"
        );
        // 无图标文件时仍能重新打开并再次保存。
        let mut reopened = test_app();
        assert!(reopened.load_file(&map2_path, &ctx));
        let tmp_path = dir2.join("again.mm");
        assert!(reopened.save_as_path(&tmp_path, &ctx));
        assert!(tmp_path.is_file());

        // ZIP 打包/解包：自定义图标随 T31 资源一起进入压缩包并可离线打开。
        let (zip, summary) =
            crate::media::pack_map_zip(&reopened.map, Some(dir2.as_path()), "map2.mm").unwrap();
        assert!(summary.entry_count >= 2, "ZIP 应包含 .mm 与图标");
        assert!(
            summary.missing.iter().any(|s| s.contains("gone.png")),
            "打包摘要应列出缺失图标：{:?}",
            summary.missing
        );
        let unpack_dir = base.join("unpacked");
        let result = crate::media::unpack_zip_bytes(&zip, &unpack_dir).unwrap();
        assert!(
            result.files.iter().any(|f| f == "icons/badge.png"),
            "解包文件：{:?}",
            result.files
        );
        let unpacked_mm = result
            .mm_files
            .iter()
            .find(|f| !f.contains('/'))
            .cloned()
            .expect("ZIP 应包含 .mm");
        let unpacked_map =
            mm::parse(&std::fs::read(unpack_dir.join(unpacked_mm)).unwrap()).unwrap();
        assert!(unpacked_map
            .root
            .children
            .iter()
            .any(|n| n.icons.iter().any(|i| i == "user:badge.png")));

        // 未命名地图：导入先暂存，首次保存时物化到 icons/ 并改写引用。
        let mut blank = test_app();
        blank.select_only(blank.map.root.id);
        let pending = blank
            .import_custom_icon_file(&src, &ctx)
            .expect("未命名地图导入应暂存");
        assert!(pending.starts_with(crate::icons::PENDING_ICON_PREFIX));
        assert!(blank.map.root.icons[0].starts_with("pending-icon://"));
        let dir3 = base.join("c");
        std::fs::create_dir_all(&dir3).unwrap();
        let pending_path = dir3.join("pending.mm");
        assert!(blank.save_as_path(&pending_path, &ctx));
        let saved_icons = &blank.map.root.icons;
        assert_eq!(saved_icons.len(), 1);
        assert!(saved_icons[0].starts_with("user:"), "{:?}", saved_icons);
        assert!(dir3
            .join("icons")
            .join(saved_icons[0].trim_start_matches("user:"))
            .is_file());
        assert!(
            crate::icons::pending_icon_bytes(&pending).is_none(),
            "保存成功后暂存应清理"
        );
        let parsed3 = mm::parse(&std::fs::read(&pending_path).unwrap()).unwrap();
        assert_eq!(parsed3.root.icons, *saved_icons);
    }

    #[test]
    fn t36_图标按别名切换并可排序移除且未知图标原样保留() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        app.map.find_mut(a).unwrap().icons = vec![
            "idea".into(),
            "custom-unknown".into(),
            "Mail".into(),
            "star".into(),
        ];
        // 按别名 `mail` 移除规范写法 `Mail`，不触碰未知图标
        app.toggle_node_icon(a, "mail", &ctx);
        assert_eq!(
            app.map.find(a).unwrap().icons,
            vec![
                "idea".to_string(),
                "custom-unknown".to_string(),
                "star".to_string()
            ]
        );
        // 未知图标只按原名精确匹配；不同未知名称不会被误判为同一个
        app.toggle_node_icon(a, "custom-other", &ctx);
        assert_eq!(app.map.find(a).unwrap().icons.len(), 4);
        app.toggle_node_icon(a, "custom-other", &ctx);
        assert_eq!(
            app.map.find(a).unwrap().icons,
            vec![
                "idea".to_string(),
                "custom-unknown".to_string(),
                "star".to_string()
            ]
        );
        // 排序：未知图标同样参与移动，名称不变
        app.move_node_icon(a, 1, -1, &ctx);
        assert_eq!(
            app.map.find(a).unwrap().icons,
            vec![
                "custom-unknown".to_string(),
                "idea".to_string(),
                "star".to_string()
            ]
        );
        app.move_node_icon(a, 2, 1, &ctx);
        assert_eq!(
            app.map.find(a).unwrap().icons,
            vec![
                "custom-unknown".to_string(),
                "idea".to_string(),
                "star".to_string()
            ],
            "越界移动不改变顺序"
        );
        app.move_node_icon(a, 0, 1, &ctx);
        assert_eq!(
            app.map.find(a).unwrap().icons,
            vec![
                "idea".to_string(),
                "custom-unknown".to_string(),
                "star".to_string()
            ]
        );
        // 单个移除
        app.remove_node_icon_at(a, 1, &ctx);
        assert_eq!(
            app.map.find(a).unwrap().icons,
            vec!["idea".to_string(), "star".to_string()]
        );
        app.remove_node_icon_at(a, 99, &ctx);
        assert_eq!(
            app.map.find(a).unwrap().icons,
            vec!["idea".to_string(), "star".to_string()]
        );
        // 撤销逐步恢复；清除全部也保持原名
        app.do_undo(&ctx);
        assert_eq!(
            app.map.find(a).unwrap().icons,
            vec![
                "idea".to_string(),
                "custom-unknown".to_string(),
                "star".to_string()
            ]
        );
        app.clear_node_icons(a, &ctx);
        assert!(app.map.find(a).unwrap().icons.is_empty());
        app.do_undo(&ctx);
        assert_eq!(
            app.map.find(a).unwrap().icons,
            vec![
                "idea".to_string(),
                "custom-unknown".to_string(),
                "star".to_string()
            ]
        );
    }

    #[test]
    fn t32_颜色输入缓冲保留未提交输入并跟随即时改动() {
        let mut node = Node::new(1, "x");
        node.background = Some("#eef2ff".into());
        let mut inputs = StyleColorInputs::default();
        inputs.sync(&node);
        assert_eq!(inputs.bg, "#eef2ff");
        // 正在输入但尚未提交：节点未变化，缓冲文本保持不变
        inputs.bg = "rgb(1,2,3".into();
        inputs.sync(&node);
        assert_eq!(inputs.bg, "rgb(1,2,3");
        // 节点值变化（提交/色板/撤销）后，输入框同步为规范值
        node.background = Some("#010203".into());
        inputs.sync(&node);
        assert_eq!(inputs.bg, "#010203");
        node.color = Some("#ffffff".into());
        inputs.sync(&node);
        assert_eq!(inputs.fg, "#ffffff");
        node.cloud = Some("#60a5fa".into());
        inputs.sync(&node);
        assert_eq!(inputs.cloud, "#60a5fa");
        node.border_color = Some("#ff0000".into());
        inputs.sync(&node);
        assert_eq!(inputs.border, "#ff0000");
        node.edge = Some(crate::model::EdgeStyle {
            color: Some("#00aa00".into()),
            ..Default::default()
        });
        inputs.sync(&node);
        assert_eq!(inputs.edge, "#00aa00");
        // 切换到另一个节点：全部缓冲按新节点重置
        let other = Node::new(2, "y");
        inputs.bg_err = true;
        inputs.sync(&other);
        assert_eq!(inputs.node, Some(2));
        assert_eq!(inputs.bg, "");
        assert_eq!(inputs.fg, "");
        assert!(!inputs.bg_err);
    }

    /// T32/T35/T40/T41 集成：外观修改真实变化才产生撤销与 MODIFIED 更新；
    /// 无变化不写撤销/不清空重做/不改时间；重置保留 T40 属性、T05 箭头扩展属性、时间、图标与备注/链接。
    #[test]
    fn t32_t35_t41_外观编辑与重置仅真实变化才更新时间并保留属性时间链接() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        const OLD_CREATED: &str = "1000000000";
        const OLD_MODIFIED: &str = "1000000000000";
        {
            let n = app.map.find_mut(a).unwrap();
            n.created = Some(OLD_CREATED.into());
            n.modified = Some(OLD_MODIFIED.into());
            n.attributes = vec![
                ("优先级".into(), "高".into()),
                ("标签".into(), "x".into()),
                ("优先级".into(), "低".into()),
            ];
            n.link = Some("https://example.com/a".into());
            n.note = Some("备注".into());
            n.icons = vec!["idea".into(), "custom-unknown".into()];
            n.arrowlinks.push(ArrowLink {
                destination: "ID_root".into(),
                target: Some(root),
                start_arrow: Some("None".into()),
                end_arrow: Some("Default".into()),
                color: Some("#00aa00".into()),
                extra_attrs: vec![
                    ("ID".into(), "ID_arrow_1".into()),
                    ("STARTINCLINATION".into(), "10;20;".into()),
                    ("ENDINCLINATION".into(), "30;40;".into()),
                ],
            });
        }
        {
            let root_node = app.map.find_mut(root).unwrap();
            root_node.created = Some(OLD_CREATED.into());
            root_node.modified = Some(OLD_MODIFIED.into());
        }
        app.time_baseline = app.map.clone();

        // 真实外观修改：一次撤销、仅该节点 MODIFIED 更新，CREATED/根节点时间不变
        app.update_node_look(a, "设置外观", &ctx, |n| {
            n.style = Some("bubble".into());
            n.background = Some("#eef2ff".into());
            n.border_color = Some("#ff0000".into());
            n.border_width = Some(2.0);
            n.border_dash = Some("DASHES".into());
            n.max_width = Some(140.0);
            n.wrap = Some(false);
            n.padding_x = Some(16.0);
            n.padding_y = Some(8.0);
            n.cloud = Some("#60a5fa".into());
            n.cloud_shape = Some("STAR".into());
            n.edge = Some(crate::model::EdgeStyle {
                color: Some("#123456".into()),
                style: Some("horizontal".into()),
                width: Some(2.5),
                dash: Some("DASHES".into()),
            });
        });
        assert_eq!(app.undo.len(), 1);
        let modified_after = app.map.find(a).unwrap().modified.clone().unwrap();
        assert_ne!(modified_after, OLD_MODIFIED);
        assert_eq!(
            app.map.find(a).unwrap().created.as_deref(),
            Some(OLD_CREATED)
        );
        assert_eq!(
            app.map.find(root).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED),
            "只改子节点外观不应改写父节点时间"
        );

        // 重复设置相同外观：不产生撤销、不改时间、状态栏提示未变化
        app.update_node_look(a, "设置外观", &ctx, |n| {
            n.style = Some("bubble".into());
            n.border_color = Some("#ff0000".into());
        });
        assert_eq!(app.undo.len(), 1, "无变化不应新增撤销");
        assert_eq!(
            app.map.find(a).unwrap().modified.as_deref(),
            Some(modified_after.as_str()),
            "无变化不应改写 MODIFIED"
        );
        assert!(app.status.contains("未变化"), "状态：{}", app.status);

        // 撤销后保留重做；无变化外观修改不得清空重做栈
        app.do_undo(&ctx);
        assert_eq!(app.redo.len(), 1);
        app.update_node_look(a, "无操作", &ctx, |_n| {});
        assert_eq!(app.redo.len(), 1, "无变化不应清空重做栈");
        assert_eq!(app.undo.len(), 0);
        app.do_redo(&ctx);
        assert_eq!(app.map.find(a).unwrap().style.as_deref(), Some("bubble"));
        assert_eq!(
            app.map.find(a).unwrap().modified.as_deref(),
            Some(modified_after.as_str())
        );

        // 一键重置：清空外观，保留 T40 属性、T41 时间、T05 箭头扩展属性、图标/备注/链接
        let before_reset = mm::to_xml(&app.map).unwrap();
        let undo_before = app.undo.len();
        app.reset_node_appearance(a, &ctx);
        assert_eq!(app.undo.len(), undo_before + 1);
        {
            let n = app.map.find(a).unwrap();
            assert!(n.style.is_none() && n.background.is_none() && n.cloud.is_none());
            assert!(n.cloud_shape.is_none() && n.edge.is_none() && n.border_color.is_none());
            assert!(n.max_width.is_none() && n.wrap.is_none());
            assert!(n.padding_x.is_none() && n.padding_y.is_none());
            assert_eq!(n.created.as_deref(), Some(OLD_CREATED));
            assert_ne!(n.modified.as_deref(), Some(OLD_MODIFIED));
            // 重置与上次外观修改可能落在同一毫秒，时间只要求不回退且已重新写入
            let reset_ms =
                crate::model::parse_node_timestamp(n.modified.as_deref().unwrap()).unwrap();
            let after_ms = crate::model::parse_node_timestamp(&modified_after).unwrap();
            assert!(reset_ms >= after_ms, "重置后 MODIFIED 不应早于上次修改");
            assert_eq!(
                n.attributes,
                vec![
                    ("优先级".to_string(), "高".to_string()),
                    ("标签".to_string(), "x".to_string()),
                    ("优先级".to_string(), "低".to_string()),
                ]
            );
            assert_eq!(n.link.as_deref(), Some("https://example.com/a"));
            assert_eq!(n.note.as_deref(), Some("备注"));
            assert_eq!(
                n.icons,
                vec!["idea".to_string(), "custom-unknown".to_string()]
            );
            assert_eq!(n.arrowlinks.len(), 1);
            assert_eq!(
                n.arrowlinks[0].extra_attrs,
                vec![
                    ("ID".to_string(), "ID_arrow_1".to_string()),
                    ("STARTINCLINATION".to_string(), "10;20;".to_string()),
                    ("ENDINCLINATION".to_string(), "30;40;".to_string()),
                ]
            );
        }
        assert_ne!(before_reset, mm::to_xml(&app.map).unwrap());

        // 已是默认外观时再次重置：不产生撤销、不改时间、不丢属性/时间
        let modified_reset = app.map.find(a).unwrap().modified.clone();
        let undo_now = app.undo.len();
        app.reset_node_appearance(a, &ctx);
        assert_eq!(app.undo.len(), undo_now);
        assert_eq!(app.map.find(a).unwrap().modified, modified_reset);
        assert!(app.status.contains("无需重置"), "状态：{}", app.status);

        // 清理后的地图写回再解析：属性、重复键、时间、箭头扩展属性仍完整保留
        let xml = mm::to_xml(&app.map).unwrap();
        let reparsed = mm::parse(xml.as_bytes()).unwrap();
        let again = reparsed.find(a).unwrap();
        assert_eq!(again.created.as_deref(), Some(OLD_CREATED));
        assert_eq!(again.attributes.len(), 3);
        assert_eq!(again.arrowlinks[0].extra_attrs.len(), 3);
        assert_eq!(
            again.icons,
            vec!["idea".to_string(), "custom-unknown".to_string()]
        );
        assert!(reparsed.save_risks().is_empty());
    }

    /// T23/T32/T36 集成：通过外观面板修改颜色或图标后，活动过滤立即重新匹配并更新隐藏状态。
    #[test]
    fn t23_t32_t36_颜色与图标修改后过滤结果即时刷新() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        app.time_baseline = app.map.clone();

        // 按背景色过滤：初始无匹配（仅根可见，A/B 隐藏）
        app.filter.logic = FilterLogic::And;
        app.filter.conditions = vec![FilterCondition::Color {
            field: crate::model::FilterColorField::Background,
            hex: "#ff0000".into(),
        }];
        let count = app.apply_filter(&ctx);
        assert_eq!(count, 0);
        assert!(app.filter.active);
        assert!(app.map.find(a).unwrap().filter_hidden);
        assert!(app.map.find(b).unwrap().filter_hidden);

        // 外观面板改背景色为匹配值：过滤结果立即包含 A，并刷新隐藏标记
        app.update_node_look(a, "设置背景", &ctx, |n| {
            n.background = Some("#FF0000".into());
            n.style = Some("bubble".into());
        });
        assert_eq!(app.filter.matches, vec![a]);
        assert!(!app.map.find(a).unwrap().filter_hidden);
        assert!(app.map.find(b).unwrap().filter_hidden);
        assert!(app.filter.active, "样式修改不应清除过滤视图");

        // 再改回不匹配颜色：A 立即隐藏
        app.update_node_look(a, "清除匹配", &ctx, |n| {
            n.background = Some("#00ff00".into());
        });
        assert!(app.filter.matches.is_empty());
        assert!(app.map.find(a).unwrap().filter_hidden);

        // 按图标过滤：点击图标后面板动作走 toggle_node_icon，过滤即时刷新
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 0);
        app.toggle_node_icon(a, "idea", &ctx);
        assert_eq!(app.filter.matches, vec![a]);
        assert!(!app.map.find(a).unwrap().filter_hidden);
        assert!(app.map.find(b).unwrap().filter_hidden);
        // 排序/移除图标同样触发过滤刷新
        app.map.find_mut(a).unwrap().icons.push("star".into());
        app.move_node_icon(a, 0, 1, &ctx);
        assert_eq!(app.filter.matches, vec![a]);
        app.remove_node_icon_at(a, 0, &ctx);
        assert_eq!(app.filter.matches, vec![a]);
        app.toggle_node_icon(a, "idea", &ctx);
        assert!(app.filter.matches.is_empty());
        assert!(app.map.find(a).unwrap().filter_hidden);
    }

    #[test]
    fn t47_t32_t35_t36_只读阻止样式写入与撤销重做但允许查看导出() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        app.time_baseline = app.map.clone();
        // 正常状态写入样式与图标，再撤销一步以同时保留可撤销/可重做栈
        app.update_node_look(a, "设置外观", &ctx, |n| {
            n.style = Some("bubble".into());
            n.background = Some("#eef2ff".into());
            n.color = Some("#112233".into());
            n.border_color = Some("#ff0000".into());
            n.font = Some(crate::model::NodeFont {
                name: Some("SansSerif".into()),
                size: Some(15.0),
                bold: true,
                italic: false,
            });
            n.cloud = Some("#60a5fa".into());
            n.cloud_shape = Some("STAR".into());
            n.edge = Some(crate::model::EdgeStyle {
                color: Some("#00aa00".into()),
                style: Some("horizontal".into()),
                width: Some(2.0),
                dash: Some("DASHES".into()),
            });
            n.icons = vec!["idea".into(), "custom-unknown".into(), "Mail".into()];
        });
        app.toggle_node_icon(a, "star", &ctx);
        app.do_undo(&ctx);
        assert!(!app.undo.is_empty() && !app.redo.is_empty());

        app.select_only(a);
        app.dirty = true;
        let before_xml = mm::to_xml(&app.map).unwrap();
        let before_undo = app.undo.len();
        let before_redo = app.redo.len();
        let before_modified = app.map.find(a).unwrap().modified.clone();
        let before_icons = app.map.find(a).unwrap().icons.clone();
        app.prefs.read_only = true;

        // 只读：背景/文字色、连续开关、字体（含清空）、连线（含清除）、图标（切换/排序/移除/清空）、
        // 通用外观修改与一键重置、箭头与分支方向、撤销重做，全部在方法级被拒绝。
        app.set_node_background(a, Some("#ffcc00"), &ctx);
        assert!(app.status.contains("只读模式"));
        app.set_selected_background(Some("#ffcc00"), &ctx);
        app.set_node_color(a, Some("#ff0000"), &ctx);
        app.set_node_cloud(a, Some("#123456".into()), &ctx);
        app.update_node_font(
            a,
            |f| {
                f.bold = !f.bold;
                f.size = Some(22.0);
            },
            &ctx,
        );
        app.clear_node_font(a, &ctx);
        app.update_node_edge(
            a,
            |e| {
                e.width = Some(4.0);
            },
            &ctx,
        );
        app.clear_node_edge(a, &ctx);
        app.toggle_node_icon(a, "star", &ctx);
        app.remove_node_icon_at(a, 0, &ctx);
        app.move_node_icon(a, 0, 1, &ctx);
        app.clear_node_icons(a, &ctx);
        app.update_node_look(a, "改外观", &ctx, |n| {
            n.style = Some("fork".into());
            n.border_width = Some(5.0);
            n.background = None;
        });
        app.reset_node_appearance(a, &ctx);
        app.add_arrowlink(a, b, &ctx);
        app.remove_arrowlink(a, 0, &ctx);
        app.set_branch_side(a, "right", &ctx);
        app.do_undo(&ctx);
        app.do_redo(&ctx);

        assert_eq!(
            mm::to_xml(&app.map).unwrap(),
            before_xml,
            "只读下所有样式/图标/箭头/分支方向写入与撤销重做不得改动地图"
        );
        assert_eq!(app.undo.len(), before_undo);
        assert_eq!(app.redo.len(), before_redo);
        assert_eq!(app.map.find(a).unwrap().modified, before_modified);
        assert_eq!(app.map.find(a).unwrap().icons, before_icons);
        assert!(app.dirty);

        // 只读允许选择/查看与导出，导出仍渲染已保存的样式（只读只阻止写入）
        app.select_only(b);
        assert_eq!(app.selected, Some(b));
        let state = ExportDialogState::new(ExportKind::Svg);
        let svg = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
        assert!(svg.contains("A") && svg.contains("B"));
        assert!(svg.contains("fill=\"#eef2ff\""));
        assert!(svg.contains("fill=\"#60a5fa\" fill-opacity=\"0.18\""));
        assert!(svg.contains("fill=\"#112233\""));
        assert!(svg.contains("stroke=\"#ff0000\""));
        assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);

        // 关闭只读后恢复写入、撤销与时间更新；重复相同值不写撤销（T41）
        app.prefs.read_only = false;
        app.select_only(a);
        let undo_now = app.undo.len();
        app.update_node_look(a, "修改边框", &ctx, |n| {
            n.border_width = Some(3.0);
        });
        assert_eq!(app.undo.len(), undo_now + 1);
        assert_eq!(app.map.find(a).unwrap().border_width, Some(3.0));
        let modified_now = app.map.find(a).unwrap().modified.clone();
        app.update_node_look(a, "重复", &ctx, |n| {
            n.border_width = Some(3.0);
        });
        assert_eq!(app.undo.len(), undo_now + 1);
        assert_eq!(app.map.find(a).unwrap().modified, modified_now);
        app.do_undo(&ctx);
        assert_ne!(app.map.find(a).unwrap().border_width, Some(3.0));
        // 旧样式写入入口（保留用于只读守卫校验）在可写时生效并更新撤销栈；
        // 已是默认时再次清除不写撤销/时间。
        let undo_after_undo = app.undo.len();
        app.clear_node_edge(a, &ctx);
        assert!(app.map.find(a).unwrap().edge.is_none());
        assert_eq!(app.undo.len(), undo_after_undo + 1);
        let modified_cleared = app.map.find(a).unwrap().modified.clone();
        app.clear_node_edge(a, &ctx);
        assert_eq!(app.undo.len(), undo_after_undo + 1);
        assert_eq!(app.map.find(a).unwrap().modified, modified_cleared);
        app.do_undo(&ctx);
        assert!(app.map.find(a).unwrap().edge.is_some());
    }

    /// T46/T47/T23 × T32/T35/T36：专注根/仅路径投影与过滤隐藏下，布局仅包含可见投影节点，
    /// 投影副本保留外观字段；整图导出按 T47/T23/T55 语义包含全部节点并输出样式。
    #[test]
    fn t46_t47_t23_t32_投影与过滤下样式保留且布局仅投影导出完整() {
        let ctx = Context::default();
        // 真实字体测量需要先安装字体并跑过一帧（与画布/导出不头测量一致）
        crate::text::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A分支", None).unwrap();
        let a1 = app.map.add_child(a, "A1子节点", None).unwrap();
        let b = app.map.add_child(root, "B分支", None).unwrap();
        let b1 = app.map.add_child(b, "B1子节点", None).unwrap();
        {
            let n = app.map.find_mut(a).unwrap();
            n.style = Some("bubble".into());
            n.background = Some("#eef2ff".into());
            n.border_color = Some("#ff0000".into());
            n.border_width = Some(2.0);
            n.cloud = Some("#60a5fa".into());
            n.cloud_shape = Some("STAR".into());
            n.font = Some(crate::model::NodeFont {
                name: Some("Microsoft YaHei".into()),
                size: Some(16.0),
                bold: true,
                italic: false,
            });
            n.icons = vec!["idea".into(), "custom-unknown".into()];
            n.note = Some("A 的备注".into());
        }
        {
            let n = app.map.find_mut(a1).unwrap();
            n.style = Some("fork".into());
            n.border_color = Some("#16a34a".into());
            n.border_dash = Some("DISTANT_DOTS".into());
            n.cloud = Some("#fbbf24".into());
            n.cloud_shape = Some("ROUND_RECT".into());
            n.max_width = Some(90.0);
            n.padding_x = Some(14.0);
            n.padding_y = Some(6.0);
            n.edge = Some(crate::model::EdgeStyle {
                color: Some("#2e86ab".into()),
                style: Some("horizontal".into()),
                width: Some(2.5),
                dash: Some("DOTS_AND_DASHES".into()),
            });
        }
        app.map.find_mut(b).unwrap().background = Some("#fef3c7".into());
        app.map.find_mut(b1).unwrap().style = Some("fork".into());
        app.time_baseline = app.map.clone();
        let style = app.style.clone();
        let measure = |n: &Node, f: f32| {
            let wrap = style.node_wrap_width(n);
            crate::text::measure_node_text(&ctx, n, f, wrap)
        };

        // T47 专注：投影临时根为 A，只包含 A 子树；节点外观/云框/字体保留
        app.select_only(a);
        app.enter_focus(&ctx);
        assert_eq!(app.focus_root, Some(a));
        app.refresh_view_projection();
        let focused = app.display_map().clone();
        assert_eq!(focused.root.id, a);
        assert_eq!(focused.root.style.as_deref(), Some("bubble"));
        assert_eq!(focused.root.background.as_deref(), Some("#eef2ff"));
        assert_eq!(focused.root.cloud_shape.as_deref(), Some("STAR"));
        assert_eq!(
            focused.root.icons,
            vec!["idea".to_string(), "custom-unknown".to_string()]
        );
        assert!(focused.find(a1).is_some());
        assert!(focused.find(b).is_none() && focused.find(b1).is_none());
        let lay_focus = crate::layout::layout(&focused, &style, measure);
        assert!(lay_focus.boxes.contains_key(&a) && lay_focus.boxes.contains_key(&a1));
        assert!(!lay_focus.boxes.contains_key(&b) && !lay_focus.boxes.contains_key(&b1));
        // 投影布局中 A1 仍套用节点级内边距/最大宽度
        let na1 = focused.find(a1).unwrap();
        let font_a1 = style.node_font_size(na1, 1);
        assert_eq!(
            lay_focus.rect_of(a1).unwrap().size(),
            style.node_size_for(na1, measure(na1, font_a1))
        );
        app.exit_focus(&ctx);
        assert!(app.focus_root.is_none());

        // T46 仅路径：只投影根→A→A1，B/B1 不参与布局；样式字段完整保留
        app.path_only = Some(a1);
        app.refresh_view_projection();
        let path_map = app.display_map().clone();
        assert!(path_map.find(a).is_some() && path_map.find(a1).is_some());
        assert!(path_map.find(b).is_none() && path_map.find(b1).is_none());
        assert_eq!(path_map.find(a1).unwrap().style.as_deref(), Some("fork"));
        assert_eq!(
            path_map.find(a1).unwrap().cloud_shape.as_deref(),
            Some("ROUND_RECT")
        );
        assert_eq!(path_map.find(a1).unwrap().max_width, Some(90.0));
        let lay_path = crate::layout::layout(&path_map, &style, measure);
        assert!(!lay_path.boxes.contains_key(&b) && !lay_path.boxes.contains_key(&b1));

        // T23 过滤隐藏（B/B1 隐藏）与仅路径共存：投影/布局不出现被隐藏或排除节点
        app.path_only = None;
        app.map.find_mut(b).unwrap().filter_hidden = true;
        app.map.find_mut(b1).unwrap().filter_hidden = true;
        app.refresh_view_projection();
        let lay_filter = crate::layout::layout(&app.map, &style, measure);
        assert!(!lay_filter.boxes.contains_key(&b) && !lay_filter.boxes.contains_key(&b1));
        assert!(lay_filter.boxes.contains_key(&a) && lay_filter.boxes.contains_key(&a1));

        // T55/T56/T47：整图导出忽略专注/仅路径/过滤（派生清除 filter_hidden），保留全部节点与样式
        let state = ExportDialogState::new(ExportKind::Svg);
        let svg = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
        for name in ["A分支", "A1子节点", "B分支", "B1子节点"] {
            assert!(svg.contains(name), "导出应包含全部节点：{name}");
        }
        assert!(svg.contains("fill=\"#eef2ff\""));
        assert!(svg.contains("fill=\"#60a5fa\" fill-opacity=\"0.18\""));
        assert!(svg.contains("stroke=\"#ff0000\" stroke-width=\"2.0\""));
        assert!(svg.contains("stroke=\"#16a34a\""));
        assert!(svg.contains("fill=\"#fbbf24\" fill-opacity=\"0.18\""));
        assert!(svg.contains("font-family=\"&quot;Microsoft YaHei&quot;, sans-serif\""));
        assert!(svg.contains("notes-appendix") && svg.contains("A 的备注"));
        assert_eq!(mm::to_xml(&app.map).unwrap(), {
            // 导出不改地图；过滤隐藏标记仅视图状态，本就不写入文件
            let mut expected = app.map.clone();
            let _ = expected.clear_filter_visibility();
            mm::to_xml(&expected).unwrap()
        });
        assert!(
            app.map.find(b).unwrap().filter_hidden,
            "导出不应清除原图过滤隐藏标记"
        );
        assert!(app.map.find(root).is_some());
    }

    #[test]
    fn t21_多选剪切按文档顺序批量移除并可撤销() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        app.select_only(a);
        app.toggle_select_node(b); // 多选 A、B，主选区 B
        app.cut_selected(&ctx);
        assert!(app.map.find(a).is_none());
        assert!(app.map.find(b).is_none());
        assert!(app.map.find(c).is_some());
        assert_eq!(
            app.clipboard
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A", "B"],
            "批量剪切应按文档顺序保存顶层子树"
        );
        assert_eq!(app.selected, Some(root));
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);
        assert!(app.map.find(a).is_some());
        assert!(app.map.find(b).is_some());
    }

    #[test]
    fn t14_历史配置偏好序列化往返与钳制() {
        let mut prefs = AppPrefs::default();
        assert_eq!(prefs.history_interval_secs, 300);
        assert_eq!(prefs.history_limit, 30);
        prefs.history_interval_secs = 45;
        prefs.history_limit = 7;
        prefs.show_outline = true;
        let text = prefs.to_text();
        let back = AppPrefs::from_text(&text);
        assert_eq!(back.history_interval_secs, 45);
        assert_eq!(back.history_limit, 7);
        assert!(back.show_outline);
        let clamped = AppPrefs::from_text("history_interval_secs=0\nhistory_limit=9999\n");
        assert_eq!(clamped.history_interval_secs, 1);
        assert_eq!(clamped.history_limit, 200);
        let invalid = AppPrefs::from_text("history_interval_secs=abc\nhistory_limit=-3\n");
        assert_eq!(invalid.history_interval_secs, 300);
        assert_eq!(invalid.history_limit, 30);
    }

    #[test]
    fn t14_历史快照按来源保留且不清理非本应用文件() {
        let dir = t15_dir("t14-capture");
        let backup = dir.join("backups");
        let file = dir.join("doc.mm");
        let mut app = test_app();
        app.backup_root = Some(backup.clone());
        app.file_path = Some(file.clone());
        app.prefs.history_limit = 2;
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        assert!(app.capture_history_version().is_some());
        assert!(
            app.capture_history_version().is_none(),
            "内容未变不应新增历史版本"
        );
        assert_eq!(app.list_history_versions(&file).len(), 1);
        app.map.find_mut(a).unwrap().text = "A2".into();
        assert!(app.capture_history_version().is_some());
        app.map.find_mut(a).unwrap().text = "A3".into();
        assert!(app.capture_history_version().is_some());
        let versions = app.list_history_versions(&file);
        assert_eq!(versions.len(), 2, "保留上限应为 2");
        assert!(versions.iter().all(|v| v.valid));

        // 外来无元数据文件、其它来源历史版本与草稿备份都不能被当前来源清理误删
        let history_dir = backup.join("history");
        let foreign = history_dir.join("foreign.mm");
        std::fs::write(&foreign, b"foreign").unwrap();
        let other_source = dir.join("other.mm");
        let other_snapshot = history_dir.join("other-source.mm");
        let other_map = MindMap::with_root_text("外部来源");
        std::fs::write(&other_snapshot, mm::to_xml(&other_map).unwrap()).unwrap();
        std::fs::write(
            backup_meta_path(&other_snapshot),
            format!(
                "version=1\nkind=history\nsource={}\n",
                other_source.display()
            ),
        )
        .unwrap();
        let draft = backup.join("draft.mm");
        std::fs::write(&draft, b"draft").unwrap();
        write_backup_meta(&draft, &DraftSource::Named(file.clone()));
        assert_eq!(app.list_history_versions(&other_source).len(), 1);

        app.prefs.history_limit = 1;
        app.prune_current_history();
        assert_eq!(app.list_history_versions(&file).len(), 1);
        assert!(foreign.exists(), "无历史元数据的文件不能被清理");
        assert!(
            other_snapshot.exists(),
            "其它来源的历史版本不能被当前来源清理"
        );
        assert!(draft.exists(), "草稿备份不能被历史清理");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t14_按id对比新增删除修改移动并刷新窗口() {
        let ctx = Context::default();
        let dir = t15_dir("t14-diff");
        let file = dir.join("doc.mm");
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.file_path = Some(file.clone());
        let root = app.map.root.id;
        set_file_id(&mut app, root, "ID_ROOT");
        let a = app.map.add_child(root, "A", None).unwrap();
        set_file_id(&mut app, a, "ID_A");
        let b = app.map.add_child(root, "B", None).unwrap();
        set_file_id(&mut app, b, "ID_B");
        let c = app.map.add_child(root, "C", None).unwrap();
        set_file_id(&mut app, c, "ID_C");
        let d = app.map.add_child(root, "D", None).unwrap();
        set_file_id(&mut app, d, "ID_D");
        assert!(app.capture_history_version().is_some());
        app.open_history_view(&ctx);
        let view = app.history_view.as_ref().expect("历史窗口应打开");
        assert_eq!(view.source, Some(file.clone()));
        assert_eq!(view.versions.len(), 1);
        assert!(view.versions[0].valid);
        assert!(view.changes.is_empty());
        let version_path = view.versions[0].path.clone();

        app.map.find_mut(b).unwrap().text = "B 新".into();
        app.map.move_node(c, b, 0);
        app.map.remove_node(d);
        let e = app.map.add_child(root, "E", None).unwrap();
        set_file_id(&mut app, e, "ID_E");
        app.touch();
        app.refresh_history_diff_if_stale();

        let changes = app
            .history_view
            .as_ref()
            .expect("历史窗口应仍打开")
            .changes
            .clone();
        assert_eq!(
            changes.len(),
            4,
            "应恰好为修改/移动/删除/新增各一项：{:?}",
            changes
        );
        let has =
            |kind: HistoryKind, id: &str| changes.iter().any(|c| c.kind == kind && c.id == id);
        assert!(has(HistoryKind::Modified, "ID_B"));
        assert!(has(HistoryKind::Moved, "ID_C"));
        assert!(has(HistoryKind::Deleted, "ID_D"));
        assert!(has(HistoryKind::Added, "ID_E"));
        assert!(!changes.iter().find(|c| c.id == "ID_E").unwrap().restorable);
        assert!(changes.iter().find(|c| c.id == "ID_D").unwrap().restorable);
        assert!(changes.iter().find(|c| c.id == "ID_C").unwrap().restorable);
        // 新增节点不可从旧版本恢复；根节点不支持按分支恢复
        let nodes_before = app.map.total_nodes();
        assert!(app
            .restore_history_branch(&version_path, "ID_E", &ctx)
            .is_err());
        assert!(app
            .restore_history_branch(&version_path, "ID_ROOT", &ctx)
            .is_err());
        assert!(app.undo.is_empty());
        assert_eq!(app.map.total_nodes(), nodes_before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t14_恢复单分支恢复内容位置并可撤销() {
        let ctx = Context::default();
        let dir = t15_dir("t14-restore");
        let file = dir.join("doc.mm");
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.file_path = Some(file.clone());
        let root = app.map.root.id;
        set_file_id(&mut app, root, "ID_ROOT");
        let a = app.map.add_child(root, "A", None).unwrap();
        set_file_id(&mut app, a, "ID_A");
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        set_file_id(&mut app, a1, "ID_A1");
        let b = app.map.add_child(root, "B", None).unwrap();
        set_file_id(&mut app, b, "ID_B");
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        set_file_id(&mut app, b1, "ID_B1");
        assert!(app.capture_history_version().is_some());
        let version = app.list_history_versions(&file)[0].path.clone();

        // 当前文档：修改 A/A1，删除 B 分支
        app.map.find_mut(a).unwrap().text = "A 新".into();
        app.map.find_mut(a1).unwrap().text = "A1 新".into();
        app.map.remove_node(b);
        assert!(app.map.find(b).is_none());

        // 恢复 A 分支（当前存在目标）：子树内容回旧版，B 保持删除
        app.restore_history_branch(&version, "ID_A", &ctx).unwrap();
        assert_eq!(app.undo.len(), 1);
        let ids = mm::all_ids(&app.map);
        let new_a = *ids
            .iter()
            .find_map(|(rt, fid)| (fid == "ID_A").then_some(rt))
            .expect("恢复后应存在 ID_A");
        assert_ne!(new_a, a, "恢复应分配新的运行期 ID");
        let restored_a = app.map.find(new_a).unwrap();
        assert_eq!(restored_a.text, "A");
        assert_eq!(restored_a.children[0].text, "A1");
        assert!(app.map.find(b).is_none(), "恢复 A 不应恢复其它分支");
        assert_eq!(app.selected, Some(new_a));

        // 一次撤销回到恢复前状态
        app.do_undo(&ctx);
        assert!(app.undo.is_empty());
        assert_eq!(app.map.find(a).unwrap().text, "A 新");
        assert!(app.map.find(b).is_none());

        // 恢复已删除的 B 分支：按旧位置插回根下第 2 个位置，A 保持当前内容
        app.restore_history_branch(&version, "ID_B", &ctx).unwrap();
        assert_eq!(app.undo.len(), 1);
        let ids2 = mm::all_ids(&app.map);
        let new_b = *ids2
            .iter()
            .find_map(|(rt, fid)| (fid == "ID_B").then_some(rt))
            .expect("恢复后应存在 ID_B");
        assert_eq!(app.map.find(new_b).unwrap().text, "B");
        assert_eq!(app.map.find(new_b).unwrap().children[0].text, "B1");
        assert_eq!(app.map.parent_of(new_b), Some(root));
        assert_eq!(app.map.index_of(root, new_b), Some(1));
        assert_eq!(app.map.find(a).unwrap().text, "A 新");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t14_恢复分支时稳定id冲突被拒绝() {
        let ctx = Context::default();
        let dir = t15_dir("t14-conflict");
        let file = dir.join("doc.mm");
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.file_path = Some(file.clone());
        let root = app.map.root.id;
        set_file_id(&mut app, root, "ID_ROOT");
        let a = app.map.add_child(root, "A", None).unwrap();
        set_file_id(&mut app, a, "ID_A");
        let x = app.map.add_child(a, "X", None).unwrap();
        set_file_id(&mut app, x, "ID_X");
        let b = app.map.add_child(root, "B", None).unwrap();
        set_file_id(&mut app, b, "ID_B");
        assert!(app.capture_history_version().is_some());
        let version = app.list_history_versions(&file)[0].path.clone();
        // 当前：X 被移到根下（不再属于 A 子树），A 文本也被修改
        app.map.move_node(x, root, 2);
        app.map.find_mut(a).unwrap().text = "A 改".into();
        assert_eq!(app.map.parent_of(x), Some(root));
        let err = app
            .restore_history_branch(&version, "ID_A", &ctx)
            .unwrap_err();
        assert!(err.contains("恢复冲突"), "应为 ID 冲突：{err}");
        assert!(err.contains("ID_X"), "应指出冲突 ID：{err}");
        assert!(app.undo.is_empty(), "拒绝恢复不应产生撤销记录");
        assert_eq!(app.map.find(a).unwrap().text, "A 改");
        assert_eq!(app.map.parent_of(x), Some(root));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t14_恢复分支重映射外部箭头与撤销() {
        let ctx = Context::default();
        let dir = t15_dir("t14-arrows");
        let file = dir.join("doc.mm");
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.file_path = Some(file.clone());
        let root = app.map.root.id;
        set_file_id(&mut app, root, "ID_ROOT");
        let s = app.map.add_child(root, "S", None).unwrap();
        set_file_id(&mut app, s, "ID_S");
        let t = app.map.add_child(root, "T", None).unwrap();
        set_file_id(&mut app, t, "ID_T");
        let u = app.map.add_child(t, "U", None).unwrap();
        set_file_id(&mut app, u, "ID_U");
        app.map.find_mut(s).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_T".into(),
            target: Some(t),
            start_arrow: None,
            end_arrow: None,
            color: None,
            extra_attrs: Vec::new(),
        });
        app.map.find_mut(t).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_U".into(),
            target: Some(u),
            start_arrow: None,
            end_arrow: None,
            color: None,
            extra_attrs: Vec::new(),
        });
        assert!(app.capture_history_version().is_some());
        let version = app.list_history_versions(&file)[0].path.clone();
        app.map.find_mut(t).unwrap().text = "T 新".into();
        app.restore_history_branch(&version, "ID_T", &ctx).unwrap();
        let ids = mm::all_ids(&app.map);
        let new_t = *ids
            .iter()
            .find_map(|(rt, fid)| (fid == "ID_T").then_some(rt))
            .unwrap();
        let new_u = *ids
            .iter()
            .find_map(|(rt, fid)| (fid == "ID_U").then_some(rt))
            .unwrap();
        assert_ne!(new_t, t);
        assert_ne!(new_u, u);
        assert_eq!(app.map.find(new_t).unwrap().text, "T");
        assert_eq!(app.map.find(new_u).unwrap().text, "U");
        assert_eq!(app.map.parent_of(new_u), Some(new_t));
        let restored_t_arrows = &app.map.find(new_t).unwrap().arrowlinks;
        assert_eq!(restored_t_arrows.len(), 1);
        assert_eq!(restored_t_arrows[0].target, Some(new_u));
        assert_eq!(restored_t_arrows[0].destination, "ID_U");
        let arrows = &app.map.find(s).unwrap().arrowlinks;
        assert_eq!(arrows.len(), 1);
        assert_eq!(arrows[0].target, Some(new_t));
        assert_eq!(arrows[0].destination, "ID_T");
        // 一次撤销把内外部箭头都恢复指向原运行期目标
        app.do_undo(&ctx);
        assert_eq!(app.map.find(t).unwrap().text, "T 新");
        assert_eq!(app.map.find(s).unwrap().arrowlinks[0].target, Some(t));
        assert_eq!(app.map.find(t).unwrap().arrowlinks[0].target, Some(u));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t14_同父相对顺序变化判定为移动() {
        let dir = t15_dir("t14-reorder");
        let file = dir.join("doc.mm");
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.file_path = Some(file.clone());
        let root = app.map.root.id;
        set_file_id(&mut app, root, "ID_ROOT");
        let a = app.map.add_child(root, "A", None).unwrap();
        set_file_id(&mut app, a, "ID_A");
        let b = app.map.add_child(root, "B", None).unwrap();
        set_file_id(&mut app, b, "ID_B");
        let c = app.map.add_child(root, "C", None).unwrap();
        set_file_id(&mut app, c, "ID_C");
        assert!(app.capture_history_version().is_some());
        let version = app.list_history_versions(&file)[0].path.clone();
        app.map.move_node(b, root, 0); // 根子节点顺序 A,B,C → B,A,C
        let changes = app.diff_history_version(&version).unwrap();
        assert_eq!(
            changes.len(),
            2,
            "应只将相对顺序变化的 A/B 判为移动：{:?}",
            changes
        );
        assert!(changes.iter().all(|c| c.kind == HistoryKind::Moved));
        assert!(changes.iter().any(|c| c.id == "ID_A"));
        assert!(changes.iter().any(|c| c.id == "ID_B"));
        assert!(!changes.iter().any(|c| c.id == "ID_C"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t14_定时历史快照遵循间隔配置() {
        let ctx = Context::default();
        let dir = t15_dir("t14-tick");
        let file = dir.join("doc.mm");
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.file_path = Some(file.clone());
        app.prefs.history_interval_secs = 10;
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        app.dirty = true;
        app.map_rev = 2;
        app.last_history_rev = 0;
        let now = ctx.input(|i| i.time);
        app.last_history_time = now - 100.0;
        app.tick_history(&ctx);
        assert_eq!(app.list_history_versions(&file).len(), 1);
        // 间隔未到：即使内容已变也不记录
        app.map.find_mut(a).unwrap().text = "A2".into();
        app.map_rev = 3;
        app.tick_history(&ctx);
        assert_eq!(app.list_history_versions(&file).len(), 1);
        // 模拟间隔到达后再记录一版
        app.last_history_time = now - 100.0;
        app.tick_history(&ctx);
        assert_eq!(app.list_history_versions(&file).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t18_删除但保留孩子重要引用先确认并可撤销() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        set_file_id(&mut app, root, "ID_ROOT");
        let p = app.map.add_child(root, "P", None).unwrap();
        set_file_id(&mut app, p, "ID_P");
        let p1 = app.map.add_child(p, "P1", None).unwrap();
        set_file_id(&mut app, p1, "ID_P1");
        let p2 = app.map.add_child(p, "P2", None).unwrap();
        set_file_id(&mut app, p2, "ID_P2");
        let q = app.map.add_child(root, "Q", None).unwrap();
        set_file_id(&mut app, q, "ID_Q");
        app.map.find_mut(p).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_Q".into(),
            target: Some(q),
            ..Default::default()
        });
        app.map.find_mut(q).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_P".into(),
            target: Some(p),
            ..Default::default()
        });
        app.map.find_mut(q).unwrap().link = Some("#ID_P".into());

        app.select_only(p);
        app.delete_selected_keep_children(&ctx);
        let pending = app.pending_keep_delete.as_ref().expect("有引用时应先确认");
        assert_eq!(pending.incoming_arrows, 1);
        assert_eq!(pending.outgoing_arrows, 1);
        assert_eq!(pending.link_refs, 1);
        assert!(app.undo.is_empty(), "确认前不应修改地图");
        app.cancel_keep_delete(&ctx);
        assert!(app.pending_keep_delete.is_none());
        assert!(app.map.find(p).is_some());
        assert!(app.status.contains("取消"));

        app.select_only(p);
        app.delete_selected_keep_children(&ctx);
        app.confirm_keep_delete(&ctx);
        assert!(app.pending_keep_delete.is_none());
        assert!(app.map.find(p).is_none());
        assert_eq!(app.map.parent_of(p1), Some(root));
        assert_eq!(app.map.parent_of(p2), Some(root));
        assert_eq!(app.map.index_of(root, p1), Some(0));
        assert_eq!(app.map.index_of(root, p2), Some(1));
        assert_eq!(app.map.parent_of(q), Some(root));
        assert!(app.map.find(q).unwrap().arrowlinks.is_empty());
        assert_eq!(app.map.find(q).unwrap().link.as_deref(), Some("#ID_P"));
        assert_eq!(app.undo.len(), 1);
        assert_eq!(app.selected, Some(p1));
        assert!(app.status.contains("保留 2 个孩子"));

        app.do_undo(&ctx);
        assert!(app.map.find(p).is_some());
        assert_eq!(app.map.parent_of(p1), Some(p));
        assert_eq!(app.map.parent_of(p2), Some(p));
        assert_eq!(app.map.find(q).unwrap().arrowlinks.len(), 1);
        assert_eq!(app.map.find(p).unwrap().arrowlinks.len(), 1);
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![p, q]
        );
    }

    #[test]
    fn t18_无引用直接删除保留孩子且根节点禁用() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let p = app.map.add_child(root, "P", None).unwrap();
        let p1 = app.map.add_child(p, "P1", None).unwrap();
        let p2 = app.map.add_child(p, "P2", None).unwrap();
        let q = app.map.add_child(root, "Q", None).unwrap();

        app.select_only(root);
        app.delete_selected_keep_children(&ctx);
        assert!(app.pending_keep_delete.is_none());
        assert!(app.undo.is_empty());
        assert!(app.status.contains("根节点不能删除"));
        assert!(app.map.find(root).is_some());

        app.select_only(p);
        app.delete_selected_keep_children(&ctx);
        assert!(app.pending_keep_delete.is_none(), "无引用不应弹出确认");
        assert!(app.map.find(p).is_none());
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![p1, p2, q]
        );
        assert_eq!(app.undo.len(), 1);
        assert_eq!(app.selected, Some(p1));
        assert!(app.status.contains("保留 2 个孩子"));
        app.do_undo(&ctx);
        assert!(app.map.find(p).is_some());
        assert_eq!(app.map.parent_of(p1), Some(p));
        assert_eq!(app.map.parent_of(p2), Some(p));
    }

    #[test]
    fn t19_快速复制与ctrl拖动复制保持id唯一可撤销() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        set_file_id(&mut app, root, "ID_ROOT");
        let a = app.map.add_child(root, "A", None).unwrap();
        set_file_id(&mut app, a, "ID_A");
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        set_file_id(&mut app, a1, "ID_A1");
        let b = app.map.add_child(root, "B", None).unwrap();
        set_file_id(&mut app, b, "ID_B");

        app.select_only(a);
        app.duplicate_selected_branch(&ctx);
        assert_eq!(app.undo.len(), 1);
        let copy_id = app.map.root.children[1].id;
        assert_ne!(copy_id, a);
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, copy_id, b]
        );
        assert_eq!(app.map.find(copy_id).unwrap().text, "A");
        assert_eq!(app.map.find(copy_id).unwrap().children[0].text, "A1");
        let copy_child = app.map.find(copy_id).unwrap().children[0].id;
        assert_ne!(copy_child, a1);
        assert!(app.map.find(copy_id).unwrap().file_id.is_none());
        assert!(app.map.find(copy_child).unwrap().file_id.is_none());
        let xml = mm::to_xml(&app.map).unwrap();
        assert_eq!(xml.matches("ID=\"ID_A\"").count(), 1, "复制不得产生重复 ID");
        assert_eq!(xml.matches("ID=\"ID_A1\"").count(), 1);
        assert_eq!(app.selected, Some(copy_id));
        assert_eq!(mm::all_ids(&app.map).len(), app.map.total_nodes());
        app.do_undo(&ctx);
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, b]
        );

        // Ctrl 拖动到 B 之后：插入副本而非移动，父与孩子都获得新 ID
        app.drag = Some(Dragging {
            id: a,
            pointer: Pos2::ZERO,
            copy: true,
        });
        app.drop_target = Some(DropTarget {
            node_id: b,
            zone: DropZone::After,
        });
        app.finish_drag(&ctx);
        assert_eq!(app.undo.len(), 1);
        assert_eq!(app.map.root.children.len(), 3);
        assert_eq!(app.map.root.children[0].id, a, "原分支应保留");
        assert_eq!(app.map.root.children[1].id, b);
        let dragged_copy = app.map.root.children[2].id;
        assert_ne!(dragged_copy, a);
        assert_eq!(app.map.find(dragged_copy).unwrap().text, "A");
        assert_eq!(app.map.find(dragged_copy).unwrap().children[0].text, "A1");
        assert_ne!(app.map.find(dragged_copy).unwrap().children[0].id, a1);
        assert!(app.map.find(dragged_copy).unwrap().file_id.is_none());
        assert_eq!(app.selected, Some(dragged_copy));
        assert!(app.status.contains("Ctrl 拖动"));
        app.do_undo(&ctx);
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, b]
        );
    }

    #[test]
    fn t19_复制纯文字替换剪贴板且不改文档() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "节点文字", None).unwrap();
        app.clipboard = vec![Node::new(1, "旧内部子树")];
        app.clipboard_text = Some("旧内部子树".into());
        app.select_only(a);
        app.copy_selected_text(&ctx);
        assert!(app.clipboard.is_empty(), "纯文字复制应替换内部子树剪贴板");
        assert_eq!(app.clipboard_text.as_deref(), Some("节点文字"));
        assert!(app.undo.is_empty());
        assert!(!app.dirty);
        assert!(app.status.contains("纯文字"));
        // 即使外部文本与上次复制文本相同，也不能误用已清掉的旧内部子树
        app.paste_into_selected(&ctx, Some("节点文字"));
        let pasted = app.map.find(a).unwrap().children.last().unwrap().clone();
        assert_eq!(pasted.text, "节点文字");
        let mut has_old_clipboard = false;
        app.map.for_each(|n| {
            if n.text == "旧内部子树" {
                has_old_clipboard = true;
            }
        });
        assert!(!has_old_clipboard);
    }

    #[test]
    fn t19_同级与子节点排序一次撤销并保持选择() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a10 = app.map.add_child(root, "A10", None).unwrap();
        let a2 = app.map.add_child(root, "A2", None).unwrap();
        let a1 = app.map.add_child(root, "A1", None).unwrap();
        app.select_only(a10);
        app.sort_siblings(ChildSort::Natural, &ctx);
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a1, a2, a10]
        );
        assert_eq!(app.selected, Some(a10));
        assert_eq!(app.undo.len(), 1);
        assert!(app.status.contains("自然数"));
        app.do_undo(&ctx);
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a10, a2, a1]
        );

        let parent = app.map.add_child(root, "日期父节点", None).unwrap();
        let may2 = app.map.add_child(parent, "项目 2024-05-02", None).unwrap();
        let missing = app.map.add_child(parent, "无日期", None).unwrap();
        let apr30 = app
            .map
            .add_child(parent, "会议 2024年4月30日", None)
            .unwrap();
        app.select_only(parent);
        app.sort_selected_children(ChildSort::Date, &ctx);
        assert_eq!(
            app.map
                .find(parent)
                .unwrap()
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![apr30, may2, missing]
        );
        assert_eq!(app.selected, Some(parent));
        assert_eq!(app.undo.len(), 1);
        // 已排序再排不留下额外撤销记录
        app.sort_selected_children(ChildSort::Date, &ctx);
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);
        assert_eq!(
            app.map
                .find(parent)
                .unwrap()
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![may2, missing, apr30]
        );
    }

    #[test]
    fn t16_上方兄弟insert加子与中文候选不创建节点() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let shift = eframe::egui::Modifiers {
            shift: true,
            ..Default::default()
        };
        app.select_only(b);
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::Enter)],
            shift,
        );
        assert!(app.editing.as_ref().map(|e| e.is_new).unwrap_or(false));
        let inserted = app.editing.as_ref().unwrap().id;
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, inserted, b]
        );
        app.cancel_edit(&ctx);
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, b]
        );
        assert!(app.undo.is_empty(), "Esc/取消不应留下空节点或撤销");

        // Insert 加子
        app.select_only(a);
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::Insert)],
            eframe::egui::Modifiers::default(),
        );
        let child = app.editing.as_ref().unwrap().id;
        assert_eq!(app.map.parent_of(child), Some(a));
        app.cancel_edit(&ctx);
        assert!(app.map.find(child).is_none());

        // IME 候选组合期间按 Enter：不得被全局快捷键当成“添加兄弟/子节点”
        app.select_only(b);
        run_shortcuts(
            &mut app,
            &ctx,
            vec![
                eframe::egui::Event::Ime(eframe::egui::ImeEvent::Preedit("hou".into())),
                key_event(eframe::egui::Key::Enter),
            ],
            eframe::egui::Modifiers::default(),
        );
        assert!(app.editing.is_none());
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, b]
        );
        assert!(app.undo.is_empty());

        // IME 提交文本：直接进入编辑并把提交文本追加到主选节点
        app.select_only(a);
        run_shortcuts(
            &mut app,
            &ctx,
            vec![eframe::egui::Event::Ime(eframe::egui::ImeEvent::Commit(
                "中文".into(),
            ))],
            eframe::egui::Modifiers::default(),
        );
        assert_eq!(app.editing.as_ref().unwrap().id, a);
        assert_eq!(app.editing.as_ref().unwrap().buf, "A中文");
        app.cancel_edit(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "A");
    }

    #[test]
    fn t16_直接键入编辑与esc取消及插入时间() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "旧", None).unwrap();
        app.select_only(a);
        // “f” 不再触发适应窗口，而是直接编辑
        app.fit_pending = false;
        run_shortcuts(
            &mut app,
            &ctx,
            vec![eframe::egui::Event::Text("f".into())],
            eframe::egui::Modifiers::default(),
        );
        assert!(app.editing.is_some());
        assert!(!app.fit_pending);
        assert_eq!(app.editing.as_ref().unwrap().buf, "旧f");
        app.cancel_edit(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "旧");

        // 直接键入“新”并提交，一次撤销
        app.select_only(a);
        run_shortcuts(
            &mut app,
            &ctx,
            vec![eframe::egui::Event::Text("新".into())],
            eframe::egui::Modifiers::default(),
        );
        assert_eq!(app.editing.as_ref().unwrap().buf, "旧新");
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "旧新");
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "旧");

        // 适应窗口改由 Ctrl+Shift+F；Ctrl+F 搜索不受影响
        let search_mods = eframe::egui::Modifiers {
            command: true,
            ..Default::default()
        };
        app.search.open = false;
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::F)],
            search_mods,
        );
        assert!(app.search.open, "Ctrl+F 仍应打开搜索");
        let fit_mods = eframe::egui::Modifiers {
            command: true,
            shift: true,
            ..Default::default()
        };
        app.fit_pending = false;
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::F)],
            fit_mods,
        );
        assert!(app.fit_pending);

        // 插入当前 UTC 时间（非编辑）并一次撤销
        app.select_only(a);
        app.insert_current_time(&ctx);
        let stamped = app.map.find(a).unwrap().text.clone();
        assert!(stamped.starts_with("旧 "));
        assert!(stamped.contains(" UTC"));
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "旧");
        // 编辑中插入时间只改缓冲区，Esc/取消不写入
        app.select_only(a);
        let prev_dirty = app.dirty;
        app.start_edit(a, false, prev_dirty);
        app.insert_current_time(&ctx);
        let buf = app.editing.as_ref().unwrap().buf.clone();
        assert!(buf.starts_with("旧 "));
        assert!(buf.contains(" UTC"));
        app.cancel_edit(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "旧");
        // 新的空节点取消后不留空节点
        app.select_only(root);
        app.add_child_node(&ctx);
        let new_child = app.editing.as_ref().unwrap().id;
        app.cancel_edit(&ctx);
        assert!(app.map.find(new_child).is_none());
    }

    #[test]
    fn t17_按光标拆分保留子树样式与emoji边界() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let n = app.map.add_child(root, "旧文字", None).unwrap();
        let n1 = app.map.add_child(n, "子1", None).unwrap();
        let n2 = app.map.add_child(n, "子2", None).unwrap();
        let after = app.map.add_child(root, "后", None).unwrap();
        set_file_id(&mut app, n, "ID_N");
        {
            let node = app.map.find_mut(n).unwrap();
            node.position = Some("left".into());
            node.color = Some("#112233".into());
            node.style = Some("bubble".into());
            node.icons = vec!["idea".into()];
            node.note = Some("原备注".into());
            node.link = Some("#ID_N".into());
        }
        let prev_dirty = app.dirty;
        app.start_edit(n, false, prev_dirty);
        app.editing.as_mut().unwrap().buf = "中文😀尾巴".into();
        assert!(app.split_editing_at(3, &ctx));
        assert!(app.editing.is_none());
        let new_id = app.selected.expect("拆分后应选中新节点");
        assert_ne!(new_id, n);
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|c| c.id)
                .collect::<Vec<_>>(),
            vec![n, new_id, after]
        );
        {
            let original = app.map.find(n).unwrap();
            assert_eq!(original.text, "中文😀");
            assert_eq!(
                original.children.iter().map(|c| c.id).collect::<Vec<_>>(),
                vec![n1, n2]
            );
            assert_eq!(original.note.as_deref(), Some("原备注"));
            assert_eq!(original.file_id.as_deref(), Some("ID_N"));
            assert_eq!(original.link.as_deref(), Some("#ID_N"));
            let split = app.map.find(new_id).unwrap();
            assert_eq!(split.text, "尾巴");
            assert!(split.children.is_empty());
            assert_eq!(split.position.as_deref(), Some("left"));
            assert_eq!(split.color.as_deref(), Some("#112233"));
            assert_eq!(split.style.as_deref(), Some("bubble"));
            assert_eq!(split.icons, vec!["idea".to_string()]);
            assert_eq!(split.file_id, None);
            assert_eq!(split.note, None);
            assert_eq!(split.link, None);
        }
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|c| c.id)
                .collect::<Vec<_>>(),
            vec![n, after]
        );
        assert_eq!(app.map.find(n).unwrap().text, "旧文字");
        assert_eq!(app.map.find(n).unwrap().children.len(), 2);

        // 光标在文字边界时拒绝拆分，仍留在编辑状态。
        let prev_dirty = app.dirty;
        app.start_edit(n, false, prev_dirty);
        app.editing.as_mut().unwrap().buf = "AB".into();
        assert!(!app.split_editing_at(0, &ctx));
        assert!(!app.split_editing_at(2, &ctx));
        assert!(app.editing.is_some());
        app.cancel_edit(&ctx);

        // ZWJ 家庭 emoji 内部的光标位置应向前对齐到完整序列之后，不截断序列。
        let z = app.map.add_child(root, "A👨‍👩‍👧B", None).unwrap();
        let prev_dirty = app.dirty;
        app.start_edit(z, false, prev_dirty);
        assert!(app.split_editing_at(2, &ctx));
        let z2 = app.selected.expect("拆分后应选中新节点");
        let first = app.map.find(z).unwrap().text.clone();
        let second = app.map.find(z2).unwrap().text.clone();
        assert_eq!(first, "A👨‍👩‍👧");
        assert_eq!(second, "B");
        assert_eq!(format!("{first}{second}"), "A👨‍👩‍👧B");

        // 根节点不支持拆分。
        let prev_dirty = app.dirty;
        app.start_edit(root, false, prev_dirty);
        app.editing.as_mut().unwrap().buf = "AB".into();
        assert!(!app.split_editing_at(1, &ctx));
        assert!(app.editing.is_some());
        app.cancel_edit(&ctx);
    }

    #[test]
    fn t17_合并备注冲突先预览并重映射引用() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        set_file_id(&mut app, a, "ID_A");
        set_file_id(&mut app, b, "ID_B");
        set_file_id(&mut app, c, "ID_C");
        {
            let node = app.map.find_mut(a).unwrap();
            node.note = Some("备注 A".into());
            node.note_html = Some(
                "<html><head><style>p{color:red}</style></head><body><p><b>备注 A</b></p></body></html>"
                    .into(),
            );
            node.icons = vec!["idea".into()];
        }
        {
            let node = app.map.find_mut(b).unwrap();
            node.note = Some("备注 B".into());
            node.note_html = Some(
                "<html><head><style>p{color:red}</style></head><body><p><i>备注 B</i></p></body></html>"
                    .into(),
            );
            node.icons = vec!["idea".into(), "star".into()];
            node.arrowlinks.push(ArrowLink {
                destination: "ID_C".into(),
                target: Some(c),
                start_arrow: None,
                end_arrow: None,
                color: None,
                extra_attrs: Vec::new(),
            });
        }
        {
            let node = app.map.find_mut(c).unwrap();
            node.link = Some("#ID_B".into());
            node.arrowlinks.push(ArrowLink {
                destination: "ID_B".into(),
                target: Some(b),
                start_arrow: None,
                end_arrow: None,
                color: None,
                extra_attrs: Vec::new(),
            });
        }
        app.select_only(a);
        app.toggle_select_node(b);
        app.merge_selected_siblings(&ctx);
        let pending = app.pending_merge.as_ref().expect("两个备注应先预览");
        assert_eq!(pending.run, vec![a, b]);
        assert_eq!(pending.text, "A\nB");
        assert_eq!(pending.note.as_deref(), Some("备注 A\n\n备注 B"));
        assert_eq!(pending.note_sources, 2);
        assert!(pending.note_formatting_lost);
        assert_eq!(pending.children_added, 1);
        // 预览期间树与撤销栈不变。
        assert_eq!(app.map.root.children.len(), 3);
        assert_eq!(app.map.find(a).unwrap().text, "A");
        assert!(app.map.find(b).is_some());
        assert!(app.undo.is_empty());
        app.cancel_merge(&ctx);
        assert!(app.pending_merge.is_none());
        assert_eq!(app.map.root.children.len(), 3);

        app.merge_selected_siblings(&ctx);
        assert!(app.pending_merge.is_some());
        app.confirm_merge(&ctx);
        assert!(app.pending_merge.is_none());
        {
            let merged = app.map.find(a).expect("保留第一个节点");
            assert_eq!(merged.text, "A\nB");
            assert_eq!(merged.note.as_deref(), Some("备注 A\n\n备注 B"));
            assert_eq!(merged.note_html, None);
            assert_eq!(merged.file_id.as_deref(), Some("ID_A"));
            assert_eq!(merged.icons, vec!["idea".to_string(), "star".to_string()]);
            assert_eq!(
                merged.children.iter().map(|n| n.id).collect::<Vec<_>>(),
                vec![a1, b1]
            );
            assert_eq!(merged.arrowlinks.len(), 1);
            assert_eq!(merged.arrowlinks[0].target, Some(c));
        }
        assert!(app.map.find(b).is_none());
        assert!(app.map.find(b1).is_some());
        assert_eq!(app.map.parent_of(a1), Some(a));
        assert_eq!(app.map.parent_of(b1), Some(a));
        {
            let node = app.map.find(c).unwrap();
            assert_eq!(node.link.as_deref(), Some("#ID_A"));
            assert_eq!(node.arrowlinks[0].target, Some(a));
            assert_eq!(node.arrowlinks[0].destination, "ID_A");
        }
        assert_eq!(app.selected, Some(a));
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "A");
        assert_eq!(app.map.find(a).unwrap().children.len(), 1);
        assert_eq!(app.map.find(b).unwrap().children[0].id, b1);
        assert_eq!(app.map.find(c).unwrap().arrowlinks[0].target, Some(b));
        assert_eq!(app.map.find(c).unwrap().link.as_deref(), Some("#ID_B"));
    }

    #[test]
    fn t17_合并无备注直接执行_采纳id并拒绝非相邻() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        set_file_id(&mut app, b, "ID_B");
        set_file_id(&mut app, c, "ID_C");
        {
            let node = app.map.find_mut(c).unwrap();
            node.link = Some("#ID_B".into());
            node.arrowlinks.push(ArrowLink {
                destination: "ID_B".into(),
                target: Some(b),
                start_arrow: None,
                end_arrow: None,
                color: None,
                extra_attrs: Vec::new(),
            });
        }
        // 单选与下一个同级合并；两个节点都没有备注，不需要预览。
        app.select_only(a);
        app.merge_selected_siblings(&ctx);
        assert!(app.pending_merge.is_none());
        {
            let merged = app.map.find(a).unwrap();
            assert_eq!(merged.text, "A\nB");
            assert_eq!(merged.file_id.as_deref(), Some("ID_B"));
            assert_eq!(
                merged.children.iter().map(|n| n.id).collect::<Vec<_>>(),
                vec![b1]
            );
            assert!(app.map.find(b).is_none());
            assert_eq!(
                app.map
                    .root
                    .children
                    .iter()
                    .map(|n| n.id)
                    .collect::<Vec<_>>(),
                vec![a, c]
            );
        }
        {
            let node = app.map.find(c).unwrap();
            assert_eq!(node.link.as_deref(), Some("#ID_B"));
            assert_eq!(node.arrowlinks[0].target, Some(a));
            assert_eq!(node.arrowlinks[0].destination, "ID_B");
        }
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);
        assert!(app.map.find(b).is_some());
        assert_eq!(app.map.find(b).unwrap().children[0].id, b1);

        // 多选非相邻的同级节点：拒绝且不改变树。
        app.select_only(a);
        app.toggle_select_node(c);
        app.merge_selected_siblings(&ctx);
        assert!(app.pending_merge.is_none());
        assert_eq!(app.map.root.children.len(), 3);
        assert_eq!(app.map.find(a).unwrap().text, "A");
        assert!(app.undo.is_empty());

        // 多个不同 LINK 无法无损保留：拒绝。
        app.map.find_mut(a).unwrap().link = Some("https://a.example".into());
        app.map.find_mut(b).unwrap().link = Some("https://b.example".into());
        app.select_only(a);
        app.merge_selected_siblings(&ctx);
        assert!(app.pending_merge.is_none());
        assert_eq!(app.map.root.children.len(), 3);
        assert_eq!(app.map.find(a).unwrap().text, "A");
        assert!(app.undo.is_empty());
    }

    #[test]
    fn t20_范围命令明确区分全选同级孩子与整分支() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let a2 = app.map.add_child(a, "A2", None).unwrap();
        let a1a = app.map.add_child(a1, "A1a", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();

        app.select_only(a);
        app.select_siblings(&ctx);
        assert_eq!(app.selected, Some(a));
        assert_eq!(app.selected_ids(), vec![a, b]);
        assert!(!app.selected_ids().contains(&root));

        app.select_only(a);
        app.select_direct_children(&ctx);
        assert_eq!(app.selected, Some(a1));
        assert_eq!(app.selected_ids(), vec![a1, a2]);
        assert!(!app.selected_ids().contains(&a1a));
        assert!(!app.selected_ids().contains(&a));

        app.select_only(a);
        app.select_branch(&ctx);
        assert_eq!(app.selected, Some(a));
        assert_eq!(app.selected_ids(), vec![a, a1, a1a, a2]);
        assert!(!app.selected_ids().contains(&b));

        app.select_only(b1);
        app.select_all_nodes(&ctx);
        assert_eq!(app.selected, Some(b1));
        let all = app.selected_ids();
        assert_eq!(all.len(), app.map.total_nodes());
        for id in [root, a, b, a1, a2, a1a, b1] {
            assert!(all.contains(&id), "全选应包含 {id}");
        }

        app.select_only(root);
        app.select_siblings(&ctx);
        assert_eq!(app.selected, Some(root));
        assert_eq!(app.selected_ids(), vec![root]);
        app.select_only(a1a);
        app.select_direct_children(&ctx);
        assert_eq!(app.selected, Some(a1a));
        assert_eq!(app.selected_ids(), vec![a1a]);
        assert!(app.undo.is_empty(), "范围选择不应产生撤销记录");
    }

    #[test]
    fn t20_框选按屏幕矩形命中且缩放平移后仍准确() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let a1a = app.map.add_child(a1, "A1a", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        let canvas = Rect::from_min_size(
            eframe::egui::pos2(0.0, 0.0),
            eframe::egui::vec2(2000.0, 1500.0),
        );
        app.canvas = canvas;
        app.layout = crate::layout::layout(&app.map, &app.style, |n, f| {
            eframe::egui::vec2(n.text.chars().count() as f32 * f * 0.6, f * 1.2)
        });
        let leaf = a1a;
        let screen = |app: &FreemindApp, id: NodeId| {
            app.view
                .rect_to_screen(app.canvas, app.layout.boxes.get(&id).unwrap().rect)
        };

        // 初始缩放/平移。
        app.view.zoom = 1.0;
        app.view.pan = Vec2::ZERO;
        let leaf_screen = screen(&app, leaf);
        app.marquee = Some(Marquee {
            start: leaf_screen.min,
            current: leaf_screen.max,
        });
        app.finish_marquee(&ctx, canvas);
        assert!(app.marquee.is_none());
        assert_eq!(app.selected, Some(leaf));
        assert_eq!(app.selected_ids(), vec![leaf]);

        // 改变缩放与平移后，以新屏幕坐标框选同一节点仍然准确。
        app.clear_selection();
        app.view.zoom = 1.75;
        app.view.pan = Vec2::new(140.0, -85.0);
        let leaf_screen = screen(&app, leaf);
        app.marquee = Some(Marquee {
            start: eframe::egui::pos2(leaf_screen.max.x, leaf_screen.max.y),
            current: eframe::egui::pos2(leaf_screen.min.x, leaf_screen.min.y),
        });
        app.finish_marquee(&ctx, canvas);
        assert_eq!(app.selected, Some(leaf));
        assert_eq!(app.selected_ids(), vec![leaf]);

        let b1_screen = screen(&app, b1);
        app.marquee = Some(Marquee {
            start: b1_screen.min,
            current: b1_screen.max,
        });
        app.finish_marquee(&ctx, canvas);
        assert_eq!(app.selected, Some(b1));
        assert_eq!(app.selected_ids(), vec![b1]);

        // Ctrl/Cmd + 框选追加到原选区，主选保持不变。
        app.select_only(root);
        let leaf_screen = screen(&app, leaf);
        let mut raw = eframe::egui::RawInput::default();
        raw.modifiers.command = true;
        raw.focused = true;
        let _ = ctx.run(raw, |ctx| {
            app.marquee = Some(Marquee {
                start: leaf_screen.min,
                current: leaf_screen.max,
            });
            app.finish_marquee(ctx, canvas);
        });
        assert_eq!(app.selected, Some(root));
        let ids = app.selected_ids();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&root) && ids.contains(&leaf));
    }

    #[test]
    fn t21_批量复制去重祖先并按文档顺序粘贴() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let _a2 = app.map.add_child(a, "A2", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        set_file_id(&mut app, a, "ID_A");
        set_file_id(&mut app, a1, "ID_A1");

        app.select_only(c);
        app.toggle_select_node(b1);
        app.toggle_select_node(a1);
        app.toggle_select_node(a);
        app.copy_selected(&ctx);
        assert_eq!(
            app.clipboard
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A", "B1", "C"],
            "批量复制应去重祖先（A1 被 A 覆盖）并按文档顺序保存"
        );
        assert_eq!(
            app.clipboard[0]
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A1", "A2"]
        );
        assert!(app.undo.is_empty());
        assert!(app.status.contains("3 个顶层节点"));

        app.select_only(b);
        app.paste_into_selected(&ctx, None);
        let b_children = app.map.find(b).unwrap().children.clone();
        assert_eq!(
            b_children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["B1", "A", "B1", "C"]
        );
        let new_ids: Vec<NodeId> = b_children[1..].iter().map(|n| n.id).collect();
        assert_eq!(app.selected_ids(), new_ids);
        assert_eq!(app.undo.len(), 1);
        assert!(app.status.contains("3 个顶层子树"));
        let new_a = app.map.find(new_ids[0]).unwrap();
        assert!(new_a.file_id.is_none());
        assert!(new_a.children[0].file_id.is_none());
        assert_ne!(new_a.children[0].id, a1);
        assert_eq!(mm::all_ids(&app.map).len(), app.map.total_nodes());
        app.do_undo(&ctx);
        assert_eq!(
            app.map
                .find(b)
                .unwrap()
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["B1"]
        );

        // 根节点参与多选时不复制根；其后代仍按祖先去重。
        app.select_only(root);
        app.toggle_select_node(a);
        app.toggle_select_node(a1);
        app.copy_selected(&ctx);
        assert_eq!(
            app.clipboard
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A"]
        );
    }

    #[test]
    fn t21_批量剪切忽略根去重祖先并一次撤销() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let _b1 = app.map.add_child(b, "B1", None).unwrap();

        app.select_only(root);
        app.toggle_select_node(a);
        app.toggle_select_node(a1);
        app.toggle_select_node(b);
        app.cut_selected(&ctx);
        assert!(app.map.find(a).is_none());
        assert!(app.map.find(a1).is_none());
        assert!(app.map.find(b).is_none());
        assert!(app.map.find(root).is_some());
        assert!(app.map.find(c).is_some());
        assert_eq!(
            app.clipboard
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A", "B"]
        );
        assert_eq!(
            app.clipboard[0]
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A1"]
        );
        assert_eq!(app.selected, Some(root));
        assert_eq!(app.undo.len(), 1);
        assert!(app.status.contains("2 个顶层节点"));
        app.do_undo(&ctx);
        assert!(app.map.find(a).is_some());
        assert!(app.map.find(a1).is_some());
        assert!(app.map.find(b).is_some());

        // 只选根：拒绝且不产生撤销/不改文档。
        app.select_only(root);
        let before = mm::to_xml(&app.map).unwrap();
        app.cut_selected(&ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert!(app.status.contains("根节点不能剪切"));
    }

    #[test]
    fn t21_批量插入共同父节点按位置归组并可取消() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let _a2 = app.map.add_child(a, "A2", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        app.map.find_mut(a).unwrap().position = Some("left".into());
        app.map.find_mut(b).unwrap().position = Some("right".into());
        set_file_id(&mut app, a, "ID_A");

        app.select_only(a);
        app.toggle_select_node(a1);
        app.toggle_select_node(b1);
        assert_eq!(app.batch_top_level_selected(), vec![a, b1]);
        let total_before = app.map.total_nodes();
        app.insert_parent_node(&ctx);
        let new_id = app.editing.as_ref().expect("应进入共同父节点编辑").id;
        assert!(app.editing.as_ref().unwrap().is_new);
        assert_eq!(app.selected, Some(new_id));
        assert_eq!(app.undo.len(), 1);
        assert_eq!(app.map.total_nodes(), total_before + 1);
        let root_children: Vec<NodeId> = app
            .map
            .find(root)
            .unwrap()
            .children
            .iter()
            .map(|n| n.id)
            .collect();
        assert_eq!(root_children, vec![new_id, b, c]);
        let parent = app.map.find(new_id).unwrap();
        assert_eq!(
            parent
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A", "B1"]
        );
        assert_eq!(parent.position.as_deref(), Some("left"));
        assert_eq!(
            app.map
                .find(a)
                .unwrap()
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A1", "A2"]
        );
        assert!(app.map.find(b).unwrap().children.is_empty());
        assert_eq!(app.map.find(a).unwrap().position, None);
        assert_eq!(app.map.find(b1).unwrap().position, None);
        assert_eq!(app.map.find(a).unwrap().file_id.as_deref(), Some("ID_A"));
        assert!(app.status.contains("共同父节点"));

        app.cancel_edit(&ctx);
        assert!(app.editing.is_none());
        assert!(app.map.find(new_id).is_none());
        assert_eq!(app.map.total_nodes(), total_before);
        let root_children: Vec<NodeId> = app
            .map
            .find(root)
            .unwrap()
            .children
            .iter()
            .map(|n| n.id)
            .collect();
        assert_eq!(root_children, vec![a, b, c]);
        assert_eq!(app.map.find(b).unwrap().children[0].id, b1);
        assert_eq!(app.map.find(a).unwrap().position.as_deref(), Some("left"));
        assert!(app.undo.is_empty());
        assert!(!app.dirty);

        app.select_only(root);
        let before = mm::to_xml(&app.map).unwrap();
        app.insert_parent_node(&ctx);
        assert!(app.editing.is_none());
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert!(app.status.contains("根节点不能插入父节点"));
    }

    #[test]
    fn t21_多选拖拽按文档顺序移动去重祖先并阻止循环() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let _a2 = app.map.add_child(a, "A2", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        let _c1 = app.map.add_child(c, "C1", None).unwrap();

        // 选中 A、A1（后代应去重）、B，主选是 B；拖到 C 之后。
        app.select_only(a);
        app.toggle_select_node(a1);
        app.toggle_select_node(b);
        assert_eq!(app.drag_group_for(b), vec![a, b]);
        app.drag = Some(Dragging {
            id: b,
            pointer: Pos2::ZERO,
            copy: false,
        });
        app.drop_target = Some(DropTarget {
            node_id: c,
            zone: DropZone::After,
        });
        app.finish_drag(&ctx);
        assert_eq!(
            app.map
                .find(root)
                .unwrap()
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![c, a, b],
            "整组按文档顺序插入，A1 不应被单独移动"
        );
        assert_eq!(app.selected, Some(b));
        assert_eq!(app.selected_ids(), vec![b, a]);
        assert_eq!(app.undo.len(), 1);
        assert!(app.status.contains("已移动 2 个节点"));
        assert_eq!(
            app.map
                .find(a)
                .unwrap()
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A1", "A2"]
        );
        assert_eq!(app.map.find(b).unwrap().children[0].id, b1);
        app.do_undo(&ctx);
        assert_eq!(
            app.map
                .find(root)
                .unwrap()
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, b, c]
        );

        // 失败路径：把 A、B 拖进 A 的后代 A1，必须整组拒绝、无撤销/无文档变化。
        app.select_only(a);
        app.toggle_select_node(b);
        let before = mm::to_xml(&app.map).unwrap();
        let redo_before = app.redo.len();
        app.drag = Some(Dragging {
            id: b,
            pointer: Pos2::ZERO,
            copy: false,
        });
        app.drop_target = Some(DropTarget {
            node_id: a1,
            zone: DropZone::Into,
        });
        app.finish_drag(&ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert_eq!(app.redo.len(), redo_before, "失败操作不得丢失重做栈");
        assert!(app.status.contains("不能把选中的节点移动"));
        assert_eq!(app.selected_ids(), vec![b, a]);
        assert!(app.drag.is_none() && app.drop_target.is_none());
    }

    #[test]
    fn t21_多选拖拽复制保持源节点并按文档顺序插入() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        let _a1 = app.map.add_child(a, "A1", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        let c1 = app.map.add_child(c, "C1", None).unwrap();
        set_file_id(&mut app, a, "ID_A");
        set_file_id(&mut app, b1, "ID_B1");

        app.select_only(a);
        app.toggle_select_node(b1);
        assert_eq!(app.drag_group_for(b1), vec![a, b1]);
        app.drag = Some(Dragging {
            id: b1,
            pointer: Pos2::ZERO,
            copy: true,
        });
        app.drop_target = Some(DropTarget {
            node_id: c,
            zone: DropZone::Into,
        });
        app.finish_drag(&ctx);
        assert_eq!(
            app.map
                .find(root)
                .unwrap()
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, b, c],
            "复制不得删除源节点"
        );
        assert!(app.map.find(b).unwrap().children.iter().any(|n| n.id == b1));
        let c_children = app.map.find(c).unwrap().children.clone();
        assert_eq!(
            c_children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["C1", "A", "B1"]
        );
        let new_ids: Vec<NodeId> = c_children[1..].iter().map(|n| n.id).collect();
        assert_ne!(new_ids[0], a);
        assert_ne!(new_ids[1], b1);
        assert_eq!(c_children[0].id, c1);
        assert_eq!(app.selected, Some(new_ids[1]));
        assert_eq!(app.selected_ids(), vec![new_ids[1], new_ids[0]]);
        assert!(app.status.contains("已复制 2 个节点（Ctrl 拖动）"));
        assert_eq!(app.undo.len(), 1);
        assert!(app.map.find(new_ids[0]).unwrap().file_id.is_none());
        assert!(app.map.find(new_ids[1]).unwrap().file_id.is_none());
        assert_eq!(mm::all_ids(&app.map).len(), app.map.total_nodes());
        app.do_undo(&ctx);
        assert_eq!(
            app.map
                .find(c)
                .unwrap()
                .children
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![c1]
        );
    }

    #[test]
    fn t21_批量剪贴板换行差异仍按内部子树粘贴() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        app.map.find_mut(a).unwrap().note = Some("备注保留".into());
        app.select_only(a);
        app.toggle_select_node(b1);
        app.copy_selected(&ctx);
        let saved = app.clipboard_text.clone().unwrap();
        let crlf = saved.replace('\n', "\r\n");
        app.select_only(b);
        app.paste_into_selected(&ctx, Some(&crlf));
        let children = app.map.find(b).unwrap().children.clone();
        assert_eq!(children.len(), 3);
        let pasted_a = &children[1];
        assert_eq!(pasted_a.text, "A");
        assert_eq!(
            pasted_a.note.as_deref(),
            Some("备注保留"),
            "CRLF 不应让内部批量剪贴板退化为纯文本解析"
        );
        assert_eq!(pasted_a.children[0].text, "A1");
        assert_ne!(pasted_a.id, a);
        assert_ne!(pasted_a.children[0].id, a1);
        assert_eq!(app.undo.len(), 1);
    }

    #[test]
    fn t06_搜索范围与命中计数() {
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "Alpha 标题", None).unwrap();
        app.map.find_mut(a).unwrap().note = Some("alpha 备注".into());
        let b = app.map.add_child(root, "beta", None).unwrap();
        app.map.find_mut(b).unwrap().note = Some("ALPHA 备注".into());
        let _c = app.map.add_child(root, "gamma", None).unwrap();
        let d = app.map.add_child(root, "旧文本", None).unwrap();
        app.map.find_mut(d).unwrap().rich_html = Some(
            "<html><head><style>p{margin:0}</style></head><body><p><b>Alpha</b></p></body></html>"
                .into(),
        );

        app.search.open = true;
        app.search.query = "alpha".into();
        app.search.scope = SearchScope::Title;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a, d]);
        assert_eq!(app.search.occurrences, 2);
        assert_eq!(
            app.map.search("alpha").len(),
            3,
            "默认 search 保持标题+备注兼容"
        );

        app.search.scope = SearchScope::Note;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a, b]);
        assert_eq!(app.search.occurrences, 2);

        app.search.scope = SearchScope::Both;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a, b, d]);
        assert_eq!(app.search.occurrences, 4);

        app.search.query = "ALPHA".into();
        app.search.scope = SearchScope::Title;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a, d], "匹配不区分大小写");
        assert_eq!(app.search.occurrences, 2);

        app.search.query = "   ".into();
        app.refresh_search(false);
        assert!(app.search.matches.is_empty());
        assert_eq!(app.search.occurrences, 0);
    }

    #[test]
    fn t06_单个替换按标题优先且每次只替换一处() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "Alpha alpha", None).unwrap();
        app.map.find_mut(a).unwrap().note = Some("alpha note".into());
        let b = app.map.add_child(root, "ALPHA", None).unwrap();
        let _c = app.map.add_child(root, "gamma", None).unwrap();

        app.search.open = true;
        app.search.query = "alpha".into();
        app.search.replace = "X".into();
        app.search.scope = SearchScope::Both;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a, b]);
        assert_eq!(app.search.occurrences, 4);

        app.replace_current(&ctx, false);
        assert_eq!(app.map.find(a).unwrap().text, "X alpha");
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("alpha note"));
        assert_eq!(app.map.find(b).unwrap().text, "ALPHA");
        assert_eq!(app.undo.len(), 1);
        assert_eq!(app.search.matches, vec![a, b]);
        assert_eq!(app.search.occurrences, 3);
        assert_eq!(app.selected, Some(a), "单个替换后定位到当前命中");
        assert!(app.status.contains("剩余 3 处"));

        app.replace_current(&ctx, false);
        assert_eq!(app.map.find(a).unwrap().text, "X X");
        assert_eq!(app.search.occurrences, 2);
        assert_eq!(app.undo.len(), 2);

        app.replace_current(&ctx, false);
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("X note"));
        assert_eq!(app.map.find(b).unwrap().text, "ALPHA");
        assert_eq!(app.search.matches, vec![b]);
        assert_eq!(app.search.occurrences, 1);
        assert_eq!(app.selected, Some(b), "当前节点替换完后跳到下一命中");
        assert_eq!(app.undo.len(), 3);

        app.replace_current(&ctx, false);
        assert_eq!(app.map.find(b).unwrap().text, "X");
        assert!(app.search.matches.is_empty());
        assert_eq!(app.search.occurrences, 0);
        assert_eq!(app.undo.len(), 4);
    }

    #[test]
    fn t06_全部替换不区分大小写并一次撤销() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "Alpha alpha", None).unwrap();
        app.map.find_mut(a).unwrap().note = Some("alpha note".into());
        let b = app.map.add_child(root, "ALPHA title", None).unwrap();
        app.map.find_mut(b).unwrap().note = Some("Alpha note".into());
        let c = app.map.add_child(root, "gamma", None).unwrap();

        app.search.open = true;
        app.search.query = "alpha".into();
        app.search.replace = "X".into();
        app.search.scope = SearchScope::Both;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a, b]);
        assert_eq!(app.search.occurrences, 5);
        let before = mm::to_xml(&app.map).unwrap();

        app.replace_all(&ctx, false);
        assert_eq!(app.map.find(a).unwrap().text, "X X");
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("X note"));
        assert_eq!(app.map.find(b).unwrap().text, "X title");
        assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("X note"));
        assert_eq!(app.map.find(c).unwrap().text, "gamma");
        assert_eq!(app.undo.len(), 1);
        assert!(app.search.matches.is_empty());
        assert_eq!(app.search.occurrences, 0);
        assert!(app.status.contains("已替换 5 处（2 个节点）"));

        app.do_undo(&ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    }

    #[test]
    fn t06_替换范围与空查询安全() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "alpha title", None).unwrap();
        app.map.find_mut(a).unwrap().note = Some("alpha note".into());
        let b = app.map.add_child(root, "beta", None).unwrap();
        app.map.find_mut(b).unwrap().note = Some("alpha note".into());

        app.search.open = true;
        app.search.query = "alpha".into();
        app.search.replace = "Z".into();
        app.search.scope = SearchScope::Title;
        app.refresh_search(false);
        app.replace_all(&ctx, false);
        assert_eq!(app.map.find(a).unwrap().text, "Z title");
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("alpha note"));
        assert_eq!(app.map.find(b).unwrap().text, "beta");
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);

        app.search.scope = SearchScope::Note;
        app.refresh_search(false);
        app.replace_all(&ctx, false);
        assert_eq!(app.map.find(a).unwrap().text, "alpha title");
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("Z note"));
        assert_eq!(app.map.find(b).unwrap().text, "beta");
        assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("Z note"));
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);

        // 空查询：单个与全部替换都不修改文档、不产生撤销。
        app.search.query.clear();
        app.search.scope = SearchScope::Both;
        app.refresh_search(false);
        let before = mm::to_xml(&app.map).unwrap();
        app.replace_current(&ctx, false);
        app.replace_all(&ctx, false);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert!(app.search.matches.is_empty());
        assert_eq!(app.search.occurrences, 0);
        assert!(app.status.contains("空"));

        // 替换文本与原文相同：不修改文档、不产生撤销。
        app.search.query = "alpha".into();
        app.search.replace = "alpha".into();
        app.refresh_search(false);
        let before = mm::to_xml(&app.map).unwrap();
        app.replace_all(&ctx, false);
        app.replace_current(&ctx, false);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert!(app.status.contains("未修改"));

        // 活动节点编辑中禁止替换，避免覆盖尚未提交的编辑缓冲。
        app.search.query = "alpha".into();
        app.search.replace = "X".into();
        app.search.scope = SearchScope::Title;
        app.refresh_search(false);
        let before = mm::to_xml(&app.map).unwrap();
        let prev_dirty = app.dirty;
        app.start_edit(a, false, prev_dirty);
        app.replace_all(&ctx, false);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert!(app.status.contains("请先完成当前编辑"));
        app.cancel_edit(&ctx);
    }

    #[test]
    fn t06_ctrl_h打开替换与ctrl_f切换查找() {
        let ctx = Context::default();
        let mut app = test_app();
        let mods = eframe::egui::Modifiers {
            command: true,
            ..Default::default()
        };

        run_shortcuts(&mut app, &ctx, vec![key_event(eframe::egui::Key::H)], mods);
        assert!(app.search.open);
        assert!(app.search.replace_open);
        assert!(app.search.focus_input);

        run_shortcuts(&mut app, &ctx, vec![key_event(eframe::egui::Key::F)], mods);
        assert!(app.search.open);
        assert!(!app.search.replace_open, "Ctrl+F 切回仅查找");
        assert!(app.undo.is_empty());
    }

    #[test]
    fn t06_富文本替换需确认且不越界覆盖另一字段() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let r = app.map.add_child(root, "占位", None).unwrap();
        let title_html =
            "<html><head><style>p { color: red; }</style></head><body><p><b>Alpha</b> 标题</p></body></html>";
        let note_html =
            "<html><head><style>ul { color: blue; }</style></head><body><ul><li><b>Alpha</b> 备注</li></ul></body></html>";
        {
            let node = app.map.find_mut(r).unwrap();
            node.text = "Alpha 标题".into();
            node.rich_html = Some(title_html.into());
            node.note = Some("Alpha 备注".into());
            node.note_html = Some(note_html.into());
        }

        app.search.open = true;
        app.search.query = "Alpha".into();
        app.search.replace = "Beta".into();
        app.search.scope = SearchScope::Title;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![r]);
        let before = mm::to_xml(&app.map).unwrap();

        // 单个替换与全部替换在未确认时都不得写入或产生撤销。
        app.replace_current(&ctx, false);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert!(app.search.confirm_lossy);
        assert!(app.status.contains("富文本"));

        app.replace_all(&ctx, false);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert!(app.search.confirm_lossy);

        app.replace_all(&ctx, true);
        assert_eq!(app.undo.len(), 1);
        assert!(!app.search.confirm_lossy);
        let node = app.map.find(r).unwrap();
        assert_eq!(node.text, "Beta 标题");
        let title_now = node.rich_html.as_deref().unwrap();
        assert!(title_now.contains("<style>p { color: red; }</style>"));
        assert!(title_now.contains("Beta 标题"));
        assert!(!title_now.contains("<b>"), "确认后标题格式降级为纯文本正文");
        assert_eq!(node.note.as_deref(), Some("Alpha 备注"));
        assert_eq!(node.note_html.as_deref(), Some(note_html));
        assert!(app.search.matches.is_empty());
        assert_eq!(app.search.occurrences, 0);

        // 撤销恢复标题富文本，再对带格式备注做替换：同样先确认。
        app.do_undo(&ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        app.search.scope = SearchScope::Note;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![r]);
        assert_eq!(app.search.occurrences, 1);
        app.replace_all(&ctx, false);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert!(app.search.confirm_lossy);

        app.replace_all(&ctx, true);
        assert_eq!(app.undo.len(), 1);
        let node = app.map.find(r).unwrap();
        assert_eq!(node.note.as_deref(), Some("Beta 备注"));
        let note_now = node.note_html.as_deref().unwrap();
        assert!(note_now.contains("<style>ul { color: blue; }</style>"));
        assert!(note_now.contains("Beta 备注"));
        assert!(!note_now.contains("<ul>"), "确认后备注格式降级为纯文本正文");
        assert_eq!(
            node.rich_html.as_deref(),
            Some(title_html),
            "替换备注不得覆盖标题富文本"
        );
        assert_eq!(node.text, "Alpha 标题");

        app.do_undo(&ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    }

    /// T22：默认选项保持 T06 行为；当前分支包含折叠隐藏后代；主选变化自动刷新；无效主选回退整图。
    #[test]
    fn t22_默认行为兼容与分支范围含隐藏后代() {
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "Alpha 分支", None).unwrap();
        let a1 = app.map.add_child(a, "隐藏 alpha 后代", None).unwrap();
        let a2 = app.map.add_child(a1, "更深 alpha", None).unwrap();
        let b = app.map.add_child(root, "beta", None).unwrap();
        let b1 = app.map.add_child(b, "alpha 其他分支", None).unwrap();
        app.map.find_mut(a).unwrap().folded = true;
        // 富文本标题以显示纯文本匹配（T02）
        let rich = app.map.add_child(root, "旧文本", None).unwrap();
        app.map.find_mut(rich).unwrap().rich_html =
            Some("<html><head></head><body><p><b>Alpha</b> 富文本</p></body></html>".into());

        // 默认：整图、不区分大小写、字面量、标题+备注
        assert_eq!(app.search.range, SearchRange::WholeMap);
        assert!(!app.search.case_sensitive);
        assert!(!app.search.regex);
        assert_eq!(app.search.scope, SearchScope::Both);
        app.open_search();
        app.search.query = "alpha".into();
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a, a1, a2, b1, rich]);
        assert_eq!(app.search.occurrences, 5);
        assert!(app.search.error.is_none());
        assert_eq!(app.map.search("alpha").len(), 5, "旧搜索接口保持兼容");
        assert!(app.map.find(a).unwrap().folded, "整图查找不展开折叠节点");
        assert_eq!(app.search.labels.len(), 5);
        assert_eq!(app.search.note_only.len(), 5);

        // 当前分支：主选变化后自动刷新，且包含折叠节点下的隐藏后代
        app.search.range = SearchRange::Branch;
        app.select_only(a);
        assert_eq!(app.search.branch_root, Some(a));
        assert_eq!(app.search.matches, vec![a, a1, a2]);
        assert_eq!(app.search.occurrences, 3);
        assert!(app.map.find(a).unwrap().folded, "刷新分支结果不改变折叠");
        app.select_only(b);
        assert_eq!(app.search.branch_root, Some(b));
        assert_eq!(app.search.matches, vec![b1]);
        // 根作为分支 = 整图
        app.select_only(root);
        assert_eq!(app.search.matches, vec![a, a1, a2, b1, rich]);

        // 跳转命中节点不改变“当前分支”根，命中集不漂移
        app.select_only(a);
        assert_eq!(app.search.matches, vec![a, a1, a2]);
        app.search_step(true);
        assert_eq!(app.selected, Some(a1));
        app.map.find_mut(a).unwrap().folded = true;
        app.sync_search_selection();
        assert_eq!(app.search.branch_root, Some(a));
        assert_eq!(app.search.matches, vec![a, a1, a2]);

        // 无有效主选：回退整图
        app.clear_selection();
        assert_eq!(app.search.branch_root, None);
        assert_eq!(app.search.matches, vec![a, a1, a2, b1, rich]);
        // 主选指向已不存在的节点：同样回退整图
        app.selected = Some(999_999);
        app.refresh_search(false);
        assert_eq!(app.search.branch_root, None);
        assert_eq!(app.search.matches, vec![a, a1, a2, b1, rich]);

        // 高级模式（当前分支）下替换禁用：不写文档、不产生撤销
        let ctx = Context::default();
        app.search.query = "alpha".into();
        app.select_only(a);
        app.search.replace = "X".into();
        let before = mm::to_xml(&app.map).unwrap();
        app.replace_current(&ctx, false);
        app.replace_all(&ctx, false);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert!(app.status.contains("高级查找"));
    }

    /// T22：区分大小写、正则匹配、非法表达式提示与修正后恢复。
    #[test]
    fn t22_区分大小写与正则错误恢复() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "Alpha alpha", None).unwrap();
        app.map.find_mut(a).unwrap().note = Some("note Alpha".into());
        let b = app.map.add_child(root, "报告2024", None).unwrap();

        app.open_search();
        app.search.query = "Alpha".into();
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a]);
        assert_eq!(app.search.occurrences, 3, "标题 2 处 + 备注 1 处");

        // 区分大小写：标题 "Alpha" + 备注 "Alpha"
        app.search.case_sensitive = true;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a]);
        assert_eq!(app.search.occurrences, 2);

        // 正则：默认不区分大小写
        app.search.case_sensitive = false;
        app.search.regex = true;
        app.search.query = "^报告\\d+$".into();
        app.refresh_search(false);
        assert!(app.search.error.is_none());
        assert_eq!(app.search.matches, vec![b]);
        assert_eq!(app.search.occurrences, 1);

        // 非法正则：明确提示、清空旧匹配/标签/计数、不修改文档、保留修正能力
        let before = mm::to_xml(&app.map).unwrap();
        let dirty_before = app.dirty;
        app.search.query = "(".into();
        app.refresh_search(true);
        let err = app.search.error.clone().expect("非法正则应给出提示");
        assert!(err.contains("正则表达式无效"), "{err}");
        assert!(app.search.matches.is_empty(), "非法表达式不显示旧匹配");
        assert!(app.search.labels.is_empty());
        assert_eq!(app.search.occurrences, 0);
        assert_eq!(app.search.current, 0);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before, "非法正则不修改文档");
        assert_eq!(app.dirty, dirty_before);
        // 修正后恢复
        app.search.query = "报告".into();
        app.refresh_search(false);
        assert!(app.search.error.is_none());
        assert_eq!(app.search.matches, vec![b]);
        assert_eq!(app.search.occurrences, 1);
        // 正则 + 区分大小写
        app.search.case_sensitive = true;
        app.search.query = "alpha".into();
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a]);
        assert_eq!(app.search.occurrences, 1, "仅标题中的小写 alpha");
        // 仅备注范围 + 正则
        app.search.scope = SearchScope::Note;
        app.search.case_sensitive = false;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a]);
        assert_eq!(app.search.occurrences, 1);

        // 高级模式（正则/区分大小写）下替换禁用
        app.search.replace = "X".into();
        let before = mm::to_xml(&app.map).unwrap();
        app.replace_current(&ctx, false);
        app.replace_all(&ctx, false);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert!(app.status.contains("高级查找"));
    }

    /// T22：结果列表标签/顺序、上下循环跳转与点击跳转。
    #[test]
    fn t22_结果列表顺序与上下跳转() {
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A 分支", None).unwrap();
        let a1 = app.map.add_child(a, "项 alpha 1", None).unwrap();
        let a2 = app.map.add_child(a, "项 alpha 2", None).unwrap();
        let b = app.map.add_child(root, "B 分支", None).unwrap();
        let b1 = app.map.add_child(b, "项 alpha 3", None).unwrap();
        // 仅备注命中
        let c = app.map.add_child(root, "备注节点", None).unwrap();
        app.map.find_mut(c).unwrap().note = Some("这里有 alpha".into());

        app.open_search();
        app.search.query = "alpha".into();
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a1, a2, b1, c]);
        assert_eq!(app.search.occurrences, 4);
        // 标签与 matches 等长、可区分、标注仅备注命中
        assert_eq!(app.search.labels.len(), app.search.matches.len());
        assert_eq!(app.search.note_only, vec![false, false, false, true]);
        assert!(app.search.labels[3].starts_with("〔备注〕"));
        assert!(app.search.labels[0].contains("根 › A 分支"));
        assert!(app.search.labels[2].contains("根 › B 分支"));
        assert_ne!(app.search.labels[0], app.search.labels[1]);
        assert!(app.search.labels.iter().all(|l| l.chars().count() <= 96));

        // 向下循环
        app.search_step(true);
        assert_eq!(app.search.current, 1);
        assert_eq!(app.selected, Some(a2));
        app.search_step(true);
        assert_eq!(app.search.current, 2);
        assert_eq!(app.selected, Some(b1));
        app.search_step(true);
        assert_eq!(app.search.current, 3);
        assert_eq!(app.selected, Some(c));
        app.search_step(true);
        assert_eq!(app.search.current, 0);
        assert_eq!(app.selected, Some(a1));
        // 向上循环
        app.search_step(false);
        assert_eq!(app.search.current, 3);
        assert_eq!(app.selected, Some(c));

        // 点击结果列表某条：设置 current 并跳转
        app.search.current = 1;
        app.search_jump_to(app.search.matches[1]);
        assert_eq!(app.search.current, 1);
        assert_eq!(app.selected, Some(a2));
        // 结果列表可隐藏（关闭结果恢复折叠由单独测试覆盖），重新显示后仍可访问全部结果
        app.set_search_results_visible(false);
        assert!(!app.search.show_results);
        assert_eq!(app.search.matches.len(), 4);
        app.set_search_results_visible(true);
        assert!(app.search.show_results);
        assert!(app.search.scroll_to_current);
    }

    /// T22：搜索跳转临时展开祖先；关闭/清空/关闭结果/切换分支均恢复；手动折叠不被覆盖。
    #[test]
    fn t22_折叠临时展开与恢复() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "alpha 命中", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let b1 = app.map.add_child(b, "alpha 另一处", None).unwrap();
        app.map.find_mut(a).unwrap().folded = true;
        app.map.find_mut(b).unwrap().folded = true;

        // 跳转临时展开 A，并记录原始折叠状态
        app.open_search();
        app.search.query = "alpha".into();
        app.refresh_search(true);
        assert_eq!(app.search.matches, vec![a1, b1]);
        assert_eq!(app.selected, Some(a1));
        assert!(!app.map.find(a).unwrap().folded, "搜索跳转临时展开折叠祖先");
        assert!(app.map.find(b).unwrap().folded);
        assert_eq!(app.search.fold_backup, vec![(a, true)]);

        // 关闭搜索（Esc/×/顶栏统一入口）：恢复搜索前折叠
        app.close_search();
        assert!(app.map.find(a).unwrap().folded);
        assert!(app.search.fold_backup.is_empty());
        assert!(!app.search.open);

        // 重新打开后跳转到 B 分支临时展开 B；清空查询恢复折叠
        app.open_search();
        app.search_step(true); // 当前 0 → 1，跳 b1
        assert_eq!(app.selected, Some(b1));
        assert!(!app.map.find(b).unwrap().folded);
        app.search.query.clear();
        app.refresh_search(true);
        assert!(app.search.matches.is_empty());
        assert!(app.map.find(b).unwrap().folded, "清空查询应恢复临时展开");

        // 关闭结果列表：恢复临时展开
        app.search.query = "alpha".into();
        app.refresh_search(true);
        assert!(!app.map.find(a).unwrap().folded);
        app.set_search_results_visible(false);
        assert!(!app.search.show_results);
        assert!(
            app.map.find(a).unwrap().folded,
            "关闭结果列表应恢复临时展开"
        );
        app.set_search_results_visible(true);

        // 切换分支（主选改为 B）：恢复旧分支 A 的临时展开，结果按 B 子树刷新
        app.search_jump_to(app.search.matches[0]);
        assert!(!app.map.find(a).unwrap().folded);
        app.search.range = SearchRange::Branch;
        app.select_only(b);
        assert!(
            app.map.find(a).unwrap().folded,
            "切换分支应恢复旧分支临时展开"
        );
        assert_eq!(app.search.branch_root, Some(b));
        assert_eq!(app.search.matches, vec![b1]);
        assert_eq!(app.selected, Some(b));
        assert!(app.map.find(b).unwrap().folded, "仅切换分支不跳转、不展开");

        // 手动折叠：搜索临时展开 B 后用户手动折叠，关闭搜索不得重新展开
        app.search_step(true);
        assert!(!app.map.find(b).unwrap().folded);
        app.select_only(b);
        assert!(!app.map.find(b).unwrap().folded);
        app.toggle_fold(&ctx);
        assert!(app.map.find(b).unwrap().folded);
        app.close_search();
        assert!(app.map.find(b).unwrap().folded, "用户手动折叠应被保留");

        // 手动展开：搜索临时展开后用户手动折叠再展开，关闭搜索不得重新折叠
        app.open_search();
        app.search.query = "alpha".into();
        app.search.range = SearchRange::Branch;
        app.select_only(b);
        app.refresh_search(true);
        assert!(!app.map.find(b).unwrap().folded);
        app.select_only(b);
        app.toggle_fold(&ctx);
        assert!(app.map.find(b).unwrap().folded);
        app.toggle_fold(&ctx);
        assert!(!app.map.find(b).unwrap().folded);
        app.close_search();
        assert!(
            !app.map.find(b).unwrap().folded,
            "用户手动展开后关闭搜索不得重新折叠"
        );
    }

    /// T22：撤销快照与保存不写入搜索临时展开；撤销后搜索仍开启时保持临时展开显示。
    #[test]
    fn t22_撤销与保存不写入搜索临时展开() {
        let ctx = Context::default();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t22-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("demo.mm");

        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.file_path = Some(path.clone());
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let _a1 = app.map.add_child(a, "alpha", None).unwrap();
        app.map.find_mut(a).unwrap().folded = true;

        app.open_search();
        app.search.query = "alpha".into();
        app.refresh_search(true);
        assert!(!app.map.find(a).unwrap().folded);

        // 撤销快照：临时展开的 A 应保存为搜索前的折叠状态
        app.push_undo();
        assert!(
            app.undo.last().unwrap().find(a).unwrap().folded,
            "撤销快照不应包含搜索临时展开"
        );
        // 保存：文档中 A 仍为折叠状态，当前界面保持临时展开
        assert!(app.write_file(&path, &ctx));
        let saved = mm::parse(&std::fs::read(&path).unwrap()).unwrap();
        assert!(
            saved.root.children[0].folded,
            "保存文件不得写入搜索临时展开"
        );
        assert!(
            !app.map.find(a).unwrap().folded,
            "保存后界面仍保持搜索临时展开"
        );

        // 关闭搜索后撤销：临时展开不会借撤销永久回到文档
        app.close_search();
        app.do_undo(&ctx);
        assert!(
            app.map.find(a).unwrap().folded,
            "撤销恢复的地图不应带有搜索临时展开"
        );

        // 搜索仍开启时撤销：恢复地图后重新应用临时展开以显示命中
        app.open_search();
        app.search_step(true);
        assert!(!app.map.find(a).unwrap().folded);
        app.push_undo();
        app.do_undo(&ctx);
        assert!(
            !app.map.find(a).unwrap().folded,
            "搜索开启时撤销后应重新应用临时展开"
        );

        // 清理测试目录（先释放文档锁）
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // -----------------------------------------------------------------------
    // T24 多文档状态隔离 / T25 标签页与会话
    // -----------------------------------------------------------------------

    /// T24/T25 测试目录（每个测试独立子目录，结束时清理）。
    fn tabs_dir(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t25-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 写入一个“根 + 子节点列表”的 .mm 测试文件（T24/T25）。
    fn write_tab_file(dir: &Path, name: &str, root: &str, children: &[&str]) -> PathBuf {
        let path = dir.join(name);
        let mut xml = format!(r#"<map version="1.0.1"><node TEXT="{root}">"#);
        for c in children {
            xml.push_str(&format!(r#"<node TEXT="{c}"/>"#));
        }
        xml.push_str("</node></map>");
        write_file_atomic(&path, xml.as_bytes()).unwrap();
        path
    }

    #[test]
    fn t24_切换标签页十次文档状态互不串用() {
        use eframe::egui::vec2;

        let ctx = Context::default();
        let dir = tabs_dir("isolation");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二", "A三"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));

        // 标签页 0：打开 A（复用初始空白标签页）
        app.open_path_with_backup(&a, &ctx);
        assert_eq!(app.tabs.entries.len(), 1, "空白未命名标签页应被复用");
        let a_sel = app.map.root.children[1].id;
        // 两次编辑，形成 2 条撤销记录
        app.push_undo();
        app.map.root.children[2].text = "A三改".into();
        app.touch();
        app.push_undo();
        app.map.root.children[1].text = "A二改".into();
        app.touch();
        app.select_only(a_sel);
        app.view = View {
            pan: vec2(11.5, -7.25),
            zoom: 1.6,
        };
        app.last_autosave_rev = 77;
        app.last_autosave_time = 123.5;
        app.open_search();
        app.search.query = "A二改".into();
        app.refresh_search(false);
        let a_matches = app.search.matches.clone();
        assert_eq!(a_matches, vec![a_sel], "A 的搜索命中应指向 A 的节点");
        // 在 A 上打开备注编辑草稿（未保存），切换后不得出现在 B
        app.open_note_editor(&ctx);
        app.note_editor.as_mut().unwrap().buf = "A备注草稿".into();
        assert!(app.dirty);
        assert_eq!(app.undo.len(), 2);

        // 新标签页打开 B（当前标签页已命名，不复用）
        app.open_path_with_backup(&b, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
        assert_eq!(app.map.root.text, "B根");
        assert!(!app.dirty, "新标签页不应继承 A 的脏标记");
        assert!(app.undo.is_empty());
        assert!(
            app.search.query.is_empty() && !app.search.open,
            "不继承 A 的搜索"
        );
        assert!(app.note_editor.is_none(), "不继承 A 的备注编辑草稿");
        assert_eq!(app.view.zoom, 1.0, "不继承 A 的缩放");
        assert_eq!(app.view.pan, Vec2::ZERO, "不继承 A 的平移");
        assert_eq!(app.last_autosave_rev, 1);
        // B 上做一次编辑与自己的搜索/视图
        let b_sel = app.map.root.children[0].id;
        app.push_undo();
        app.map.root.children[0].text = "B一改".into();
        app.touch();
        app.select_only(b_sel);
        app.view = View {
            pan: vec2(-3.0, 4.0),
            zoom: 0.8,
        };
        app.open_search();
        app.search.query = "B一改".into();
        app.refresh_search(false);
        let b_matches = app.search.matches.clone();
        assert_eq!(b_matches, vec![b_sel]);
        assert_eq!(app.undo.len(), 1);
        assert!(app.dirty);

        // 来回切换十次：每次核对两边的路径、内容、脏标记、撤销栈、选区、搜索、草稿与视图
        for round in 0..10 {
            app.switch_tab(0, &ctx);
            assert_eq!(app.tabs.active, 0, "round {round}");
            assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
            assert_eq!(app.map.root.text, "A根");
            assert_eq!(app.map.root.children[1].text, "A二改");
            assert_eq!(app.map.root.children[2].text, "A三改");
            assert_eq!(app.selected, Some(a_sel));
            assert_eq!(app.map.find(a_sel).unwrap().text, "A二改");
            assert!(app.dirty, "A 应保持脏标记");
            assert_eq!(app.undo.len(), 2, "A 的撤销栈独立");
            assert_eq!(app.redo.len(), 0);
            assert!(app.search.open);
            assert_eq!(app.search.query, "A二改");
            assert_eq!(app.search.matches, a_matches);
            assert_eq!(app.view.zoom, 1.6);
            assert_eq!(app.view.pan, vec2(11.5, -7.25));
            assert_eq!(app.last_autosave_rev, 77, "A 的草稿时间戳独立");
            assert_eq!(app.last_autosave_time, 123.5);
            assert_eq!(
                app.note_editor.as_ref().map(|e| e.buf.as_str()),
                Some("A备注草稿"),
                "A 的未保存备注草稿切回后仍在"
            );
            assert_eq!(app.note_editor.as_ref().map(|e| e.id), Some(a_sel));

            app.switch_tab(1, &ctx);
            assert_eq!(app.tabs.active, 1, "round {round}");
            assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
            assert_eq!(app.map.root.text, "B根");
            assert_eq!(app.map.root.children[0].text, "B一改");
            assert_eq!(app.selected, Some(b_sel));
            assert_eq!(app.map.find(b_sel).unwrap().text, "B一改");
            assert!(app.dirty, "B 应保持脏标记");
            assert_eq!(app.undo.len(), 1, "B 的撤销栈独立");
            assert_eq!(app.redo.len(), 0);
            assert!(app.search.open);
            assert_eq!(app.search.query, "B一改");
            assert_eq!(app.search.matches, b_matches);
            assert_eq!(app.view.zoom, 0.8);
            assert_eq!(app.view.pan, vec2(-3.0, 4.0));
            assert_eq!(app.last_autosave_rev, 1, "A 的草稿时间戳未串到 B");
            assert!(app.note_editor.is_none(), "A 的备注草稿未串到 B");
        }

        // B 的撤销/重做只作用于 B 自己的地图
        app.switch_tab(1, &ctx);
        app.do_undo(&ctx);
        assert_eq!(app.map.root.text, "B根");
        assert_eq!(app.map.root.children[0].text, "B一");
        app.do_redo(&ctx);
        assert_eq!(app.map.root.children[0].text, "B一改");
        // A 的撤销栈未被 B 的撤销/重做改动
        app.switch_tab(0, &ctx);
        assert_eq!(app.undo.len(), 2);

        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t24_新建标签页保留原文档且切换前提交行内编辑() {
        let ctx = Context::default();
        let dir = tabs_dir("new-tab");
        let mut app = test_app();
        app.tabs.session_path_override = Some(dir.join("session.json"));
        let root = app.map.root.id;
        let child = app.map.add_child(root, "原节点", None).unwrap();
        app.select_only(child);
        app.start_edit(child, false, false);
        app.editing.as_mut().unwrap().buf = "编辑后的文字".into();

        // 有进行中的行内编辑：新建前先提交编辑，再开新标签页，原文档保留
        app.action_new(&ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        assert_eq!(app.map.root.text, "中心主题");
        assert!(!app.dirty);
        assert_eq!(
            app.tabs.entries[0].doc.map.find(child).unwrap().text,
            "编辑后的文字",
            "切换前应提交行内编辑"
        );
        assert!(app.tabs.entries[0].doc.dirty);
        assert_eq!(app.tabs.entries[0].doc.undo.len(), 1);

        // 新标签页本身就是空白未命名文档：再次新建复用当前空白页，不堆积空标签页
        app.action_new(&ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        assert_eq!(app.map.root.text, "中心主题");
        assert_eq!(app.map.root.children.len(), 3);
        assert!(!app.dirty);

        // 切回原标签页：编辑结果、选区与撤销栈保留
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.root.text, "根");
        assert_eq!(app.map.find(child).unwrap().text, "编辑后的文字");
        assert_eq!(app.selected, Some(child));
        assert!(app.dirty);
        assert_eq!(app.undo.len(), 1);
        assert_eq!(app.view.zoom, 1.0);

        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t25_crl_tab循环切换与ctrl_w关闭及ctrl_shift_t恢复() {
        let ctx = Context::default();
        let dir = tabs_dir("shortcuts");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
        let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&a, &ctx);
        app.open_path_with_backup(&b, &ctx);
        app.open_path_with_backup(&c, &ctx);
        assert_eq!(app.tabs.entries.len(), 3);
        assert_eq!(app.tabs.active, 2);

        let ctrl = eframe::egui::Modifiers {
            command: true,
            ..Default::default()
        };
        let ctrl_shift = eframe::egui::Modifiers {
            command: true,
            shift: true,
            ..Default::default()
        };
        // Ctrl+Tab 从末尾循环到开头
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::Tab)],
            ctrl,
        );
        assert_eq!(app.tabs.active, 0);
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::Tab)],
            ctrl,
        );
        assert_eq!(app.tabs.active, 1);
        // Ctrl+Shift+Tab 反向切换
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::Tab)],
            ctrl_shift,
        );
        assert_eq!(app.tabs.active, 0);
        assert_eq!(app.map.root.text, "A根");

        // Ctrl+W 关闭当前干净的 A
        run_shortcuts(&mut app, &ctx, vec![key_event(eframe::egui::Key::W)], ctrl);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tab_display_name(0), "b.mm");
        assert_eq!(app.tab_display_name(1), "c.mm");
        assert_eq!(app.tabs.active, 0);
        assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
        assert!(!app.tabs.closed.is_empty());

        // Ctrl+Shift+T 恢复关闭的 A（干净的已保存文件从磁盘重新读取）
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::T)],
            ctrl_shift,
        );
        assert_eq!(app.tabs.entries.len(), 3);
        assert_eq!(app.tabs.active, 2);
        assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
        assert_eq!(app.map.root.text, "A根");
        assert!(app.status.contains("已恢复关闭的标签页"));

        // 关闭唯一/最后一个标签页也会保留一个空白未命名标签页
        app.close_tab_request(1, &ctx); // 清理 b
        assert_eq!(app.tabs.entries.len(), 2);
        app.close_tab_request(0, &ctx); // 清理 c
        assert_eq!(app.tabs.entries.len(), 1);
        app.close_tab_request(0, &ctx); // 清理 a → 剩余空白标签页
        assert_eq!(app.tabs.entries.len(), 1);
        assert!(app.file_path.is_none());
        assert_eq!(app.map.root.text, "中心主题");
        assert!(!app.dirty);
        assert_eq!(app.tabs.closed.len(), 3);

        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t25_关闭未保存标签页可取消保存或丢弃并恢复() {
        let ctx = Context::default();
        let dir = tabs_dir("close-confirm");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
        let c = write_tab_file(&dir, "c.mm", "C根", &["C一", "C二"]);
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&a, &ctx);
        app.open_path_with_backup(&b, &ctx);
        // B 改成未保存
        app.map.root.children[0].text = "B一未保存".into();
        app.touch();
        assert!(app.dirty);

        // 第一次请求关闭：弹出确认，标签页与磁盘文件均未变化
        app.close_tab_request(1, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert!(app.tabs.pending_close.is_some());
        assert_eq!(app.pending_close_tab_index(), Some(1));
        // 取消：保留标签页、内容与脏状态
        app.cancel_close_tab(&ctx);
        assert!(app.tabs.pending_close.is_none());
        assert_eq!(app.tabs.entries.len(), 2);
        assert!(app.dirty);
        assert!(app.status.contains("已取消关闭标签页"));
        assert!(!std::fs::read_to_string(&b).unwrap().contains("B一未保存"));

        // 再次请求并“保存并关闭”：先写回 b 再关闭
        app.close_tab_request(1, &ctx);
        assert!(app.confirm_close_tab_save(&ctx));
        assert_eq!(app.tabs.entries.len(), 1);
        assert_eq!(app.tabs.active, 0);
        assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
        assert!(!app.dirty);
        assert!(std::fs::read_to_string(&b).unwrap().contains("B一未保存"));
        // 恢复关闭的 b：干净已保存文件从磁盘重载，保留已保存内容
        assert!(app.reopen_closed_tab(&ctx));
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
        assert_eq!(app.map.root.children[0].text, "B一未保存");
        assert!(!app.dirty);

        // 打开 C 并改成未保存后“不保存并关闭”：内容进草稿备份，磁盘 C 不变
        app.open_path_with_backup(&c, &ctx);
        assert_eq!(app.tabs.entries.len(), 3);
        let c_sel = app.map.root.children[1].id;
        app.push_undo();
        app.map.root.children[1].text = "C二未保存".into();
        app.touch();
        app.select_only(c_sel);
        app.close_tab_request(2, &ctx);
        assert!(app.tabs.pending_close.is_some());
        app.confirm_close_tab_discard(&ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
        assert!(!std::fs::read_to_string(&c).unwrap().contains("C二未保存"));
        let backups = backup_mm_files(&dir);
        assert!(
            backups
                .iter()
                .any(|p| std::fs::read_to_string(p).unwrap().contains("C二未保存")),
            "不保存关闭前应把未保存内容写入草稿备份"
        );
        assert!(app.status.contains("已备份到"));

        // 恢复关闭的 C：未保存文档用内存快照恢复，内容、选区、撤销栈与脏标记都保留
        assert!(app.reopen_closed_tab(&ctx));
        assert_eq!(app.tabs.entries.len(), 3);
        assert_eq!(app.tabs.active, 2);
        assert_eq!(app.file_path.as_deref(), Some(c.as_path()));
        assert_eq!(app.map.root.text, "C根");
        assert_eq!(app.map.root.children[1].text, "C二未保存");
        assert_eq!(app.selected, Some(c_sel));
        assert!(app.dirty, "恢复的未保存文档仍标记为脏");
        assert!(!app.undo.is_empty(), "恢复的未保存文档保留撤销栈");
        assert!(app.status.contains("已恢复关闭的标签页"));

        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t25_固定标签页排最前拒绝关闭并限制拖动排序() {
        let ctx = Context::default();
        let dir = tabs_dir("pin-order");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
        let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&a, &ctx);
        app.open_path_with_backup(&b, &ctx);
        app.open_path_with_backup(&c, &ctx);
        assert_eq!(app.tabs.active, 2);
        assert_eq!(app.map.root.text, "C根");

        // 固定 b：固定标签页排到最前，活动文档仍为 c
        app.set_tab_pinned(1, true, &ctx);
        assert_eq!(
            (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
            vec!["b.mm", "a.mm", "c.mm"]
        );
        assert!(app.tabs.entries[0].pinned);
        assert_eq!(app.tabs.active, 2, "固定/移动不应改变活动文档");
        assert_eq!(app.map.root.text, "C根");
        assert!(app.status.contains("已固定标签页"));

        // 固定标签页拒绝直接关闭（不弹确认、不改变列表）
        app.close_tab_request(0, &ctx);
        assert_eq!(app.tabs.entries.len(), 3);
        assert!(app.tabs.pending_close.is_none());
        assert!(app.status.contains("已固定"));

        // 固定标签页不能拖到普通组之后（落点被夹回固定组）
        app.move_tab(0, 2, false, &ctx);
        assert_eq!(
            (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
            vec!["b.mm", "a.mm", "c.mm"],
            "固定标签页应留在固定组内"
        );
        assert_eq!(app.tabs.active, 2);

        // 再固定 a：固定组内顺序为 b、a
        app.set_tab_pinned(1, true, &ctx);
        assert_eq!(
            (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
            vec!["b.mm", "a.mm", "c.mm"]
        );
        assert_eq!(app.tabs.active, 2);
        // 固定组内拖动排序：把 b 拖到 a 之后 → a、b、c
        app.move_tab(0, 1, true, &ctx);
        assert_eq!(
            (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
            vec!["a.mm", "b.mm", "c.mm"]
        );
        assert_eq!(app.tabs.active, 2, "排序后活动标签页仍跟随 c");
        assert_eq!(app.map.root.text, "C根");

        // 取消固定 b 后 b 进入普通组；再把 c 拖到 b 前 → a、c、b
        app.set_tab_pinned(1, false, &ctx);
        assert_eq!(
            (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
            vec!["a.mm", "b.mm", "c.mm"]
        );
        app.move_tab(2, 1, false, &ctx);
        assert_eq!(
            (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
            vec!["a.mm", "c.mm", "b.mm"]
        );
        assert_eq!(app.tabs.active, 1, "活动标签页索引跟随 c 移动");
        assert_eq!(app.file_path.as_deref(), Some(c.as_path()));
        assert_eq!(app.map.root.text, "C根");
        // 普通标签页不能拖到固定组之前
        app.move_tab(1, 0, false, &ctx);
        assert_eq!(
            (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
            vec!["a.mm", "c.mm", "b.mm"],
            "普通标签页不能插到固定组之前"
        );

        // 固定/取消固定活动标签页（a）：活动文档不变，取消固定后仍保留内容
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.root.text, "A根");
        app.toggle_pin_active_tab(&ctx);
        assert!(!app.tabs.entries[0].pinned);
        assert_eq!(app.tabs.active, 0);
        assert_eq!(app.map.root.text, "A根");
        assert_eq!(app.file_path.as_deref(), Some(a.as_path()));

        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t25_会话保存与重启还原顺序固定与视图() {
        let ctx = Context::default();
        let dir = tabs_dir("session");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
        let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
        let session = dir.join("session.json");

        let mut first = test_app();
        first.backup_root = Some(dir.join("backups"));
        first.tabs.session_path_override = Some(session.clone());
        first.open_path_with_backup(&a, &ctx);
        first.open_path_with_backup(&b, &ctx);
        first.open_path_with_backup(&c, &ctx);
        assert_eq!(first.tabs.entries.len(), 3);

        // 各标签页不同视图：a(1.25, 5/6)、c(.75, -8/2.5)，固定 b 并给 b 自己的视图
        first.switch_tab(0, &ctx);
        first.view = View {
            pan: Vec2::new(5.0, 6.0),
            zoom: 1.25,
        };
        first.switch_tab(2, &ctx);
        first.view = View {
            pan: Vec2::new(-8.0, 2.5),
            zoom: 0.75,
        };
        first.set_tab_pinned(1, true, &ctx);
        assert_eq!(first.tabs.active, 2, "固定 b 后活动仍为 c");
        first.switch_tab(0, &ctx); // b 移到索引 0
        assert_eq!(first.file_path.as_deref(), Some(b.as_path()));
        first.view = View {
            pan: Vec2::new(1.0, 2.0),
            zoom: 1.1,
        };
        first.save_session();
        let text = std::fs::read_to_string(&session).expect("会话文件应写入");
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(json["active"], 0);
        assert_eq!(json["tabs"].as_array().unwrap().len(), 3);
        assert!(json["tabs"][0]["pinned"].as_bool().unwrap());
        drop(first);

        // 重启：还原顺序（固定组在前）、固定状态、活动标签页与各页视图
        let mut second = test_app();
        second.backup_root = Some(dir.join("backups"));
        second.tabs.session_path_override = Some(session.clone());
        assert!(second.restore_session(&ctx));
        assert_eq!(second.tabs.entries.len(), 3);
        assert_eq!(
            (0..3)
                .map(|i| second.tab_display_name(i))
                .collect::<Vec<_>>(),
            vec!["b.mm", "a.mm", "c.mm"]
        );
        assert!(second.tabs.entries[0].pinned);
        assert!(!second.tabs.entries[1].pinned && !second.tabs.entries[2].pinned);
        assert_eq!(second.tabs.active, 0);
        assert_eq!(second.file_path.as_deref(), Some(b.as_path()));
        assert_eq!(second.map.root.text, "B根");
        assert_eq!(second.view.zoom, 1.1);
        assert_eq!(second.view.pan, Vec2::new(1.0, 2.0));
        assert!(!second.tabs.session_dirty);
        assert!(second.status.contains("已还原上次的 3 个标签页"));

        second.switch_tab(1, &ctx);
        assert_eq!(second.map.root.text, "A根");
        assert_eq!(second.view.zoom, 1.25);
        assert_eq!(second.view.pan, Vec2::new(5.0, 6.0));
        second.switch_tab(2, &ctx);
        assert_eq!(second.map.root.text, "C根");
        assert_eq!(second.view.zoom, 0.75);
        assert_eq!(second.view.pan, Vec2::new(-8.0, 2.5));

        // 切换活动标签页后保存会话，再次重启应还原到新的活动标签页
        second.save_session();
        drop(second);
        let mut third = test_app();
        third.backup_root = Some(dir.join("backups"));
        third.tabs.session_path_override = Some(session.clone());
        assert!(third.restore_session(&ctx));
        assert_eq!(third.tabs.entries.len(), 3);
        assert_eq!(third.tabs.active, 2);
        assert_eq!(third.file_path.as_deref(), Some(c.as_path()));
        assert_eq!(third.view.zoom, 0.75);

        // 视图变化且指针空闲时自动落盘会话（拖动中延后，由 maybe_save_session 控制）
        third.view = View {
            pan: Vec2::new(3.0, 4.0),
            zoom: 2.0,
        };
        third.maybe_save_session(&ctx);
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&session).unwrap()).unwrap();
        assert_eq!(saved["active"], 2);
        assert_eq!(saved["tabs"][2]["zoom"], 2.0);
        assert_eq!(saved["tabs"][2]["pan"][0], 3.0);

        drop(third);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t25_会话还原跳过缺失或损坏文件() {
        let ctx = Context::default();
        let dir = tabs_dir("session-missing");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
        let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
        let session = dir.join("session.json");
        let mut first = test_app();
        first.backup_root = Some(dir.join("backups"));
        first.tabs.session_path_override = Some(session.clone());
        first.open_path_with_backup(&a, &ctx);
        first.open_path_with_backup(&b, &ctx);
        first.open_path_with_backup(&c, &ctx);
        first.save_session();
        drop(first);
        // b 被外部删除，c 被写坏；只有 a 仍可还原
        std::fs::remove_file(&b).unwrap();
        let broken = "<map version=\"1.0.1\"><node";
        write_file_atomic(&c, broken.as_bytes()).unwrap();

        let mut second = test_app();
        second.backup_root = Some(dir.join("backups"));
        second.tabs.session_path_override = Some(session.clone());
        assert!(second.restore_session(&ctx));
        assert_eq!(second.tabs.entries.len(), 1);
        assert_eq!(second.tabs.active, 0);
        assert_eq!(second.file_path.as_deref(), Some(a.as_path()));
        assert_eq!(second.map.root.text, "A根");
        assert!(second.status.contains("已跳过"), "{}", second.status);
        assert_eq!(
            std::fs::read_to_string(&c).unwrap(),
            broken,
            "损坏文件不应被改写"
        );

        // 会话文件全部无效时返回 false 且不破坏当前文档
        second.restore_session(&ctx); // 仍只有 a 有效，可再次还原
        std::fs::remove_file(&a).unwrap();
        let before = second.map.root.text.clone();
        assert!(!second.restore_session(&ctx));
        assert_eq!(second.map.root.text, before);

        second.reset_transient_state();
        drop(second);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t25_关闭多个未保存标签页可取消且全部保存才退出() {
        let ctx = Context::default();
        let dir = tabs_dir("close-all");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&a, &ctx);
        app.open_path_with_backup(&b, &ctx);
        // 两个标签页都改成未保存
        app.map.root.children[0].text = "B未保存".into();
        app.touch();
        app.switch_tab(0, &ctx);
        app.map.root.children[0].text = "A未保存".into();
        app.touch();
        assert_eq!(app.dirty_tab_names().len(), 2);

        // 模拟系统关闭窗口请求：有未保存标签页时弹出退出确认并取消本次关闭
        let close_raw = eframe::egui::RawInput {
            viewports: std::iter::once((
                eframe::egui::ViewportId::ROOT,
                eframe::egui::ViewportInfo {
                    events: vec![eframe::egui::ViewportEvent::Close],
                    ..Default::default()
                },
            ))
            .collect(),
            focused: true,
            ..Default::default()
        };
        let _ = ctx.run(close_raw, |ctx| app.handle_close_request(ctx));
        assert!(app.show_close_dialog);
        assert!(!app.allow_close);

        // 取消退出：窗口保持、两个标签页仍脏、磁盘文件均未改动
        app.cancel_close_dialog(&ctx);
        assert!(!app.show_close_dialog);
        assert!(!app.allow_close);
        assert_eq!(app.dirty_tab_names().len(), 2);
        assert!(!std::fs::read_to_string(&a).unwrap().contains("A未保存"));
        assert!(!std::fs::read_to_string(&b).unwrap().contains("B未保存"));

        // 保存并退出：第二页保存失败时中止退出，第一页已保存、第二页仍脏且窗口不关
        app.switch_tab(1, &ctx);
        let good_b = app.file_path.clone().unwrap();
        app.file_path = Some(dir.join("missing-dir").join("b.mm"));
        app.switch_tab(0, &ctx);
        app.show_close_dialog = true;
        assert!(!app.close_after_save(&ctx));
        assert!(!app.allow_close);
        assert!(app.show_close_dialog, "保存失败应保留退出确认窗口");
        assert_eq!(app.tabs.active, 1, "应停保存失败的标签页方便处理");
        assert!(!app.tab_dirty(0));
        assert!(app.tab_dirty(1));
        assert!(std::fs::read_to_string(&a).unwrap().contains("A未保存"));
        assert!(!std::fs::read_to_string(&b).unwrap().contains("B未保存"));
        assert!(app.status.contains("写入失败"));

        // 修正第二页路径后再次保存并退出：全部写入成功才允许关闭
        app.file_path = Some(good_b.clone());
        assert!(app.close_after_save(&ctx));
        assert!(app.allow_close);
        assert!(!app.show_close_dialog);
        assert!(!app.tab_dirty(0) && !app.tab_dirty(1));
        assert!(std::fs::read_to_string(&b).unwrap().contains("B未保存"));

        // 不保存退出：允许关闭、不写入文档文件（会话仍落盘）
        app.allow_close = false;
        app.map.root.children[0].text = "B再改".into();
        app.touch();
        app.switch_tab(0, &ctx);
        app.map.root.children[0].text = "A再改".into();
        app.touch();
        app.show_close_dialog = true;
        app.discard_and_close();
        assert!(app.allow_close);
        assert!(!app.show_close_dialog);
        assert!(!std::fs::read_to_string(&a).unwrap().contains("A再改"));
        assert!(!std::fs::read_to_string(&b).unwrap().contains("B再改"));
        assert!(dir.join("session.json").is_file());

        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t25_再次打开已打开文件切换标签页且不重复加载() {
        let ctx = Context::default();
        let dir = tabs_dir("reopen-existing");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&a, &ctx);
        app.open_path_with_backup(&b, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        // b 有未保存修改
        app.map.root.children[0].text = "B未保存".into();
        app.touch();
        let backups_before = backup_mm_files(&dir).len();

        // 再次打开 a：切换到已有标签页，不新增标签页、不产生备份、不重载内容
        app.open_path_with_backup(&a, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 0);
        assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
        assert_eq!(app.map.root.text, "A根");
        assert!(!app.dirty);
        assert!(app.status.contains("沿用当前文档"));
        assert_eq!(
            backup_mm_files(&dir).len(),
            backups_before,
            "切换到已打开标签页不应产生额外备份"
        );

        // 再次打开 b：切回仍带未保存修改的标签页，内容不变
        app.open_path_with_backup(&b, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
        assert_eq!(app.map.root.children[0].text, "B未保存");
        assert!(app.dirty);
        assert!(!std::fs::read_to_string(&b).unwrap().contains("B未保存"));

        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t25_收藏与最近文件偏好往返且分开关联() {
        let a = PathBuf::from("C:/maps/甲.mm");
        let b = PathBuf::from("C:/maps/乙.mm");
        let c = PathBuf::from("C:/maps/丙.mm");
        let mut prefs = AppPrefs::default();
        assert!(!prefs.is_favorite(&a));
        // 收藏在内存中切换：再次收藏同路径去重并置顶
        assert!(prefs.toggle_favorite(&a));
        assert!(prefs.is_favorite(&a));
        assert!(prefs.toggle_favorite(&b));
        assert!(prefs.toggle_favorite(&c));
        assert_eq!(prefs.favorite_files, vec![c.clone(), b.clone(), a.clone()]);
        assert!(!prefs.toggle_favorite(&b));
        assert!(!prefs.is_favorite(&b));
        assert_eq!(prefs.favorite_files, vec![c.clone(), a.clone()]);
        assert!(!prefs.toggle_favorite(&a), "再次切换应取消收藏");
        assert_eq!(prefs.favorite_files, vec![c.clone()]);
        assert!(prefs.toggle_favorite(&a), "重新收藏应置顶且不重复");
        assert_eq!(prefs.favorite_files, vec![a.clone(), c.clone()]);

        // 最近文件与收藏分开保存、分别回读
        prefs.recent_files = vec![c.clone(), b.clone()];
        let text = prefs.to_text();
        assert!(text.contains("recent="));
        assert!(text.contains("favorite="));
        let loaded = AppPrefs::from_text(&text);
        assert_eq!(loaded.recent_files, vec![c.clone(), b.clone()]);
        assert_eq!(loaded.favorite_files, vec![a.clone(), c.clone()]);
        assert!(loaded.is_favorite(&a));
        assert!(!loaded.is_favorite(&b));
        // 清空最近记录不影响收藏
        let mut cleared = loaded.clone();
        cleared.recent_files.clear();
        assert!(cleared.is_favorite(&a));
        // 收藏最多保留 20 个，重复路径只记录一次
        let many: String = (0..25)
            .map(|i| format!("favorite=C:/maps/{i}.mm\n"))
            .collect::<String>()
            + "favorite=C:/maps/0.mm\n";
        let parsed = AppPrefs::from_text(&many);
        assert_eq!(parsed.favorite_files.len(), 20);
        assert_eq!(parsed.favorite_files[0], PathBuf::from("C:/maps/0.mm"));
        assert_eq!(parsed.favorite_files[1], PathBuf::from("C:/maps/1.mm"));
    }

    // -----------------------------------------------------------------------
    // T52 文本编码失败取消 / 目录树预览确认 测试
    // -----------------------------------------------------------------------

    #[test]
    fn t52_文本编码失败可取消且不破坏当前图() {
        let ctx = Context::default();
        let mut app = test_app();
        let original_root = app.map.root.text.clone();
        let original_nodes = app.map.total_nodes();
        let original_undo = app.undo.len();
        let original_dirty = app.dirty;

        // 无效字节：严格编码识别失败，只挂起待处理对话框，不修改文档。
        app.start_text_import(
            PathBuf::from("坏.txt"),
            vec![b'a', 0xFF, b'\n'],
            ImportKind::Txt,
            &ctx,
        );
        assert!(app.pending_text_decode(&ctx).is_some());
        assert_eq!(app.map.root.text, original_root);
        assert_eq!(app.map.total_nodes(), original_nodes);
        assert_eq!(app.undo.len(), original_undo);
        assert_eq!(app.dirty, original_dirty);
        assert!(app.status.contains("当前导图未改动"), "{}", app.status);

        // 取消：对话框关闭，当前图与脏标记保持不变。
        app.cancel_pending_text_decode(&ctx);
        assert!(app.pending_text_decode(&ctx).is_none());
        assert_eq!(app.map.root.text, original_root);
        assert_eq!(app.map.total_nodes(), original_nodes);
        assert_eq!(app.dirty, original_dirty);
        assert!(app.status.contains("已取消导入"), "{}", app.status);

        // 再次失败后选择有损强制导入：有损文字替换到新导图，原图被替换（仅此时才改动）。
        app.start_text_import(
            PathBuf::from("坏.txt"),
            vec![b'a', 0xFF, b'\n'],
            ImportKind::Txt,
            &ctx,
        );
        app.force_pending_text_decode(import::TextEncoding::Utf8, &ctx);
        assert!(app.pending_text_decode(&ctx).is_none());
        assert!(app.map.root.text.starts_with('a'));
        assert!(app.map.root.text.contains('\u{FFFD}'));
        assert!(app.dirty);
        assert!(app.undo.is_empty());
        assert!(app.status.contains("已导入 TXT"), "{}", app.status);

        // 可解析文本但解析失败（控制字符）：不改动当前图。
        let before_root = app.map.root.text.clone();
        let before_dirty = app.dirty;
        app.start_text_import(
            PathBuf::from("坏字符.txt"),
            "第一行\n第二\u{0001}行\n".as_bytes().to_vec(),
            ImportKind::Txt,
            &ctx,
        );
        assert!(app.pending_text_decode(&ctx).is_none());
        assert_eq!(app.map.root.text, before_root);
        assert_eq!(app.dirty, before_dirty);
        assert!(app.status.contains("导入 TXT 失败"), "{}", app.status);

        // HTML 编码失败：挂起的是 HTML 类型；取消仍不改图。
        let before_root = app.map.root.text.clone();
        app.start_text_import(
            PathBuf::from("坏.html"),
            vec![0xFF, 0xFE, 0x00],
            ImportKind::Html,
            &ctx,
        );
        let pending = app.pending_text_decode(&ctx).unwrap();
        assert_eq!(pending.kind, TextImportKind::Html);
        app.cancel_pending_text_decode(&ctx);
        assert_eq!(app.map.root.text, before_root);
    }

    #[test]
    fn t52_目录树预览确认才导入取消不改图() {
        let ctx = Context::default();
        let mut app = test_app();
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t52-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("root");
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(root.join("a").join("x.txt"), "x").unwrap();
        std::fs::write(root.join("README.md"), "r").unwrap();

        let original_root = app.map.root.text.clone();
        let original_nodes = app.map.total_nodes();

        // 打开预览：只读扫描，不替换当前图。
        app.open_dir_import(root.clone(), &ctx);
        assert!(app.dir_import_dialog(&ctx).is_some());
        assert_eq!(app.map.root.text, original_root);
        assert_eq!(app.map.total_nodes(), original_nodes);
        assert!(!app.dirty);
        assert!(
            app.status.contains("确认导入前不会修改当前导图"),
            "{}",
            app.status
        );

        // 修改选项后刷新：最大深度 0 时只剩根节点。
        let mut dialog = app.dir_import_dialog(&ctx).unwrap();
        dialog.options.max_depth = 0;
        app.set_dir_import_dialog(&ctx, Some(dialog));
        app.refresh_dir_import(&ctx);
        let dialog = app.dir_import_dialog(&ctx).unwrap();
        assert!(dialog.error.is_none());
        assert_eq!(dialog.plan.total_nodes(), 1);
        assert_eq!(dialog.plan.preview_lines(10), vec!["root/"]);
        assert_eq!(app.map.root.text, original_root);

        // 取消：不改图，清空对话框。
        app.cancel_dir_import(&ctx);
        assert!(app.dir_import_dialog(&ctx).is_none());
        assert_eq!(app.map.root.text, original_root);
        assert_eq!(app.map.total_nodes(), original_nodes);
        assert!(!app.dirty);
        assert!(app.status.contains("已取消目录树导入"), "{}", app.status);

        // 重新打开并确认：替换为新导图，目录树结构正确。
        app.open_dir_import(root.clone(), &ctx);
        app.confirm_dir_import(&ctx);
        assert!(app.dir_import_dialog(&ctx).is_none());
        assert_eq!(app.map.root.text, "root");
        let children: Vec<&str> = app
            .map
            .root
            .children
            .iter()
            .map(|n| n.text.as_str())
            .collect();
        assert_eq!(children, vec!["a", "b", "README.md"]);
        assert_eq!(app.map.root.children[0].children[0].text, "x.txt");
        assert!(app.dirty);
        assert!(app.status.contains("已导入目录树"), "{}", app.status);

        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn t54_xmind_多画布预览报告确认与取消不改图() {
        let ctx = Context::default();
        let mut app = test_app();
        let original_root = app.map.root.text.clone();
        let original_nodes = app.map.total_nodes();
        // 两个画布的小型 XMind（stored ZIP；第二个画布带 labels）。
        let b64 = "UEsDBBQAAAAAAAAAIVhlvKIAIQEAACEBAAAMAAAAY29udGVudC5qc29uW3siaWQiOiJzMSIsImNsYXNzIjoic2hlZXQiLCJ0aXRsZSI6IueUsueUu+W4gyIsInJvb3RUb3BpYyI6eyJpZCI6InIxIiwiY2xhc3MiOiJ0b3BpYyIsInRpdGxlIjoi5qC555SyIiwiY2hpbGRyZW4iOnsiYXR0YWNoZWQiOlt7ImlkIjoiYzEiLCJ0aXRsZSI6IuWtkOeUsiJ9XX19fSx7ImlkIjoiczIiLCJjbGFzcyI6InNoZWV0IiwidGl0bGUiOiLkuZnnlLvluIMiLCJyb290VG9waWMiOnsiaWQiOiJyMiIsImNsYXNzIjoidG9waWMiLCJ0aXRsZSI6IuagueS5mSIsImxhYmVscyI6WyLmoIfnrb7kuIAiXX19XVBLAQIUABQAAAAAAAAAIVhlvKIAIQEAACEBAAAMAAAAAAAAAAAAAACAAQAAAABjb250ZW50Lmpzb25QSwUGAAAAAAEAAQA6AAAASwEAAAAA";
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();

        // 列出两个画布：打开选择对话框本身不修改当前导图。
        app.start_xmind_import(PathBuf::from("示例.xmind"), bytes.clone(), &ctx);
        let dialog = app.xmind_dialog(&ctx).unwrap();
        assert_eq!(dialog.sheets.len(), 2);
        assert_eq!(dialog.sheets[0].title, "甲画布");
        assert_eq!(dialog.sheets[0].topic_count, 2);
        assert_eq!(dialog.sheets[1].title, "乙画布");
        assert_eq!(dialog.sheets[1].topic_count, 1);
        assert_eq!(app.map.root.text, original_root);
        assert_eq!(app.map.total_nodes(), original_nodes);
        assert!(!app.dirty);

        // 选择第二个画布并生成预览与报告：仍未替换当前图。
        let mut dialog = app.xmind_dialog(&ctx).unwrap();
        dialog.selected = 1;
        app.set_xmind_dialog(&ctx, Some(dialog));
        app.preview_xmind_sheet(&ctx);
        let dialog = app.xmind_dialog(&ctx).unwrap();
        assert!(dialog.error.is_none());
        let preview = dialog.preview.as_ref().unwrap();
        assert_eq!(preview.map.root.text, "根乙");
        assert_eq!(preview.report.node_count, 1);
        assert!(
            preview
                .report
                .unsupported_summary()
                .contains("主题标签（labels）：1"),
            "{}",
            preview.report.unsupported_summary()
        );
        assert_eq!(app.map.root.text, original_root);
        assert!(!app.dirty);

        // 取消：不修改当前图，关闭对话框。
        app.cancel_xmind_import(&ctx);
        assert!(app.xmind_dialog(&ctx).is_none());
        assert_eq!(app.map.root.text, original_root);
        assert_eq!(app.map.total_nodes(), original_nodes);
        assert!(!app.dirty);
        assert!(app.status.contains("已取消 XMind 导入"), "{}", app.status);

        // 重新打开、选默认画布并确认：此时才替换导图。
        app.start_xmind_import(PathBuf::from("示例.xmind"), bytes.clone(), &ctx);
        app.preview_xmind_sheet(&ctx);
        app.confirm_xmind_import(&ctx);
        assert!(app.xmind_dialog(&ctx).is_none());
        assert_eq!(app.map.root.text, "根甲");
        assert_eq!(app.map.root.children[0].text, "子甲");
        assert!(app.dirty);
        assert!(app.status.contains("已导入 XMind"), "{}", app.status);

        // 无效文件只报状态，不修改当前图。
        let before = app.map.root.text.clone();
        app.start_xmind_import(
            PathBuf::from("坏.xmind"),
            b"not a zip file.....".to_vec(),
            &ctx,
        );
        assert!(app.xmind_dialog(&ctx).is_none());
        assert_eq!(app.map.root.text, before);
        assert!(app.status.contains("读取 XMind 失败"), "{}", app.status);

        // 没有预览时确认不会改变当前图。
        app.start_xmind_import(PathBuf::from("示例.xmind"), bytes, &ctx);
        let before = app.map.root.text.clone();
        app.confirm_xmind_import(&ctx);
        assert_eq!(app.map.root.text, before);
        assert!(app.status.contains("尚未生成预览"), "{}", app.status);
    }

    // -----------------------------------------------------------------------
    // T55 分支另存与导图插入
    // -----------------------------------------------------------------------

    /// 构造带备注/链接的目标图与选中分支。
    fn t55_app_with_map() -> (FreemindApp, NodeId, NodeId) {
        let mut map = MindMap::with_root_text("目标根");
        let a = map.add_child(1, "目标分支", None).unwrap();
        let a1 = map.add_child(a, "目标子节点", None).unwrap();
        map.find_mut(a).unwrap().note = Some("目标备注".into());
        map.find_mut(a1).unwrap().link = Some("https://example.com".into());
        let mut app = test_app();
        app.map = map;
        app.selected = Some(a);
        app.multi_selected = vec![a];
        app.selection_anchor = Some(a);
        (app, a, a1)
    }

    /// 外部导图：根 → 外部子（备注、文件内 ID 与指向根的箭头链接）。
    fn t55_external_map() -> MindMap {
        let mut m = MindMap::with_root_text("外部根");
        let x = m.add_child(1, "外部子", None).unwrap();
        {
            let n = m.find_mut(x).unwrap();
            n.note = Some("外部备注".into());
            n.file_id = Some("ID_external".into());
            n.arrowlinks.push(ArrowLink {
                destination: "ID_other".into(),
                target: Some(1),
                start_arrow: None,
                end_arrow: None,
                color: None,
                extra_attrs: Vec::new(),
            });
        }
        m
    }

    /// T55：分支另存 .mm 写出独立分支（保留后代/备注/链接），当前文档状态完全不变。
    #[test]
    fn t55_分支另存不改当前文档() {
        let (app, a, a1) = t55_app_with_map();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t55-branch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("branch.mm");
        let before_dirty = app.dirty;
        let before_undo = app.undo.len();
        let before_redo = app.redo.len();
        let before_selected = app.selected;
        let before_multi = app.multi_selected.clone();
        let before_path = app.file_path.clone();
        let before_total = app.map.total_nodes();

        app.export_branch_mm_to_path(a, &path).unwrap();
        let xml = std::fs::read_to_string(&path).unwrap();
        let parsed = mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(parsed.root.text, "目标分支");
        assert_eq!(parsed.root.children.len(), 1);
        assert_eq!(parsed.root.note.as_deref(), Some("目标备注"));
        assert_eq!(parsed.root.children[0].text, "目标子节点");
        assert_eq!(
            parsed.root.children[0].link.as_deref(),
            Some("https://example.com")
        );
        assert!(!xml.contains("目标根"), "另存分支不应包含分支之外的祖先");
        // 当前文档与界面状态完全未变（导出不改当前文档）
        assert_eq!(app.selected, before_selected);
        assert_eq!(app.multi_selected, before_multi);
        assert_eq!(app.dirty, before_dirty);
        assert_eq!(app.undo.len(), before_undo);
        assert_eq!(app.redo.len(), before_redo);
        assert_eq!(app.file_path, before_path);
        assert_eq!(app.map.total_nodes(), before_total);
        assert_eq!(app.map.find(a).unwrap().children.len(), 1);
        assert_eq!(app.map.find(a1).unwrap().text, "目标子节点");
        assert_eq!(app.map.find(1).unwrap().text, "目标根");

        // 不存在的分支不写出文件、不改变状态
        let bad = dir.join("bad.mm");
        let err = app.export_branch_mm_to_path(999_999, &bad).unwrap_err();
        assert!(err.to_string().contains("分支不存在"));
        assert!(!bad.exists());
        // 根节点另存等价于整图副本
        let whole = dir.join("whole.mm");
        app.export_branch_mm_to_path(1, &whole).unwrap();
        assert_eq!(
            mm::parse(&std::fs::read(&whole).unwrap())
                .unwrap()
                .root
                .text,
            "目标根"
        );
        // 默认文件名主干：清理非法字符、限长、空标题回退
        assert_eq!(safe_branch_file_stem("a/b:c*?"), "a_b_c__");
        assert_eq!(safe_branch_file_stem("  ..  "), "分支");
        assert_eq!(safe_branch_file_stem("   "), "分支");
        assert!(safe_branch_file_stem(&"长".repeat(80)).chars().count() <= 40);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T55：插入导图只修改当前目标图（源文件不变）、重映射 ID/清理外部关联，并可一步撤销/重做。
    #[test]
    fn t55_插入导图只改目标图且可一步撤销() {
        let (mut app, a, a1) = t55_app_with_map();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t55-insert-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let source_path = dir.join("external.mm");
        std::fs::write(&source_path, mm::to_xml(&t55_external_map()).unwrap()).unwrap();
        let source_bytes = std::fs::read(&source_path).unwrap();

        let external = mm::parse(&source_bytes).unwrap();
        let total_before = app.map.total_nodes();
        let external_total = external.total_nodes();
        let map_rev_before = app.map_rev;
        let new_id = app.insert_external_map(external).expect("插入应成功");
        // 目标图包含源图全部节点，插入节点挂在选中分支下并成为新的主选
        assert_eq!(app.map.total_nodes(), total_before + external_total);
        assert_eq!(app.map.parent_of(new_id), Some(a));
        assert_eq!(app.selected, Some(new_id));
        assert_eq!(app.multi_selected, vec![new_id]);
        let inserted = app.map.find(new_id).unwrap();
        assert_eq!(inserted.text, "外部根");
        assert_eq!(inserted.children.len(), 1);
        let child = inserted.children[0].clone();
        assert_eq!(child.text, "外部子");
        assert_eq!(child.note.as_deref(), Some("外部备注"));
        // 副本不继承文件内 ID 与箭头链接（沿用 insert_subtree 的复制规则），运行期 ID 唯一
        assert_eq!(child.file_id, None);
        assert!(child.arrowlinks.is_empty());
        assert_ne!(child.id, new_id);
        // 原有节点 ID 与内容保持不变
        assert_eq!(app.map.parent_of(a1), Some(a));
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("目标备注"));
        assert_eq!(
            app.map.find(a1).unwrap().link.as_deref(),
            Some("https://example.com")
        );
        // 一次撤销记录；文档标记为已修改；源文件只读未变
        assert_eq!(app.undo.len(), 1);
        assert!(app.dirty);
        assert_eq!(app.map_rev, map_rev_before + 1);
        assert_eq!(std::fs::read(&source_path).unwrap(), source_bytes);

        // 一步撤销：目标图完全还原，插入子树消失；重做可恢复整棵子树
        let ctx = egui::Context::default();
        app.do_undo(&ctx);
        assert_eq!(app.map.total_nodes(), total_before);
        assert!(app.map.find(new_id).is_none());
        assert_eq!(app.map.find(a1).unwrap().text, "目标子节点");
        assert_eq!(
            app.map.find(a1).unwrap().link.as_deref(),
            Some("https://example.com")
        );
        assert_eq!(app.undo.len(), 0);
        assert_eq!(app.redo.len(), 1);
        app.do_redo(&ctx);
        assert_eq!(app.map.total_nodes(), total_before + external_total);
        assert!(app.map.find(new_id).is_some());

        // 没有有效选区时插入到根节点下
        let mut app2 = test_app();
        app2.selected = None;
        app2.multi_selected.clear();
        let ext2 = t55_external_map();
        let root_child = app2.insert_external_map(ext2).expect("应插入根下");
        assert_eq!(app2.map.parent_of(root_child), Some(1));
        assert_eq!(app2.map.find(root_child).unwrap().text, "外部根");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T55/T56：按导出设置生成全部格式的字节（范围/折叠/备注/位图透明与像素），且不修改文档状态。
    #[test]
    fn t55_导出设置字节覆盖格式与选项() {
        let (mut app, a, _a1) = t55_app_with_map();
        // 让“目标分支”折叠（隐藏其子节点），验证导出选项与文档折叠状态互不干扰
        app.map.find_mut(a).unwrap().folded = true;
        app.open_export_dialog(ExportKind::Opml);
        let mut state = app.export_dialog.clone().unwrap();
        // 默认：全图、全部展开、含备注
        let text = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
        assert!(text.contains("text=\"目标根\""));
        assert!(text.contains("text=\"目标子节点\""));
        assert!(text.contains("_note=\"目标备注\""));
        // 全图 + 当前折叠：折叠分支的后代不导出，折叠节点本身保留
        state.current_fold = true;
        let text = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
        assert!(text.contains("text=\"目标分支\""));
        assert!(!text.contains("目标子节点"));
        // 选中分支 + 不含备注
        state.branch_only = true;
        state.include_notes = false;
        let text = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
        assert!(text.contains("text=\"目标分支\""));
        assert!(!text.contains("目标根"));
        assert!(!text.contains("_note="));
        // 设置窗口状态不会因生成字节而改变
        assert!(app.export_dialog.is_some());
        app.close_export_dialog();
        assert!(app.export_dialog.is_none());

        // 其他文本格式：Markdown / 离线 HTML / SVG
        let md = String::from_utf8(
            app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Markdown), None)
                .unwrap(),
        )
        .unwrap();
        assert!(md.starts_with("# 目标根"));
        let html = String::from_utf8(
            app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Html), None)
                .unwrap(),
        )
        .unwrap();
        assert!(html.contains("<!DOCTYPE html>"));
        let svg = String::from_utf8(
            app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
                .unwrap(),
        )
        .unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("notes-appendix"), "SVG 默认包含备注附录");

        // PNG：透明背景 + 指定宽度
        let mut png = ExportDialogState::new(ExportKind::Png);
        png.transparent = true;
        png.width_px = Some(320);
        let bytes = app.export_dialog_bytes(&png, None).unwrap();
        let img = image::load_from_memory(&bytes).unwrap();
        assert_eq!(img.width(), 320);
        let rgba = img.to_rgba8();
        assert_eq!(rgba.get_pixel(0, 0)[3], 0, "透明 PNG 角落应为透明");

        // JPEG：指定高度 + 透明选项（按白色合成，不报错）
        let mut jpg = ExportDialogState::new(ExportKind::Jpeg);
        jpg.height_px = Some(240);
        jpg.transparent = true;
        let bytes = app.export_dialog_bytes(&jpg, None).unwrap();
        assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF]);
        assert_eq!(image::load_from_memory(&bytes).unwrap().height(), 240);

        // 导出只读当前文档：折叠、节点数、备注、撤销栈、脏标记均不变
        assert!(app.map.find(a).unwrap().folded);
        assert_eq!(app.map.total_nodes(), 3);
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("目标备注"));
        assert_eq!(app.undo.len(), 0);
        assert!(!app.dirty);

        // 选中分支但主选无效时报错
        let mut state = ExportDialogState::new(ExportKind::Opml);
        state.branch_only = true;
        app.selected = None;
        let err = app.export_dialog_bytes(&state, None).unwrap_err();
        assert!(err.to_string().contains("请先选择要导出的分支节点"));
    }

    /// T55/T56：导出设置窗口在各格式下无头渲染不 panic。
    #[test]
    fn t55_导出设置窗口渲染冒烟() {
        let ctx = egui::Context::default();
        for kind in [
            ExportKind::Png,
            ExportKind::Jpeg,
            ExportKind::Svg,
            ExportKind::Opml,
            ExportKind::Markdown,
            ExportKind::Html,
        ] {
            let mut app = test_app();
            app.open_export_dialog(kind);
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                app.export_dialog_window(ctx);
            });
            assert!(app.export_dialog.is_some(), "仅渲染不应关闭设置窗口");
            app.close_export_dialog();
            assert!(app.export_dialog.is_none());
        }
    }

    /// T56：同一导出设置在不同窗口/画布尺寸与缩放平移的两个应用实例上得到完全一致的 PNG/JPEG 字节。
    #[test]
    fn t56_位图导出与窗口大小无关() {
        let mut state = ExportDialogState::new(ExportKind::Png);
        state.scale = 1.5;
        let (mut small, _, _) = t55_app_with_map();
        small.canvas = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(320.0, 200.0));
        small.view = View {
            pan: egui::vec2(123.0, -45.0),
            zoom: 0.35,
        };
        let (mut large, _, _) = t55_app_with_map();
        large.canvas = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(2560.0, 1440.0));
        large.view = View {
            pan: egui::vec2(-999.0, 777.0),
            zoom: 3.8,
        };
        let a = small.export_dialog_bytes(&state, None).unwrap();
        let b = large.export_dialog_bytes(&state, None).unwrap();
        assert_eq!(a, b, "离屏整图导出不应受窗口/画布尺寸或当前缩放平移影响");
        // JPEG 同样一致
        let mut jstate = ExportDialogState::new(ExportKind::Jpeg);
        jstate.scale = 1.5;
        assert_eq!(
            small.export_dialog_bytes(&jstate, None).unwrap(),
            large.export_dialog_bytes(&jstate, None).unwrap()
        );
    }

    // -----------------------------------------------------------------------
    // T55：多标签页下的导出与插入（T24/T25 集成）
    // -----------------------------------------------------------------------

    fn t55_tab_xml_a() -> &'static str {
        r#"<map version="1.0.1"><node TEXT="A根"><node TEXT="A分支"><richcontent TYPE="NOTE"><html><head></head><body><p>A备注</p></body></html></richcontent><node TEXT="A子"/></node><node TEXT="A折叠" FOLDED="true"><node TEXT="A隐藏"/></node></node></map>"#
    }

    fn t55_tab_xml_b() -> &'static str {
        r#"<map version="1.0.1"><node TEXT="B根"><node TEXT="B分支"><richcontent TYPE="NOTE"><html><head></head><body><p>B备注</p></body></html></richcontent><node TEXT="B子"/></node></node></map>"#
    }

    /// T55：导出设置与导出字节只使用当前活动标签页的地图/选区/撤销栈；切换或关闭标签页会重置设置窗口。
    #[test]
    fn t55_多标签页导出使用活动文档并重置导出设置() {
        let ctx = Context::default();
        let dir = tabs_dir("export-tabs");
        let a_path = dir.join("a.mm");
        let b_path = dir.join("b.mm");
        std::fs::write(&a_path, t55_tab_xml_a()).unwrap();
        std::fs::write(&b_path, t55_tab_xml_b()).unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&a_path, &ctx);
        app.open_path_with_backup(&b_path, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1, "B 应为活动标签页");

        // 活动标签页 B：分支导出只读 B 的地图与选区
        let b_branch = app.map.root.children[0].id;
        app.select_only(b_branch);
        let mut state = ExportDialogState::new(ExportKind::Opml);
        state.branch_only = true;
        let out = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
        assert!(out.contains("text=\"B分支\""));
        assert!(out.contains("B备注"));
        assert!(!out.contains("A根") && !out.contains("A分支"));

        // 打开导出设置窗口后切换标签页：设置窗口被重置，不会带着旧文档范围继续导出
        app.open_export_dialog(ExportKind::Png);
        assert!(app.export_dialog.is_some());
        app.switch_tab(0, &ctx);
        assert_eq!(app.tabs.active, 0);
        assert!(app.export_dialog.is_none(), "切换标签页应重置导出设置");

        // 活动标签页 A：全图当前折叠导出不含 A 隐藏后代，也不串入 B 的内容
        let a_branch = app.map.root.children[0].id;
        app.select_only(a_branch);
        let mut whole = ExportDialogState::new(ExportKind::Html);
        whole.current_fold = true;
        let html = String::from_utf8(app.export_dialog_bytes(&whole, None).unwrap()).unwrap();
        assert!(html.contains("A根"));
        assert!(html.contains("A子"));
        assert!(
            !html.contains("A隐藏"),
            "A 当前折叠导出不应包含折叠隐藏的后代"
        );
        assert!(!html.contains("B根") && !html.contains("B分支"));
        // 分支导出只含 A 分支（根为 A分支，含 A子 与 A备注）
        let mut branch = ExportDialogState::new(ExportKind::Opml);
        branch.branch_only = true;
        let out = String::from_utf8(app.export_dialog_bytes(&branch, None).unwrap()).unwrap();
        assert!(out.contains("text=\"A分支\""));
        assert!(out.contains("A备注"));
        assert!(out.contains("text=\"A子\""));
        assert!(!out.contains("A根"));
        assert!(!out.contains("B根"));
        // 导出不改动 A 的选区/撤销栈/脏标记
        assert_eq!(app.selected, Some(a_branch));
        assert_eq!(app.undo.len(), 0);
        assert!(!app.dirty);

        // 切回 B：B 的选区与内容保持不变（T24），导出仍只读 B
        app.switch_tab(1, &ctx);
        assert_eq!(app.selected, Some(b_branch));
        assert_eq!(app.map.root.text, "B根");
        let out = String::from_utf8(app.export_dialog_bytes(&branch, None).unwrap()).unwrap();
        assert!(out.contains("text=\"B分支\""));
        assert!(!out.contains("A分支"));

        // 关闭非活动标签页（A）时收起导出设置窗口；仅剩 B
        app.open_export_dialog(ExportKind::Markdown);
        app.close_tab_request(0, &ctx);
        assert!(
            app.export_dialog.is_none(),
            "关闭其他标签页也应重置导出设置"
        );
        assert_eq!(app.tabs.entries.len(), 1);
        assert_eq!(app.tabs.active, 0);
        assert_eq!(app.map.root.text, "B根");

        // 关闭活动标签页（B）同样重置；最后一个标签页关闭后回退为空白文档
        app.open_export_dialog(ExportKind::Svg);
        app.close_active_tab(&ctx);
        assert!(app.export_dialog.is_none(), "关闭活动标签页应重置导出设置");
        assert_eq!(app.tabs.entries.len(), 1);
        assert_eq!(app.map.root.text, "中心主题");

        // T52/T54 导入替换当前文档：导出设置重置，标签页与另一个标签页的文档状态保留（T24/T25）
        app.open_path_with_backup(&a_path, &ctx);
        app.open_path_with_backup(&b_path, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        app.open_export_dialog(ExportKind::Html);
        app.start_text_import(
            dir.join("import.txt"),
            "导入根\n  导入子\n".as_bytes().to_vec(),
            ImportKind::Txt,
            &ctx,
        );
        assert!(
            app.export_dialog.is_none(),
            "导入替换当前文档应重置导出设置"
        );
        assert!(
            app.pending_text_decode(&ctx).is_none(),
            "导入完成后不应残留待处理的文本编码对话框"
        );
        assert_eq!(app.tabs.entries.len(), 2, "导入替换不应丢失其他标签页");
        assert_eq!(app.tabs.active, 1, "导入替换应留在当前标签页");
        assert_eq!(app.map.root.text, "导入根");
        assert_eq!(app.map.total_nodes(), 2);
        assert!(app.undo.is_empty());
        assert_eq!(app.file_path, None);
        assert!(app.dirty);
        // 另一个标签页 A 保持原内容；切回导入后的标签页，新内容仍在
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.root.text, "A根");
        assert_eq!(app.map.total_nodes(), 5);
        app.switch_tab(1, &ctx);
        assert_eq!(app.map.root.text, "导入根");
        assert_eq!(app.tabs.entries.len(), 2);
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T55：插入导图只修改当前活动标签页的文档（一次撤销可还原），不影响其他标签页的地图与撤销栈。
    #[test]
    fn t55_多标签页插入导图只改当前文档且撤销栈隔离() {
        let ctx = Context::default();
        let dir = tabs_dir("insert-tabs");
        let a_path = dir.join("a.mm");
        let b_path = dir.join("b.mm");
        std::fs::write(&a_path, t55_tab_xml_a()).unwrap();
        std::fs::write(&b_path, t55_tab_xml_b()).unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&a_path, &ctx);
        app.open_path_with_backup(&b_path, &ctx);
        app.switch_tab(0, &ctx);
        assert_eq!(app.tabs.active, 0);
        let a_branch = app.map.root.children[0].id;
        app.select_only(a_branch);
        let a_total = app.map.total_nodes();
        let new_id = app
            .insert_external_map(t55_external_map())
            .expect("插入应成功");
        assert_eq!(app.map.total_nodes(), a_total + 2);
        assert_eq!(app.map.parent_of(new_id), Some(a_branch));
        assert_eq!(app.map.find(new_id).unwrap().text, "外部根");
        assert_eq!(app.undo.len(), 1);
        assert!(app.dirty);

        // 切到 B：B 的地图、撤销栈、脏标记与选区均未被 A 的插入改动
        app.switch_tab(1, &ctx);
        let b_root = app.map.root.id;
        assert_eq!(app.map.root.text, "B根");
        assert_eq!(app.map.total_nodes(), 3);
        assert!(app.undo.is_empty(), "插入导图不应改动其他标签页的撤销栈");
        assert!(!app.dirty);
        assert_eq!(app.selected, Some(b_root));
        let b_total = app.map.total_nodes();
        // 在 B 上导出也不包含 A 插入的子树
        let state = ExportDialogState::new(ExportKind::Markdown);
        let md = String::from_utf8(app.export_dialog_bytes(&state, None).unwrap()).unwrap();
        assert!(md.starts_with("# B根"));
        assert!(!md.contains("外部根"));

        // 切回 A：插入内容仍在且只有 A 的 1 条撤销记录；一步撤销只还原 A
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.total_nodes(), a_total + 2);
        assert_eq!(app.undo.len(), 1);
        app.do_undo(&ctx);
        assert_eq!(app.map.total_nodes(), a_total);
        assert!(app.map.find(new_id).is_none());
        assert_eq!(app.undo.len(), 0);
        assert_eq!(app.redo.len(), 1);

        // B 再次切换仍保持原样
        app.switch_tab(1, &ctx);
        assert_eq!(app.map.total_nodes(), b_total);
        assert_eq!(app.map.root.text, "B根");
        assert!(app.undo.is_empty());
        // 在 B 上打开导出设置后切换标签页会被重置
        app.open_export_dialog(ExportKind::Png);
        app.switch_tab(0, &ctx);
        assert!(app.export_dialog.is_none());
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T40：属性键值增删改、顺序、重名覆盖/追加与撤销/保存重开一致。
    #[test]
    fn t40_属性增删改顺序重名与撤销保存重开() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        app.select_only(a);

        // 空属性名拒绝，不产生撤销
        app.set_node_attribute(a, "  ", "x", AttributeDuplicatePolicy::Overwrite, &ctx);
        assert!(app.map.find(a).unwrap().attributes.is_empty());
        assert!(app.undo.is_empty());
        assert!(app.status.contains("不能为空"));

        app.set_node_attribute(
            a,
            " 优先级 ",
            "高",
            AttributeDuplicatePolicy::Overwrite,
            &ctx,
        );
        app.set_node_attribute(
            a,
            "状态",
            "进行中",
            AttributeDuplicatePolicy::Overwrite,
            &ctx,
        );
        app.set_node_attribute(a, "标签", "x", AttributeDuplicatePolicy::Append, &ctx);
        app.set_node_attribute(a, "标签", "y", AttributeDuplicatePolicy::Append, &ctx);
        assert_eq!(
            app.map.find(a).unwrap().attributes,
            vec![
                ("优先级".to_string(), "高".to_string()),
                ("状态".to_string(), "进行中".to_string()),
                ("标签".to_string(), "x".to_string()),
                ("标签".to_string(), "y".to_string()),
            ]
        );
        assert_eq!(app.undo.len(), 4);

        // 同名覆盖：无变化不产生撤销；有变化时合并重复项并保留首处位置
        app.set_node_attribute(a, "优先级", "高", AttributeDuplicatePolicy::Overwrite, &ctx);
        assert_eq!(app.undo.len(), 4, "属性未变化不应产生撤销");
        assert!(app.status.contains("未变化"));
        app.set_node_attribute(a, "标签", "z", AttributeDuplicatePolicy::Overwrite, &ctx);
        assert_eq!(
            app.map.find(a).unwrap().attributes,
            vec![
                ("优先级".to_string(), "高".to_string()),
                ("状态".to_string(), "进行中".to_string()),
                ("标签".to_string(), "z".to_string()),
            ]
        );
        assert_eq!(app.undo.len(), 5);

        // 顺序调整：上移/下移；越界不产生撤销
        app.move_node_attribute(a, 2, -1, &ctx);
        assert_eq!(
            app.map.find(a).unwrap().attributes,
            vec![
                ("优先级".to_string(), "高".to_string()),
                ("标签".to_string(), "z".to_string()),
                ("状态".to_string(), "进行中".to_string()),
            ]
        );
        assert_eq!(app.undo.len(), 6);
        app.move_node_attribute(a, 0, -1, &ctx);
        assert_eq!(app.undo.len(), 6);
        assert!(app.status.contains("无法移动"));

        // 行内编辑：空键拒绝；无变化不撤销；成功后可用撤销/重做恢复
        app.edit_node_attribute(a, 1, "  ", "q", &ctx);
        assert_eq!(app.map.find(a).unwrap().attributes[1].1, "z");
        assert_eq!(app.undo.len(), 6);
        app.edit_node_attribute(a, 1, "标签", "z", &ctx);
        assert_eq!(app.undo.len(), 6);
        app.edit_node_attribute(a, 1, "标签", "w", &ctx);
        assert_eq!(
            app.map.find(a).unwrap().attributes[1],
            ("标签".to_string(), "w".to_string())
        );
        assert_eq!(app.undo.len(), 7);
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().attributes[1].1, "z");
        app.do_redo(&ctx);
        assert_eq!(app.map.find(a).unwrap().attributes[1].1, "w");

        // 保存重开一致：属性键值、重复项与顺序保持一致
        let xml = mm::to_xml(&app.map).unwrap();
        let reopened = mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(
            reopened.root.children[0].attributes,
            app.map.find(a).unwrap().attributes
        );
        assert_eq!(mm::to_xml(&reopened).unwrap(), xml);

        // 删除单行后撤销恢复
        let before_remove = mm::to_xml(&app.map).unwrap();
        app.remove_node_attribute(a, 1, &ctx);
        assert_eq!(
            app.map.find(a).unwrap().attributes,
            vec![
                ("优先级".to_string(), "高".to_string()),
                ("状态".to_string(), "进行中".to_string()),
            ]
        );
        app.do_undo(&ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before_remove);
    }

    /// T40：批量赋值只作用于当前选区，一次撤销；重名策略与未变化节点不误写。
    #[test]
    fn t40_批量赋值仅作用于选中节点一次撤销() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();

        app.select_only(a);
        app.toggle_select_node(b);
        app.assign_attribute_to_selected(
            "负责人",
            "张三",
            AttributeDuplicatePolicy::Overwrite,
            &ctx,
        );
        assert_eq!(app.map.find(a).unwrap().attributes.len(), 1);
        assert_eq!(app.map.find(b).unwrap().attributes.len(), 1);
        assert!(
            app.map.find(c).unwrap().attributes.is_empty(),
            "未选中的节点不得被修改"
        );
        assert_eq!(app.undo.len(), 1, "批量赋值只产生一次撤销");
        assert!(app.status.contains("已为 2 个节点赋值"));

        // c、a 单独赋不同值；随后对 a/b/c 覆盖为张三：a、c 变化，b 未变化
        app.select_only(c);
        app.assign_attribute_to_selected(
            "负责人",
            "李四",
            AttributeDuplicatePolicy::Overwrite,
            &ctx,
        );
        assert_eq!(
            app.map.find(c).unwrap().attributes[0],
            ("负责人".to_string(), "李四".to_string())
        );
        assert_eq!(app.undo.len(), 2);
        app.select_only(a);
        app.assign_attribute_to_selected(
            "负责人",
            "李四",
            AttributeDuplicatePolicy::Overwrite,
            &ctx,
        );
        assert_eq!(app.undo.len(), 3);
        app.select_only(a);
        app.toggle_select_node(b);
        app.toggle_select_node(c);
        app.assign_attribute_to_selected(
            "负责人",
            "张三",
            AttributeDuplicatePolicy::Overwrite,
            &ctx,
        );
        assert_eq!(app.undo.len(), 4);
        assert!(app.status.contains("已为 2 个节点赋值"), "{}", app.status);
        assert!(app.status.contains("1 个节点未变化"), "{}", app.status);
        for id in [a, b, c] {
            assert_eq!(
                app.map.find(id).unwrap().attribute_values("负责人"),
                vec!["张三"]
            );
        }
        app.do_undo(&ctx);
        assert_eq!(
            app.map.find(c).unwrap().attributes[0],
            ("负责人".to_string(), "李四".to_string())
        );
        assert_eq!(
            app.map.find(a).unwrap().attributes[0],
            ("负责人".to_string(), "李四".to_string())
        );

        // 追加策略允许重名
        app.select_only(a);
        app.toggle_select_node(b);
        app.assign_attribute_to_selected("标签", "x", AttributeDuplicatePolicy::Append, &ctx);
        app.assign_attribute_to_selected("标签", "y", AttributeDuplicatePolicy::Append, &ctx);
        assert_eq!(
            app.map.find(a).unwrap().attribute_values("标签"),
            vec!["x", "y"]
        );
        assert_eq!(
            app.map.find(b).unwrap().attribute_values("标签"),
            vec!["x", "y"]
        );
        assert!(app.map.find(c).unwrap().attribute_values("标签").is_empty());

        // 空键与空选区拒绝，不产生撤销
        let undo_before = app.undo.len();
        app.assign_attribute_to_selected(" ", "v", AttributeDuplicatePolicy::Overwrite, &ctx);
        app.clear_selection();
        app.assign_attribute_to_selected("k", "v", AttributeDuplicatePolicy::Overwrite, &ctx);
        assert_eq!(app.undo.len(), undo_before);
        assert!(app.status.contains("请先选择"));
    }

    /// T40：旧文件重复键在行编辑/追加/保存时保留；覆盖策略才合并重复项。
    #[test]
    fn t40_旧文件重复键与行编辑覆盖策略() {
        let ctx = Context::default();
        let xml = r#"<map version="1.0.1"><node TEXT="根"><node TEXT="旧"><attribute NAME="k" VALUE="v1"/><attribute NAME="a" VALUE="1"/><attribute NAME="k" VALUE="v2"/></node></node></map>"#;
        let mut app = test_app();
        app.map = mm::parse(xml.as_bytes()).unwrap();
        let old = app.map.root.children[0].id;
        app.select_only(old);
        let before = mm::to_xml(&app.map).unwrap();

        // 行编辑只改该行，不合并其它同名项；撤销恢复旧文件
        app.edit_node_attribute(old, 0, "k", "v3", &ctx);
        assert_eq!(
            app.map.find(old).unwrap().attributes,
            vec![
                ("k".to_string(), "v3".to_string()),
                ("a".to_string(), "1".to_string()),
                ("k".to_string(), "v2".to_string()),
            ]
        );
        app.do_undo(&ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before, "撤销应恢复旧重复键");

        // 追加策略保留同名重复项
        app.set_node_attribute(old, "k", "v3", AttributeDuplicatePolicy::Append, &ctx);
        assert_eq!(
            app.map.find(old).unwrap().attribute_values("k"),
            vec!["v1", "v2", "v3"]
        );

        // 覆盖策略才合并同名项并保留首处位置
        app.set_node_attribute(old, "k", "v4", AttributeDuplicatePolicy::Overwrite, &ctx);
        assert_eq!(
            app.map.find(old).unwrap().attributes,
            vec![
                ("k".to_string(), "v4".to_string()),
                ("a".to_string(), "1".to_string()),
            ]
        );
        // 保存重开仍一致
        let saved = mm::to_xml(&app.map).unwrap();
        let reopened = mm::parse(saved.as_bytes()).unwrap();
        assert_eq!(
            reopened.root.children[0].attributes,
            vec![
                ("k".to_string(), "v4".to_string()),
                ("a".to_string(), "1".to_string()),
            ]
        );
        // 删除全部同名键不误删其它键
        app.set_node_attribute(old, "k", "v5", AttributeDuplicatePolicy::Append, &ctx);
        app.remove_node_attributes_by_key(old, "k", &ctx);
        assert_eq!(
            app.map.find(old).unwrap().attributes,
            vec![("a".to_string(), "1".to_string())]
        );
    }

    /// T41：编辑只更新受影响节点；浏览/搜索/导出/折叠不改时间；撤销重做恢复；新节点补时间戳。
    #[test]
    fn t41_编辑仅更新受影响节点时间且浏览不变() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        const OLD_MS: &str = "1000000000000";
        const OLD_SEC: &str = "1000000000";
        for id in [root, a, a1, b, b1] {
            let node = app.map.find_mut(id).unwrap();
            node.created = Some(OLD_SEC.to_string());
            node.modified = Some(OLD_MS.to_string());
        }
        // 模拟加载旧文件后建立基线
        app.time_baseline = app.map.clone();
        let unchanged = |app: &FreemindApp, ids: &[NodeId]| {
            for id in ids {
                let node = app.map.find(*id).unwrap();
                assert_eq!(
                    node.modified.as_deref(),
                    Some(OLD_MS),
                    "节点 {id} 的修改时间不应被非编辑操作改写"
                );
            }
        };

        // 选择、折叠/展开、浏览不改变任何节点时间
        app.select_only(a);
        app.toggle_fold(&ctx);
        assert!(app.map.find(a).unwrap().folded);
        unchanged(&app, &[root, a, a1, b, b1]);
        app.toggle_fold(&ctx);
        assert!(!app.map.find(a).unwrap().folded);
        unchanged(&app, &[root, a, a1, b, b1]);

        // 搜索与跳转不改变时间
        app.open_search();
        app.search.query = "B1".into();
        app.refresh_search(true);
        app.search_step(true);
        unchanged(&app, &[root, a, a1, b, b1]);
        app.close_search();

        // 导出不改时间
        let markdown = crate::export::to_markdown(&app.map);
        let opml = crate::export::to_opml(&app.map);
        let html = crate::export::to_html(&app.map);
        assert!(!markdown.is_empty() && !opml.is_empty() && !html.is_empty());
        for id in [root, a, a1, b, b1] {
            let node = app.map.find(id).unwrap();
            assert_eq!(node.created.as_deref(), Some(OLD_SEC));
            assert_eq!(node.modified.as_deref(), Some(OLD_MS));
        }

        // 编辑单个节点：仅该节点 MODIFIED 更新；CREATED 保留（旧秒级原值不动），父/子/兄弟不变
        app.select_only(a);
        app.set_node_background(a, Some("#ff0000"), &ctx);
        let a_modified = app.map.find(a).unwrap().modified.clone().unwrap();
        assert_ne!(a_modified, OLD_MS);
        assert!(crate::model::parse_node_timestamp(&a_modified).unwrap() > 1_000_000_000_000);
        assert_eq!(
            app.map.find(a).unwrap().created.as_deref(),
            Some(OLD_SEC),
            "编辑不应改写创建时间或把旧秒级值格式化"
        );
        unchanged(&app, &[root, a1, b, b1]);

        // 撤销恢复旧时间；重做恢复编辑后的时间
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().background, None);
        assert_eq!(app.map.find(a).unwrap().modified.as_deref(), Some(OLD_MS));
        app.do_redo(&ctx);
        assert_eq!(
            app.map.find(a).unwrap().background.as_deref(),
            Some("#ff0000")
        );
        assert_eq!(
            app.map.find(a).unwrap().modified.as_deref(),
            Some(a_modified.as_str())
        );

        // 子节点文字变化只更新子节点自身，不波及父节点
        let b_modified_before = app.map.find(b).unwrap().modified.clone();
        app.map.find_mut(b1).unwrap().text = "B1 修改".into();
        app.touch();
        let b1_modified = app.map.find(b1).unwrap().modified.clone().unwrap();
        assert_ne!(b1_modified, OLD_MS);
        assert_eq!(
            app.map.find(b).unwrap().modified,
            b_modified_before,
            "子节点内容变化不更新父节点时间"
        );

        // 新建子节点：新节点补 CREATED/MODIFIED；父节点因直接孩子变化更新；其它节点不变
        app.select_only(b);
        let before_nodes = app.map.total_nodes();
        app.add_child_node(&ctx);
        app.editing = None;
        assert_eq!(app.map.total_nodes(), before_nodes + 1);
        let new_id = app.selected.expect("新建子节点应被选中");
        let new_node = app.map.find(new_id).unwrap();
        assert!(
            new_node
                .created
                .as_deref()
                .and_then(crate::model::parse_node_timestamp)
                .is_some(),
            "新节点应记录创建时间"
        );
        assert!(
            new_node
                .modified
                .as_deref()
                .and_then(crate::model::parse_node_timestamp)
                .is_some(),
            "新节点应记录修改时间"
        );
        assert_eq!(app.map.find(b).unwrap().created.as_deref(), Some(OLD_SEC));
        assert_ne!(
            app.map.find(b).unwrap().modified.as_deref(),
            Some(OLD_MS),
            "直接孩子变化应更新父节点修改时间"
        );
        assert_eq!(
            app.map.find(root).unwrap().modified.as_deref(),
            Some(OLD_MS)
        );

        // 时间显示：毫秒/旧秒级同一 UTC 文本；未记录与无法解析有明确提示
        assert_eq!(node_time_label(None), "未记录");
        assert_eq!(
            node_time_label(Some("1700000000000")),
            "2023-11-14 22:13:20 UTC"
        );
        assert_eq!(
            node_time_label(Some("1700000000")),
            "2023-11-14 22:13:20 UTC"
        );
        assert_eq!(node_time_label(Some("abc")), "无法解析（abc）");
    }

    /// T23：应用过滤仅显示匹配项及祖先；清除还原；批处理只作用于明确选中的结果。
    #[test]
    fn t23_过滤显示匹配项及祖先并清除还原() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A 分支", None).unwrap();
        let a1 = app.map.add_child(a, "A1 命中", None).unwrap();
        let a2 = app.map.add_child(a, "A2 普通", None).unwrap();
        let b = app.map.add_child(root, "B 分支", None).unwrap();
        let b1 = app.map.add_child(b, "B1 命中", None).unwrap();
        let c = app.map.add_child(root, "C 普通", None).unwrap();
        for id in [a1, b1] {
            app.map.find_mut(id).unwrap().icons.push("idea".into());
        }
        app.time_baseline = app.map.clone();
        let before = mm::to_xml(&app.map).unwrap();
        let dirty_before = app.dirty;
        assert_eq!(app.selected, Some(root));

        app.filter.logic = FilterLogic::And;
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        let count = app.apply_filter(&ctx);
        assert_eq!(count, 2);
        assert!(app.filter.active);
        assert_eq!(app.filter.matches, vec![a1, b1]);
        assert_eq!(app.map.visible_nodes(), 5);
        for id in [root, a, a1, b, b1] {
            assert!(!app.map.find(id).unwrap().filter_hidden, "节点 {id} 应可见");
        }
        for id in [a2, c] {
            assert!(
                app.map.find(id).unwrap().filter_hidden,
                "节点 {id} 应被过滤隐藏"
            );
        }
        assert_eq!(mm::to_xml(&app.map).unwrap(), before, "应用过滤不修改文档");
        assert_eq!(app.dirty, dirty_before);
        assert!(app.undo.is_empty());
        assert_eq!(app.selected, None, "非匹配的旧选区应清空");

        // T55/T56 集成：导出派生副本不继承过滤隐藏标记，导出只读当前文档与视图状态
        app.open_export_dialog(ExportKind::Svg);
        let export_state = app.export_dialog.clone().unwrap();
        let svg = String::from_utf8(app.export_dialog_bytes(&export_state, None).unwrap()).unwrap();
        for hidden in ["A2 普通", "C 普通"] {
            assert!(
                svg.contains(hidden),
                "导出 SVG 应包含被过滤隐藏的节点：{hidden}"
            );
        }
        assert!(app.filter.active);
        assert!(app.map.find(a2).unwrap().filter_hidden);
        assert_eq!(app.map.visible_nodes(), 5);
        app.close_export_dialog();

        // 未明确选中任何结果时，批处理不生效，也不会自动作用于全部匹配
        app.set_selected_background(Some("#00ff00"), &ctx);
        assert!(app.undo.is_empty());
        assert!(app.map.find(a1).unwrap().background.is_none());
        assert!(app.map.find(b1).unwrap().background.is_none());
        assert!(app.status.contains("请先选择"));

        // 选中全部匹配：只选匹配节点，不选仅作为祖先显示的节点
        app.select_all_filter_matches(&ctx);
        assert_eq!(app.selected_ids(), vec![a1, b1]);
        assert_eq!(app.selected, Some(a1));
        // 取消 b1，只批量修改 a1：其它匹配与祖先不得被修改
        app.toggle_select_node(b1);
        assert_eq!(app.selected_ids(), vec![a1]);
        app.set_selected_background(Some("#ff0000"), &ctx);
        assert_eq!(
            app.map.find(a1).unwrap().background.as_deref(),
            Some("#ff0000")
        );
        assert_eq!(app.map.find(b1).unwrap().background, None);
        assert_eq!(app.map.find(a).unwrap().background, None);
        assert_eq!(app.filter.matches, vec![a1, b1], "批处理后过滤结果保持");
        assert_eq!(app.map.visible_nodes(), 5);

        // 撤销：过滤视图仍生效，隐藏节点保持隐藏
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a1).unwrap().background, None);
        assert!(app.filter.active);
        assert_eq!(app.filter.matches, vec![a1, b1]);
        assert_eq!(app.map.visible_nodes(), 5);
        assert!(app.map.find(a2).unwrap().filter_hidden);

        // 清除过滤：恢复完整视图，不修改文档/撤销栈
        let undo_len = app.undo.len();
        app.clear_filter(&ctx);
        assert!(!app.filter.active);
        assert!(app.filter.matches.is_empty());
        for id in [root, a, a1, a2, b, b1, c] {
            assert!(!app.map.find(id).unwrap().filter_hidden);
        }
        assert_eq!(app.map.visible_nodes(), app.map.total_nodes());
        assert_eq!(app.undo.len(), undo_len);
        assert!(app.status.contains("恢复完整视图"));

        // 无匹配时仅根节点可见（视图不崩溃）
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "missing".into(),
        }];
        let count = app.apply_filter(&ctx);
        assert_eq!(count, 0);
        assert_eq!(app.map.visible_nodes(), 1);
        assert!(!app.map.find(root).unwrap().filter_hidden);
        assert!(app.map.find(a).unwrap().filter_hidden);
        app.clear_filter(&ctx);

        // 编辑改变条件属性后，生效中的过滤应随地图变化刷新匹配与可见性
        let d = app.map.add_child(root, "D 新节点", None).unwrap();
        app.filter.conditions = vec![FilterCondition::Attribute {
            key: "状态".into(),
            value: Some("完成".into()),
        }];
        let count = app.apply_filter(&ctx);
        assert_eq!(count, 0);
        assert!(app.map.find(d).unwrap().filter_hidden);
        app.set_node_attribute(d, "状态", "完成", AttributeDuplicatePolicy::Overwrite, &ctx);
        assert_eq!(app.filter.matches, vec![d], "编辑属性后过滤匹配应刷新");
        assert!(!app.map.find(d).unwrap().filter_hidden);
        assert!(app.map.find(b).unwrap().filter_hidden);
        assert_eq!(app.map.visible_nodes(), 2, "仅根节点与新命中的 D 可见");
        app.clear_filter(&ctx);
    }

    /// T23：过滤预设保存/覆盖/加载、偏好文本往返与切换文档清理视图状态。
    #[test]
    fn t23_过滤预设保存加载与偏好往返() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        app.map.find_mut(a1).unwrap().icons.push("idea".into());
        app.map
            .find_mut(b)
            .unwrap()
            .attributes
            .push(("优先级".into(), "高".into()));
        app.map.find_mut(c).unwrap().icons.push("warning".into());
        let conditions = vec![
            FilterCondition::Icon {
                icon: "idea".into(),
            },
            FilterCondition::Attribute {
                key: "优先级".into(),
                value: Some("高".into()),
            },
        ];

        // 预设保存（通过偏好 upsert + 文本往返验证，避免测试写用户偏好文件）
        let preset = FilterPreset::new("组合预设", FilterLogic::Or, conditions.clone());
        assert!(!app.prefs.upsert_filter_preset(preset.clone()));
        assert_eq!(app.prefs.filter_presets.len(), 1);
        let text = app.prefs.to_text();
        assert!(text.contains("filter_preset="));
        let back = AppPrefs::from_text(&text);
        assert_eq!(back.filter_presets, vec![preset.clone()]);
        assert!(back.recent_files.is_empty());
        // 损坏/缺字段的预设行被忽略，不影响合法预设
        let bad = AppPrefs::from_text(
            "filter_preset=not-json\n\
             filter_preset={\"name\":\"x\",\"logic\":\"xor\",\"conditions\":[]}\n\
             filter_preset={\"name\":\"y\",\"logic\":\"and\",\"conditions\":[{\"kind\":\"icon\"}]}\n\
             filter_preset={\"name\":\"z\",\"logic\":\"and\",\"conditions\":[]}\n",
        );
        assert_eq!(bad.filter_presets.len(), 1, "仅合法预设行被解析");
        assert_eq!(bad.filter_presets[0].name, "z");
        // 同名预设覆盖
        let replacement = FilterPreset::new(
            "组合预设",
            FilterLogic::And,
            vec![FilterCondition::Icon { icon: "*".into() }],
        );
        assert!(app.prefs.upsert_filter_preset(replacement.clone()));
        assert_eq!(app.prefs.filter_presets, vec![replacement]);

        // 加载预设：写回条件/逻辑并立即应用；OR 命中 a1 与 b
        app.prefs.filter_presets = vec![preset.clone()];
        assert!(app.load_filter_preset("组合预设", &ctx));
        assert!(app.filter.active);
        assert_eq!(app.filter.logic, FilterLogic::Or);
        assert_eq!(app.filter.conditions, conditions);
        assert_eq!(app.filter.matches, vec![a1, b]);
        assert_eq!(app.map.visible_nodes(), 4);
        assert!(app.map.find(c).unwrap().filter_hidden);
        assert!(!app.map.find(b).unwrap().filter_hidden);

        // 加载不存在预设：返回 false 且不改变当前条件
        let before_conditions = app.filter.conditions.clone();
        assert!(!app.load_filter_preset("不存在", &ctx));
        assert_eq!(app.filter.conditions, before_conditions);
        assert!(app.status.contains("未找到"));

        // 切换文档清理视图过滤条件/窗口/隐藏标记，但已保存预设仍保留在偏好中
        app.filter.open = true;
        let presets_before = app.prefs.filter_presets.clone();
        app.reset_transient_state();
        assert!(!app.filter.open);
        assert!(!app.filter.active);
        assert!(app.filter.conditions.is_empty());
        assert!(app.filter.matches.is_empty());
        assert_eq!(app.prefs.filter_presets, presets_before);
        assert!(!app.map.find(c).unwrap().filter_hidden);
    }

    /// T24 集成：切换标签页不串属性编辑/时间基线/过滤与编辑器草稿；预设列表为全局偏好。
    #[test]
    fn t24_标签页隔离属性时间过滤与编辑器状态() {
        let ctx = Context::default();
        let dir = tabs_dir("filter-props-isolation");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        const OLD_CREATED: &str = "1000000000";
        const OLD_MODIFIED: &str = "1000000000000";

        app.open_path_with_backup(&a, &ctx);
        assert_eq!(app.tabs.entries.len(), 1);
        let a_root = app.map.root.id;
        let a1 = app.map.root.children[0].id;
        let a2 = app.map.root.children[1].id;
        for id in [a_root, a1, a2] {
            let node = app.map.find_mut(id).unwrap();
            node.created = Some(OLD_CREATED.to_string());
            node.modified = Some(OLD_MODIFIED.to_string());
        }
        // A：属性编辑 + 图标编辑；撤销栈、属性与时间戳属于 A
        app.select_only(a1);
        app.set_node_attribute(
            a1,
            "优先级",
            "高",
            AttributeDuplicatePolicy::Overwrite,
            &ctx,
        );
        app.toggle_node_icon(a1, "idea", &ctx);
        assert_eq!(app.undo.len(), 2);
        let a1_modified = app.map.find(a1).unwrap().modified.clone().unwrap();
        assert_ne!(a1_modified, OLD_MODIFIED);
        assert_eq!(
            app.map.find(a1).unwrap().created.as_deref(),
            Some(OLD_CREATED)
        );
        assert_eq!(
            app.map.find(a_root).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED)
        );
        assert_eq!(
            app.map.find(a2).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED)
        );
        // A：属性编辑器草稿与过滤状态
        app.attr_editor.node = Some(a1);
        app.attr_editor.new_key = "A待新增".into();
        app.attr_editor.new_value = "A值".into();
        app.attr_editor.edit_index = Some(0);
        app.attr_editor.edit_key = "优先级".into();
        app.attr_editor.edit_value = "高".into();
        app.attr_editor.policy = AttributeDuplicatePolicy::Append;
        app.attr_editor.batch_key = "A批量键".into();
        app.attr_editor.batch_value = "A批量值".into();
        app.attr_editor.batch_policy = AttributeDuplicatePolicy::Append;
        app.filter.logic = FilterLogic::And;
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        app.filter.preset_name = "A预设名".into();
        app.filter.open = true;
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.filter.matches, vec![a1]);
        assert_eq!(app.map.visible_nodes(), 2);
        assert!(app.map.find(a2).unwrap().filter_hidden);
        let global_preset =
            FilterPreset::new("全局预设", FilterLogic::And, app.filter.conditions.clone());
        assert!(!app.prefs.upsert_filter_preset(global_preset));
        assert!(app.dirty);

        // 打开 B：新标签页默认状态，不继承 A 的属性草稿、时间、过滤或撤销
        app.open_export_dialog(ExportKind::Markdown);
        app.open_dir_import(dir.clone(), &ctx);
        assert!(app.export_dialog.is_some());
        assert!(app.dir_import_dialog(&ctx).is_some());
        app.open_path_with_backup(&b, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        assert_eq!(app.map.root.text, "B根");
        assert!(app.export_dialog.is_none(), "打开新标签页应重置导出设置");
        assert!(
            app.dir_import_dialog(&ctx).is_none(),
            "打开文件应清理导入对话框"
        );
        assert!(!app.dirty);
        assert!(app.undo.is_empty());
        assert!(!app.filter.active && !app.filter.open);
        assert!(app.filter.conditions.is_empty() && app.filter.matches.is_empty());
        assert!(app.filter.preset_name.is_empty());
        assert_eq!(app.attr_editor.node, None);
        assert!(app.attr_editor.new_key.is_empty());
        assert_eq!(app.attr_editor.edit_index, None);
        assert!(app.attr_editor.batch_key.is_empty());
        assert_eq!(app.attr_editor.policy, AttributeDuplicatePolicy::Overwrite);
        assert_eq!(app.map.visible_nodes(), app.map.total_nodes());
        assert!(app
            .map
            .root
            .children
            .iter()
            .all(|c| c.attributes.is_empty() && !c.filter_hidden));
        assert_eq!(app.prefs.filter_presets.len(), 1, "预设列表是全局偏好");

        // B：旧时间戳 + 编辑/批量赋值/过滤，均只作用于 B
        let b_root = app.map.root.id;
        let b1 = app.map.root.children[0].id;
        let b2 = app.map.root.children[1].id;
        for id in [b_root, b1, b2] {
            let node = app.map.find_mut(id).unwrap();
            node.created = Some(OLD_CREATED.to_string());
            node.modified = Some(OLD_MODIFIED.to_string());
        }
        app.set_node_background(b1, Some("#ff0000"), &ctx);
        assert_eq!(app.undo.len(), 1);
        assert_ne!(
            app.map.find(b1).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED)
        );
        assert_eq!(
            app.map.find(b_root).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED),
            "B 根不应被 A 的时间基线误判"
        );
        assert_eq!(
            app.map.find(b2).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED)
        );
        app.select_only(b1);
        app.toggle_select_node(b2);
        app.assign_attribute_to_selected("标签", "B", AttributeDuplicatePolicy::Overwrite, &ctx);
        assert_eq!(app.undo.len(), 2);
        assert_eq!(
            app.map.find(b1).unwrap().attribute_values("标签"),
            vec!["B"]
        );
        assert_eq!(
            app.map.find(b2).unwrap().attribute_values("标签"),
            vec!["B"]
        );
        let b1_modified = app.map.find(b1).unwrap().modified.clone().unwrap();
        let b2_modified = app.map.find(b2).unwrap().modified.clone().unwrap();
        app.attr_editor.node = Some(b1);
        app.attr_editor.new_key = "B待新增".into();
        app.attr_editor.batch_key = "B批量键".into();
        app.filter.conditions = vec![FilterCondition::Attribute {
            key: "标签".into(),
            value: Some("B".into()),
        }];
        app.filter.preset_name = "B预设名".into();
        app.filter.open = true;
        assert_eq!(app.apply_filter(&ctx), 2);
        assert_eq!(app.filter.matches, vec![b1, b2]);
        assert_eq!(app.map.visible_nodes(), 3);

        // 切回 A：A 的属性、撤销栈、时间、过滤与编辑器草稿原样恢复；B 的编辑/过滤不串入
        app.open_export_dialog(ExportKind::Html);
        app.open_dir_import(dir.clone(), &ctx);
        assert!(app.export_dialog.is_some());
        assert!(app.dir_import_dialog(&ctx).is_some());
        app.switch_tab(0, &ctx);
        assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
        assert_eq!(app.map.root.text, "A根");
        assert!(app.export_dialog.is_none(), "切换标签页应重置导出设置");
        assert!(
            app.dir_import_dialog(&ctx).is_none(),
            "切换标签页应清理导入对话框"
        );
        assert!(app.filter.active && app.filter.open);
        assert_eq!(
            app.filter.conditions,
            vec![FilterCondition::Icon {
                icon: "idea".into()
            }]
        );
        assert_eq!(app.filter.matches, vec![a1]);
        assert_eq!(app.filter.preset_name, "A预设名");
        assert_eq!(app.map.visible_nodes(), 2);
        assert!(app.map.find(a2).unwrap().filter_hidden);
        assert!(!app.map.find(a1).unwrap().filter_hidden);
        assert_eq!(
            app.map.find(a1).unwrap().attribute_values("优先级"),
            vec!["高"]
        );
        assert!(
            app.map.find(a2).unwrap().attributes.is_empty(),
            "B 批量赋值不得串入 A"
        );
        assert_eq!(app.undo.len(), 2);
        assert!(app.undo.iter().all(|m| m.root.text == "A根"));
        assert_eq!(
            app.map.find(a1).unwrap().modified.as_deref(),
            Some(a1_modified.as_str())
        );
        assert_eq!(
            app.map.find(a_root).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED)
        );
        assert_eq!(
            app.map.find(a2).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED)
        );
        assert_eq!(app.attr_editor.node, Some(a1));
        assert_eq!(app.attr_editor.new_key, "A待新增");
        assert_eq!(app.attr_editor.new_value, "A值");
        assert_eq!(app.attr_editor.edit_index, Some(0));
        assert_eq!(app.attr_editor.edit_key, "优先级");
        assert_eq!(app.attr_editor.edit_value, "高");
        assert_eq!(app.attr_editor.policy, AttributeDuplicatePolicy::Append);
        assert_eq!(app.attr_editor.batch_key, "A批量键");
        assert_eq!(
            app.attr_editor.batch_policy,
            AttributeDuplicatePolicy::Append
        );

        // A 上修改使过滤随当前文档重算；B 的过滤状态不受影响
        app.select_only(a2);
        app.toggle_node_icon(a2, "idea", &ctx);
        assert_eq!(app.filter.matches, vec![a1, a2]);
        assert!(!app.map.find(a2).unwrap().filter_hidden);
        assert_eq!(app.map.visible_nodes(), 3);
        assert_eq!(app.undo.len(), 3);

        app.switch_tab(1, &ctx);
        assert_eq!(app.map.root.text, "B根");
        assert!(app.filter.active && app.filter.open);
        assert_eq!(
            app.filter.conditions,
            vec![FilterCondition::Attribute {
                key: "标签".into(),
                value: Some("B".into())
            }]
        );
        assert_eq!(app.filter.matches, vec![b1, b2]);
        assert_eq!(app.filter.preset_name, "B预设名");
        assert_eq!(app.map.visible_nodes(), 3);
        assert_eq!(
            app.map.find(b1).unwrap().attribute_values("标签"),
            vec!["B"]
        );
        assert!(
            app.map
                .find(b1)
                .unwrap()
                .attributes
                .iter()
                .all(|(k, _)| k != "优先级"),
            "A 属性不得串入 B"
        );
        assert_eq!(app.undo.len(), 2);
        assert_eq!(
            app.map.find(b1).unwrap().modified.as_deref(),
            Some(b1_modified.as_str())
        );
        assert_eq!(
            app.map.find(b2).unwrap().modified.as_deref(),
            Some(b2_modified.as_str())
        );
        assert_eq!(
            app.map.find(b_root).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED)
        );
        assert_eq!(app.attr_editor.new_key, "B待新增");
        assert_eq!(app.attr_editor.policy, AttributeDuplicatePolicy::Overwrite);
        assert_eq!(app.attr_editor.batch_key, "B批量键");
        assert_eq!(app.prefs.filter_presets.len(), 1, "保存的预设仍为全局偏好");

        // 全局预设加载到当前文档 B 只作用于 B；A 的过滤状态保持不变
        assert!(app.load_filter_preset("全局预设", &ctx));
        assert!(app.filter.active);
        assert_eq!(app.filter.preset_name, "全局预设");
        assert_eq!(
            app.filter.conditions,
            vec![FilterCondition::Icon {
                icon: "idea".into()
            }]
        );
        assert!(app.filter.matches.is_empty(), "B 中没有 idea 节点");
        assert_eq!(app.map.visible_nodes(), 1);
        assert!(app.map.find(b1).unwrap().filter_hidden);
        app.switch_tab(0, &ctx);
        assert_eq!(app.filter.preset_name, "A预设名");
        assert_eq!(app.filter.matches, vec![a1, a2]);
        assert_eq!(app.map.visible_nodes(), 3);

        // T52/T55/T24 集成：目录预览不改文档；确认导入替换后重置本页属性草稿、时间基线、
        // 过滤隐藏视图与引用旧文档的导出设置
        let import_root = dir.join("import-src");
        std::fs::create_dir_all(&import_root).unwrap();
        std::fs::write(import_root.join("leaf.txt"), "leaf").unwrap();
        app.open_export_dialog(ExportKind::Markdown);
        app.open_dir_import(import_root, &ctx);
        assert!(app.export_dialog.is_some());
        assert!(app.dir_import_dialog(&ctx).is_some());
        assert!(app.filter.active);
        assert_eq!(app.filter.matches, vec![a1, a2]);
        assert_eq!(app.attr_editor.new_key, "A待新增");
        assert_eq!(app.map.root.text, "A根");
        app.confirm_dir_import(&ctx);
        assert!(app.dir_import_dialog(&ctx).is_none());
        assert!(
            app.export_dialog.is_none(),
            "导入替换应关闭引用旧文档的导出设置"
        );
        assert_eq!(app.map.root.text, "import-src");
        assert!(!app.filter.active && !app.filter.open);
        assert!(app.filter.conditions.is_empty() && app.filter.matches.is_empty());
        assert!(app.filter.preset_name.is_empty());
        assert_eq!(app.attr_editor.node, None);
        assert!(app.attr_editor.new_key.is_empty());
        assert!(app.attr_editor.edit_key.is_empty());
        assert!(app.attr_editor.batch_key.is_empty());
        assert_eq!(app.attr_editor.policy, AttributeDuplicatePolicy::Overwrite);
        assert!(app.undo.is_empty() && app.redo.is_empty());
        assert!(!app.map.root.filter_hidden);
        assert!(app.map.root.children.iter().all(|c| !c.filter_hidden));
        let imported_child = app.map.root.children[0].id;
        assert_eq!(app.map.find(imported_child).unwrap().text, "leaf.txt");
        let root_modified_before = app.map.root.modified.clone();
        let child_modified_before = app.map.find(imported_child).unwrap().modified.clone();
        app.toggle_node_icon(imported_child, "idea", &ctx);
        assert_eq!(app.undo.len(), 1);
        assert_eq!(
            app.map.root.modified, root_modified_before,
            "导入替换后的时间基线应指向新地图"
        );
        assert_ne!(
            app.map.find(imported_child).unwrap().modified,
            child_modified_before
        );

        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T25 集成：关闭未保存标签页与恢复快照保留本页属性/时间/过滤/编辑器状态，不串到其它标签页。
    #[test]
    fn t25_关闭恢复保留属性时间过滤与编辑器状态() {
        let ctx = Context::default();
        let dir = tabs_dir("filter-props-close-reopen");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        const OLD: &str = "1000000000000";

        app.open_path_with_backup(&a, &ctx);
        let a1 = app.map.root.children[0].id;
        let a2 = app.map.root.children[1].id;
        for child in &mut app.map.root.children {
            child.modified = Some(OLD.to_string());
        }
        app.select_only(a1);
        app.set_node_attribute(
            a1,
            "负责人",
            "甲",
            AttributeDuplicatePolicy::Overwrite,
            &ctx,
        );
        app.toggle_node_icon(a1, "idea", &ctx);
        let a1_modified = app.map.find(a1).unwrap().modified.clone().unwrap();
        app.attr_editor.node = Some(a1);
        app.attr_editor.new_key = "A草稿".into();
        app.attr_editor.batch_key = "A批量".into();
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        app.filter.preset_name = "关闭前过滤".into();
        app.filter.open = true;
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.filter.matches, vec![a1]);
        assert!(app.map.find(a2).unwrap().filter_hidden);
        assert!(app.dirty);

        // 打开 B 并建立不同的过滤/编辑器状态
        app.open_path_with_backup(&b, &ctx);
        let b1 = app.map.root.children[0].id;
        let b2 = app.map.root.children[1].id;
        app.toggle_node_icon(b1, "star", &ctx);
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "star".into(),
        }];
        app.filter.preset_name = "B过滤".into();
        app.filter.open = true;
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.filter.matches, vec![b1]);
        assert!(app.map.find(b2).unwrap().filter_hidden);

        // 切回 A（脏、过滤生效）并关闭/丢弃
        app.open_dir_import(dir.clone(), &ctx);
        assert!(app.dir_import_dialog(&ctx).is_some());
        app.switch_tab(0, &ctx);
        assert!(
            app.dir_import_dialog(&ctx).is_none(),
            "切换标签页应清理导入对话框"
        );
        assert_eq!(app.filter.preset_name, "关闭前过滤");
        app.open_dir_import(dir.clone(), &ctx);
        assert!(app.dir_import_dialog(&ctx).is_some());
        app.close_tab_request(0, &ctx);
        assert!(
            app.dir_import_dialog(&ctx).is_none(),
            "关闭标签页应清理导入对话框"
        );
        assert!(app.tabs.pending_close.is_some());
        assert_eq!(app.tabs.active, 0);
        app.confirm_close_tab_discard(&ctx);
        assert_eq!(app.tabs.entries.len(), 1);
        // 关闭后活动 B：B 自己的过滤/草稿/撤销仍在，不是 A 的隐藏视图
        assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
        assert_eq!(app.map.root.text, "B根");
        assert!(app.filter.active && app.filter.open);
        assert_eq!(
            app.filter.conditions,
            vec![FilterCondition::Icon {
                icon: "star".into()
            }]
        );
        assert_eq!(app.filter.matches, vec![b1]);
        assert_eq!(app.filter.preset_name, "B过滤");
        assert_eq!(app.map.visible_nodes(), 2);
        assert!(app.map.find(b2).unwrap().filter_hidden);
        assert!(!app.map.find(b1).unwrap().filter_hidden);
        assert_eq!(app.attr_editor.node, None);
        assert!(app.attr_editor.new_key.is_empty());
        assert_eq!(app.undo.len(), 1, "B 的撤销栈仅含自己的图标编辑");

        // 恢复关闭的脏标签页（内存快照，保留属性/时间/过滤/编辑器状态）
        app.open_dir_import(dir.clone(), &ctx);
        assert!(app.dir_import_dialog(&ctx).is_some());
        assert!(app.reopen_closed_tab(&ctx));
        assert!(
            app.dir_import_dialog(&ctx).is_none(),
            "恢复关闭标签页应清理导入对话框"
        );
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
        assert!(app.dirty);
        assert!(app.filter.active && app.filter.open);
        assert_eq!(
            app.filter.conditions,
            vec![FilterCondition::Icon {
                icon: "idea".into()
            }]
        );
        assert_eq!(app.filter.matches, vec![a1]);
        assert_eq!(app.filter.preset_name, "关闭前过滤");
        assert_eq!(app.map.visible_nodes(), 2);
        assert!(app.map.find(a2).unwrap().filter_hidden);
        assert!(!app.map.find(a1).unwrap().filter_hidden);
        assert_eq!(
            app.map.find(a1).unwrap().attribute_values("负责人"),
            vec!["甲"]
        );
        assert_eq!(
            app.map.find(a1).unwrap().modified.as_deref(),
            Some(a1_modified.as_str())
        );
        assert_eq!(app.undo.len(), 2);
        assert_eq!(app.attr_editor.node, Some(a1));
        assert_eq!(app.attr_editor.new_key, "A草稿");
        assert_eq!(app.attr_editor.batch_key, "A批量");

        // 再切到 B：B 自身状态保持，未被恢复的 A 覆盖
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.root.text, "B根");
        assert!(app.filter.active && app.filter.open);
        assert_eq!(app.filter.preset_name, "B过滤");
        assert_eq!(app.filter.matches, vec![b1]);
        assert_eq!(app.attr_editor.node, None);
        assert!(app.attr_editor.new_key.is_empty());

        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// 生成一张纯色 PNG 测试图片（无个人信息）。
    fn test_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn t29_图片入口暂存保存与截图插入保持文字() {
        let ctx = Context::default();
        let dir = t15_dir("t29-media");
        let map_dir = dir.join("map");
        std::fs::create_dir_all(&map_dir).unwrap();
        let map_path = map_dir.join("demo.mm");
        let img_path = dir.join("photo.png");
        let img_bytes = test_png(40, 20, [200, 10, 10, 255]);
        std::fs::write(&img_path, &img_bytes).unwrap();

        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        let id = app.map.root.id;
        app.select_only(id);

        // 本地选择：未命名文档暂存为 pending 引用，保留原文字与宽高，产生一次撤销
        assert!(app.insert_image_file_into_selected(&img_path, &ctx));
        let html = app.map.find(id).unwrap().rich_html.clone().unwrap();
        assert!(html.contains(crate::media::PENDING_PREFIX));
        assert!(html.contains("width=\"40\""));
        assert!(html.contains("height=\"20\""));
        assert_eq!(app.map.find(id).unwrap().text, "根");
        assert!(app.dirty);
        assert_eq!(app.undo.len(), 1);
        // 未命名时显示层也能解析暂存图片
        let (w, h) = crate::rich::image_display_size(
            &crate::media::html_image_srcs(&html)[0],
            None,
            Some(40.0),
            Some(20.0),
            Some(280.0),
            1.0,
        );
        assert!((w - 40.0).abs() < 0.1 && (h - 20.0).abs() < 0.1);

        // 保存：暂存图片写入 images/，引用改写为相对路径，不覆盖同名文件
        assert!(app.write_file(&map_path, &ctx));
        assert_eq!(app.file_path.as_deref(), Some(map_path.as_path()));
        assert!(map_dir.join("images/photo.png").is_file());
        assert_eq!(
            std::fs::read(map_dir.join("images/photo.png")).unwrap(),
            img_bytes
        );
        let html = app.map.find(id).unwrap().rich_html.clone().unwrap();
        assert!(html.contains("src=\"images/photo.png\""));
        assert!(!html.contains(crate::media::PENDING_PREFIX));

        // 已保存地图再次插入同名文件：自动改为 photo-1.png，不覆盖已有 photo.png
        let other = test_png(40, 20, [10, 10, 200, 255]);
        std::fs::write(dir.join("photo.png"), &other).unwrap();
        assert!(app.insert_image_file_into_selected(&img_path, &ctx));
        assert!(map_dir.join("images/photo-1.png").is_file());
        assert_eq!(
            std::fs::read(map_dir.join("images/photo.png")).unwrap(),
            img_bytes
        );
        assert!(app
            .map
            .find(id)
            .unwrap()
            .rich_html
            .as_deref()
            .unwrap()
            .contains("images/photo-1.png"));

        // 粘贴截图（PNG 字节）插入当前节点：写入 images/screenshot.png
        let shot = test_png(12, 8, [0, 200, 0, 255]);
        assert!(app.insert_image_bytes_into_selected("screenshot.png", shot.clone(), &ctx));
        assert_eq!(
            std::fs::read(map_dir.join("images/screenshot.png")).unwrap(),
            shot
        );

        // 文字剪贴板策略不回退为图片（含同时存在图片时的判断）
        assert_eq!(
            crate::media::choose_clipboard_paste(Some("文字"), true),
            "text"
        );
        assert_eq!(crate::media::choose_clipboard_paste(None, true), "image");
        // 文字粘贴仍按原有路径生成子节点
        let before = app.map.total_nodes();
        app.paste_into_selected(&ctx, Some("- 文字节点\n  - 子项"));
        assert_eq!(app.map.total_nodes(), before + 2);

        // 保存后重开：相对路径与宽高属性保留
        app.dirty = true;
        assert!(app.write_file(&map_path, &ctx));
        let reopened = crate::mm::parse(&std::fs::read(&map_path).unwrap()).unwrap();
        let root_html = reopened.root.rich_html.as_deref().unwrap();
        assert!(root_html.contains("src=\"images/photo.png\""));
        assert!(root_html.contains("width=\"40\""));
        assert!(root_html.contains("height=\"20\""));
        assert!(root_html.contains("images/screenshot.png"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t30_图片显示导出重开尺寸一致并可重新定位() {
        let ctx = Context::default();
        ctx.set_visuals(egui::Visuals::light());
        crate::text::install_fonts(&ctx);
        // egui 字体系统需运行过一帧后才能测量文字
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let dir = t15_dir("t30-media");
        let map_dir = dir.join("map");
        std::fs::create_dir_all(map_dir.join("images")).unwrap();
        let png = test_png(80, 40, [1, 2, 3, 255]);
        std::fs::write(map_dir.join("images/pic.png"), &png).unwrap();
        let mut map = MindMap::with_root_text("图");
        // 指定 120×30 适配框：80×40 的原图必须等比放入，结果为 60×30，而不是拉伸成 120×30。
        map.root.rich_html = Some(
            r#"<html><head></head><body><p>图</p><img src="images/pic.png" width="120" height="30"/></body></html>"#
                .into(),
        );
        let style = LayoutStyle::default();
        let lay = crate::layout::layout(&map, &style, |n, font| {
            crate::rich::measure_node(&ctx, n, font, style.max_text_w, Some(&map_dir))
        });
        let svg = crate::export::to_svg_with_base(&map, &lay, &style, Some(&map_dir));
        let (w, h) = crate::rich::image_display_size(
            "images/pic.png",
            Some(&map_dir),
            Some(120.0),
            Some(30.0),
            style.max_text_w,
            1.0,
        );
        assert!((w - 60.0).abs() < 0.1 && (h - 30.0).abs() < 0.1);
        assert!(
            svg.contains("width=\"60.0\" height=\"30.0\""),
            "SVG 导出尺寸应与等比缩放结果一致：{svg}"
        );
        assert!(svg.contains("data:image/png;base64,"), "SVG 应内嵌本地图片");

        // 写回 .mm 并重开：尺寸属性与显示结果保持一致
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.map = map;
        app.file_path = Some(map_dir.join("demo.mm"));
        app.dirty = true;
        assert!(app.write_file(&map_dir.join("demo.mm"), &ctx));
        let reopened = crate::mm::parse(&std::fs::read(map_dir.join("demo.mm")).unwrap()).unwrap();
        let (rw, rh) = crate::rich::image_display_size(
            "images/pic.png",
            Some(&map_dir),
            Some(120.0),
            Some(30.0),
            style.max_text_w,
            1.0,
        );
        assert!((rw - w).abs() < 0.01 && (rh - h).abs() < 0.01);
        assert!(reopened
            .root
            .rich_html
            .as_deref()
            .unwrap()
            .contains("width=\"120\" height=\"30\""));

        // 缺图占位与重新定位：选择外部新文件后复制进 images/ 并改写引用，不移动外部原件
        std::fs::remove_file(map_dir.join("images/pic.png")).unwrap();
        let (pw, ph) = crate::rich::image_display_size(
            "images/pic.png",
            Some(&map_dir),
            None,
            None,
            style.max_text_w,
            1.0,
        );
        assert!(pw > 0.0 && ph > 0.0, "缺图应有占位尺寸");
        let replacement = dir.join("replacement.png");
        let new_png = test_png(10, 30, [9, 9, 9, 255]);
        std::fs::write(&replacement, &new_png).unwrap();
        app.map = reopened;
        app.file_path = Some(map_dir.join("demo.mm"));
        assert!(app.relocate_image("images/pic.png", &replacement, &ctx));
        assert!(map_dir.join("images/replacement.png").is_file());
        assert_eq!(
            std::fs::read(map_dir.join("images/replacement.png")).unwrap(),
            new_png
        );
        assert!(replacement.is_file(), "重新定位不得移动或删除外部原件");
        let html = app.map.root.rich_html.as_deref().unwrap();
        assert!(html.contains("src=\"images/replacement.png\""));
        assert!(!html.contains("src=\"images/pic.png\""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t31_另存复制资源清理预览与不删外部原件() {
        let ctx = Context::default();
        let dir = t15_dir("t31-media");
        let old_dir = dir.join("old");
        let new_dir = dir.join("new");
        std::fs::create_dir_all(old_dir.join("images")).unwrap();
        std::fs::create_dir_all(new_dir.join("images")).unwrap();
        let img_a = test_png(20, 10, [5, 6, 7, 255]);
        let img_ext = test_png(8, 8, [8, 9, 10, 255]);
        let img_unused = test_png(4, 4, [1, 1, 1, 255]);
        std::fs::write(old_dir.join("images/a.png"), &img_a).unwrap();
        std::fs::write(old_dir.join("images/unused.png"), &img_unused).unwrap();
        // 目标目录已有同名不同内容文件：另存不得覆盖
        std::fs::write(new_dir.join("images/a.png"), b"KEEP").unwrap();
        let external = dir.join("external.png");
        std::fs::write(&external, &img_ext).unwrap();

        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.map.root.rich_html = Some(format!(
            r#"<html><head></head><body><p>图</p><img src="images/a.png"/><img src="{}"/></body></html>"#,
            external.display()
        ));
        app.file_path = Some(old_dir.join("old.mm"));
        app.dirty = true;

        // 另存为：复制相对/外部资源到新目录并改写地图；原目录与外部原件保留
        let new_map = new_dir.join("new.mm");
        assert!(app.save_as_path(&new_map, &ctx));
        assert_eq!(app.file_path.as_deref(), Some(new_map.as_path()));
        assert_eq!(
            std::fs::read(new_dir.join("images/a.png")).unwrap(),
            b"KEEP"
        );
        assert_eq!(
            std::fs::read(new_dir.join("images/a-1.png")).unwrap(),
            img_a
        );
        let html = app.map.root.rich_html.as_deref().unwrap();
        assert!(html.contains("src=\"images/a-1.png\""));
        assert!(html.contains("src=\"images/external.png\""));
        assert!(!html.contains(&external.display().to_string()));
        assert!(old_dir.join("images/a.png").is_file());
        assert!(old_dir.join("images/unused.png").is_file());
        assert!(external.is_file());

        // 目标目录地图可重开；引用均为相对路径，移动目录后仍可解析
        let reopened = crate::mm::parse(&std::fs::read(&new_map).unwrap()).unwrap();
        let refs = crate::media::collect_image_srcs(&reopened);
        assert!(refs.iter().all(|s| s.starts_with("images/")));
        let entries = crate::media::collect_resources(&reopened, Some(&new_dir));
        assert!(entries
            .iter()
            .all(|e| e.kind == crate::media::ResourceKind::Local));
        assert!(entries.iter().any(|e| e.src == "images/a-1.png"));

        // 清理预览：仅列出 images/ 下未引用文件，确认前不删除
        std::fs::write(new_dir.join("images/unused-new.png"), &img_unused).unwrap();
        app.preview_unused_resources(&ctx);
        let preview = app.pending_cleanup.clone().expect("应生成清理预览");
        assert!(preview.files.iter().any(|f| f.name == "unused-new.png"));
        // 目标目录里未被新地图引用的 a.png（冲突保留的旧文件）也在未引用预览中列出
        assert!(preview.files.iter().any(|f| f.name == "a.png"));
        assert!(new_dir.join("images/unused-new.png").exists());
        app.confirm_cleanup_unused(&ctx);
        assert!(app.pending_cleanup.is_none());
        assert!(!new_dir.join("images/unused-new.png").exists());
        assert!(
            new_dir.join("images/a-1.png").is_file(),
            "仍被引用的图片不得清理"
        );
        assert!(external.is_file(), "外部原件不得清理或删除");
        assert!(
            old_dir.join("images/unused.png").is_file(),
            "旧目录未引用文件不属于本次清理范围"
        );
        let backups = dir.join("backups").join("cleaned-images");
        assert!(backups.exists(), "清理应移入备份目录而非永久删除");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t29_t30_t31_按文档标签页隔离并随导入替换清理() {
        let ctx = Context::default();
        let dir = tabs_dir("media-isolation");
        let a_path = write_tab_file(&dir, "a.mm", "A根", &["A子"]);
        let b_dir = dir.join("bdir");
        std::fs::create_dir_all(&b_dir).unwrap();
        let b_path = write_tab_file(&b_dir, "b.mm", "B根", &[]);
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&a_path, &ctx);
        assert_eq!(app.tabs.entries.len(), 1);

        // 未命名标签页 U：插入图片只做内存暂存，并打开图片查看/附件窗口。
        app.action_new(&ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        let u_img = dir.join("u.png");
        let u_bytes = test_png(14, 7, [1, 2, 3, 255]);
        std::fs::write(&u_img, &u_bytes).unwrap();
        assert!(app.insert_image_file_into_selected(&u_img, &ctx));
        let u_html = app.map.root.rich_html.clone().unwrap();
        let u_token = crate::media::html_image_srcs(&u_html)[0].clone();
        assert!(crate::media::is_pending_image(&u_token));
        app.open_image_viewer(&u_token, Some(app.map.root.id));
        app.show_resources = true;

        // 打开 B 新标签页：查看器/附件/清理预览均不继承 U 的状态。
        app.open_path_with_backup(&b_path, &ctx);
        assert_eq!(app.tabs.entries.len(), 3);
        assert_eq!(app.tabs.active, 2);
        assert!(app.image_viewer.is_none());
        assert!(!app.show_resources);
        assert!(app.pending_cleanup.is_none());
        assert!(!app
            .map
            .root
            .rich_html
            .as_deref()
            .unwrap_or("")
            .contains(&u_token));
        assert!(crate::media::collect_resources(&app.map, Some(&b_dir)).is_empty());

        // B 已保存：插入图片写入 B 的 images/；打开查看器、附件窗口并生成清理预览。
        let b_img = dir.join("b.png");
        let b_bytes = test_png(10, 10, [20, 30, 40, 255]);
        std::fs::write(&b_img, &b_bytes).unwrap();
        assert!(app.insert_image_file_into_selected(&b_img, &ctx));
        assert_eq!(std::fs::read(b_dir.join("images/b.png")).unwrap(), b_bytes);
        app.open_image_viewer("images/b.png", Some(app.map.root.id));
        app.show_resources = true;
        let stale = test_png(2, 2, [9, 9, 9, 255]);
        std::fs::write(b_dir.join("images/stale.png"), &stale).unwrap();
        app.preview_unused_resources(&ctx);
        assert!(app
            .pending_cleanup
            .as_ref()
            .unwrap()
            .files
            .iter()
            .any(|f| f.name == "stale.png"));
        assert!(!b_dir.join("images/u.png").exists());
        assert!(
            crate::media::pending_image_bytes(&u_token).is_some(),
            "切换到其它文档不得消费 A 的暂存图片"
        );

        // 切回 U：U 的查看器/附件窗口与暂存引用恢复，B 的清理预览不串入。
        app.switch_tab(1, &ctx);
        assert_eq!(app.image_viewer.as_ref().unwrap().src, u_token);
        assert!(app.show_resources);
        assert!(app.pending_cleanup.is_none());
        assert!(app
            .map
            .root
            .rich_html
            .as_deref()
            .unwrap()
            .contains(&u_token));

        // 再切回 B：B 自身的查看器与清理预览恢复；确认清理只作用于 B 目录。
        app.switch_tab(2, &ctx);
        assert_eq!(app.image_viewer.as_ref().unwrap().src, "images/b.png");
        assert!(app.show_resources);
        assert!(app.pending_cleanup.is_some());
        app.confirm_cleanup_unused(&ctx);
        assert!(app.pending_cleanup.is_none());
        assert!(!b_dir.join("images/stale.png").exists());
        assert!(b_dir.join("images/b.png").is_file());

        // 回 U 另存：仅 U 的暂存图片写入 U 的目录，不污染 B。
        app.switch_tab(1, &ctx);
        let u_dir = dir.join("udir");
        std::fs::create_dir_all(&u_dir).unwrap();
        let u_path = u_dir.join("u.mm");
        assert!(app.save_as_path(&u_path, &ctx));
        assert_eq!(std::fs::read(u_dir.join("images/u.png")).unwrap(), u_bytes);
        assert!(crate::media::pending_image_bytes(&u_token).is_none());
        assert!(app
            .map
            .root
            .rich_html
            .as_deref()
            .unwrap()
            .contains("images/u.png"));
        assert!(!b_dir.join("images/u.png").exists());

        // 在 B 打开查看器/附件/导出窗口后执行导入替换：相关界面状态与时间基线按新文档清理。
        app.switch_tab(2, &ctx);
        assert!(app.image_viewer.is_some());
        app.show_resources = true;
        app.export_dialog = Some(ExportDialogState::new(ExportKind::Svg));
        app.apply_imported_map(MindMap::with_root_text("导入根"));
        assert_eq!(app.map.root.text, "导入根");
        assert!(app.image_viewer.is_none());
        assert!(!app.show_resources);
        assert!(app.pending_cleanup.is_none());
        assert!(app.export_dialog.is_none());
        assert_eq!(app.time_baseline.root.text, "导入根");
        assert!(app.undo.is_empty());
        assert!(app.file_path.is_none());
        assert!(app.dirty);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t41_图片插入与另存迁移时间基线及离屏导出整合() {
        let ctx = Context::default();
        let dir = t15_dir("media-time-export");
        let old_dir = dir.join("old");
        let new_dir = dir.join("new");
        std::fs::create_dir_all(old_dir.join("images")).unwrap();
        std::fs::create_dir_all(new_dir.join("images")).unwrap();
        let old_img = test_png(12, 6, [60, 70, 80, 255]);
        std::fs::write(old_dir.join("images/a.png"), &old_img).unwrap();
        // 目标目录已有同名不同内容文件：另存迁移必须改名并保留目标文件。
        std::fs::write(new_dir.join("images/a.png"), b"KEEP").unwrap();

        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        let root = app.map.root.id;
        app.map.root.rich_html = Some(
            r#"<html><head></head><body><p>根</p><img src="images/a.png" width="12" height="6"/></body></html>"#
                .into(),
        );
        let child = app.map.add_child(root, "子", None).unwrap();
        let old_ts = "1700000000000";
        app.map.root.modified = Some(old_ts.into());
        app.map.find_mut(child).unwrap().modified = Some(old_ts.into());
        app.file_path = Some(old_dir.join("old.mm"));
        app.time_baseline = app.map.clone();
        app.select_only(root);

        // 1) 插入图片：走一次撤销、置脏，仅修改被编辑的根节点 MODIFIED。
        let add_img = dir.join("add.png");
        std::fs::write(&add_img, test_png(8, 4, [1, 1, 1, 255])).unwrap();
        assert!(app.insert_image_file_into_selected(&add_img, &ctx));
        assert!(app.dirty);
        assert_eq!(app.undo.len(), 1);
        assert_ne!(app.map.root.modified.as_deref(), Some(old_ts));
        assert_eq!(
            app.map.find(child).unwrap().modified.as_deref(),
            Some(old_ts)
        );
        let root_ts_after_insert = app.map.root.modified.clone();

        // 2) 另存为到新目录：复制/改名资源并改写 src，但不修改节点时间戳，且同步基线。
        let new_map = new_dir.join("new.mm");
        assert!(app.save_as_path(&new_map, &ctx));
        assert_eq!(
            std::fs::read(new_dir.join("images/a.png")).unwrap(),
            b"KEEP"
        );
        assert_eq!(
            std::fs::read(new_dir.join("images/a-1.png")).unwrap(),
            old_img
        );
        assert!(new_dir.join("images/add.png").is_file());
        assert_eq!(app.map.root.modified, root_ts_after_insert);
        assert_eq!(
            app.map.find(child).unwrap().modified.as_deref(),
            Some(old_ts)
        );
        assert_eq!(app.time_baseline.root.modified, root_ts_after_insert);
        // 保存迁移后仅修改子节点：父节点不因 src 改写被误判为内容修改。
        app.map.find_mut(child).unwrap().text = "子改".into();
        app.touch();
        assert_eq!(
            app.map.root.modified, root_ts_after_insert,
            "父节点未编辑，不得因资源路径迁移补写修改时间"
        );
        assert_ne!(
            app.map.find(child).unwrap().modified.as_deref(),
            Some(old_ts)
        );

        // 3) 离屏导出 SVG/PNG/JPEG：解析相对图片，不修改文档/撤销/脏/时间。
        let dirty_before = app.dirty;
        let undo_before = app.undo.len();
        let html_before = app.map.root.rich_html.clone();
        let root_ts_before = app.map.root.modified.clone();
        let base = app.map_base_dir();
        let svg_bytes = app
            .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), base.as_deref())
            .unwrap();
        let svg = String::from_utf8(svg_bytes).unwrap();
        assert!(svg.contains("<image"));
        assert!(svg.contains("data:image/png;base64,"));
        let png = app
            .export_dialog_bytes(&ExportDialogState::new(ExportKind::Png), base.as_deref())
            .unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        let jpg = app
            .export_dialog_bytes(&ExportDialogState::new(ExportKind::Jpeg), base.as_deref())
            .unwrap();
        assert!(jpg.starts_with(&[0xFF, 0xD8]));
        assert_eq!(app.dirty, dirty_before);
        assert_eq!(app.undo.len(), undo_before);
        assert_eq!(app.map.root.rich_html, html_before);
        assert_eq!(app.map.root.modified, root_ts_before);

        // 4) 未命名文档的待保存图片同样可离屏导出，且导出不消费暂存。
        let mut unsaved = test_app();
        let token =
            crate::media::register_pending_image("shot.png", test_png(4, 4, [7, 8, 9, 255]));
        unsaved.map.root.text = "图".into();
        unsaved.map.root.rich_html = Some(format!(
            r#"<html><head></head><body><p>图</p><img src="{token}" width="4" height="4"/></body></html>"#
        ));
        unsaved.time_baseline = unsaved.map.clone();
        let svg = String::from_utf8(
            unsaved
                .export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
                .unwrap(),
        )
        .unwrap();
        assert!(svg.contains("data:image/png;base64,"));
        let png = unsaved
            .export_dialog_bytes(&ExportDialogState::new(ExportKind::Png), None)
            .unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(
            crate::media::pending_image_bytes(&token).is_some(),
            "导出不得消费未保存文档的暂存图片"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// T46：展开至 N 层、递归展开、折叠其他、仅显示路径与恢复原状态；隐藏节点不丢失。
    #[test]
    fn t46_层级折叠仅路径与恢复原状态保留隐藏节点() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let a11 = app.map.add_child(a1, "A11", None).unwrap();
        let a2 = app.map.add_child(a, "A2", None).unwrap();
        let a21 = app.map.add_child(a2, "A21", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let _b1 = app.map.add_child(b, "B1", None).unwrap();
        let total = app.map.total_nodes();
        let before = mm::to_xml(&app.map).unwrap();
        // T41：加载后建立时间基线；折叠/展开/浏览不改写节点时间戳。
        app.time_baseline = app.map.clone();
        app.undo.clear();
        app.redo.clear();
        app.dirty = false;
        app.selected = Some(a1);

        // 展开至 1 层：根展开，一级分支（有孩子）折叠；节点总数与内容不变。
        app.fold_to_level_cmd(1, &ctx);
        assert!(!app.map.find(root).unwrap().folded);
        assert!(app.map.find(a).unwrap().folded);
        assert!(app.map.find(b).unwrap().folded);
        assert_eq!(app.map.total_nodes(), total, "折叠不能删除隐藏节点");
        assert_eq!(app.map.find(a11).unwrap().text, "A11");
        assert_eq!(app.undo.len(), 1);
        assert!(app.dirty);
        // 恢复原状态：折叠状态与视图还原，节点仍在。
        app.restore_fold_state_cmd(&ctx);
        assert!(!app.map.find(a).unwrap().folded);
        assert!(!app.map.find(b).unwrap().folded);
        assert!(!app.map.find(a2).unwrap().folded);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.fold_restore.is_none());
        assert_eq!(app.map.total_nodes(), total);

        // 递归展开当前分支：只影响当前子树。
        app.undo.clear();
        app.redo.clear();
        app.dirty = false;
        app.map.find_mut(a).unwrap().folded = true;
        app.map.find_mut(a1).unwrap().folded = true;
        app.map.find_mut(b).unwrap().folded = true;
        app.selected = Some(a);
        app.expand_current_recursive(&ctx);
        assert!(!app.map.find(a).unwrap().folded);
        assert!(!app.map.find(a1).unwrap().folded);
        assert!(app.map.find(b).unwrap().folded, "其他分支保持不变");
        assert_eq!(app.undo.len(), 1);
        assert_eq!(app.map.total_nodes(), total);
        app.restore_fold_state_cmd(&ctx);
        app.undo.clear();
        app.redo.clear();
        app.dirty = false;

        // 折叠其他：保留根路径与当前子树，折叠 A2/B；隐藏节点仍存在。
        app.map.find_mut(a).unwrap().folded = false;
        app.map.find_mut(a1).unwrap().folded = false;
        app.map.find_mut(a2).unwrap().folded = false;
        app.map.find_mut(b).unwrap().folded = false;
        app.selected = Some(a11);
        app.fold_others_cmd(&ctx);
        assert!(!app.map.find(root).unwrap().folded);
        assert!(!app.map.find(a).unwrap().folded);
        assert!(!app.map.find(a1).unwrap().folded);
        assert!(app.map.find(a2).unwrap().folded);
        assert!(app.map.find(b).unwrap().folded);
        assert_eq!(app.map.total_nodes(), total);
        assert_eq!(app.map.find(a21).unwrap().text, "A21");
        assert_eq!(app.map.find(a11).unwrap().text, "A11");
        app.do_undo(&ctx);
        assert!(!app.map.find(a2).unwrap().folded);
        assert!(!app.map.find(b).unwrap().folded);
        app.fold_restore = None;
        app.undo.clear();
        app.redo.clear();
        app.dirty = false;

        // 仅显示路径：视图只包含根→A→A1→A11，原树与折叠状态不变，不产生撤销/脏标记。
        let folds_snapshot = app.map.collect_fold_states();
        let view_before = app.view;
        app.selected = Some(a11);
        app.show_only_path_cmd(&ctx);
        assert_eq!(app.path_only, Some(a11));
        assert!(!app.dirty);
        assert!(app.undo.is_empty());
        app.refresh_view_projection();
        let projected = app.display_map().clone();
        let mut projected_ids = Vec::new();
        projected.for_each(|n| projected_ids.push(n.id));
        assert_eq!(projected_ids, vec![root, a, a1, a11]);
        assert!(projected.find(b).is_none());
        assert!(projected.find(a2).is_none());
        assert_eq!(app.map.total_nodes(), total, "原树隐藏节点不丢失");
        assert_eq!(app.map.collect_fold_states(), folds_snapshot);
        // 恢复原状态：清除路径过滤并还原视图；隐藏节点重新可见。
        app.restore_fold_state_cmd(&ctx);
        assert!(app.path_only.is_none());
        assert_eq!(app.view.pan, view_before.pan);
        assert_eq!(app.view.zoom, view_before.zoom);
        app.refresh_view_projection();
        assert!(app.display_map().find(b).is_some());
        assert_eq!(app.map.total_nodes(), total);
    }

    /// T47：专注临时根、面包屑、上级/全图、Esc/Home、全屏；退出还原视图且不改原树。
    #[test]
    fn t47_专注临时根面包屑上级退出还原视图且不改原树() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let _a11 = app.map.add_child(a1, "A11", None).unwrap();
        let a2 = app.map.add_child(a, "A2", None).unwrap();
        let _a21 = app.map.add_child(a2, "A21", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let _b1 = app.map.add_child(b, "B1", None).unwrap();
        app.map.find_mut(a1).unwrap().folded = true;
        let before = mm::to_xml(&app.map).unwrap();
        let total = app.map.total_nodes();
        let saved_view = View {
            pan: Vec2::new(12.0, -7.0),
            zoom: 1.7,
        };
        app.view = saved_view;
        app.selected = Some(a1);
        app.enter_focus(&ctx);
        assert_eq!(app.focus_root, Some(a1));
        assert_eq!(mm::to_xml(&app.map).unwrap(), before, "进入专注不改原树");
        assert!(!app.dirty);
        assert!(app.undo.is_empty());
        let crumbs = app.focus_breadcrumb();
        let crumb_ids: Vec<NodeId> = crumbs.iter().map(|(id, _)| *id).collect();
        let crumb_labels: Vec<&str> = crumbs.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(crumb_ids, vec![root, a, a1]);
        assert_eq!(crumb_labels, vec!["根", "A", "A1"]);
        app.refresh_view_projection();
        let view_map = app.display_map();
        assert_eq!(view_map.root.id, a1, "专注视图以临时根为根");
        assert!(!view_map.root.folded, "临时根强制展开以便看到子节点");
        assert!(view_map.find(b).is_none());
        assert!(view_map.find(_a11).is_some());
        assert!(app.map.find(a1).unwrap().folded, "原折叠状态不被专注修改");
        assert_eq!(app.map.total_nodes(), total);

        // 专注临时根受根级保护：不能升降级/删除/插父/复制/合并/改同级顺序。
        app.selected = Some(a1);
        app.promote_selected(&ctx);
        app.demote_selected(&ctx);
        app.delete_selected(&ctx);
        app.insert_parent_node(&ctx);
        app.duplicate_selected_branch(&ctx);
        app.merge_selected_siblings(&ctx);
        app.move_selected_sibling(&ctx, -1);
        assert!(app.undo.is_empty());
        assert!(app.editing.is_none());
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        // 临时根上“添加兄弟”等价于添加子节点；取消编辑完整回滚。
        app.add_sibling_node(&ctx);
        assert!(app.editing.is_some());
        assert_eq!(app.map.find(a1).unwrap().children.len(), 2);
        app.cancel_edit(&ctx);
        assert_eq!(app.map.find(a1).unwrap().children.len(), 1);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());

        // 上级：临时根移到父节点；父节点为根时退出并还原视图。
        app.focus_to_parent(&ctx);
        assert_eq!(app.focus_root, Some(a));
        assert_eq!(app.selected, Some(a));
        assert_eq!(
            app.focus_breadcrumb()
                .iter()
                .map(|(id, _)| *id)
                .collect::<Vec<_>>(),
            vec![root, a]
        );
        app.refresh_view_projection();
        assert_eq!(app.display_map().root.id, a);
        assert!(app.display_map().find(b).is_none());
        assert!(app.display_map().find(a2).is_some());
        app.view = View {
            pan: Vec2::new(90.0, 40.0),
            zoom: 0.4,
        };
        app.focus_to_parent(&ctx);
        assert!(app.focus_root.is_none());
        assert_eq!(app.view.pan, saved_view.pan);
        assert_eq!(app.view.zoom, saved_view.zoom);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(!app.dirty);
        app.refresh_view_projection();
        assert_eq!(app.display_map().root.id, root);

        // 面包屑跳转 + Esc 退出。
        app.enter_focus(&ctx);
        app.focus_jump(a, &ctx);
        assert_eq!(app.focus_root, Some(a));
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(Key::Escape)],
            eframe::egui::Modifiers::default(),
        );
        assert!(app.focus_root.is_none(), "Esc 退出专注");
        assert_eq!(app.view.pan, saved_view.pan);

        // Home 退出专注并回到根；F11 切换全屏。
        app.enter_focus(&ctx);
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(Key::Home)],
            eframe::egui::Modifiers::default(),
        );
        assert!(app.focus_root.is_none());
        assert_eq!(app.selected, Some(root));
        assert!(app.fit_pending);
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(Key::F11)],
            eframe::egui::Modifiers::default(),
        );
        assert!(app.fullscreen);
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(Key::F11)],
            eframe::egui::Modifiers::default(),
        );
        assert!(!app.fullscreen);

        // 专注节点被撤销删除后自动退出并还原视图。
        app.selected = Some(a);
        app.undo.clear();
        app.redo.clear();
        app.dirty = false;
        app.add_child_node(&ctx);
        let temp_id = app.editing.as_ref().unwrap().id;
        app.editing.as_mut().unwrap().buf = "临时焦点".into();
        app.commit_edit(&ctx);
        let saved2 = View {
            pan: Vec2::new(-3.0, 5.0),
            zoom: 1.2,
        };
        app.view = saved2;
        assert_eq!(app.selected, Some(temp_id));
        app.enter_focus(&ctx);
        assert_eq!(app.focus_root, Some(temp_id));
        app.do_undo(&ctx);
        assert!(app.map.find(temp_id).is_none());
        assert!(app.focus_root.is_none(), "专注目标被撤销后自动退出");
        assert_eq!(app.view.pan, saved2.pan);
        assert_eq!(app.view.zoom, saved2.zoom);
    }

    /// T47：只读禁止修改/撤销/保存/批量操作，保留导航、选择、复制；偏好可持久化往返。
    #[test]
    fn t47_只读禁写保留导航复制且偏好往返() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let _a1 = app.map.add_child(a, "A1", None).unwrap();
        // 先制造一条撤销记录并进入脏状态。
        app.select_only(a);
        app.edit_node(a, &ctx);
        app.editing.as_mut().unwrap().buf = "A改".into();
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "A改");
        assert_eq!(app.undo.len(), 1);
        assert!(app.dirty);

        app.prefs.read_only = true;
        let before = mm::to_xml(&app.map).unwrap();
        let undo_len = app.undo.len();
        let dirty_before = app.dirty;
        let total = app.map.total_nodes();
        app.select_only(a);
        app.add_child_node(&ctx);
        app.add_sibling_node(&ctx);
        app.add_sibling_before_node(&ctx);
        app.edit_node(a, &ctx);
        app.outline_begin_edit(a, &ctx);
        app.outline_enter_new(&ctx);
        app.outline_indent(true, &ctx);
        assert!(app.editing.is_none());
        app.toggle_fold(&ctx);
        assert!(!app.map.find(a).unwrap().folded);
        app.delete_selected(&ctx);
        app.delete_selected_keep_children(&ctx);
        app.cut_selected(&ctx);
        app.paste_into_selected(&ctx, Some("- 外部"));
        app.insert_current_time(&ctx);
        app.promote_selected(&ctx);
        app.demote_selected(&ctx);
        app.move_selected_sibling(&ctx, -1);
        app.duplicate_selected_branch(&ctx);
        app.insert_parent_node(&ctx);
        app.merge_selected_siblings(&ctx);
        app.balance_sides(&ctx);
        app.set_all_folded(true, &ctx);
        assert!(!app.apply_note_edit(a, "备注", "", true, &ctx));
        assert!(!app.apply_batch_note(&[a], "批量", &ctx));
        assert!(!app.move_nodes_relative(&[a], b, false, &ctx));
        app.do_undo(&ctx);
        app.do_redo(&ctx);
        assert!(!app.save_document(&ctx));
        assert!(!app.save_as(&ctx));
        app.restore_fold_state_cmd(&ctx);
        app.go_home(&ctx);
        assert_eq!(app.selected, Some(root), "导航与选择仍可用");
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert_eq!(app.undo.len(), undo_len);
        assert_eq!(app.dirty, dirty_before);
        assert_eq!(app.map.total_nodes(), total);

        // 只读下仍可多选、复制、专注查看。
        app.select_only(b);
        app.toggle_select_node(a);
        assert_eq!(app.selected_ids().len(), 2);
        app.copy_selected(&ctx);
        assert_eq!(app.clipboard.len(), 2);
        app.enter_focus(&ctx);
        assert_eq!(app.focus_root, Some(a));
        app.exit_focus(&ctx);
        assert!(app.focus_root.is_none());
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);

        // 偏好读写往返。
        let prefs = AppPrefs {
            read_only: true,
            ..AppPrefs::default()
        };
        let text = prefs.to_text();
        assert!(text.contains("read_only=true"));
        assert!(AppPrefs::from_text(&text).read_only);
        assert!(!AppPrefs::default().read_only);
        assert!(!AppPrefs::from_text("read_only=false\n").read_only);

        // 关闭只读后恢复写入与撤销。
        app.prefs.read_only = false;
        app.select_only(a);
        app.add_child_node(&ctx);
        assert!(app.editing.is_some());
        app.cancel_edit(&ctx);
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "A");
    }

    /// T48：独占大纲行内改名、Enter 新增、Tab/Shift+Tab 降升；退出后画布 Tab 仍添加孩子。
    #[test]
    fn t48_独占大纲改名新增降升与退出后画布_tab() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        app.undo.clear();
        app.redo.clear();
        app.dirty = false;
        app.selected = Some(a);
        app.set_outline_mode(true, &ctx);
        assert!(app.outline_mode);
        assert_eq!(
            app.outline_visible_ids()
                .iter()
                .map(|(id, d)| (*id, *d))
                .collect::<Vec<_>>(),
            vec![(root, 0), (a, 1), (b, 1)]
        );

        // 行内改名。
        app.outline_begin_edit(a, &ctx);
        assert_eq!(app.editing.as_ref().map(|e| e.id), Some(a));
        assert_eq!(app.outline_pending_focus, Some(a));
        app.editing.as_mut().unwrap().buf = "A改名".into();
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "A改名");
        assert_eq!(app.undo.len(), 1);
        assert!(app.editing.is_none());

        // Enter 新增：在当前节点后新增兄弟并保持编辑。
        app.selected = Some(a);
        app.outline_enter_new(&ctx);
        let new_id = app.editing.as_ref().unwrap().id;
        assert!(app.editing.as_ref().unwrap().is_new);
        assert_eq!(app.map.parent_of(new_id), Some(root));
        assert_eq!(app.map.index_of(root, new_id), Some(1));
        assert_eq!(app.outline_pending_focus, Some(new_id));
        assert_eq!(app.undo.len(), 2);
        app.editing.as_mut().unwrap().buf = "新节点".into();
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(new_id).unwrap().text, "新节点");
        assert_eq!(app.undo.len(), 2);

        // Tab 降一级：成为前一个兄弟 A 的孩子，并保持编辑。
        app.select_only(new_id);
        app.outline_indent(true, &ctx);
        assert_eq!(app.map.parent_of(new_id), Some(a));
        assert_eq!(app.editing.as_ref().map(|e| e.id), Some(new_id));
        assert_eq!(app.outline_pending_focus, Some(new_id));
        assert_eq!(app.map.find(new_id).unwrap().text, "新节点");
        // Shift+Tab 升一级：回到根的兄弟位置。
        app.outline_indent(false, &ctx);
        assert_eq!(app.map.parent_of(new_id), Some(root));
        assert_eq!(app.map.index_of(root, new_id), Some(1));
        assert_eq!(app.editing.as_ref().map(|e| e.id), Some(new_id));
        assert_eq!(app.map.find(new_id).unwrap().text, "新节点");

        // 编辑中退出大纲：提交编辑；空的新建节点回滚。
        app.outline_enter_new(&ctx);
        let blank = app.editing.as_ref().unwrap().id;
        let total_before_blank = app.map.total_nodes();
        app.set_outline_mode(false, &ctx);
        assert!(!app.outline_mode);
        assert!(app.editing.is_none());
        assert!(app.map.find(blank).is_none(), "空白新节点退出时回滚");
        assert_eq!(app.map.total_nodes(), total_before_blank - 1);

        // 焦点离开大纲后，画布 Tab 仍添加孩子。
        app.select_only(a);
        let a_children = app.map.find(a).unwrap().children.len();
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(Key::Tab)],
            eframe::egui::Modifiers::default(),
        );
        assert_eq!(app.map.find(a).unwrap().children.len(), a_children + 1);
        assert!(app.editing.is_some());
        app.cancel_edit(&ctx);
        assert_eq!(app.map.find(a).unwrap().children.len(), a_children);
    }

    /// T49：大纲多行粘贴、拖动排序（含循环/无变化拒绝）、批量备注与共用撤销栈。
    #[test]
    fn t49_大纲多行粘贴拖动排序批量备注共享撤销栈() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let _a11 = app.map.add_child(a1, "A11", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        let total = app.map.total_nodes();
        app.undo.clear();
        app.redo.clear();
        app.dirty = false;
        app.set_outline_mode(true, &ctx);

        // 多行粘贴（缩进大纲）插入到 A 下：一次撤销。
        app.select_only(a);
        app.outline_paste_multiline("- 粘贴1\n  - 粘贴1.1\n- 粘贴2", &ctx);
        {
            let children = &app.map.find(a).unwrap().children;
            assert_eq!(children.len(), 3);
            assert_eq!(children[1].text, "粘贴1");
            assert_eq!(children[1].children[0].text, "粘贴1.1");
            assert_eq!(children[2].text, "粘贴2");
        }
        assert_eq!(app.undo.len(), 1);

        // 拖动排序：C 移到 B 前 -> A,C,B；一次撤销。
        assert!(app.move_nodes_relative(&[c], b, false, &ctx));
        let order = |app: &FreemindApp| -> Vec<String> {
            app.map
                .root
                .children
                .iter()
                .map(|n| n.text.clone())
                .collect()
        };
        assert_eq!(order(&app), vec!["A", "C", "B"]);
        assert_eq!(app.undo.len(), 2);
        // 多选拖动 [B,C] 移到 A 前，按文档顺序保持 C,B -> C,B,A；一次撤销。
        assert!(app.move_nodes_relative(&[b, c], a, false, &ctx));
        assert_eq!(order(&app), vec!["C", "B", "A"]);
        assert_eq!(app.undo.len(), 3);
        // 同父顺序未变化：不写文档、不产生撤销、不改变脏标记。
        let undo_before = app.undo.len();
        let dirty_before = app.dirty;
        assert!(!app.move_nodes_relative(&[c], b, false, &ctx));
        assert_eq!(app.undo.len(), undo_before);
        assert_eq!(app.dirty, dirty_before);
        assert_eq!(order(&app), vec!["C", "B", "A"]);
        // 循环/拖入自身子树拒绝；根节点不可拖动。
        let xml_before = mm::to_xml(&app.map).unwrap();
        let undo_before = app.undo.len();
        assert!(!app.move_nodes_relative(&[a], a1, true, &ctx));
        assert!(!app.move_nodes_relative(&[root], b, false, &ctx));
        assert!(!app.move_nodes_relative(&[a], root, false, &ctx));
        assert_eq!(app.undo.len(), undo_before);
        assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);

        // 批量备注：A、B 多选；B 原有带格式备注，写入后保留外框并重建正文。
        app.select_only(a);
        app.toggle_select_node(b);
        app.map.find_mut(b).unwrap().note = Some("旧备注".into());
        app.map.find_mut(b).unwrap().note_html =
            Some("<html><head></head><body><p><b>旧备注</b></p></body></html>".into());
        app.outline_batch_note_open = true;
        app.outline_batch_note = "新备注".into();
        let undo_before = app.undo.len();
        assert!(app.apply_batch_note_selected(&ctx));
        assert_eq!(app.undo.len(), undo_before + 1);
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("新备注"));
        assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("新备注"));
        let b_html = app.map.find(b).unwrap().note_html.clone().unwrap();
        assert!(b_html.contains("<html") && b_html.contains("新备注"));
        // 一次撤销恢复两个节点的备注与富文本外框。
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().note, None);
        assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("旧备注"));
        assert!(app
            .map
            .find(b)
            .unwrap()
            .note_html
            .as_deref()
            .unwrap()
            .contains("<b>旧备注</b>"));
        // 继续撤销共用的层级操作：多选移动、单节点移动、多行粘贴依次还原。
        app.do_undo(&ctx);
        assert_eq!(order(&app), vec!["A", "C", "B"]);
        app.do_undo(&ctx);
        assert_eq!(order(&app), vec!["A", "B", "C"]);
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().children.len(), 1);
        assert_eq!(app.map.find(a).unwrap().children[0].text, "A1");
        assert_eq!(app.map.total_nodes(), total);
        assert!(app.undo.is_empty());
    }

    /// T49：大纲与画布共用选区/折叠/撤销栈；退出大纲后画布 Tab 恢复添加孩子。
    #[test]
    fn t49_大纲与画布选择折叠同步且退出大纲后_tab恢复() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let _a11 = app.map.add_child(a1, "A11", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        app.undo.clear();
        app.redo.clear();
        app.dirty = false;
        app.set_outline_mode(true, &ctx);

        // 大纲选择与画布共用 selected/multi_selected。
        app.select_only(a);
        app.toggle_select_node(b);
        let selected = app.selected_ids();
        assert_eq!(selected.len(), 2);
        assert!(selected.contains(&a) && selected.contains(&b));
        // 在大纲中折叠 A：大纲可见行与画布使用同一折叠状态。
        app.select_only(a);
        app.toggle_fold(&ctx);
        assert!(app.map.find(a).unwrap().folded);
        let visible: Vec<NodeId> = app
            .outline_visible_ids()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(visible, vec![root, a, b]);
        assert_eq!(app.map.visible_nodes(), 3);
        app.toggle_fold(&ctx);
        assert!(!app.map.find(a).unwrap().folded);
        assert_eq!(app.map.visible_nodes(), 5);
        let visible: Vec<NodeId> = app
            .outline_visible_ids()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert!(visible.contains(&a1));
        assert!(visible.contains(&_a11));

        // 大纲编辑中退出：提交改名并释放焦点；画布 Tab 添加孩子。
        app.select_only(a);
        app.outline_begin_edit(a, &ctx);
        app.editing.as_mut().unwrap().buf = "A同步".into();
        app.set_outline_mode(false, &ctx);
        assert!(!app.outline_mode);
        assert!(app.editing.is_none());
        assert_eq!(app.map.find(a).unwrap().text, "A同步");
        let children_before = app.map.find(a).unwrap().children.len();
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(Key::Tab)],
            eframe::egui::Modifiers::default(),
        );
        assert_eq!(app.map.find(a).unwrap().children.len(), children_before + 1);
        assert!(app.editing.is_some());
        app.cancel_edit(&ctx);
        assert_eq!(app.map.find(a).unwrap().children.len(), children_before);
        // 共享撤销栈：撤销最近一次改名。
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().text, "A");
    }

    /// T23+T46/T47：过滤隐藏与专注/仅路径投影协同；过滤变化立即刷新投影与大纲列表。
    #[test]
    fn t23_t46_t47_过滤与专注仅路径投影协同并刷新缓存() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let a2 = app.map.add_child(a, "A2", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let b1 = app.map.add_child(b, "B1", None).unwrap();
        app.map.find_mut(a1).unwrap().icons.push("idea".into());
        app.map.find_mut(b1).unwrap().icons.push("star".into());
        app.time_baseline = app.map.clone();
        let before = mm::to_xml(&app.map).unwrap();

        // 专注 A 内选中 A1，再应用 idea 过滤：A 作为匹配祖先保持可见，A2 被过滤隐藏。
        app.select_only(a1);
        app.enter_focus(&ctx);
        app.focus_jump(a, &ctx);
        app.select_only(a1);
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.focus_root, Some(a), "专注根 A 是匹配祖先，应保留专注");
        assert_eq!(app.selected, Some(a1));
        assert_eq!(app.filter.matches, vec![a1]);
        assert!(app.map.find(a2).unwrap().filter_hidden);
        assert!(
            app.view_projection_key.is_some(),
            "过滤应用后应立即刷新投影缓存"
        );
        {
            let view = app.display_map();
            assert_eq!(view.root.id, a);
            assert!(view.find(a1).is_some());
            assert!(view.find(a2).map(|n| n.filter_hidden).unwrap_or(false));
            assert!(view.find(b).is_none(), "专注投影不包含子树外节点");
        }
        let ids: Vec<NodeId> = app
            .outline_visible_ids()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, vec![root, a, a1], "大纲列表跳过被过滤隐藏的节点");

        // 清除过滤：专注仍保留，A2 在投影与大纲中恢复可见。
        app.clear_filter(&ctx);
        assert_eq!(app.focus_root, Some(a));
        assert_eq!(app.selected, Some(a1));
        app.refresh_view_projection();
        assert!(app.display_map().find(a2).is_some());
        assert!(app.display_map().find(b).is_none());
        let ids: Vec<NodeId> = app
            .outline_visible_ids()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert!(ids.contains(&a2) && ids.contains(&b1));
        app.exit_focus(&ctx);

        // 仅显示路径 A1 + idea 过滤：路径目标为匹配节点，过滤器与路径投影并存。
        app.select_only(a1);
        app.show_only_path_cmd(&ctx);
        assert_eq!(app.path_only, Some(a1));
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.path_only, Some(a1), "路径目标可见时应保留仅路径");
        app.refresh_view_projection();
        {
            let view = app.display_map();
            assert_eq!(view.root.id, root);
            let mut ids = Vec::new();
            view.for_each(|n| ids.push(n.id));
            assert_eq!(ids, vec![root, a, a1]);
        }
        let ids: Vec<NodeId> = app
            .outline_visible_ids()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, vec![root, a, a1]);

        // 仅路径下插入导图：新节点在路径过滤中不可见，选区可见性规则应退出仅路径。
        let total_before_insert = app.map.total_nodes();
        let undo_before_insert = app.undo.len();
        let inserted = app
            .insert_external_map(MindMap::with_root_text("插入根"))
            .expect("非只读模式应可插入导图");
        assert_eq!(app.map.parent_of(inserted), Some(a1));
        assert!(
            app.path_only.is_none(),
            "选中被路径过滤隐藏的新节点时应退出仅路径"
        );
        assert_eq!(app.map.total_nodes(), total_before_insert + 1);
        assert_eq!(app.undo.len(), undo_before_insert + 1);
        app.do_undo(&ctx);
        assert_eq!(app.map.total_nodes(), total_before_insert);
        assert!(app.map.find(inserted).is_none());

        // 过滤改为 star：路径目标 A1 变为隐藏，仅路径应自动退出；投影只呈现 star 匹配及祖先。
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "star".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert!(app.path_only.is_none(), "路径目标被过滤隐藏时应退出仅路径");
        assert!(app.focus_root.is_none());
        assert_eq!(app.filter.matches, vec![b1]);
        app.refresh_view_projection();
        {
            let view = app.display_map();
            assert!(view.find(a1).unwrap().filter_hidden);
            assert!(view.find(b1).is_some());
        }
        let ids: Vec<NodeId> = app
            .outline_visible_ids()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, vec![root, b, b1]);

        // 清除后在 A 上专注，再应用 star：专注根 A 被隐藏，应自动退出专注并还原视图。
        app.clear_filter(&ctx);
        let saved_view = View {
            pan: Vec2::new(17.0, -9.0),
            zoom: 1.4,
        };
        app.view = saved_view;
        app.select_only(a);
        app.enter_focus(&ctx);
        assert_eq!(app.focus_root, Some(a));
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "star".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert!(app.focus_root.is_none(), "专注根被过滤隐藏时应退出专注");
        assert_eq!(app.view.pan, saved_view.pan);
        assert_eq!(app.view.zoom, saved_view.zoom);
        app.clear_filter(&ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before, "视图过滤不修改原树");
    }

    /// T23+T46/T47：过滤/投影/专注/大纲批量瞬态在切换、新建、打开、关闭、导入替换时清理或按文档恢复。
    #[test]
    fn t23_t46_t47_标签页新建关闭打开与导入替换清理瞬态不串过滤() {
        let ctx = Context::default();
        let dir = tabs_dir("outline-filter-transient");
        let a_path = dir.join("a.mm");
        let b_path = dir.join("b.mm");
        let c_path = dir.join("c.mm");
        std::fs::write(&a_path, t55_tab_xml_a()).unwrap();
        std::fs::write(&b_path, t55_tab_xml_b()).unwrap();
        std::fs::write(
            &c_path,
            r#"<map version="1.0.1"><node TEXT="C根"><node TEXT="C子"/></node></map>"#,
        )
        .unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&a_path, &ctx);
        app.open_path_with_backup(&b_path, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        assert_eq!(app.map.root.text, "B根");

        // B：图标 + star 过滤；专注 B分支 + 独占大纲 + 批量备注草稿。
        let b_branch = app.map.root.children[0].id;
        let b_child = app.map.find(b_branch).unwrap().children[0].id;
        app.select_only(b_branch);
        app.toggle_node_icon(b_branch, "star", &ctx);
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "star".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.filter.matches, vec![b_branch]);
        assert!(app.map.find(b_child).unwrap().filter_hidden);
        app.select_only(b_branch);
        app.enter_focus(&ctx);
        app.refresh_view_projection();
        assert_eq!(app.display_map().root.id, b_branch);
        app.set_outline_mode(true, &ctx);
        app.outline_batch_note_open = true;
        app.outline_batch_note = "B草稿".into();

        // 切换到 A：B 的投影/专注/大纲/批量瞬态不得串入 A；A 自身过滤初始为空。
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.root.text, "A根");
        assert!(app.focus_root.is_none() && app.focus_view_backup.is_none());
        assert!(app.path_only.is_none() && app.fold_restore.is_none());
        assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
        assert!(!app.outline_mode && !app.outline_batch_note_open);
        assert!(app.outline_batch_note.is_empty());
        assert!(!app.filter.active && app.filter.conditions.is_empty());
        assert!(app.map.root.children.iter().all(|c| !c.filter_hidden));
        // A 建立自己的 idea 过滤与隐藏视图。
        let a_branch = app.map.root.children[0].id;
        let a_child = app.map.find(a_branch).unwrap().children[0].id;
        app.select_only(a_branch);
        app.toggle_node_icon(a_branch, "idea", &ctx);
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.filter.matches, vec![a_branch]);
        assert!(app.map.find(a_child).unwrap().filter_hidden);

        // 切回 B：B 的过滤/隐藏按文档恢复，其它视图瞬态保持清理状态。
        app.switch_tab(1, &ctx);
        assert_eq!(app.map.root.text, "B根");
        assert!(app.filter.active);
        assert_eq!(app.filter.matches, vec![b_branch]);
        assert!(app.map.find(b_child).unwrap().filter_hidden);
        assert!(!app.map.find(b_branch).unwrap().filter_hidden);
        assert!(app.focus_root.is_none() && app.path_only.is_none());
        assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
        assert!(!app.outline_mode && !app.outline_batch_note_open);
        let ids: Vec<NodeId> = app
            .outline_visible_ids()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, vec![app.map.root.id, b_branch]);

        // 新建标签页：退出专注/大纲/批量并清空新文档过滤；关闭后 B 的过滤保留但瞬态不回流。
        app.select_only(b_branch);
        app.enter_focus(&ctx);
        app.set_outline_mode(true, &ctx);
        app.outline_batch_note_open = true;
        app.outline_batch_note = "新建前草稿".into();
        app.action_new(&ctx);
        assert_eq!(app.tabs.entries.len(), 3);
        assert_eq!(app.tabs.active, 2);
        assert_eq!(app.map.root.text, "中心主题");
        assert!(app.focus_root.is_none() && app.path_only.is_none());
        assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
        assert!(
            !app.outline_mode && !app.outline_batch_note_open && app.outline_batch_note.is_empty()
        );
        assert!(!app.filter.active && app.filter.conditions.is_empty());
        app.close_tab_request(2, &ctx);
        assert!(app.tabs.pending_close.is_none());
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        assert_eq!(app.map.root.text, "B根");
        assert!(app.filter.active);
        assert_eq!(app.filter.matches, vec![b_branch]);
        assert!(app.focus_root.is_none() && app.path_only.is_none());
        assert!(!app.outline_mode && !app.outline_batch_note_open);

        // 打开文件：新标签页 C 不继承 B 的过滤/投影/大纲状态；切回 B 过滤仍按文档保留。
        app.select_only(b_branch);
        app.enter_focus(&ctx);
        app.set_outline_mode(true, &ctx);
        app.outline_batch_note_open = true;
        app.outline_batch_note = "打开前草稿".into();
        app.open_path_with_backup(&c_path, &ctx);
        assert_eq!(app.tabs.entries.len(), 3);
        assert_eq!(app.tabs.active, 2);
        assert_eq!(app.map.root.text, "C根");
        assert!(app.focus_root.is_none() && app.path_only.is_none());
        assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
        assert!(
            !app.outline_mode && !app.outline_batch_note_open && app.outline_batch_note.is_empty()
        );
        assert!(!app.filter.active && app.filter.conditions.is_empty());
        assert!(app.map.root.children.iter().all(|c| !c.filter_hidden));
        app.switch_tab(1, &ctx);
        assert_eq!(app.map.root.text, "B根");
        assert!(app.filter.active && app.filter.matches == vec![b_branch]);
        assert!(app.map.find(b_child).unwrap().filter_hidden);
        assert!(app.focus_root.is_none() && app.path_only.is_none());
        assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
        assert!(!app.outline_mode);

        // 导入替换：清除过滤隐藏/匹配与所有视图瞬态，新树无隐藏标记。
        app.select_only(b_branch);
        app.enter_focus(&ctx);
        app.set_outline_mode(true, &ctx);
        app.outline_batch_note_open = true;
        app.outline_batch_note = "导入前草稿".into();
        app.apply_imported_map(MindMap::with_root_text("替换根"));
        assert_eq!(app.map.root.text, "替换根");
        assert!(app.focus_root.is_none() && app.focus_view_backup.is_none());
        assert!(app.path_only.is_none() && app.fold_restore.is_none());
        assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
        assert!(
            !app.outline_mode && !app.outline_batch_note_open && app.outline_batch_note.is_empty()
        );
        assert!(
            !app.filter.active && app.filter.conditions.is_empty() && app.filter.matches.is_empty()
        );
        assert!(!app.map.root.filter_hidden);

        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T23+T47：只读不阻断过滤/预设/导出，但阻止插入导图与导入确认；偏好往返保留两者。
    #[test]
    fn t23_t47_只读不阻断过滤预设导出且阻止插入与导入确认() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A 分支", None).unwrap();
        let a1 = app.map.add_child(a, "A1 命中", None).unwrap();
        let a2 = app.map.add_child(a, "A2 普通", None).unwrap();
        let b = app.map.add_child(root, "B 分支", None).unwrap();
        let b1 = app.map.add_child(b, "B1 命中", None).unwrap();
        app.map.find_mut(a1).unwrap().icons.push("idea".into());
        app.map.find_mut(b1).unwrap().icons.push("star".into());
        app.time_baseline = app.map.clone();
        let preset = FilterPreset::new(
            "只读预设",
            FilterLogic::Or,
            vec![FilterCondition::Icon {
                icon: "star".into(),
            }],
        );
        app.prefs.filter_presets.push(preset.clone());
        app.prefs.read_only = true;
        // 只读阻止 T40 属性写入（单节点与批量赋值）。
        app.select_only(a);
        app.set_node_attribute(a, "只读键", "值", AttributeDuplicatePolicy::Overwrite, &ctx);
        app.assign_attribute_to_selected("只读键", "值", AttributeDuplicatePolicy::Overwrite, &ctx);
        assert!(app.map.find(a).unwrap().attributes.is_empty());
        assert!(app.undo.is_empty());
        app.filter.open = true;
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        // 只读下仍可应用/清除过滤与加载预设，过滤窗口与只读偏好互不影响。
        assert_eq!(app.apply_filter(&ctx), 1);
        assert!(app.filter.active && app.filter.open && app.prefs.read_only);
        assert_eq!(app.filter.matches, vec![a1]);
        assert!(app.map.find(a2).unwrap().filter_hidden);
        app.clear_filter(&ctx);
        assert!(!app.filter.active && app.filter.open && app.prefs.read_only);
        assert!(app.load_filter_preset("只读预设", &ctx));
        assert!(app.filter.active && app.filter.open && app.prefs.read_only);
        assert_eq!(app.filter.matches, vec![b1]);
        let text = app.prefs.to_text();
        assert!(text.contains("read_only=true"));
        assert!(text.contains("filter_preset="));
        let loaded = AppPrefs::from_text(&text);
        assert!(loaded.read_only);
        assert_eq!(loaded.filter_presets, vec![preset]);

        // 过滤 + 专注可同时存在：B 为匹配祖先，专注投影只覆盖 B 子树；导出仍按整图且忽略过滤隐藏。
        app.select_only(b);
        app.enter_focus(&ctx);
        assert_eq!(app.focus_root, Some(b));
        app.refresh_view_projection();
        assert_eq!(app.display_map().root.id, b);
        let export_state = ExportDialogState::new(ExportKind::Svg);
        let svg = String::from_utf8(app.export_dialog_bytes(&export_state, None).unwrap()).unwrap();
        for name in ["A 分支", "A1 命中", "A2 普通", "B 分支", "B1 命中"] {
            assert!(svg.contains(name), "导出应包含全部节点：{name}");
        }
        assert!(app.filter.active && app.prefs.read_only);
        assert!(app.map.find(a1).unwrap().filter_hidden);
        assert_eq!(app.focus_root, Some(b), "导出不改过滤/专注/只读状态");
        let xml = mm::to_xml(&app.map).unwrap();
        assert!(xml.contains("A1 命中") && xml.contains("A2 普通"));
        assert!(!xml.contains("filter_hidden"));

        // 只读阻止插入导图（不改地图/撤销栈）。
        let before_nodes = app.map.total_nodes();
        let before_undo = app.undo.len();
        let before_xml = mm::to_xml(&app.map).unwrap();
        assert!(app
            .insert_external_map(MindMap::with_root_text("外部插入"))
            .is_none());
        assert_eq!(app.map.total_nodes(), before_nodes);
        assert_eq!(app.undo.len(), before_undo);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);

        // 只读阻止目录树确认导入与编码失败强制导入；对话框/待处理状态保留、地图不变。
        let dir = tabs_dir("readonly-filter-dir");
        std::fs::write(dir.join("leaf.txt"), "root\n  child\n").unwrap();
        app.open_dir_import(dir.clone(), &ctx);
        assert!(app.dir_import_dialog(&ctx).is_some());
        app.confirm_dir_import(&ctx);
        assert!(
            app.dir_import_dialog(&ctx).is_some(),
            "只读确认导入被拒绝后应保留预览对话框"
        );
        assert_eq!(app.map.total_nodes(), before_nodes);
        assert_eq!(app.map.root.text, "根");
        app.cancel_dir_import(&ctx);
        app.start_text_import(
            PathBuf::from("坏.txt"),
            vec![b'a', 0xFF, b'\n'],
            ImportKind::Txt,
            &ctx,
        );
        assert!(app.pending_text_decode(&ctx).is_some());
        app.force_pending_text_decode(import::TextEncoding::Utf8, &ctx);
        assert!(
            app.pending_text_decode(&ctx).is_some(),
            "只读强制导入被拒绝后应保留待处理状态"
        );
        assert_eq!(app.map.total_nodes(), before_nodes);
        app.cancel_pending_text_decode(&ctx);
        assert!(!app.save_document(&ctx), "只读禁止保存");
        assert_eq!(app.map.total_nodes(), before_nodes);
        assert!(app.prefs.read_only);

        app.exit_focus(&ctx);
        app.clear_filter(&ctx);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T29–T31+T47：只读阻止写入图片/定位/清理/ZIP 解包，允许查看/放大/附件列表与导出。
    #[test]
    fn t29_t31_只读阻止媒体写入允许查看且替换清理媒体状态() {
        let ctx = Context::default();
        let dir = t15_dir("readonly-media");
        let map_dir = dir.join("map");
        std::fs::create_dir_all(&map_dir).unwrap();
        let map_path = map_dir.join("demo.mm");
        std::fs::write(
            &map_path,
            r#"<map version="1.0.1"><node TEXT="根"><node TEXT="子"/></node></map>"#,
        )
        .unwrap();
        let photo = dir.join("photo.png");
        let replacement = dir.join("replacement.png");
        std::fs::write(&photo, test_png(16, 8, [200, 10, 10, 255])).unwrap();
        std::fs::write(&replacement, test_png(8, 8, [10, 200, 10, 255])).unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.open_path_with_backup(&map_path, &ctx);
        let root = app.map.root.id;
        app.select_only(root);

        // 非只读：先正常插入图片，产生 images/ 资源与引用。
        assert!(app.insert_image_file_into_selected(&photo, &ctx));
        let html_ref = app.map.find(root).unwrap().rich_html.clone().unwrap();
        assert!(html_ref.contains("images/"));
        let images_dir = map_dir.join("images");
        let files_after_insert: Vec<String> = std::fs::read_dir(&images_dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        assert_eq!(files_after_insert.len(), 1);
        // 增加一个未引用文件，供清理预览/确认测试。
        std::fs::write(images_dir.join("orphan.png"), [1u8, 2, 3, 4]).unwrap();
        let xml_before = mm::to_xml(&app.map).unwrap();
        let undo_before = app.undo.len();
        let dirty_before = app.dirty;

        app.prefs.read_only = true;
        app.select_only(root);
        // 插入图片（本地/字节/直接写入资源）均被阻止，不写文件、不改地图/撤销栈。
        assert!(!app.insert_image_file_into_selected(&photo, &ctx));
        assert!(!app.insert_image_bytes_into_selected(
            "shot.png",
            test_png(4, 4, [9, 9, 9, 255]),
            &ctx
        ));
        assert!(app
            .stage_image_bytes("x.png", test_png(2, 2, [0, 0, 0, 255]))
            .is_err());
        assert!(app.rich_image_src(&photo).is_err());
        assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
        assert_eq!(app.undo.len(), undo_before);
        assert_eq!(app.dirty, dirty_before);
        let names: Vec<String> = std::fs::read_dir(&images_dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        assert_eq!(names.len(), 2, "只读不得复制新图片文件");
        assert!(names.contains(&"orphan.png".to_string()));

        // 只读允许查看/放大图片与附件列表，窗口状态保留。
        app.open_image_viewer("images/photo.png", Some(root));
        assert!(app.image_viewer.is_some());
        app.show_resources = true;
        if let Some(v) = app.image_viewer.as_mut() {
            v.zoom = 2.0;
            v.fit = false;
        }
        assert_eq!(app.image_viewer.as_ref().unwrap().zoom, 2.0);
        assert!(app.show_resources);

        // 重新定位/清理/解包等会改引用或写文件的媒体操作被阻止。
        assert!(!app.relocate_image("images/photo.png", &replacement, &ctx));
        assert!(app.status.contains("只读模式"), "{}", app.status);
        app.relocate_image_dialog("images/photo.png", &ctx);
        assert!(app.status.contains("只读模式"), "{}", app.status);
        assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
        assert_eq!(app.undo.len(), undo_before);
        let names: Vec<String> = std::fs::read_dir(&images_dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        assert_eq!(names.len(), 2, "只读重新定位不得复制新图片文件");

        // 清理预览只读可生成，但确认移动文件被拒绝且预览保留。
        app.preview_unused_resources(&ctx);
        let preview = app.pending_cleanup.clone().expect("应生成未引用资源预览");
        assert!(preview.files.iter().any(|f| f.name == "orphan.png"));
        app.confirm_cleanup_unused(&ctx);
        assert!(
            app.pending_cleanup.is_some(),
            "只读确认清理被拒绝应保留预览"
        );
        assert!(images_dir.join("orphan.png").exists());
        assert!(app.status.contains("只读模式"), "{}", app.status);
        app.pending_cleanup = None;

        // ZIP 解包（写入新目录并打开地图）在只读下被拒绝，不弹文件选择器。
        app.unpack_zip_dialog(&ctx);
        assert!(app.status.contains("只读模式"), "{}", app.status);
        // 只读导出仍可用（离屏派生输出，不改文档）。
        let export_state = ExportDialogState::new(ExportKind::Svg);
        assert!(app.export_dialog_bytes(&export_state, None).is_ok());
        assert!(app.image_viewer.is_some() && app.show_resources);
        assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);

        // 替换文档/重置瞬态会清理媒体查看器/附件/清理预览，但只读全局偏好保留。
        app.preview_unused_resources(&ctx);
        assert!(app.pending_cleanup.is_some());
        app.apply_imported_map(MindMap::with_root_text("替换后"));
        assert!(app.image_viewer.is_none());
        assert!(!app.show_resources);
        assert!(app.pending_cleanup.is_none());
        assert!(app.prefs.read_only, "只读是全局偏好，替换文档不清除");
        assert_eq!(app.map.root.text, "替换后");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T29–T31+T23/T46/T47：媒体窗口按文档隔离，专注/仅路径/过滤不破坏图片查看与附件状态。
    #[test]
    fn t29_t31_媒体状态随文档隔离且专注路径过滤不互相破坏() {
        let ctx = Context::default();
        let dir = tabs_dir("media-view-tabs");
        let a_path = dir.join("a.mm");
        let b_path = dir.join("b.mm");
        std::fs::write(
            &a_path,
            r#"<map version="1.0.1"><node TEXT="A根"><node TEXT="A子"/></node></map>"#,
        )
        .unwrap();
        std::fs::write(
            &b_path,
            r#"<map version="1.0.1"><node TEXT="B根"><node TEXT="B分支"><node TEXT="B子"/></node></node></map>"#,
        )
        .unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&a_path, &ctx);
        app.open_path_with_backup(&b_path, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert_eq!(app.tabs.active, 1);
        let b_branch = app.map.root.children[0].id;
        let b_child = app.map.find(b_branch).unwrap().children[0].id;
        app.select_only(b_branch);
        app.toggle_node_icon(b_branch, "star", &ctx);
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "star".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.filter.matches, vec![b_branch]);
        assert!(app.map.find(b_child).unwrap().filter_hidden);

        // B：打开图片查看与附件窗口；专注/仅路径/过滤切换不得清掉或破坏媒体窗口状态。
        app.open_image_viewer("images/b.png", Some(b_branch));
        app.show_resources = true;
        app.select_only(b_branch);
        app.enter_focus(&ctx);
        app.refresh_view_projection();
        assert_eq!(app.display_map().root.id, b_branch);
        assert_eq!(app.image_viewer.as_ref().unwrap().src, "images/b.png");
        assert!(app.show_resources);
        app.exit_focus(&ctx);
        app.select_only(b_branch);
        app.show_only_path_cmd(&ctx);
        assert_eq!(app.path_only, Some(b_branch));
        app.refresh_view_projection();
        let mut ids: Vec<NodeId> = Vec::new();
        app.display_map().for_each(|n| ids.push(n.id));
        assert_eq!(ids, vec![app.map.root.id, b_branch]);
        assert_eq!(app.image_viewer.as_ref().unwrap().src, "images/b.png");
        assert!(app.show_resources);
        app.clear_filter(&ctx);
        assert!(app.image_viewer.is_some() && app.show_resources);
        assert_eq!(app.path_only, Some(b_branch));
        // 再次应用过滤，用于核对切换标签后按 B 文档恢复过滤/隐藏状态。
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "star".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        app.exit_focus(&ctx);

        // 切到 A：A 没有 B 的媒体/过滤状态；不得串文档。
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.root.text, "A根");
        assert!(app.image_viewer.is_none());
        assert!(!app.show_resources);
        assert!(app.pending_cleanup.is_none());
        assert!(!app.filter.active && app.filter.conditions.is_empty());
        assert!(app.focus_root.is_none() && app.path_only.is_none());

        // 切回 B：媒体窗口与过滤按 B 恢复，但专注/仅路径/投影瞬态保持清理。
        app.switch_tab(1, &ctx);
        assert_eq!(app.map.root.text, "B根");
        assert_eq!(app.image_viewer.as_ref().unwrap().src, "images/b.png");
        assert!(app.show_resources);
        assert!(app.filter.active);
        assert_eq!(app.filter.matches, vec![b_branch]);
        assert!(app.focus_root.is_none() && app.path_only.is_none());
        assert!(app.view_projection.is_none() && app.view_projection_key.is_none());
        let ids: Vec<NodeId> = app
            .outline_visible_ids()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, vec![app.map.root.id, b_branch]);
        // 过滤/视图投影不改变图片查看与附件状态。
        app.clear_filter(&ctx);
        assert_eq!(app.image_viewer.as_ref().unwrap().src, "images/b.png");
        assert!(app.show_resources);
        app.refresh_view_projection();
        assert!(app.display_map().find(b_child).is_some());

        // 导入替换清空当前文档媒体窗口与过滤，预置的只读偏好仍保留。
        app.prefs.read_only = true;
        app.apply_imported_map(MindMap::with_root_text("替换根"));
        assert!(app.image_viewer.is_none());
        assert!(!app.show_resources);
        assert!(app.pending_cleanup.is_none());
        assert!(!app.filter.active && app.filter.conditions.is_empty());
        assert!(app.focus_root.is_none() && app.path_only.is_none());
        assert!(app.prefs.read_only);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t27_富文本标题支持局部字体列表链接并保存重开() {
        let ctx = Context::default();
        let mut app = test_app();
        let id = app.map.root.id;
        app.map.root.rich_html = Some(
            "<html><head><style>p{margin:0}</style></head><body><p>旧标题</p></body></html>".into(),
        );
        app.map.root.note = Some("备注不动".into());
        app.map.root.note_html =
            Some("<html><head></head><body><p>备注不动</p></body></html>".into());
        let markup = r##"<p><font face="SimSun">宋体字</font> <font color="#e53935">红</font> <b>粗</b><i>斜</i><u>下划</u><s>删除</s> <a href="https://example.com/?a=1&amp;b=2">链接</a></p><ol><li>第一项</li><li>第二项</li></ol><ul><li>要点</li></ul>"##;
        app.apply_rich_edit(id, markup, &ctx);
        let n = app.map.find(id).unwrap();
        let html = n.rich_html.clone().expect("应为富文本标题");
        assert!(html.contains("<style>p{margin:0}</style>"), "保留原 head");
        assert!(html.contains("<font face=\"SimSun\">宋体字</font>"));
        assert!(html.contains("<font color=\"#e53935\">红</font>"));
        assert!(html.contains("<a href=\"https://example.com/?a=1&amp;b=2\">链接</a>"));
        assert!(html.contains("<ol><li>第一项</li><li>第二项</li></ol>"));
        assert!(html.contains("<ul><li>要点</li></ul>"));

        // 编辑缓冲（预览）与保存后的标题使用同一套解析：局部字体、颜色、样式、链接、列表
        let doc = crate::rich::parse_html(&html);
        let preview_doc = crate::rich::parse_html(markup);
        assert_eq!(doc.blocks.len(), preview_doc.blocks.len());
        let crate::rich::RichBlock::Text { runs, .. } = &doc.blocks[0] else {
            panic!("首块应为文本");
        };
        assert_eq!(runs[0].style.family.as_deref(), Some("SimSun"));
        assert!(runs
            .iter()
            .any(|r| r.style.color == Some(eframe::egui::Color32::from_rgb(0xe5, 0x39, 0x35))));
        assert!(runs.iter().any(|r| r.style.bold));
        assert!(runs.iter().any(|r| r.style.italic));
        assert!(runs.iter().any(|r| r.style.underline));
        assert!(runs.iter().any(|r| r.style.strike));
        assert!(runs
            .iter()
            .any(|r| r.style.link.as_deref() == Some("https://example.com/?a=1&b=2")));
        assert!(doc.blocks.iter().any(|b| matches!(
            b,
            crate::rich::RichBlock::Text {
                number: Some(1),
                ..
            }
        )));
        assert!(doc.blocks.iter().any(|b| matches!(
            b,
            crate::rich::RichBlock::Text {
                number: Some(2),
                ..
            }
        )));
        assert!(doc.blocks.iter().any(|b| matches!(
            b,
            crate::rich::RichBlock::Text {
                bullet: true,
                number: None,
                ..
            }
        )));

        // TEXT 纯文本回退同步，备注不被触碰
        assert_eq!(n.text, crate::rich::html_to_plain(&html));
        assert!(n.text.contains("1. 第一项"));
        assert!(n.text.contains("2. 第二项"));
        assert!(n.text.contains("• 要点"));
        assert_eq!(n.note.as_deref(), Some("备注不动"));
        assert!(n.note_html.as_deref().unwrap().contains("<p>备注不动</p>"));

        // 保存为 .mm 再解析：富文本原文、纯文本回退与备注均保留
        let xml = mm::to_xml(&app.map).unwrap();
        assert!(xml.contains("<richcontent TYPE=\"NODE\">"));
        let reopened = mm::parse(xml.as_bytes()).unwrap();
        let rn = reopened.find(id).unwrap();
        assert_eq!(rn.rich_html.as_deref(), Some(html.as_str()));
        assert_eq!(rn.text, n.text);
        assert_eq!(rn.note.as_deref(), Some("备注不动"));
        // 供手工原版 FreeMind 重开验证（默认不写文件）
        if let Some(dir) = std::env::var_os("FREEMIND_T27_EMIT") {
            let _ = std::fs::create_dir_all(&dir);
            std::fs::write(PathBuf::from(dir).join("t27-richtext.mm"), xml.as_bytes()).unwrap();
        }
    }

    #[test]
    fn t27_未知片段与表格不被静默降级() {
        let ctx = Context::default();
        let mut app = test_app();
        let id = app.map.root.id;
        app.map.root.rich_html = Some(
            "<html><head><style>p{color:blue}</style></head><body><p>旧</p></body></html>".into(),
        );
        // 含自定义片段与表格：不能被解析器当作“无格式”而降级成纯文本
        app.apply_rich_edit(
            id,
            "<p><custom data-x=\"1\">片段</custom></p><table><tr><td>格</td><td>二</td></tr></table>",
            &ctx,
        );
        let n = app.map.find(id).unwrap();
        let html = n.rich_html.clone().expect("未知片段应保留 rich_html");
        assert!(html.contains("<custom data-x=\"1\">片段</custom>"));
        assert!(html.contains("<table><tr><td>格</td><td>二</td></tr></table>"));
        assert!(html.contains("<style>p{color:blue}</style>"));
        assert!(n.text.contains("片段"));
        assert!(n.text.contains("格 | 二"));

        // 只有未知片段、没有任何受支持样式时也不能静默删除
        app.apply_rich_edit(id, "<p><custom data-x=\"1\">只有未知</custom></p>", &ctx);
        let n = app.map.find(id).unwrap();
        let html = n.rich_html.clone().expect("仅未知片段时仍保留 rich_html");
        assert!(html.contains("<custom data-x=\"1\">只有未知</custom>"));
        assert_eq!(n.text, "只有未知");

        // 保存重开保留未知片段与 head
        let xml = mm::to_xml(&app.map).unwrap();
        let reopened = mm::parse(xml.as_bytes()).unwrap();
        let rn = reopened.find(id).unwrap();
        assert_eq!(rn.rich_html.as_deref(), Some(html.as_str()));
        assert_eq!(rn.text, "只有未知");
    }

    #[test]
    fn t28_备注常驻面板切换选区不串写且取消可恢复() {
        let ctx = Context::default();
        let mut app = test_app();
        let a = app.map.alloc_id();
        let b = app.map.alloc_id();
        app.map.root.children.push(Node::new(a, "甲"));
        app.map.root.children.push(Node::new(b, "乙"));
        let a_orig =
            "<html><head><style>p{color:red}</style></head><body><p>甲备注</p></body></html>";
        {
            let na = app.map.find_mut(a).unwrap();
            na.note = Some("甲备注".into());
            na.note_html = Some(a_orig.into());
            na.link = Some("https://example.com".into());
            na.rich_html =
                Some("<html><head></head><body><p><b>甲标题</b></p></body></html>".into());
        }
        app.map.find_mut(b).unwrap().note = Some("乙备注".into());

        // 在甲上编辑：草稿按节点 ID 绑定
        app.selected = Some(a);
        assert!(app.set_note_panel_draft(a, "<p>甲草稿</p>"));
        assert!(app.note_panel.has_dirty_for(&app.map));
        assert_eq!(app.note_panel_markup(a).as_deref(), Some("<p>甲草稿</p>"));

        // 切换选区到乙：甲草稿不串写到乙，乙显示自己的已保存备注
        app.selected = Some(b);
        assert_eq!(app.note_panel_markup(b).as_deref(), Some("乙备注"));
        assert_eq!(app.note_panel_markup(a).as_deref(), Some("<p>甲草稿</p>"));
        assert!(!app.note_panel_read_only(b));
        let undo_before = app.undo.len();
        // 在乙选区保存未修改内容：不写甲、不改乙、不产生撤销
        assert!(app.apply_note_panel_edit(b, "乙备注", &ctx));
        assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("乙备注"));
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("甲备注"));
        assert_eq!(
            app.note_panel.drafts.get(&a).map(|d| d.html.as_str()),
            Some("<p>甲草稿</p>")
        );
        assert_eq!(app.undo.len(), undo_before);

        // 纯文本备注在面板中改为富文本：生成 note_html，且不改标题
        assert!(app.set_note_panel_draft(b, "<p>乙新备注</p>"));
        assert!(app.apply_note_panel_edit(b, "<p>乙新备注</p>", &ctx));
        let nb = app.map.find(b).unwrap();
        assert_eq!(nb.note.as_deref(), Some("乙新备注"));
        assert!(nb.note_html.as_deref().unwrap().contains("<p>乙新备注</p>"));
        assert_eq!(nb.rich_html, None);
        // 清空正文即移除备注（note 与 note_html 同时清空）
        assert!(app.set_note_panel_draft(b, ""));
        assert!(app.apply_note_panel_edit(b, "", &ctx));
        let nb = app.map.find(b).unwrap();
        assert_eq!(nb.note, None);
        assert_eq!(nb.note_html, None);
        let undo_before = app.undo.len();

        // 切回甲：草稿恢复；取消可恢复已保存备注，节点不变
        app.selected = Some(a);
        assert_eq!(app.note_panel_markup(a).as_deref(), Some("<p>甲草稿</p>"));
        app.cancel_note_panel_edit(a, &ctx);
        assert_eq!(app.note_panel_markup(a).as_deref(), Some("<p>甲备注</p>"));
        assert!(!app.note_panel.has_dirty_for(&app.map));
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("甲备注"));
        assert_eq!(app.undo.len(), undo_before);

        // 保存富文本备注：保留 head、只更新 note/note_html，不触碰标题与链接
        assert!(app.set_note_panel_draft(a, "<p>甲新备注 <b>加粗</b></p>"));
        assert!(app.apply_note_panel_edit(a, "<p>甲新备注 <b>加粗</b></p>", &ctx));
        let na = app.map.find(a).unwrap();
        assert_eq!(na.note.as_deref(), Some("甲新备注 加粗"));
        let note_html = na.note_html.as_deref().unwrap();
        assert!(note_html.contains("<style>p{color:red}</style>"));
        assert!(note_html.contains("<body>"));
        assert!(note_html.contains("<p>甲新备注 <b>加粗</b></p>"));
        assert_eq!(na.link.as_deref(), Some("https://example.com"));
        assert!(na.rich_html.as_deref().unwrap().contains("<b>甲标题</b>"));
        assert_eq!(app.undo.len(), undo_before + 1);
        assert!(!app.note_panel.has_dirty_for(&app.map));

        // 保存重开往返
        let xml = mm::to_xml(&app.map).unwrap();
        let reopened = mm::parse(xml.as_bytes()).unwrap();
        let ra = reopened.find(a).unwrap();
        assert_eq!(ra.note.as_deref(), Some("甲新备注 加粗"));
        assert_eq!(ra.note_html.as_deref(), Some(note_html));
        assert_eq!(
            ra.rich_html.as_deref(),
            app.map.find(a).unwrap().rich_html.as_deref()
        );

        // 撤销恢复原备注
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("甲备注"));
        assert!(app
            .map
            .find(a)
            .unwrap()
            .note_html
            .as_deref()
            .unwrap()
            .contains("<p>甲备注</p>"));

        // 关闭/收起面板：丢弃未保存草稿，节点保持已保存内容
        app.prefs.show_notes_panel = true;
        assert!(app.set_note_panel_draft(a, "<p>未保存修改</p>"));
        app.close_notes_panel(&ctx);
        assert!(!app.prefs.show_notes_panel);
        assert!(!app.note_panel.has_dirty_for(&app.map));
        assert!(app.note_panel.drafts.is_empty());
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("甲备注"));
        assert_eq!(
            app.note_panel_markup(a).as_deref(),
            app.note_panel_source(a).as_deref()
        );

        // 原「编辑备注 / 链接」弹窗保留，与常驻面板互斥
        app.selected = Some(a);
        app.open_note_editor(&ctx);
        assert!(app.note_editor.is_some());
        assert!(app.rich_editor.is_none());
        app.note_editor = None;
    }

    #[test]
    fn t28_复杂表格只读且简单表格富文本备注可保存重开() {
        let ctx = Context::default();
        let mut app = test_app();
        let id = app.map.root.id;
        app.map.root.rich_html =
            Some("<html><head></head><body><p><b>标题</b></p></body></html>".into());
        let complex = "<html><head></head><body><table><tr><td colspan=\"2\">合并</td></tr></table></body></html>";
        app.map.root.note = Some("合并".into());
        app.map.root.note_html = Some(complex.into());
        assert!(app.note_panel_read_only(id));
        // 复杂表格：拒绝写入草稿与保存，不产生撤销，节点内容不变
        assert!(!app.set_note_panel_draft(id, "<p>尝试修改</p>"));
        assert!(app.note_panel.drafts.is_empty());
        let undo_before = app.undo.len();
        assert!(!app.apply_note_panel_edit(id, "<p>尝试修改</p>", &ctx));
        assert_eq!(app.map.root.note.as_deref(), Some("合并"));
        assert_eq!(app.map.root.note_html.as_deref(), Some(complex));
        assert_eq!(app.undo.len(), undo_before);
        // 复杂表格的嵌套段落/合并单元格也被识别
        app.map.root.note_html = Some(
            "<html><body><table><tr><td><table><tr><td>嵌套</td></tr></table></td></tr></table></body></html>"
                .into(),
        );
        app.map.root.note = Some("嵌套".into());
        assert!(app.note_panel_read_only(id));
        assert!(!app.apply_note_panel_edit(id, "<table><tr><td>嵌套</td></tr></table>", &ctx));

        // 简单表格：可编辑、预览可测量，保存重开保留表格与纯文本显示
        app.map.root.note = Some("旧".into());
        app.map.root.note_html = Some("<html><head></head><body><p>旧</p></body></html>".into());
        assert!(!app.note_panel_read_only(id));
        let table = "<table><tr><td>甲</td><td>乙</td></tr><tr><td>丙</td><td>丁</td></tr></table>";
        assert!(app.set_note_panel_draft(id, table));
        assert!(app.note_panel.has_dirty_for(&app.map));
        assert!(app.apply_note_panel_edit(id, table, &ctx));
        let n = app.map.find(id).unwrap();
        let note_html = n.note_html.as_deref().unwrap();
        assert!(note_html.contains(table));
        // mm 备注纯文本按表格行分段、同行单元格直接相连
        assert_eq!(n.note.as_deref(), Some("甲乙\n丙丁"));
        assert!(n.rich_html.as_deref().unwrap().contains("<b>标题</b>"));
        let doc = crate::rich::parse_html(note_html);
        assert!(doc
            .blocks
            .iter()
            .any(|b| matches!(b, crate::rich::RichBlock::Table { complex: false, .. })));
        let xml = mm::to_xml(&app.map).unwrap();
        let reopened = mm::parse(xml.as_bytes()).unwrap();
        let rn = reopened.find(id).unwrap();
        assert_eq!(rn.note_html.as_deref(), Some(note_html));
        assert_eq!(rn.note.as_deref(), Some("甲乙\n丙丁"));
        assert_eq!(rn.rich_html, n.rich_html);
        // 供手工原版 FreeMind 重开验证（默认不写文件）
        if let Some(dir) = std::env::var_os("FREEMIND_T28_EMIT") {
            let _ = std::fs::create_dir_all(&dir);
            std::fs::write(PathBuf::from(dir).join("t28-table-note.mm"), xml.as_bytes()).unwrap();
        }
    }

    #[test]
    fn t28_常驻备注面板偏好往返() {
        let mut prefs = AppPrefs::default();
        assert!(!prefs.show_notes_panel);
        prefs.show_notes_panel = true;
        let text = prefs.to_text();
        assert!(text.contains("show_notes_panel=true"));
        assert!(AppPrefs::from_text(&text).show_notes_panel);
        prefs.show_notes_panel = false;
        assert!(!AppPrefs::from_text(&prefs.to_text()).show_notes_panel);
    }

    #[test]
    fn t28_常驻备注面板与富文本编辑器界面冒烟() {
        let ctx = Context::default();
        let mut app = test_app();
        let id = app.map.root.id;
        app.map.root.text = "根标题".into();
        app.map.root.note = Some("甲乙\n丙丁".into());
        app.map.root.note_html = Some(
            "<html><head></head><body><p><font face=\"SimSun\">备注</font></p><table><tr><td>甲</td><td>乙</td></tr><tr><td>丙</td><td>丁</td></tr></table></body></html>"
                .into(),
        );
        app.map.root.rich_html = Some(
            "<html><head></head><body><p><font face=\"KaiTi\">标题</font> <b>粗</b> <a href=\"https://example.com/?a=1&amp;b=2\">链接</a></p><ol><li>第一</li></ol></body></html>"
                .into(),
        );
        app.prefs.show_notes_panel = true;
        app.selected = Some(id);
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 760.0))),
            ..Default::default()
        };
        // 两帧：首帧初始化字体，第二帧完成备注面板、工具栏与表格预览布局
        let _ = ctx.run(input(), |ctx| app.notes_panel(ctx));
        let second = ctx.run(input(), |ctx| app.notes_panel(ctx));
        assert!(!second.shapes.is_empty(), "备注面板应产生绘制内容");
        assert!(!app.note_panel_read_only(id));
        assert!(app.note_panel.drafts.is_empty());

        // 富文本编辑器窗口冒烟：新工具栏、预览中的表格/局部字体与链接
        app.open_rich_editor(id, &ctx);
        assert!(app.rich_editor.is_some());
        let _ = ctx.run(input(), |ctx| app.show_windows(ctx));
        let third = ctx.run(input(), |ctx| app.show_windows(ctx));
        assert!(!third.shapes.is_empty(), "富文本编辑器应产生绘制内容");
        assert!(app.rich_editor.is_some());
        app.rich_editor = None;
        // 复杂表格只读提示界面冒烟：不崩溃、不写草稿
        app.map.root.note_html = Some(
            "<html><body><table><tr><td colspan=\"2\">合并</td></tr></table></body></html>".into(),
        );
        app.map.root.note = Some("合并".into());
        let _ = ctx.run(input(), |ctx| app.notes_panel(ctx));
        let fourth = ctx.run(input(), |ctx| app.notes_panel(ctx));
        assert!(!fourth.shapes.is_empty());
        assert!(app.note_panel_read_only(id));
        assert!(app.note_panel.drafts.is_empty());
    }

    #[test]
    fn t28_标签页新建与会话隔离备注草稿() {
        let ctx = Context::default();
        let dir = tabs_dir("rich-notes-isolation");
        let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
        let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
        let session = dir.join("session.json");
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(session.clone());

        // 标签页 A：节点带备注与未保存的常驻备注草稿
        app.open_path_with_backup(&a, &ctx);
        let a1 = app.map.root.children[0].id;
        {
            let node = app.map.find_mut(a1).unwrap();
            node.note = Some("A一旧备注".into());
            node.note_html = Some("<html><body><p>A一旧备注</p></body></html>".into());
        }
        app.select_only(a1);
        assert!(app.set_note_panel_draft(a1, "<p>A 草稿</p>"));
        assert!(app.note_panel.has_dirty_for(&app.map));

        // 打开 B（新标签页）：B 不继承 A 的备注草稿
        app.open_path_with_backup(&b, &ctx);
        assert_eq!(app.tabs.entries.len(), 2);
        assert!(
            app.note_panel.drafts.is_empty(),
            "新打开的标签页不应继承上一张图的备注草稿"
        );
        assert!(!app.note_panel.has_dirty_for(&app.map));
        let b1 = app.map.root.children[0].id;
        app.map.find_mut(b1).unwrap().note = Some("B一旧备注".into());
        app.select_only(b1);
        assert!(app.set_note_panel_draft(b1, "<p>B 草稿</p>"));

        // 切回 A：草稿按标签页隔离保存/恢复（即使两个文档的节点 id 相同）
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.root.text, "A根");
        assert_eq!(app.note_panel.drafts.len(), 1);
        assert_eq!(app.note_panel_markup(a1).as_deref(), Some("<p>A 草稿</p>"));
        assert_eq!(
            app.map.find(a1).unwrap().note.as_deref(),
            Some("A一旧备注"),
            "仅编辑草稿不应改写文档"
        );

        // 在 B 保存自己的草稿：A 的草稿与备注不受影响
        app.switch_tab(1, &ctx);
        assert_eq!(app.note_panel_markup(b1).as_deref(), Some("<p>B 草稿</p>"));
        assert!(app.apply_note_panel_edit(b1, "<p>B 草稿</p>", &ctx));
        assert_eq!(app.map.find(b1).unwrap().note.as_deref(), Some("B 草稿"));
        assert!(!app.note_panel.has_dirty_for(&app.map));
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.find(a1).unwrap().note.as_deref(), Some("A一旧备注"));
        assert_eq!(app.note_panel_markup(a1).as_deref(), Some("<p>A 草稿</p>"));
        assert!(app.note_panel.has_dirty_for(&app.map));

        // 新建标签页：新文档无草稿；旧标签页 A 的草稿仍保留
        let old_tabs = app.tabs.entries.len();
        app.action_new(&ctx);
        assert_eq!(app.tabs.entries.len(), old_tabs + 1);
        assert!(app.note_panel.drafts.is_empty());
        assert!(app.note_panel_markup(app.map.root.id).is_some());
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.root.text, "A根");
        assert_eq!(app.note_panel_markup(a1).as_deref(), Some("<p>A 草稿</p>"));

        // 会话保存与恢复：只恢复文档/视图，不把旧备注草稿带入恢复后的标签页
        app.save_session();
        drop(app);
        let mut restored = test_app();
        restored.backup_root = Some(dir.join("backups"));
        restored.tabs.session_path_override = Some(session);
        assert!(restored.restore_session(&ctx));
        assert!(restored.note_panel.drafts.is_empty());
        for i in 0..restored.tabs.entries.len() {
            restored.switch_tab(i, &ctx);
            assert!(
                restored.note_panel.drafts.is_empty(),
                "会话恢复后标签页 {i} 不应携带旧备注草稿"
            );
            assert!(!restored.note_panel.has_dirty_for(&restored.map));
        }
    }

    #[test]
    fn t28_导入确认替换清理草稿而取消保留() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        app.map.root.note = Some("原备注".into());
        app.map.root.note_html = Some("<html><body><p>原备注</p></body></html>".into());
        app.select_only(root);
        assert!(app.set_note_panel_draft(root, "<p>未保存备注草稿</p>"));
        assert!(app.replace_blocked(), "存在脏备注草稿时应阻止替换");

        // T52 目录树导入：预览与取消不改图、保留草稿
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t28-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let import_root = base.join("root");
        std::fs::create_dir_all(import_root.join("a")).unwrap();
        std::fs::write(import_root.join("a").join("x.txt"), "x").unwrap();
        app.open_dir_import(import_root.clone(), &ctx);
        assert!(app.dir_import_dialog(&ctx).is_some());
        assert!(app.note_panel.has_dirty_for(&app.map));
        app.cancel_dir_import(&ctx);
        assert!(app.dir_import_dialog(&ctx).is_none());
        assert!(app.note_panel.has_dirty_for(&app.map));
        assert_eq!(
            app.note_panel_markup(root).as_deref(),
            Some("<p>未保存备注草稿</p>")
        );
        assert_eq!(app.map.root.note.as_deref(), Some("原备注"));

        // T52 编码失败：挂起与取消都不改图、不丢草稿
        app.start_text_import(
            PathBuf::from("坏.txt"),
            vec![b'a', 0xFF, b'\n'],
            ImportKind::Txt,
            &ctx,
        );
        assert!(app.pending_text_decode(&ctx).is_some());
        assert!(app.note_panel.has_dirty_for(&app.map));
        app.cancel_pending_text_decode(&ctx);
        assert!(app.pending_text_decode(&ctx).is_none());
        assert!(app.note_panel.has_dirty_for(&app.map));
        assert_eq!(app.map.root.note.as_deref(), Some("原备注"));

        // 确认目录树导入（替换当前图）：旧文档备注草稿必须清空
        app.open_dir_import(import_root.clone(), &ctx);
        app.confirm_dir_import(&ctx);
        assert!(app.dir_import_dialog(&ctx).is_none());
        assert!(
            app.note_panel.drafts.is_empty(),
            "导入替换后不应保留旧文档的备注草稿"
        );
        assert!(!app.note_panel.has_dirty_for(&app.map));
        assert_eq!(app.map.root.text, "root");
        assert!(!app.replace_blocked());
        let imported_root = app.map.root.id;
        assert_eq!(app.note_panel_markup(imported_root).as_deref(), Some(""));

        // T54 XMind：打开/预览/取消保留当前文档草稿；确认替换后清空草稿
        app.map.find_mut(imported_root).unwrap().note = Some("导入后备注".into());
        assert!(app.set_note_panel_draft(imported_root, "<p>XMind 前草稿</p>"));
        let b64 = "UEsDBBQAAAAAAAAAIVhlvKIAIQEAACEBAAAMAAAAY29udGVudC5qc29uW3siaWQiOiJzMSIsImNsYXNzIjoic2hlZXQiLCJ0aXRsZSI6IueUsueUu+W4gyIsInJvb3RUb3BpYyI6eyJpZCI6InIxIiwiY2xhc3MiOiJ0b3BpYyIsInRpdGxlIjoi5qC555SyIiwiY2hpbGRyZW4iOnsiYXR0YWNoZWQiOlt7ImlkIjoiYzEiLCJ0aXRsZSI6IuWtkOeUsiJ9XX19fSx7ImlkIjoiczIiLCJjbGFzcyI6InNoZWV0IiwidGl0bGUiOiLkuZnnlLvluIMiLCJyb290VG9waWMiOnsiaWQiOiJyMiIsImNsYXNzIjoidG9waWMiLCJ0aXRsZSI6IuagueS5mSIsImxhYmVscyI6WyLmoIfnrb7kuIAiXX19XVBLAQIUABQAAAAAAAAAIVhlvKIAIQEAACEBAAAMAAAAAAAAAAAAAACAAQAAAABjb250ZW50Lmpzb25QSwUGAAAAAAEAAQA6AAAASwEAAAAA";
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        app.start_xmind_import(PathBuf::from("示例.xmind"), bytes.clone(), &ctx);
        assert!(app.xmind_dialog(&ctx).is_some());
        app.preview_xmind_sheet(&ctx);
        assert!(app.note_panel.has_dirty_for(&app.map));
        app.cancel_xmind_import(&ctx);
        assert!(app.xmind_dialog(&ctx).is_none());
        assert!(app.note_panel.has_dirty_for(&app.map));
        assert_eq!(
            app.note_panel_markup(imported_root).as_deref(),
            Some("<p>XMind 前草稿</p>")
        );
        assert_eq!(app.map.root.text, "root");
        app.start_xmind_import(PathBuf::from("示例.xmind"), bytes, &ctx);
        app.preview_xmind_sheet(&ctx);
        app.confirm_xmind_import(&ctx);
        assert!(app.xmind_dialog(&ctx).is_none());
        assert!(app.note_panel.drafts.is_empty());
        assert!(!app.note_panel.has_dirty_for(&app.map));
        assert_eq!(app.map.root.text, "根甲");
        assert!(!app.replace_blocked());

        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn t28_备注保存更新时间过滤搜索与导出() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "富文本标题", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        const OLD_CREATED: &str = "1000000000";
        const OLD_MODIFIED: &str = "1000000000000";
        for id in [root, a, b] {
            let node = app.map.find_mut(id).unwrap();
            node.created = Some(OLD_CREATED.to_string());
            node.modified = Some(OLD_MODIFIED.to_string());
        }
        {
            let node = app.map.find_mut(a).unwrap();
            node.note = Some("旧备注".into());
            node.note_html = Some("<html><body><p>旧备注</p></body></html>".into());
            node.rich_html = Some(
                "<html><body><p><font face=\"SimSun\">富文本</font> <b>标题</b></p><table><tr><td>格甲</td><td>格乙</td></tr></table></body></html>"
                    .into(),
            );
        }
        app.map.find_mut(b).unwrap().icons.push("idea".into());
        app.time_baseline = app.map.clone();

        // 搜索刷新：保存备注前查不到草稿文本，保存后命中
        app.open_search();
        app.search.query = "新备注".into();
        app.refresh_search(false);
        assert!(app.search.matches.is_empty());
        app.select_only(a);
        assert!(app.set_note_panel_draft(a, "<p>新备注</p>"));
        assert!(app.replace_blocked(), "脏备注草稿应阻止搜索替换");
        let undo_before = app.undo.len();
        assert!(app.apply_note_panel_edit(a, "<p>新备注</p>", &ctx));
        assert!(!app.note_panel.has_dirty_for(&app.map));
        assert_eq!(app.undo.len(), undo_before + 1);
        assert!(app.dirty);
        // T41：只更新被编辑节点 A 的 MODIFIED，CREATED 与其它节点时间不变
        let a_modified = app.map.find(a).unwrap().modified.clone().unwrap();
        assert_ne!(a_modified, OLD_MODIFIED);
        assert!(crate::model::parse_node_timestamp(&a_modified).unwrap() > 1_000_000_000_000);
        assert_eq!(
            app.map.find(a).unwrap().created.as_deref(),
            Some(OLD_CREATED)
        );
        assert_eq!(
            app.map.find(root).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED)
        );
        assert_eq!(
            app.map.find(b).unwrap().modified.as_deref(),
            Some(OLD_MODIFIED)
        );
        // 搜索随文档变更刷新并命中新备注
        assert_eq!(app.search.matches, vec![a]);
        assert!(!app.replace_blocked());

        // T23：过滤匹配随备注保存后的时间戳变化刷新
        app.close_search();
        for id in [root, a, b] {
            app.map.find_mut(id).unwrap().modified = Some(OLD_MODIFIED.to_string());
        }
        app.time_baseline = app.map.clone();
        app.filter.conditions = vec![FilterCondition::Time {
            field: crate::model::FilterTimeField::Modified,
            op: crate::model::FilterTimeOp::WithinDays,
            days: 1,
        }];
        assert_eq!(app.apply_filter(&ctx), 0);
        assert!(app.filter.active);
        assert!(app.map.find(a).unwrap().filter_hidden);
        assert!(app.set_note_panel_draft(a, "<p>再改备注</p>"));
        let undo_before = app.undo.len();
        assert!(app.apply_note_panel_edit(a, "<p>再改备注</p>", &ctx));
        assert_eq!(app.undo.len(), undo_before + 1);
        assert_eq!(app.filter.matches, vec![a]);
        assert!(!app.map.find(a).unwrap().filter_hidden);

        // 取消/收起草稿不写入文档、不更新时间、不产生撤销
        let a_modified = app.map.find(a).unwrap().modified.clone();
        let undo_len = app.undo.len();
        assert!(app.set_note_panel_draft(a, "<p>不保存的修改</p>"));
        app.cancel_note_panel_edit(a, &ctx);
        assert_eq!(app.map.find(a).unwrap().modified, a_modified);
        assert_eq!(app.undo.len(), undo_len);
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("再改备注"));
        assert!(app.set_note_panel_draft(a, "<p>灰掉不保存</p>"));
        app.close_notes_panel(&ctx);
        assert_eq!(app.map.find(a).unwrap().modified, a_modified);
        assert_eq!(app.undo.len(), undo_len);
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("再改备注"));

        // T23 + T55/T56：过滤隐藏富文本/表格节点时，SVG/PNG 离屏导出仍包含该节点与最新备注
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert!(app.filter.active);
        assert_eq!(app.filter.matches, vec![b]);
        assert!(app.map.find(a).unwrap().filter_hidden);
        let mut svg_state = ExportDialogState::new(ExportKind::Svg);
        svg_state.include_notes = true;
        let svg = String::from_utf8(app.export_dialog_bytes(&svg_state, None).unwrap()).unwrap();
        for needle in [
            "富文本",
            "标题",
            "格甲",
            "格乙",
            "font-family=\"SimSun\"",
            "再改备注",
        ] {
            assert!(svg.contains(needle), "SVG 导出缺少：{needle}");
        }
        assert!(
            app.map.find(a).unwrap().filter_hidden,
            "导出不能改变过滤隐藏视图"
        );
        let mut png_state = ExportDialogState::new(ExportKind::Png);
        png_state.width_px = Some(640);
        png_state.include_notes = true;
        let png = app.export_dialog_bytes(&png_state, None).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(png.len() > 1024);
        // T56：JPEG 离屏导出同样包含富文本标题/表格/备注且不改文档状态。
        let mut jpeg_state = ExportDialogState::new(ExportKind::Jpeg);
        jpeg_state.width_px = Some(640);
        jpeg_state.include_notes = true;
        let jpeg = app.export_dialog_bytes(&jpeg_state, None).unwrap();
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        assert!(jpeg.len() > 1024);
        // 导出与过滤/取消均不更新时间或撤销栈
        assert_eq!(app.map.find(a).unwrap().modified, a_modified);
        assert_eq!(app.undo.len(), undo_len);
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("再改备注"));
        app.clear_filter(&ctx);
        assert!(!app.map.find(a).unwrap().filter_hidden);
        assert!(app.map.find(a).unwrap().rich_html.is_some());
        assert!(app.map.find(a).unwrap().note_html.is_some());
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("再改备注"));
    }

    #[test]
    fn t28_备注图片与暂存资源随保存改写且清理不误删() {
        let ctx = Context::default();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t28-media-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("images")).unwrap();
        let png = test_png(4, 4, [9, 8, 7, 255]);
        std::fs::write(dir.join("images/unused.png"), &png).unwrap();
        let mut app = test_app();
        let root = app.map.root.id;
        // T29：未命名文档暂存图片，备注中引用暂存 token
        let token = app.stage_image_bytes("note.png", png.clone()).unwrap();
        assert!(crate::media::is_pending_image(&token));
        app.map.root.note = Some("旧备注".into());
        app.map.root.note_html = Some(format!(
            "<html><head></head><body><p>旧备注</p><img src=\"{token}\"/></body></html>"
        ));
        app.select_only(root);
        let draft = format!("<p>面板新备注</p><img src=\"{token}\"/>");
        assert!(app.set_note_panel_draft(root, &draft));
        assert!(app.note_panel.has_dirty_for(&app.map));
        // T30：图片查看属于当前文档，备注草稿操作不会清掉它
        app.open_image_viewer("images/note.png", Some(root));
        assert!(app.image_viewer.is_some());

        // 保存：暂存 token 写入 images/，并同步改写地图备注与备注草稿里的引用
        assert!(app.save_as_path(&dir.join("saved.mm"), &ctx));
        let note_html = app.map.find(root).unwrap().note_html.clone().unwrap();
        assert!(!note_html.contains(crate::media::PENDING_PREFIX));
        assert!(note_html.contains("images/note.png"), "{note_html}");
        let draft_after = app.note_panel.drafts.get(&root).unwrap().html.clone();
        assert!(!draft_after.contains(crate::media::PENDING_PREFIX));
        assert!(draft_after.contains("images/note.png"));
        assert!(app.image_viewer.is_some());

        // 用改写后的草稿保存备注：保留图片引用、更新纯文本并可撤销
        let undo_before = app.undo.len();
        assert!(app.apply_note_panel_edit(root, &draft_after, &ctx));
        assert_eq!(app.undo.len(), undo_before + 1);
        let node = app.map.find(root).unwrap();
        assert_eq!(node.note.as_deref(), Some("面板新备注"));
        assert!(node
            .note_html
            .as_deref()
            .unwrap()
            .contains("images/note.png"));
        assert!(node.rich_html.is_none());

        // 再次另存并重开：备注图片被引用，未引用图片只出现在清理列表（T31）
        app.dirty = true;
        assert!(app.save_as_path(&dir.join("saved2.mm"), &ctx));
        let reopened = mm::parse(&std::fs::read(dir.join("saved2.mm")).unwrap()).unwrap();
        let refs = crate::media::collect_image_srcs(&reopened);
        assert!(refs.iter().any(|s| s.ends_with("note.png")), "{refs:?}");
        let unused = crate::media::scan_unused_images(&reopened, &dir).unwrap();
        assert!(unused.iter().any(|f| f.name == "unused.png"));
        assert!(
            !unused.iter().any(|f| f.name == "note.png"),
            "备注引用的图片不应列为未引用"
        );

        // 新建/替换文档时备注草稿与图片查看窗口清空
        app.reset_transient_state();
        assert!(app.note_panel.drafts.is_empty());
        assert!(app.image_viewer.is_none());
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t28_只读阻止备注与富文本编辑而查看导航可用() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        {
            let node = app.map.find_mut(a).unwrap();
            node.note = Some("A旧备注".into());
            node.note_html = Some(
                "<html><body><p>A旧备注</p><table><tr><td>格</td></tr></table></body></html>"
                    .into(),
            );
            node.rich_html = Some("<html><body><p><b>A标题</b></p></body></html>".into());
        }
        app.select_only(a);
        // 只读开启前有未保存草稿：toggle 进入只读时取消并丢弃草稿，原树不变。
        assert!(app.set_note_panel_draft(a, "<p>只读前草稿</p>"));
        assert!(app.note_panel.has_dirty_for(&app.map));
        let before = mm::to_xml(&app.map).unwrap();
        let undo_before = app.undo.len();
        app.toggle_read_only(&ctx);
        assert!(app.prefs.read_only);
        assert!(app.note_panel.drafts.is_empty());
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert_eq!(app.undo.len(), undo_before);

        // 只读：备注/富文本的草稿、保存、弹窗、批量备注与图片暂存全部被阻止
        assert!(app.note_panel_read_only(a));
        assert_eq!(
            app.note_panel_markup(a).as_deref(),
            Some("<p>A旧备注</p><table><tr><td>格</td></tr></table>")
        );
        assert!(!app.set_note_panel_draft(a, "<p>只读修改</p>"));
        assert!(!app.apply_note_panel_edit(a, "<p>只读修改</p>", &ctx));
        assert!(app.status.contains("只读"));
        assert!(!app.set_note_panel_draft(a, "<a href=\"https://example.com\">链接</a>"));
        assert!(!app.set_note_panel_draft(a, "<ul><li>列表</li></ul>"));
        app.open_note_editor(&ctx);
        assert!(app.note_editor.is_none());
        app.open_rich_editor(a, &ctx);
        assert!(app.rich_editor.is_none());
        app.edit_node(a, &ctx);
        assert!(app.editing.is_none());
        app.outline_begin_edit(a, &ctx);
        assert!(app.editing.is_none());
        app.apply_rich_edit(a, "<p><i>新标题</i></p>", &ctx);
        assert!(!app.apply_batch_note(&[a, b], "批量备注", &ctx));
        assert!(app
            .stage_image_bytes("readonly.png", vec![1, 2, 3, 4])
            .is_err());
        assert!(app.rich_image_src(Path::new("readonly.png")).is_err());
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert_eq!(app.undo.len(), undo_before);
        assert!(app
            .map
            .find(a)
            .unwrap()
            .rich_html
            .as_deref()
            .unwrap()
            .contains("A标题"));
        // T47：只读同样阻止 T32/T35/T36 的样式、字体、云框、连线与图标写入。
        let style_before = mm::to_xml(&app.map).unwrap();
        app.update_node_look(a, "只读样式", &ctx, |n| {
            n.style = Some("bubble".into());
            n.background = Some("#ff0000".into());
        });
        app.set_node_background(a, Some("#00ff00"), &ctx);
        app.set_node_color(a, Some("#0000ff"), &ctx);
        app.set_node_cloud(a, Some("#123456".into()), &ctx);
        app.update_node_font(a, |f| f.bold = true, &ctx);
        app.clear_node_font(a, &ctx);
        app.update_node_edge(a, |e| e.color = Some("#111111".into()), &ctx);
        app.clear_node_edge(a, &ctx);
        app.toggle_node_icon(a, "idea", &ctx);
        app.remove_node_icon_at(a, 0, &ctx);
        app.move_node_icon(a, 0, 1, &ctx);
        app.clear_node_icons(a, &ctx);
        app.reset_node_appearance(a, &ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), style_before);
        assert_eq!(app.undo.len(), undo_before);

        // 只读下仍允许查看、选择、搜索、专注与切换大纲/过滤。
        app.select_only(b);
        app.toggle_select_node(a);
        assert_eq!(app.selected_ids().len(), 2);
        app.open_search();
        app.search.query = "A旧备注".into();
        app.refresh_search(false);
        assert!(app.search.matches.contains(&a));
        app.close_search();
        app.select_only(a);
        app.enter_focus(&ctx);
        assert_eq!(app.focus_root, Some(a));
        app.exit_focus(&ctx);
        assert!(app.focus_root.is_none());
        app.set_outline_mode(true, &ctx);
        assert!(app.outline_mode);
        app.set_outline_mode(false, &ctx);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);

        // 关闭只读恢复写入能力。
        app.toggle_read_only(&ctx);
        assert!(!app.prefs.read_only);
        assert!(!app.note_panel_read_only(a));
        assert!(app.set_note_panel_draft(a, "<p>解锁后备注</p>"));
        assert!(app.apply_note_panel_edit(a, "<p>解锁后备注</p>", &ctx));
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("解锁后备注"));
    }

    #[test]
    fn t28_大纲专注过滤切换保留草稿且不串写() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        {
            let na = app.map.find_mut(a).unwrap();
            na.note = Some("A旧备注".into());
            na.note_html = Some("<html><body><p>A旧备注</p></body></html>".into());
            let na1 = app.map.find_mut(a1).unwrap();
            na1.note = Some("A1旧备注".into());
            na1.note_html = Some("<html><body><p>A1旧备注</p></body></html>".into());
            let nb = app.map.find_mut(b).unwrap();
            nb.note = Some("B旧备注".into());
            nb.note_html = Some("<html><body><p>B旧备注</p></body></html>".into());
            nb.icons.push("idea".into());
        }
        // A1 上编辑草稿，随后进入 T48 独占大纲并切换到大纲行 B。
        app.select_only(a1);
        assert!(app.set_note_panel_draft(a1, "<p>A1 大纲草稿</p>"));
        app.set_outline_mode(true, &ctx);
        assert!(app.outline_mode);
        assert_eq!(
            app.note_panel_markup(a1).as_deref(),
            Some("<p>A1 大纲草稿</p>")
        );
        app.select_only(b);
        assert_eq!(app.note_panel_markup(b).as_deref(), Some("<p>B旧备注</p>"));
        assert_eq!(
            app.note_panel_markup(a1).as_deref(),
            Some("<p>A1 大纲草稿</p>")
        );
        // 大纲行内改名 B 不应影响 A1 草稿或备注。
        app.outline_begin_edit(b, &ctx);
        assert!(app.editing.is_some());
        app.editing.as_mut().unwrap().buf = "B改".into();
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(b).unwrap().text, "B改");
        assert_eq!(app.map.find(a1).unwrap().note.as_deref(), Some("A1旧备注"));
        assert_eq!(
            app.note_panel_markup(a1).as_deref(),
            Some("<p>A1 大纲草稿</p>")
        );
        // 在 B 选区保存备注只写 B；A1 草稿仍绑定 A1。
        assert!(app.apply_note_panel_edit(b, "<p>B 新备注</p>", &ctx));
        assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("B 新备注"));
        assert_eq!(app.map.find(a1).unwrap().note.as_deref(), Some("A1旧备注"));
        assert_eq!(
            app.note_panel_markup(a1).as_deref(),
            Some("<p>A1 大纲草稿</p>")
        );
        // 退出独占大纲后草稿仍在并可正常保存。
        app.set_outline_mode(false, &ctx);
        assert!(!app.outline_mode);
        app.select_only(a1);
        assert_eq!(
            app.note_panel_markup(a1).as_deref(),
            Some("<p>A1 大纲草稿</p>")
        );
        assert!(app.apply_note_panel_edit(a1, "<p>A1 大纲草稿</p>", &ctx));
        assert_eq!(
            app.map.find(a1).unwrap().note.as_deref(),
            Some("A1 大纲草稿")
        );

        // T46 仅显示路径：投影变化不丢草稿、不写隐藏节点。
        assert!(app.set_note_panel_draft(b, "<p>B 路径草稿</p>"));
        app.select_only(b);
        app.show_only_path_cmd(&ctx);
        assert_eq!(app.path_only, Some(b));
        assert_eq!(
            app.note_panel_markup(a1).as_deref(),
            Some("<p>A1 大纲草稿</p>")
        );
        assert_eq!(
            app.note_panel_markup(b).as_deref(),
            Some("<p>B 路径草稿</p>")
        );
        assert_eq!(
            app.map.find(a1).unwrap().note.as_deref(),
            Some("A1 大纲草稿")
        );
        app.restore_fold_state_cmd(&ctx);
        assert!(app.path_only.is_none());
        assert!(app.note_panel.has_dirty_for(&app.map));
        // T47 专注：同样保留草稿且不改备注。
        app.select_only(a);
        app.enter_focus(&ctx);
        assert_eq!(app.focus_root, Some(a));
        assert_eq!(
            app.note_panel_markup(b).as_deref(),
            Some("<p>B 路径草稿</p>")
        );
        assert_eq!(
            app.note_panel_markup(a1).as_deref(),
            Some("<p>A1 大纲草稿</p>")
        );
        app.exit_focus(&ctx);
        assert!(app.focus_root.is_none());
        // T23 过滤：A/A1 被隐藏、选区清空，但草稿保留；切到 B 保存不误写 A1。
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.filter.matches, vec![b]);
        assert!(app.map.find(a1).unwrap().filter_hidden);
        assert_eq!(
            app.note_panel_markup(a1).as_deref(),
            Some("<p>A1 大纲草稿</p>")
        );
        assert_eq!(
            app.map.find(a1).unwrap().note.as_deref(),
            Some("A1 大纲草稿")
        );
        app.select_only(b);
        assert!(app.apply_note_panel_edit(b, "<p>B 路径草稿</p>", &ctx));
        assert_eq!(app.map.find(b).unwrap().note.as_deref(), Some("B 路径草稿"));
        assert_eq!(
            app.map.find(a1).unwrap().note.as_deref(),
            Some("A1 大纲草稿")
        );
        assert_eq!(
            app.note_panel_markup(a1).as_deref(),
            Some("<p>A1 大纲草稿</p>")
        );
        // 清除过滤后草稿恢复并可在选区确认保存。
        app.clear_filter(&ctx);
        assert!(!app.map.find(a1).unwrap().filter_hidden);
        app.select_only(a1);
        assert_eq!(
            app.note_panel_markup(a1).as_deref(),
            Some("<p>A1 大纲草稿</p>")
        );
        assert!(app.apply_note_panel_edit(a1, "<p>A1 大纲草稿</p>", &ctx));
        assert_eq!(
            app.map.find(a1).unwrap().note.as_deref(),
            Some("A1 大纲草稿")
        );
        // T49 批量备注写入节点时，作废该节点的旧备注草稿，避免旧草稿之后覆盖批量结果。
        app.select_only(a);
        assert!(app.set_note_panel_draft(a, "<p>批量前草稿</p>"));
        assert!(app.apply_batch_note(&[a], "批量新备注", &ctx));
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("批量新备注"));
        assert!(!app.note_panel.drafts.contains_key(&a));
    }

    #[test]
    fn t27_t28_外观字段未知属性与富文本备注共存往返() {
        use crate::model::{EdgeStyle, ExtraXml, FilterColorField, NodeFont};
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let old_note = "<html><head></head><body><p>旧备注</p></body></html>";
        {
            let n = app.map.find_mut(a).unwrap();
            n.text = "旧标题".into();
            n.style = Some("bubble".into());
            n.color = Some("#112233".into());
            n.background = Some("#eef2ff".into());
            n.max_width = Some(160.0);
            n.wrap = Some(false);
            n.padding_x = Some(18.0);
            n.padding_y = Some(9.0);
            n.border_color = Some("#ff0000".into());
            n.border_width = Some(2.5);
            n.border_dash = Some("DASHES".into());
            n.font = Some(NodeFont {
                name: Some("Microsoft YaHei".into()),
                size: Some(16.0),
                bold: true,
                italic: true,
            });
            n.cloud = Some("#60a5fa".into());
            n.cloud_shape = Some("STAR".into());
            n.edge = Some(EdgeStyle {
                color: Some("#00aa00".into()),
                style: Some("horizontal".into()),
                width: Some(3.0),
                dash: Some("DASHES".into()),
            });
            n.icons = vec![
                "idea".to_string(),
                "custom-unknown".to_string(),
                "star".to_string(),
            ];
            n.attributes = vec![("k".into(), "v".into())];
            n.extra_attrs = vec![("FMR_EXTRA".into(), "值".into())];
            n.extra_xml = vec![ExtraXml {
                after_children: 0,
                raw: "<custom-node data-x=\"1\"/>".into(),
            }];
            n.link = Some("https://example.com".into());
            n.note = Some("旧备注".into());
            n.note_html = Some(old_note.into());
            n.rich_html = Some(
                "<html><head><style>p{color:red}</style></head><body><p><b>旧标题</b></p></body></html>"
                    .into(),
            );
            n.created = Some("1000000000".into());
            n.modified = Some("1000000000000".into());
        }
        app.time_baseline = app.map.clone();
        let assert_look = |app: &FreemindApp| {
            let n = app.map.find(a).unwrap();
            assert_eq!(n.style.as_deref(), Some("bubble"));
            assert_eq!(n.color.as_deref(), Some("#112233"));
            assert_eq!(n.max_width, Some(160.0));
            assert_eq!(n.wrap, Some(false));
            assert_eq!(n.padding_x, Some(18.0));
            assert_eq!(n.padding_y, Some(9.0));
            assert_eq!(n.border_color.as_deref(), Some("#ff0000"));
            assert_eq!(n.border_width, Some(2.5));
            assert_eq!(n.border_dash.as_deref(), Some("DASHES"));
            let f = n.font.as_ref().unwrap();
            assert_eq!(f.name.as_deref(), Some("Microsoft YaHei"));
            assert_eq!(f.size, Some(16.0));
            assert!(f.bold && f.italic);
            assert_eq!(n.cloud.as_deref(), Some("#60a5fa"));
            assert_eq!(n.cloud_shape.as_deref(), Some("STAR"));
            let e = n.edge.as_ref().unwrap();
            assert_eq!(e.color.as_deref(), Some("#00aa00"));
            assert_eq!(e.style.as_deref(), Some("horizontal"));
            assert_eq!(e.width, Some(3.0));
            assert_eq!(e.dash.as_deref(), Some("DASHES"));
            assert_eq!(n.icons, vec!["idea", "custom-unknown", "star"]);
            assert_eq!(n.attributes, vec![("k".to_string(), "v".to_string())]);
            assert_eq!(
                n.extra_attrs,
                vec![("FMR_EXTRA".to_string(), "值".to_string())]
            );
            assert_eq!(n.extra_xml.len(), 1);
            assert!(n.extra_xml[0].raw.contains("custom-node"));
            assert_eq!(n.link.as_deref(), Some("https://example.com"));
        };

        // T23 颜色过滤：初始背景匹配 A。
        app.filter.conditions = vec![FilterCondition::Color {
            field: FilterColorField::Background,
            hex: "#eef2ff".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.filter.matches, vec![a]);

        // 编辑富文本标题：局部字体/链接/有序列表/表格/未知片段，外观与其它字段不变。
        app.apply_rich_edit(
            a,
            "<p><font face=\"KaiTi\">标题</font> <a href=\"https://example.com/?a=1&amp;b=2\">链接</a></p><ol><li>一</li></ol><table><tr><td>格甲</td></tr></table><custom data-x=\"1\">保留</custom>",
            &ctx,
        );
        assert_look(&app);
        assert_eq!(
            app.map.find(a).unwrap().background.as_deref(),
            Some("#eef2ff")
        );
        let rich = app.map.find(a).unwrap().rich_html.clone().unwrap();
        assert!(rich.contains("<head><style>p{color:red}</style></head>"));
        assert!(rich.contains("<font face=\"KaiTi\">"));
        assert!(rich.contains("<a href=\"https://example.com/?a=1&amp;b=2\">链接</a>"));
        assert!(rich.contains("<ol><li>一</li></ol>"));
        assert!(rich.contains("<table><tr><td>格甲</td></tr></table>"));
        assert!(rich.contains("<custom data-x=\"1\">保留</custom>"));
        assert_eq!(
            app.map.find(a).unwrap().note_html.as_deref(),
            Some(old_note)
        );
        assert!(app.filter.active);
        assert_eq!(app.filter.matches, vec![a]);

        // 常驻备注面板编辑：字体/表格/未知片段，保留标题、外观、图标、属性与未知元素。
        let note_markup = "<p>新备注 <font face=\"KaiTi\">楷</font></p><table><tr><td>甲</td><td>乙</td></tr></table><custom data-y=\"2\">未知</custom>";
        assert!(app.set_note_panel_draft(a, note_markup));
        let undo_before = app.undo.len();
        assert!(app.apply_note_panel_edit(a, note_markup, &ctx));
        assert_eq!(app.undo.len(), undo_before + 1);
        assert_look(&app);
        assert_eq!(
            app.map.find(a).unwrap().background.as_deref(),
            Some("#eef2ff")
        );
        {
            let n = app.map.find(a).unwrap();
            assert_eq!(n.rich_html.as_deref(), Some(rich.as_str()));
            let note_html = n.note_html.as_deref().unwrap();
            assert!(note_html.contains("新备注"));
            assert!(note_html.contains("<font face=\"KaiTi\">楷</font>"));
            assert!(note_html.contains("<table><tr><td>甲</td><td>乙</td></tr></table>"));
            assert!(note_html.contains("<custom data-y=\"2\">未知</custom>"));
            assert!(n.note.as_deref().unwrap().contains("新备注"));
            // T41：真实备注修改更新 MODIFIED，CREATED 与无关节点不变。
            assert_ne!(n.modified.as_deref(), Some("1000000000000"));
            assert!(
                parse_node_timestamp(n.modified.as_deref().unwrap()).unwrap() > 1_000_000_000_000
            );
            assert_eq!(n.created.as_deref(), Some("1000000000"));
            assert_eq!(app.map.find(root).unwrap().modified, None);
        }
        assert!(app.filter.active);
        assert_eq!(app.filter.matches, vec![a]);

        // 保存重开：外观、字体族、图标、属性、未知元素与标题/备注全部保留。
        let xml = mm::to_xml(&app.map).unwrap();
        let reopened = mm::parse(xml.as_bytes()).unwrap();
        let rn = reopened.find(a).unwrap();
        assert_eq!(rn.style.as_deref(), Some("bubble"));
        assert_eq!(rn.color.as_deref(), Some("#112233"));
        assert_eq!(rn.background.as_deref(), Some("#eef2ff"));
        assert_eq!(rn.max_width, Some(160.0));
        assert_eq!(rn.wrap, Some(false));
        assert_eq!(rn.padding_x, Some(18.0));
        assert_eq!(rn.padding_y, Some(9.0));
        assert_eq!(rn.border_color.as_deref(), Some("#ff0000"));
        assert_eq!(rn.border_width, Some(2.5));
        assert_eq!(rn.border_dash.as_deref(), Some("DASHES"));
        let rf = rn.font.as_ref().unwrap();
        assert_eq!(rf.name.as_deref(), Some("Microsoft YaHei"));
        assert_eq!(rf.size, Some(16.0));
        assert!(rf.bold && rf.italic);
        assert_eq!(rn.cloud.as_deref(), Some("#60a5fa"));
        assert_eq!(rn.cloud_shape.as_deref(), Some("STAR"));
        let re = rn.edge.as_ref().unwrap();
        assert_eq!(re.color.as_deref(), Some("#00aa00"));
        assert_eq!(re.style.as_deref(), Some("horizontal"));
        assert_eq!(re.width, Some(3.0));
        assert_eq!(re.dash.as_deref(), Some("DASHES"));
        assert_eq!(rn.icons, vec!["idea", "custom-unknown", "star"]);
        assert_eq!(rn.attributes, vec![("k".to_string(), "v".to_string())]);
        assert_eq!(
            rn.extra_attrs,
            vec![("FMR_EXTRA".to_string(), "值".to_string())]
        );
        assert_eq!(rn.extra_xml.len(), 1);
        assert!(rn.extra_xml[0].raw.contains("custom-node"));
        assert_eq!(rn.link.as_deref(), Some("https://example.com"));
        assert_eq!(rn.rich_html.as_deref(), Some(rich.as_str()));
        assert_eq!(
            rn.note_html.as_deref(),
            app.map.find(a).unwrap().note_html.as_deref()
        );
        assert_eq!(rn.note.as_deref(), app.map.find(a).unwrap().note.as_deref());

        // T23 颜色过滤随样式修改刷新：背景改白后不匹配并隐藏；清除过滤恢复可见。
        app.update_node_look(a, "修改背景", &ctx, |n| {
            n.background = Some("#ffffff".into());
        });
        assert!(app.filter.active);
        assert!(app.filter.matches.is_empty());
        assert!(app.map.find(a).unwrap().filter_hidden);
        app.clear_filter(&ctx);
        assert!(!app.map.find(a).unwrap().filter_hidden);

        // T23 图标过滤：备注保存刷新后仍匹配；清除图标后重新刷新为不匹配并隐藏。
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        let note_markup2 = "<p>再改备注</p><custom data-y=\"3\">未知</custom>";
        assert!(app.set_note_panel_draft(a, note_markup2));
        assert!(app.apply_note_panel_edit(a, note_markup2, &ctx));
        assert!(app.filter.active);
        assert_eq!(app.filter.matches, vec![a]);
        assert_look(&app);
        assert_eq!(
            app.map.find(a).unwrap().background.as_deref(),
            Some("#ffffff")
        );
        app.clear_node_icons(a, &ctx);
        assert!(app.filter.active);
        assert!(app.filter.matches.is_empty());
        assert!(app.map.find(a).unwrap().filter_hidden);
        app.clear_filter(&ctx);
        // 撤销清除图标，恢复图标供重置外观测试核对“重置不丢图标”。
        app.do_undo(&ctx);
        assert_eq!(
            app.map.find(a).unwrap().icons,
            vec!["idea", "custom-unknown", "star"]
        );

        // 一键重置外观：只清样式字段，保留标题/备注、图标、属性、未知元素与链接；
        // 撤销恢复全部外观字段，富文本与备注仍保持。
        let rich_before_reset = app.map.find(a).unwrap().rich_html.clone();
        let note_before_reset = app.map.find(a).unwrap().note_html.clone();
        // 固定重置前时间：避免与上一次真实编辑落在同一毫秒导致“时间已更新”断言抖动。
        app.map.find_mut(a).unwrap().modified = Some("1000000000000".into());
        app.time_baseline = app.map.clone();
        let pending_before = app.map.find(a).unwrap().modified.clone();
        app.reset_node_appearance(a, &ctx);
        {
            let n = app.map.find(a).unwrap();
            assert_eq!(n.style, None);
            assert_eq!(n.color, None);
            assert_eq!(n.background, None);
            assert_eq!(n.max_width, None);
            assert_eq!(n.wrap, None);
            assert_eq!(n.padding_x, None);
            assert_eq!(n.padding_y, None);
            assert_eq!(n.border_color, None);
            assert_eq!(n.border_width, None);
            assert_eq!(n.border_dash, None);
            assert_eq!(n.font, None);
            assert_eq!(n.cloud, None);
            assert_eq!(n.cloud_shape, None);
            assert_eq!(n.edge, None);
            assert_eq!(n.rich_html, rich_before_reset);
            assert_eq!(n.note_html, note_before_reset);
            assert_eq!(n.icons, vec!["idea", "custom-unknown", "star"]);
            assert_eq!(n.attributes, vec![("k".to_string(), "v".to_string())]);
            assert_eq!(
                n.extra_attrs,
                vec![("FMR_EXTRA".to_string(), "值".to_string())]
            );
            assert_eq!(n.extra_xml.len(), 1);
            assert_eq!(n.link.as_deref(), Some("https://example.com"));
            assert_ne!(n.modified, pending_before);
        }
        app.do_undo(&ctx);
        assert_look(&app);
        assert_eq!(
            app.map.find(a).unwrap().background.as_deref(),
            Some("#ffffff")
        );
        assert_eq!(app.map.find(a).unwrap().rich_html, rich_before_reset);
        assert_eq!(app.map.find(a).unwrap().note_html, note_before_reset);
    }

    /// T72：应用层拼音/简繁检索与替换安全、自然排序、T22 正则/分支兼容，搜索不改原文。
    #[test]
    fn t72_应用拼音简繁自然排序与匹配不改原文() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "项目管理", None).unwrap();
        app.map.find_mut(a).unwrap().note = Some("项目里程碑".into());
        let b = app.map.add_child(root, "任務10", None).unwrap();
        let c = app.map.add_child(root, "任務2", None).unwrap();
        let d = app.map.add_child(root, "任務1", None).unwrap();
        let before = mm::to_xml(&app.map).unwrap();
        let dirty_before = app.dirty;

        app.open_search();
        // 默认开启拼音：xmgl 命中“项目管理”，全拼、大小写不敏感、备注也可命中。
        assert!(app.search.pinyin);
        app.search.query = "xmgl".into();
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a]);
        assert_eq!(app.search.occurrences, 1);
        assert!(app.search.error.is_none());
        app.search.query = "XIANGMU".into();
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a]);
        // 拼音命中不提供可替换的字面量：替换操作不得修改原文或产生撤销。
        app.search.query = "xmgl".into();
        app.search.replace = "X".into();
        app.refresh_search(false);
        app.replace_current(&ctx, false);
        app.replace_all(&ctx, false);
        assert_eq!(
            mm::to_xml(&app.map).unwrap(),
            before,
            "拼音匹配不得修改原文"
        );
        assert!(app.undo.is_empty());
        assert_eq!(app.dirty, dirty_before);
        assert!(!app.status.contains("已替换"));

        // 关闭拼音后 xmgl 不再命中。
        app.search.pinyin = false;
        app.refresh_search(false);
        assert!(app.search.matches.is_empty());
        app.search.pinyin = true;

        // 可选简繁匹配：默认“項目”不命中简体节点；开启后命中且不修改原文。
        app.search.query = "項目".into();
        app.search.traditional = false;
        app.refresh_search(false);
        assert!(app.search.matches.is_empty());
        app.search.traditional = true;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a]);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);

        // 自然排序：默认文档顺序，开启后按标题数字段自然排序（1 < 2 < 10）。
        app.search.traditional = false;
        app.search.query = "任務".into();
        app.search.natural_sort = false;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![b, c, d]);
        app.search.natural_sort = true;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![d, c, b]);
        assert_eq!(app.search.occurrences, 3);
        assert!(app.search.labels[0].contains("任務1"));
        // 自然排序不改变文档顺序与原文
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);

        // T22 兼容：正则模式忽略拼音转写、仍按原文匹配。
        app.search.natural_sort = false;
        app.search.regex = true;
        app.search.pinyin = true;
        app.search.query = "^任務\\d+$".into();
        app.refresh_search(false);
        assert!(app.search.error.is_none());
        assert_eq!(app.search.matches, vec![b, c, d]);
        app.search.query = "^項目.*$".into();
        app.search.traditional = true;
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a], "简繁 + 正则可匹配简体节点");

        // 当前分支范围：仅返回分支内命中，且切换主选后跟随。
        app.search.regex = false;
        app.search.traditional = false;
        app.search.range = SearchRange::Branch;
        app.select_only(c);
        app.search.query = "任務".into();
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![c]);
        app.select_only(d);
        assert_eq!(app.search.matches, vec![d]);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
        assert_eq!(app.dirty, dirty_before);
    }

    /// T72：拼音/简繁检索与 T23 条件过滤互不篡改，清除过滤后搜索仍可用。
    #[test]
    fn t72_与条件过滤正交互不串用() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "项目管理", None).unwrap();
        let b = app.map.add_child(root, "项目风险", None).unwrap();
        app.map.find_mut(b).unwrap().icons.push("flag".into());
        app.time_baseline = app.map.clone();
        let before = mm::to_xml(&app.map).unwrap();

        app.open_search();
        app.search.query = "xm".into();
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a, b]);

        // 条件过滤只看图标：仅 b 命中，应用过滤不修改文档也不改动搜索条件。
        app.filter.logic = FilterLogic::And;
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "flag".into(),
        }];
        assert_eq!(app.apply_filter(&ctx), 1);
        assert_eq!(app.filter.matches, vec![b]);
        assert_eq!(app.search.query, "xm");
        assert_eq!(app.search.matches, vec![a, b]);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        app.clear_filter(&ctx);
        assert!(!app.filter.active);
        // 过滤清除后拼音检索继续可用，仍命中两处；文档未改动。
        app.select_only(a);
        app.refresh_search(false);
        assert_eq!(app.search.matches, vec![a, b]);
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert!(app.undo.is_empty());
    }

    /// T73：切换界面语言只影响界面文本，不翻译/改写用户内容；偏好往返持久化。
    #[test]
    fn t73_切换界面语言不改用户内容且偏好往返() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "项目管理", None).unwrap();
        app.map.find_mut(a).unwrap().note = Some("用户备注内容".into());
        app.select_only(a);
        app.push_undo();
        app.map.find_mut(a).unwrap().text = "项目管理 已编辑".into();
        app.touch();
        app.clipboard = vec![app.map.find(a).unwrap().clone()];
        let before = mm::to_xml(&app.map).unwrap();
        let undo_len = app.undo.len();
        let dirty_before = app.dirty;

        app.set_ui_language(Language::En);
        assert_eq!(app.ui_lang(), UiLocale::En);
        assert_eq!(i18n::tr(app.ui_lang(), "文件"), "File");
        assert_eq!(
            i18n::tr(app.ui_lang(), "尚未翻译的菜单项"),
            "尚未翻译的菜单项"
        );
        // 用户内容、选区、撤销栈、剪贴板与脏标记均不受语言切换影响。
        assert_eq!(mm::to_xml(&app.map).unwrap(), before);
        assert_eq!(app.map.find(a).unwrap().text, "项目管理 已编辑");
        assert_eq!(
            app.map.find(a).unwrap().note.as_deref(),
            Some("用户备注内容")
        );
        assert_eq!(app.selected, Some(a));
        assert_eq!(app.undo.len(), undo_len);
        assert_eq!(app.dirty, dirty_before);
        assert_eq!(app.clipboard.len(), 1);
        assert_eq!(app.clipboard[0].text, "项目管理 已编辑");

        app.set_ui_language(Language::ZhCn);
        assert_eq!(app.ui_lang(), UiLocale::ZhCn);
        assert_eq!(i18n::tr(app.ui_lang(), "文件"), "文件");
        assert_eq!(mm::to_xml(&app.map).unwrap(), before, "切回中文不改内容");

        // 偏好序列化往返：语言标签写入并可恢复；未知值回退跟随系统。
        let prefs = AppPrefs {
            language: Language::En,
            ..AppPrefs::default()
        };
        let text = prefs.to_text();
        assert!(text.contains("language=en"));
        assert_eq!(AppPrefs::from_text(&text).language, Language::En);
        assert_eq!(
            AppPrefs::from_text("language=zh\n").language,
            Language::ZhCn
        );
        assert_eq!(
            AppPrefs::from_text("language=garbage\n").language,
            Language::System
        );
        let _ = ctx;
    }

    /// T71：中文目录/文件名下打开 GBK 旧文件、保存为 UTF-8 并可重新解析；
    /// 备份与路径记录均按真实中文路径工作。
    #[test]
    fn t71_中文路径打开gbk保存utf8并可重开() {
        let ctx = Context::default();
        let root_dir = tabs_dir("t71-chinese-path");
        let dir = root_dir.join("项目 文档");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("年度计划.mm");
        let xml = r#"<map version="1.0.1"><node TEXT="项目根"><node TEXT="子节点"/><node TEXT="中文备注"/></node></map>"#;
        // 用 GBK 编码写入（非 UTF-8 字节），模拟国内旧文件。
        let (gbk_bytes, _, had_errors) = encoding_rs::GBK.encode(xml);
        assert!(!had_errors);
        assert!(
            std::str::from_utf8(&gbk_bytes).is_err(),
            "测试样本应为非 UTF-8 的 GBK 字节"
        );
        std::fs::write(&path, &gbk_bytes).unwrap();

        let mut app = test_app();
        app.backup_root = Some(root_dir.join("backups"));
        app.tabs.session_path_override = Some(root_dir.join("session.json"));
        app.open_path_with_backup(&path, &ctx);
        assert_eq!(app.file_path.as_deref(), Some(path.as_path()));
        assert_eq!(app.map.root.text, "项目根");
        assert_eq!(
            app.map
                .root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["子节点", "中文备注"]
        );
        assert!(!app.dirty);
        assert!(
            app.pending_save.is_none(),
            "可解码 GBK 不应触发保存风险确认"
        );

        // 中文检索仍可定位原节点（拼音首字母），且不改动文档。
        app.open_search();
        app.search.query = "zjd".into();
        app.refresh_search(false);
        let child = app.map.root.children[0].id;
        assert_eq!(app.search.matches, vec![child]);
        app.search.query.clear();
        app.close_search();

        // 修改并保存：写回同一中文路径，编码升级为 UTF-8（无 BOM）。
        app.map.find_mut(child).unwrap().text = "项目子节点".into();
        app.touch();
        assert!(app.save_document(&ctx));
        let saved = std::fs::read(&path).unwrap();
        assert!(std::str::from_utf8(&saved).is_ok(), "保存后应为合法 UTF-8");
        assert!(!saved.starts_with(&[0xEF, 0xBB, 0xBF]), "不应附加 BOM");
        let reparsed = mm::parse(&saved).expect("保存结果应可重新解析");
        assert_eq!(reparsed.root.text, "项目根");
        assert_eq!(reparsed.root.children[0].text, "项目子节点");
        assert_eq!(reparsed.root.children[1].text, "中文备注");
        assert!(!app.dirty);
        drop(app);
        let _ = std::fs::remove_dir_all(&root_dir);
    }

    // -----------------------------------------------------------------------
    // T38 链接导航 / T39 箭头编辑 / T42 克隆节点
    // -----------------------------------------------------------------------

    #[test]
    fn t38_链接解析分类与本地资源确认() {
        let base = PathBuf::from("base-dir");
        match classify_link("#ID_a", None) {
            LinkTarget::LocalNode { file_id } => assert_eq!(file_id, "ID_a"),
            other => panic!("unexpected: {other:?}"),
        }
        assert!(matches!(
            classify_link("https://example.com/a#b", None),
            LinkTarget::Url(u) if u == "https://example.com/a#b"
        ));
        assert!(matches!(
            classify_link("mailto:a@b.c", None),
            LinkTarget::Url(_)
        ));
        assert!(matches!(
            classify_link("javascript:alert(1)", None),
            LinkTarget::Unsafe { .. }
        ));
        assert!(matches!(
            classify_link("ftp://example.com/x", None),
            LinkTarget::Unsafe { .. }
        ));
        assert!(matches!(
            classify_link("   ", None),
            LinkTarget::Invalid { .. }
        ));
        assert!(matches!(
            classify_link("#", None),
            LinkTarget::Invalid { .. }
        ));
        assert!(matches!(
            classify_link("https://a\nb", None),
            LinkTarget::Invalid { .. }
        ));
        // 相对路径 .mm#ID 与相对文件/目录
        match classify_link("sub/leaf.mm#ID_leaf", Some(&base)) {
            LinkTarget::CrossMapNode { path, file_id } => {
                assert_eq!(path, base.join("sub/leaf.mm"));
                assert_eq!(file_id, "ID_leaf");
            }
            other => panic!("unexpected: {other:?}"),
        }
        assert!(matches!(
            classify_link("sub/leaf.mm", Some(&base)),
            LinkTarget::MapFile { path } if path == base.join("sub/leaf.mm")
        ));
        assert!(matches!(
            classify_link("docs/说明.txt", Some(&base)),
            LinkTarget::LocalPath { path } if path == base.join("docs/说明.txt")
        ));
        assert!(matches!(
            classify_link("docs", Some(&base)),
            LinkTarget::LocalPath { path } if path == base.join("docs")
        ));
        // 未保存文档无法解析相对路径（给出提示而不是按当前工作目录乱找）
        assert!(matches!(
            classify_link("sub/leaf.mm#ID_x", None),
            LinkTarget::RelativeWithoutBase { .. }
        ));
        assert!(matches!(
            classify_link("docs/a.txt", None),
            LinkTarget::RelativeWithoutBase { .. }
        ));
        // 含 '#' 的非 .mm 本地文件名不被拆成片段
        assert!(matches!(
            classify_link("docs/a#b.txt", Some(&base)),
            LinkTarget::LocalPath { path } if path == base.join("docs/a#b.txt")
        ));
        // 绝对路径保持不变
        let abs = std::env::temp_dir().join("t38-abs").join("file.mm");
        assert!(matches!(
            classify_link(abs.to_str().unwrap(), Some(Path::new("other"))),
            LinkTarget::MapFile { path } if path == abs
        ));
        #[cfg(windows)]
        {
            assert!(matches!(
                classify_link("file:///C:/data/a.txt", None),
                LinkTarget::LocalPath { path } if path == Path::new("C:/data/a.txt")
            ));
            assert!(matches!(
                classify_link("C:\\data\\a.txt", None),
                LinkTarget::LocalPath { path } if path == Path::new("C:\\data\\a.txt")
            ));
        }
    }

    #[test]
    fn t38_多链接编辑目标选择与外部资源确认() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "甲", None).unwrap();
        let b = app.map.add_child(root, "乙", None).unwrap();
        let c = app.map.add_child(root, "丙", None).unwrap();
        app.select_only(a);
        assert!(app.add_node_link(a, "https://example.com/a", &ctx));
        assert_eq!(
            app.map.find(a).unwrap().link.as_deref(),
            Some("https://example.com/a")
        );
        assert!(!app.add_node_link(a, "https://example.com/a", &ctx));
        // 目标选择：为乙分配唯一 ID 并添加 #ID 链接；甲已有主链接 -> 存为额外链接
        assert!(app.add_internal_link_to_node(a, b, &ctx));
        let b_fid = app
            .map
            .find(b)
            .unwrap()
            .file_id
            .clone()
            .expect("目标节点应获得文件内 ID");
        let link_b = format!("#{b_fid}");
        assert_eq!(
            app.map.find(a).unwrap().link.as_deref(),
            Some("https://example.com/a")
        );
        assert_eq!(app.map.find(a).unwrap().extra_links, vec![link_b.clone()]);
        // 重复添加与自链接拒绝且不新增撤销
        let undo_before = app.undo.len();
        assert!(!app.add_internal_link_to_node(a, b, &ctx));
        assert!(!app.add_internal_link_to_node(a, a, &ctx));
        assert_eq!(app.undo.len(), undo_before);
        // 无主链接节点：目标链接成为主 LINK
        assert!(app.add_internal_link_to_node(c, b, &ctx));
        assert_eq!(
            app.map.find(c).unwrap().link.as_deref(),
            Some(link_b.as_str())
        );
        // 提升第二链接为主链接；删除主链接后额外链接自动提升
        assert!(app.promote_node_link(a, 1, &ctx));
        assert_eq!(
            app.map.find(a).unwrap().link.as_deref(),
            Some(link_b.as_str())
        );
        assert_eq!(
            app.map.find(a).unwrap().extra_links,
            vec!["https://example.com/a".to_string()]
        );
        assert!(!app.promote_node_link(a, 0, &ctx));
        assert!(app.remove_node_link(a, 0, &ctx));
        assert_eq!(
            app.map.find(a).unwrap().link.as_deref(),
            Some("https://example.com/a")
        );
        assert!(app.map.find(a).unwrap().extra_links.is_empty());
        // 撤销/重做共享一次操作一条记录
        app.do_undo(&ctx);
        assert_eq!(
            app.map.find(a).unwrap().link.as_deref(),
            Some(link_b.as_str())
        );
        app.do_redo(&ctx);
        assert_eq!(
            app.map.find(a).unwrap().link.as_deref(),
            Some("https://example.com/a")
        );
        // 复制节点链接（图内）：已有 ID 直接使用，不改文档/不产生撤销
        app.select_only(b);
        let undo_copy = app.undo.len();
        app.copy_node_link_local(&ctx);
        assert_eq!(app.clipboard_text.as_deref(), Some(link_b.as_str()));
        assert_eq!(app.undo.len(), undo_copy);
        // 未保存文档：跨图相对链接拒绝并提示
        assert!(app.file_path.is_none());
        app.copy_node_link_cross_map(&ctx);
        assert!(app.status.contains("尚未保存"));
        // 未分配 ID 的节点：复制节点链接前补唯一 ID（可撤销）
        let d = app.map.add_child(root, "丁", None).unwrap();
        app.select_only(d);
        assert!(app.map.find(d).unwrap().file_id.is_none());
        let undo_d = app.undo.len();
        app.copy_node_link_local(&ctx);
        let d_fid = app
            .map
            .find(d)
            .unwrap()
            .file_id
            .clone()
            .expect("复制节点链接应为目标补 ID");
        assert_eq!(
            app.clipboard_text.as_deref(),
            Some(format!("#{d_fid}").as_str())
        );
        assert_eq!(app.undo.len(), undo_d + 1);
        app.do_undo(&ctx);
        assert!(app.map.find(d).unwrap().file_id.is_none());
        // 备注编辑只改主 LINK，不清空额外链接
        app.map.find_mut(a).unwrap().extra_links = vec!["docs/a.txt".into()];
        assert!(app.apply_note_edit(a, "备注", "https://example.com/new", true, &ctx));
        assert_eq!(
            app.map.find(a).unwrap().link.as_deref(),
            Some("https://example.com/new")
        );
        assert_eq!(
            app.map.find(a).unwrap().extra_links,
            vec!["docs/a.txt".to_string()]
        );
        // 多链接保存后重读：主链接 + 额外链接完整往返
        let xml = mm::to_xml(&app.map).unwrap();
        let back = mm::parse(xml.as_bytes()).unwrap();
        let an = back.root.children.iter().find(|n| n.text == "甲").unwrap();
        assert_eq!(an.link.as_deref(), Some("https://example.com/new"));
        assert_eq!(an.extra_links, vec!["docs/a.txt".to_string()]);
        assert!(back.save_risks().is_empty());

        // 外部 URL 打开前先确认：只进入等待确认状态，不直接打开/不改链接
        app.map.find_mut(a).unwrap().link = Some("https://example.com/open".into());
        app.select_only(a);
        app.open_link(&ctx);
        let pending = app.pending_link_open.clone().expect("外部 URL 应先确认");
        assert_eq!(pending.kind, LinkOpenKind::Url);
        assert_eq!(pending.target, "https://example.com/open");
        assert_eq!(
            app.map.find(a).unwrap().link.as_deref(),
            Some("https://example.com/open")
        );
        app.cancel_link_open(&ctx);
        assert!(app.pending_link_open.is_none());
        assert!(app.status.contains("已取消"));
        // 本地目录同样先确认，取消后不启动外部程序
        let dir = tabs_dir("t38-local");
        app.file_path = Some(dir.join("map.mm"));
        let sub = dir.join("子目录");
        std::fs::create_dir_all(&sub).unwrap();
        app.map.find_mut(a).unwrap().link = Some("子目录".into());
        app.open_link(&ctx);
        match app.pending_link_open.clone() {
            Some(p) => {
                assert_eq!(p.kind, LinkOpenKind::LocalPath);
                assert_eq!(p.path.as_deref(), Some(sub.as_path()));
            }
            None => panic!("本地目录应先确认"),
        }
        app.cancel_link_open(&ctx);
        assert!(app.pending_link_open.is_none());
        // 跨图相对链接复制（已保存文档）
        app.select_only(b);
        app.copy_node_link_cross_map(&ctx);
        assert_eq!(
            app.clipboard_text.as_deref(),
            Some(format!("map.mm#{b_fid}").as_str())
        );
        // 缺失目标：提示且链接保留、不进入确认
        app.map.find_mut(a).unwrap().link = Some("#ID_missing".into());
        app.select_only(a);
        app.open_link(&ctx);
        assert!(app
            .link_notice
            .as_deref()
            .unwrap_or("")
            .contains("找不到节点 ID"));
        assert_eq!(
            app.map.find(a).unwrap().link.as_deref(),
            Some("#ID_missing")
        );
        assert!(app.pending_link_open.is_none());
        app.dismiss_link_notice();
        // 未保存文档的相对路径链接：提示且不打开
        app.file_path = None;
        app.map.find_mut(a).unwrap().link = Some("docs/a.txt".into());
        app.open_link(&ctx);
        assert!(app
            .link_notice
            .as_deref()
            .unwrap_or("")
            .contains("尚未保存"));
        app.dismiss_link_notice();
        // 危险协议拒绝打开且不进入确认
        app.map.find_mut(a).unwrap().link = Some("javascript:alert(1)".into());
        app.open_link(&ctx);
        assert!(app.link_notice.is_some());
        assert!(app.pending_link_open.is_none());
        assert_eq!(
            app.map.find(a).unwrap().link.as_deref(),
            Some("javascript:alert(1)")
        );
        app.dismiss_link_notice();
        // 确认路径：资源不存在时不会启动系统程序，只提示
        app.pending_link_open = Some(PendingLinkOpen {
            kind: LinkOpenKind::LocalPath,
            raw: "missing.bin".into(),
            target: "missing.bin".into(),
            path: Some(dir.join("不存在.bin")),
        });
        app.confirm_link_open(&ctx);
        assert!(app.pending_link_open.is_none());
        assert!(app
            .link_notice
            .as_deref()
            .unwrap_or("")
            .contains("资源不存在"));
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t38_图内与跨图跳转及历史前进后退() {
        let ctx = Context::default();
        let dir = tabs_dir("t38-nav");
        let app_dir = dir.join("app");
        let sub = app_dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        write_file_atomic(
            &sub.join("leaf.mm"),
            r#"<map version="1.0.1"><node TEXT="叶根"><node TEXT="叶目标" ID="ID_leaf"/></node></map>"#
                .as_bytes(),
        )
        .unwrap();
        let main_path = app_dir.join("main.mm");
        write_file_atomic(
            &main_path,
            r#"<map version="1.0.1"><node TEXT="主根"/></map>"#.as_bytes(),
        )
        .unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.file_path = Some(main_path.clone());
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        app.map.find_mut(a).unwrap().file_id = Some("ID_A".into());
        app.map.find_mut(b).unwrap().file_id = Some("ID_B".into());
        app.map.find_mut(a).unwrap().link = Some("#ID_B".into());
        app.map.find_mut(b).unwrap().link = Some("#ID_A".into());
        // 图内跳转与后退/前进
        app.select_only(a);
        app.open_link(&ctx);
        assert_eq!(app.selected, Some(b), "图内链接应跳到目标节点");
        assert_eq!(app.link_history.back.len(), 1);
        app.link_back(&ctx);
        assert_eq!(app.selected, Some(a));
        assert_eq!(app.link_history.forward.len(), 1);
        app.link_forward(&ctx);
        assert_eq!(app.selected, Some(b));
        // 跨图跳转：新开标签页并选中目标节点
        app.select_only(b);
        app.map.find_mut(b).unwrap().link = Some("sub/leaf.mm#ID_leaf".into());
        app.open_link(&ctx);
        assert_eq!(app.tabs.entries.len(), 2, "跨图链接应打开目标导图标签页");
        assert_eq!(app.tabs.active, 1);
        assert_eq!(
            app.file_path.as_deref(),
            Some(sub.join("leaf.mm").as_path())
        );
        let leaf = app
            .map
            .find_by_file_id("ID_leaf")
            .expect("应定位到跨图节点");
        assert_eq!(app.selected, Some(leaf));
        // 后退回到原图原节点（跨标签页历史）
        app.link_back(&ctx);
        assert_eq!(app.tabs.active, 0);
        assert_eq!(app.file_path.as_deref(), Some(main_path.as_path()));
        assert_eq!(app.selected, Some(b));
        // 前进回到目标图节点
        app.link_forward(&ctx);
        assert_eq!(app.tabs.active, 1);
        let leaf_again = app.map.find_by_file_id("ID_leaf").unwrap();
        assert_eq!(app.selected, Some(leaf_again));
        // 目标节点缺失：不打开新标签页、提示、链接保留
        app.link_history = LinkHistory::default();
        app.switch_tab(0, &ctx);
        app.select_only(b);
        app.map.find_mut(b).unwrap().link = Some("sub/leaf.mm#ID_missing".into());
        let tabs_before = app.tabs.entries.len();
        app.open_link(&ctx);
        assert_eq!(app.tabs.entries.len(), tabs_before);
        assert!(app
            .link_notice
            .as_deref()
            .unwrap_or("")
            .contains("找不到节点 ID"));
        assert_eq!(
            app.map.find(b).unwrap().link.as_deref(),
            Some("sub/leaf.mm#ID_missing")
        );
        app.dismiss_link_notice();
        // 目标文件缺失
        app.map.find_mut(b).unwrap().link = Some("sub/none.mm#ID_x".into());
        app.open_link(&ctx);
        assert!(app.link_notice.as_deref().unwrap_or("").contains("不存在"));
        app.dismiss_link_notice();
        // 整体移动目录后：相对跨图链接仍可跳转
        let moved = dir.join("moved");
        std::fs::rename(&app_dir, &moved).unwrap();
        app.file_path = Some(moved.join("main.mm"));
        app.map.find_mut(b).unwrap().link = Some("sub/leaf.mm#ID_leaf".into());
        let tabs_before = app.tabs.entries.len();
        app.open_link(&ctx);
        assert_eq!(app.tabs.entries.len(), tabs_before + 1);
        let moved_leaf = moved.join("sub").join("leaf.mm");
        assert!(paths_same(app.file_path.as_deref().unwrap(), &moved_leaf));
        assert!(app.map.find_by_file_id("ID_leaf").is_some());
        // 已打开的同文件标签页：跨图跳转复用标签页而不是重复打开
        app.link_history = LinkHistory::default();
        app.switch_tab(0, &ctx);
        app.select_only(b);
        app.map.find_mut(b).unwrap().link = Some("sub/leaf.mm#ID_leaf".into());
        let tabs_before = app.tabs.entries.len();
        app.open_link(&ctx);
        assert_eq!(
            app.tabs.entries.len(),
            tabs_before,
            "已打开目标应切换而非新开"
        );
        assert_eq!(app.tabs.active, 2);
        assert_eq!(app.file_path.as_deref(), Some(moved_leaf.as_path()));
        assert_eq!(app.selected, app.map.find_by_file_id("ID_leaf"));
        // 后退目标已关闭/不存在时保留历史并提示
        app.link_history = LinkHistory::default();
        app.link_back(&ctx);
        assert!(app.status.contains("没有可后退"));
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t39_箭头编辑回读与失效目标保留() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        app.select_only(a);
        app.add_arrowlink(a, b, &ctx);
        assert_eq!(app.map.find(a).unwrap().arrowlinks.len(), 1);
        let arrow0 = app.map.find(a).unwrap().arrowlinks[0].clone();
        assert_eq!(arrow0.target, Some(b));
        assert_eq!(arrow0.start_arrow.as_deref(), Some("None"));
        assert_eq!(arrow0.end_arrow.as_deref(), Some("Default"));
        assert!(
            arrow0.destination.starts_with("ID_"),
            "箭头目标应有稳定文件内 ID：{}",
            arrow0.destination
        );
        // 打开编辑窗口：预填当前属性
        app.open_arrow_editor(a, 0, &ctx);
        let mut state = app.arrow_editor.clone().expect("箭头编辑窗口应打开");
        assert_eq!(state.start_arrow, "None");
        assert_eq!(state.end_arrow, "Default");
        // 预置未知扩展属性，编辑时不得丢失
        {
            let arrow = &mut app.map.find_mut(a).unwrap().arrowlinks[0];
            arrow
                .extra_attrs
                .push(("ID".into(), "Arrow_ID_keep".into()));
            arrow.extra_attrs.push(("CUSTOM".into(), "v".into()));
        }
        app.open_arrow_editor(a, 0, &ctx);
        state = app.arrow_editor.clone().unwrap();
        state.start_arrow = "Default".into();
        state.end_arrow = "Default".into();
        state.color = "#FF0000".into();
        state.shape = "flow".into();
        state.start_inclination = "120;30".into();
        state.end_inclination = "-80;-20;".into();
        assert!(
            app.apply_arrow_editor_form(&ctx, &state),
            "status={}",
            app.status
        );
        let arrow = app.map.find(a).unwrap().arrowlinks[0].clone();
        assert_eq!(
            crate::model::ArrowDirection::from_link(&arrow),
            Some(crate::model::ArrowDirection::Both)
        );
        assert_eq!(arrow.color.as_deref(), Some("#ff0000"));
        assert_eq!(arrow.shape(), Some("FLOW"));
        assert_eq!(arrow.start_inclination(), Some((120.0, 30.0)));
        assert_eq!(arrow.end_inclination(), Some((-80.0, -20.0)));
        assert_eq!(arrow.extra_value("ID"), Some("Arrow_ID_keep"));
        assert_eq!(arrow.extra_value("CUSTOM"), Some("v"));
        assert_eq!(arrow.target, Some(b));
        assert!(arrow.destination.starts_with("ID_"));
        assert!(app.arrow_editor.is_none(), "保存成功后应关闭编辑窗口");
        // 保存并重新解析：方向/颜色/形状/控制点/未知属性回读一致
        let xml = mm::to_xml(&app.map).unwrap();
        let again = mm::parse(xml.as_bytes()).unwrap();
        let an = again.root.children.iter().find(|n| n.text == "A").unwrap();
        let arrow2 = &an.arrowlinks[0];
        assert_eq!(arrow2.start_arrow.as_deref(), Some("Default"));
        assert_eq!(arrow2.end_arrow.as_deref(), Some("Default"));
        assert_eq!(arrow2.color.as_deref(), Some("#ff0000"));
        assert_eq!(arrow2.shape(), Some("FLOW"));
        assert_eq!(arrow2.start_inclination(), Some((120.0, 30.0)));
        assert_eq!(arrow2.end_inclination(), Some((-80.0, -20.0)));
        assert_eq!(arrow2.extra_value("ID"), Some("Arrow_ID_keep"));
        assert_eq!(arrow2.extra_value("CUSTOM"), Some("v"));
        assert!(arrow2.target.is_some());
        assert!(again.save_risks().is_empty(), "{:?}", again.save_risks());
        // 非法输入：不修改、不产生撤销，保留窗口并给出提示
        app.open_arrow_editor(a, 0, &ctx);
        let undo_before = app.undo.len();
        let mut bad = app.arrow_editor.clone().unwrap();
        bad.color = "not-a-color".into();
        assert!(!app.apply_arrow_editor_form(&ctx, &bad));
        assert_eq!(app.undo.len(), undo_before);
        assert_eq!(
            app.map.find(a).unwrap().arrowlinks[0].color.as_deref(),
            Some("#ff0000")
        );
        assert!(app.arrow_editor.as_ref().unwrap().status.contains("颜色"));
        bad.color = "#ff0000".into();
        bad.start_inclination = "bad".into();
        assert!(!app.apply_arrow_editor_form(&ctx, &bad));
        assert!(app.arrow_editor.as_ref().unwrap().status.contains("控制点"));
        assert_eq!(
            app.map.find(a).unwrap().arrowlinks[0].start_inclination(),
            Some((120.0, 30.0))
        );
        // 无变化保存：不产生撤销
        app.open_arrow_editor(a, 0, &ctx);
        let same = app.arrow_editor.clone().unwrap();
        let undo_same = app.undo.len();
        assert!(!app.apply_arrow_editor_form(&ctx, &same));
        assert_eq!(app.undo.len(), undo_same);
        app.close_arrow_editor();
        // 失效目标：保留原 DESTINATION 与未知属性，计入保存风险（交 T04）
        let c = app.map.add_child(root, "C", None).unwrap();
        app.map.find_mut(c).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_gone".into(),
            target: None,
            start_arrow: Some("None".into()),
            end_arrow: Some("Default".into()),
            color: None,
            extra_attrs: vec![("ID".into(), "Arrow_ID_gone".into())],
        });
        let edit = ArrowLinkEdit {
            start_arrow: Some("Default".into()),
            end_arrow: Some("None".into()),
            color: Some("#00ff00".into()),
            shape: Some("LINE".into()),
            start_inclination: Some("10;0;".into()),
            end_inclination: None,
        };
        let undo_gone = app.undo.len();
        assert!(app.apply_arrowlink_edit(c, 0, &edit, &ctx));
        assert_eq!(app.undo.len(), undo_gone + 1);
        let gone = app.map.find(c).unwrap().arrowlinks[0].clone();
        assert_eq!(gone.target, None);
        assert_eq!(gone.destination, "ID_gone");
        assert_eq!(gone.extra_value("ID"), Some("Arrow_ID_gone"));
        assert_eq!(
            crate::model::ArrowDirection::from_link(&gone),
            Some(crate::model::ArrowDirection::Backward)
        );
        let risks = app.map.save_risks();
        assert!(risks
            .iter()
            .any(|r| r.what.contains("无法解析目标的 arrowlink") && r.count == 1));
        let xml = mm::to_xml(&app.map).unwrap();
        assert!(xml.contains("<arrowlink DESTINATION=\"ID_gone\""));
        assert!(xml.contains("SHAPE=\"LINE\""));
        assert!(xml.contains("ID=\"Arrow_ID_gone\""));
        // 撤销回到编辑前，失效目标仍在
        app.do_undo(&ctx);
        let restored = &app.map.find(c).unwrap().arrowlinks[0];
        assert_eq!(restored.end_arrow.as_deref(), Some("Default"));
        assert_eq!(restored.destination, "ID_gone");
    }

    #[test]
    fn t42_克隆命令双向同步解除与普通复制分离() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        app.select_only(a);
        // 普通 Ctrl+D 复制不建立克隆关系
        app.duplicate_selected_branch(&ctx);
        assert_eq!(app.map.root.children.len(), 2);
        assert_eq!(app.map.clone_group_count(), 0);
        assert!(!app
            .map
            .is_clone_member(app.selected.expect("复制后应选中副本")));
        // 克隆：一次撤销，选中新克隆
        app.select_only(a);
        app.map.find_mut(a).unwrap().file_id = Some("ID_A".into());
        let undo_before = app.undo.len();
        app.clone_selected_branch(&ctx);
        assert_eq!(app.map.clone_group_count(), 1);
        let clone = app.selected.expect("应选中新克隆");
        assert!(app.map.is_clone_member(clone));
        assert_eq!(app.map.clone_members_of(a).unwrap(), vec![a, clone]);
        assert_eq!(app.undo.len(), undo_before + 1);
        assert_eq!(app.map.find(clone).unwrap().children.len(), 1);
        assert_ne!(
            app.map.find(a).unwrap().file_id,
            app.map.find(clone).unwrap().file_id
        );
        // 普通复制/粘贴克隆节点：副本独立，不带克隆关系
        app.select_only(clone);
        app.copy_selected(&ctx);
        app.select_only(root);
        app.paste_into_selected(&ctx, None);
        let pasted = app.selected.expect("粘贴后应选中新节点");
        assert_ne!(pasted, clone);
        assert!(
            !app.map.is_clone_member(pasted),
            "普通复制/粘贴不应产生克隆成员"
        );
        assert_eq!(app.map.clone_group_count(), 1);
        // 编辑源子树：经 touch 自动同步到克隆
        app.select_only(a1);
        app.start_edit(a1, false, app.dirty);
        if let Some(ed) = app.editing.as_mut() {
            ed.buf = "A1改".into();
        }
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(a1).unwrap().text, "A1改");
        let clone_child = app.map.find(clone).unwrap().children[0].id;
        assert_eq!(app.map.find(clone_child).unwrap().text, "A1改");
        // 编辑克隆子树：反向同步回源
        app.start_edit(clone_child, false, app.dirty);
        if let Some(ed) = app.editing.as_mut() {
            ed.buf = "克隆改".into();
        }
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(clone_child).unwrap().text, "克隆改");
        assert_eq!(app.map.find(a1).unwrap().text, "克隆改");
        // 源子树新增子节点并提交：同步到克隆对应子树
        app.select_only(a1);
        app.add_child_node(&ctx);
        let new_id = app.editing.as_ref().expect("新增节点应进入编辑").id;
        if let Some(ed) = app.editing.as_mut() {
            ed.buf = "新增".into();
        }
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(new_id).unwrap().text, "新增");
        let clone_node_child = app.map.find(clone).unwrap().children[0].id;
        assert_eq!(clone_node_child, clone_child, "同步保留既有成员子节点 ID");
        assert_eq!(app.map.find(clone_child).unwrap().children.len(), 1);
        assert_eq!(app.map.find(clone_child).unwrap().children[0].text, "新增");
        // 解除克隆：克隆成为独立节点，互不再同步
        app.select_only(clone);
        let undo_detach = app.undo.len();
        app.detach_clone_selected(&ctx);
        assert_eq!(app.map.clone_group_count(), 0);
        assert_eq!(app.undo.len(), undo_detach + 1);
        assert!(!app.map.is_clone_member(clone));
        app.start_edit(clone_child, false, app.dirty);
        if let Some(ed) = app.editing.as_mut() {
            ed.buf = "独立".into();
        }
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(clone_child).unwrap().text, "独立");
        assert_eq!(app.map.find(a1).unwrap().text, "克隆改", "解除后不应再同步");
        // 根节点克隆失败：不保留撤销记录、不修改文档
        app.select_only(root);
        let undo_root = app.undo.len();
        let total_before = app.map.total_nodes();
        app.clone_selected_branch(&ctx);
        assert_eq!(app.undo.len(), undo_root);
        assert_eq!(app.map.total_nodes(), total_before);
        assert!(app.status.contains("根节点不能创建克隆节点"));
        // 重新建立克隆；组内成员/后代/包含成员的分支再次克隆均拒绝
        app.select_only(a);
        app.clone_selected_branch(&ctx);
        let clone2 = app.selected.expect("应选中第二克隆");
        assert_eq!(app.map.clone_group_count(), 1);
        let total_before = app.map.total_nodes();
        for id in [clone2, a1] {
            app.select_only(id);
            let undo_nested = app.undo.len();
            app.clone_selected_branch(&ctx);
            assert_eq!(app.undo.len(), undo_nested, "嵌套克隆失败不应保留撤销");
            assert_eq!(app.map.total_nodes(), total_before);
            assert_eq!(app.map.clone_group_count(), 1);
        }
        // 多成员同时被改为不同内容：touch 时解除克隆并保留各自数据，不伪装同步成功
        let c2_child = app.map.find(clone2).unwrap().children[0].id;
        app.map.find_mut(a1).unwrap().text = "左侧独立".into();
        app.map.find_mut(c2_child).unwrap().text = "右侧独立".into();
        app.touch();
        assert_eq!(app.map.clone_group_count(), 0);
        assert!(app.clone_notice.as_deref().unwrap_or("").contains("解除"));
        assert_eq!(app.map.find(a1).unwrap().text, "左侧独立");
        assert_eq!(app.map.find(c2_child).unwrap().text, "右侧独立");
        // 保存后重开：克隆关系不持久化，但每个成员都保留完整独立数据
        let xml = mm::to_xml(&app.map).unwrap();
        assert!(!xml.to_ascii_lowercase().contains("clone"));
        let reopened = mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(reopened.clone_group_count(), 0);
        // 源 A 及其子树与克隆 A 的子树都完整写出（按文档顺序：源、克隆、后续副本/粘贴）
        assert_eq!(reopened.root.children[0].children[0].text, "左侧独立");
        assert_eq!(reopened.root.children[1].children[0].text, "右侧独立");
        assert_eq!(
            reopened.root.children[1].children[0].children[0].text,
            "新增"
        );
    }

    #[test]
    fn t42_克隆同步一次撤销并保留克隆关系() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let a1 = app.map.add_child(a, "A1", None).unwrap();
        app.select_only(a);
        app.clone_selected_branch(&ctx);
        let clone = app.selected.unwrap();
        let clone_child = app.map.find(clone).unwrap().children[0].id;
        // 编辑源子节点并提交（一次撤销记录；自动同步到克隆）
        app.start_edit(a1, false, app.dirty);
        if let Some(ed) = app.editing.as_mut() {
            ed.buf = "第一次".into();
        }
        let undo_before = app.undo.len();
        app.commit_edit(&ctx);
        assert_eq!(app.undo.len(), undo_before + 1);
        assert_eq!(app.map.find(a1).unwrap().text, "第一次");
        assert_eq!(app.map.find(clone_child).unwrap().text, "第一次");
        // 一次撤销：源与克隆都恢复，克隆组与成员保持不变
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a1).unwrap().text, "A1");
        assert_eq!(app.map.find(clone_child).unwrap().text, "A1");
        assert_eq!(app.map.clone_group_count(), 1);
        assert_eq!(app.map.clone_members_of(a).unwrap(), vec![a, clone]);
        // 撤销后再次编辑仍能同步（基线一致）
        app.start_edit(a1, false, app.dirty);
        if let Some(ed) = app.editing.as_mut() {
            ed.buf = "第二次".into();
        }
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(clone_child).unwrap().text, "第二次");
        // 重做/撤销来回切换不破坏克隆组
        app.do_undo(&ctx);
        app.do_redo(&ctx);
        assert_eq!(app.map.find(a1).unwrap().text, "第二次");
        assert_eq!(app.map.find(clone_child).unwrap().text, "第二次");
        assert_eq!(app.map.clone_group_count(), 1);
    }

    #[test]
    fn t38_t39_链接确认链接管理与箭头编辑窗口可渲染() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        app.map.find_mut(a).unwrap().link = Some("https://example.com/x".into());
        app.map.find_mut(a).unwrap().extra_links = vec!["#ID_B".into()];
        app.map.find_mut(b).unwrap().file_id = Some("ID_B".into());
        app.map.find_mut(a).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_B".into(),
            target: Some(b),
            start_arrow: Some("None".into()),
            end_arrow: Some("Default".into()),
            color: Some("#2563eb".into()),
            extra_attrs: vec![("SHAPE".into(), "CUBIC_CURVE".into())],
        });
        app.select_only(a);
        let input = || eframe::egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
            ..Default::default()
        };
        // 1) 外部链接确认窗口
        app.open_link(&ctx);
        assert!(app.pending_link_open.is_some());
        let out = ctx.run(input(), |ctx| app.link_windows(ctx));
        assert!(!out.shapes.is_empty(), "外部资源确认窗口应产生绘制内容");
        app.cancel_link_open(&ctx);
        // 2) 链接管理窗口
        app.open_link_editor(&ctx);
        let out = ctx.run(input(), |ctx| app.link_windows(ctx));
        assert!(!out.shapes.is_empty(), "链接管理窗口应产生绘制内容");
        app.close_link_editor();
        // 3) 箭头编辑窗口
        app.open_arrow_editor(a, 0, &ctx);
        let out = ctx.run(input(), |ctx| app.link_windows(ctx));
        assert!(!out.shapes.is_empty(), "箭头编辑窗口应产生绘制内容");
        app.close_arrow_editor();
        // 4) 缺失目标提示窗口
        app.link_notice = Some("当前导图中找不到节点 ID「ID_missing」".into());
        let out = ctx.run(input(), |ctx| app.link_windows(ctx));
        assert!(!out.shapes.is_empty(), "链接提示窗口应产生绘制内容");
        app.dismiss_link_notice();
    }

    #[test]
    fn t38_t42_链接后退与克隆快捷键() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        app.map.find_mut(a).unwrap().file_id = Some("ID_A".into());
        app.map.find_mut(b).unwrap().file_id = Some("ID_B".into());
        app.map.find_mut(a).unwrap().link = Some("#ID_B".into());
        app.select_only(a);
        app.open_link(&ctx);
        assert_eq!(app.selected, Some(b));
        let ctrl_shift = eframe::egui::Modifiers {
            command: true,
            shift: true,
            ..Default::default()
        };
        // Ctrl+Shift+← / → 链接后退 / 前进
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::ArrowLeft)],
            ctrl_shift,
        );
        assert_eq!(app.selected, Some(a));
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::ArrowRight)],
            ctrl_shift,
        );
        assert_eq!(app.selected, Some(b));
        // Ctrl+Shift+D 创建克隆；Ctrl+D 仍为普通复制（不建立克隆关系）
        app.select_only(a);
        run_shortcuts(
            &mut app,
            &ctx,
            vec![key_event(eframe::egui::Key::D)],
            ctrl_shift,
        );
        assert_eq!(app.map.clone_group_count(), 1);
        assert!(app
            .map
            .is_clone_member(app.selected.expect("克隆后应选中新节点")));
        app.select_only(a);
        let ctrl = eframe::egui::Modifiers {
            command: true,
            ..Default::default()
        };
        run_shortcuts(&mut app, &ctx, vec![key_event(eframe::egui::Key::D)], ctrl);
        assert_eq!(app.map.clone_group_count(), 1);
        assert!(!app
            .map
            .is_clone_member(app.selected.expect("普通复制后应选中副本")));
    }

    // -----------------------------------------------------------------------
    // T38/T39/T42 与 T23/T27/T28/T32/T35/T41/T46/T47 集成测试
    // -----------------------------------------------------------------------

    #[test]
    fn t38_t39_t42_只读阻止链接箭头克隆写入且导航可用() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        let c1 = app.map.add_child(c, "C1", None).unwrap();
        app.map.find_mut(a).unwrap().file_id = Some("ID_A".into());
        app.map.find_mut(b).unwrap().file_id = Some("ID_B".into());
        // 只读前建立多链接、箭头与克隆组，供只读态验证“写入被拒、状态保留”。
        app.select_only(a);
        assert!(app.add_node_link(a, "https://example.com/a", &ctx));
        app.add_arrowlink(a, b, &ctx);
        app.map.find_mut(c).unwrap().file_id = Some("ID_C".into());
        app.select_only(c);
        app.clone_selected_branch(&ctx);
        let clone_c = app.selected.expect("克隆后应选中克隆节点");
        assert_eq!(app.map.clone_group_count(), 1);
        let before_xml = mm::to_xml(&app.map).unwrap();
        let undo_before = app.undo.len();
        app.dirty = false;
        app.prefs.read_only = true;

        // 箭头写入被方法级阻止（新增/删除/编辑/撤销不产生）。
        let arrows_before = app.map.find(a).unwrap().arrowlinks.len();
        app.add_arrowlink(b, a, &ctx);
        assert_eq!(app.map.find(b).unwrap().arrowlinks.len(), 0);
        assert!(app.status.contains("只读模式"));
        app.remove_arrowlink(a, 0, &ctx);
        assert_eq!(app.map.find(a).unwrap().arrowlinks.len(), arrows_before);
        let edit = ArrowLinkEdit {
            start_arrow: None,
            end_arrow: None,
            color: Some("#00ff00".into()),
            shape: Some("LINE".into()),
            start_inclination: Some("10;0;".into()),
            end_inclination: None,
        };
        assert!(!app.apply_arrowlink_edit(a, 0, &edit, &ctx));
        assert!(app.map.find(a).unwrap().arrowlinks[0].color.is_none());
        app.open_arrow_editor(a, 0, &ctx);
        let mut state = app.arrow_editor.clone().expect("编辑窗口仍可打开查看");
        state.color = "#ff0000".into();
        assert!(!app.apply_arrow_editor_form(&ctx, &state));
        assert!(app.arrow_editor.is_some(), "只读拒绝保存后保留编辑窗口");
        assert!(app
            .arrow_editor
            .as_ref()
            .unwrap()
            .status
            .contains("只读模式"));
        app.close_arrow_editor();
        // 链接写入被方法级阻止。
        assert!(!app.add_node_link(a, "extra", &ctx));
        assert!(!app.remove_node_link(a, 0, &ctx));
        assert!(!app.promote_node_link(a, 0, &ctx));
        assert!(!app.add_internal_link_to_node(b, a, &ctx));
        // 复制已有 ID 的节点链接允许（查看/分享）；需要补写 ID 时阻止。
        app.select_only(a);
        app.copy_node_link_local(&ctx);
        assert_eq!(app.clipboard_text.as_deref(), Some("#ID_A"));
        assert!(app.map.find(c1).unwrap().file_id.is_none());
        app.select_only(c1);
        app.clipboard_text = Some("保留".into());
        app.copy_node_link_local(&ctx);
        assert_eq!(
            app.clipboard_text.as_deref(),
            Some("保留"),
            "只读下不得为复制链接补写 ID"
        );
        assert!(app.status.contains("只读模式"));
        // 克隆创建/解除被阻止。
        app.select_only(a);
        app.clone_selected_branch(&ctx);
        app.detach_clone_selected(&ctx);
        assert_eq!(app.map.clone_group_count(), 1);
        assert_eq!(app.map.clone_members_of(c).unwrap(), vec![c, clone_c]);
        // T33/T37/T47：只读下复制样式快照允许，但套用样式、改背景、改图标（T36/T37）均被拒绝。
        assert!(app.copy_node_style(b, &ctx), "只读下复制样式快照不写文档");
        app.select_only(a);
        assert_eq!(app.apply_style_to_selected(&ctx, false), 0);
        assert!(app.status.contains("只读模式"));
        let icons_before = app.map.find(a).unwrap().icons.clone();
        app.toggle_node_icon(a, "idea", &ctx);
        app.clear_node_icons(a, &ctx);
        app.remove_node_icon_at(a, 0, &ctx);
        app.move_node_icon(a, 0, 1, &ctx);
        assert_eq!(app.map.find(a).unwrap().icons, icons_before);
        let bg_before = app.map.find(a).unwrap().background.clone();
        app.set_node_background(a, Some("#123456"), &ctx);
        assert_eq!(app.map.find(a).unwrap().background, bg_before);
        // 备注/富文本写入被阻止（T28/T02 只读守卫）。
        assert!(!app.apply_note_edit(a, "只读备注", "#ID_B", true, &ctx));
        app.apply_rich_edit(a, "<b>只读富文本</b>", &ctx);
        app.open_note_editor(&ctx);
        assert!(app.note_editor.is_none());
        app.open_rich_editor(a, &ctx);
        assert!(app.rich_editor.is_none());
        // 全部失败路径不得修改地图、脏标记或撤销栈。
        assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);
        assert_eq!(app.undo.len(), undo_before);
        assert!(!app.dirty);
        // 导航/选择/查看仍可用。
        app.map.find_mut(a).unwrap().link = Some("#ID_B".into());
        app.select_only(a);
        app.open_link(&ctx);
        assert_eq!(app.selected, Some(b), "只读模式仍应允许图内链接跳转");
        app.link_back(&ctx);
        assert_eq!(app.selected, Some(a));
        app.open_link_editor(&ctx);
        assert!(app.link_editor.is_some());
        app.close_link_editor();
        app.map.find_mut(a).unwrap().link = Some("https://example.com/view".into());
        app.open_link(&ctx);
        assert!(
            app.pending_link_open.is_some(),
            "只读模式仍允许进入外部资源确认窗口"
        );
        app.cancel_link_open(&ctx);
        // 只读视图不改变克隆组状态。
        assert_eq!(app.map.clone_group_count(), 1);
    }

    #[test]
    fn t38_链接跳转与过滤专注路径视图协同() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "A", None).unwrap();
        let b = app.map.add_child(root, "B", None).unwrap();
        let c = app.map.add_child(root, "C", None).unwrap();
        let c1 = app.map.add_child(c, "C1", None).unwrap();
        app.map.find_mut(a).unwrap().file_id = Some("ID_A".into());
        app.map.find_mut(b).unwrap().file_id = Some("ID_B".into());
        app.map.find_mut(b).unwrap().icons.push("idea".into());
        // 只匹配 B 的过滤：A/C/C1 被隐藏。
        app.filter.conditions = vec![FilterCondition::Icon {
            icon: "idea".into(),
        }];
        app.apply_filter(&ctx);
        assert!(app.filter.active);
        assert!(app.map.find(a).unwrap().filter_hidden);
        // 从可见的 B 跳到被过滤隐藏的 A：跳转时清除过滤以显示目标。
        app.map.find_mut(b).unwrap().link = Some("#ID_A".into());
        app.select_only(b);
        app.open_link(&ctx);
        assert_eq!(app.selected, Some(a));
        assert!(!app.filter.active, "链接跳转到隐藏目标时应清除过滤");
        assert!(!app.map.find(a).unwrap().filter_hidden);
        assert!(app.status.contains("已通过链接跳转"));
        // 专注模式下跳到专注范围之外的节点：自动退出专注（投影协同）。
        app.select_only(c);
        app.enter_focus(&ctx);
        assert_eq!(app.focus_root, Some(c));
        app.open_link_value("#ID_A", &ctx);
        assert_eq!(app.selected, Some(a));
        assert!(app.focus_root.is_none(), "链接跳到专注范围外应退出专注视图");
        // 仅路径模式下跳到路径外节点：自动退出仅路径。
        app.select_only(c1);
        app.show_only_path_cmd(&ctx);
        assert_eq!(app.path_only, Some(c1));
        app.open_link_value("#ID_B", &ctx);
        assert_eq!(app.selected, Some(b));
        assert!(
            app.path_only.is_none(),
            "链接跳到仅路径范围外应退出仅路径视图"
        );
    }

    #[test]
    fn t42_克隆同步富文本备注图片与时间戳() {
        let ctx = Context::default();
        let dir = tabs_dir("t42-rich");
        let map_dir = dir.join("map");
        std::fs::create_dir_all(map_dir.join("images")).unwrap();
        std::fs::write(
            map_dir.join("images/pic.png"),
            test_png(8, 8, [20, 120, 220, 255]),
        )
        .unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.file_path = Some(map_dir.join("map.mm"));
        let root = app.map.root.id;
        let a = app.map.add_child(root, "源标题", None).unwrap();
        let _a1 = app.map.add_child(a, "子", None).unwrap();
        {
            let n = app.map.find_mut(a).unwrap();
            n.file_id = Some("ID_RICH".into());
            n.created = Some("1000".into());
            n.modified = Some("1000".into());
            n.rich_html = Some(
                "<html><head></head><body><p><b>源标题</b> <img src=\"images/pic.png\"/></p><table><tr><td>表格格</td></tr></table></body></html>".into(),
            );
            n.note = Some("源备注".into());
            n.note_html = Some(
                "<html><head></head><body><p>源备注</p><table><tr><td>备注格</td></tr></table></body></html>".into(),
            );
        }
        app.select_only(a);
        app.clone_selected_branch(&ctx);
        let clone = app.selected.expect("应选中克隆");
        assert_eq!(
            app.map.find(clone).unwrap().rich_html,
            app.map.find(a).unwrap().rich_html,
            "克隆应完整复制富文本标题与图片引用"
        );
        assert_eq!(
            app.map.find(clone).unwrap().note_html,
            app.map.find(a).unwrap().note_html
        );
        // 编辑源标题（含表格/图片）与备注（面板富文本含表格）→ 克隆同步。
        app.apply_rich_edit(
            a,
            "<b>新标题</b> <table><tr><td>新格</td></tr></table> <img src=\"images/pic.png\"/>",
            &ctx,
        );
        let src_rich = app.map.find(a).unwrap().rich_html.clone().unwrap();
        assert!(src_rich.contains("新标题") && src_rich.contains("images/pic.png"));
        assert_eq!(
            app.map.find(clone).unwrap().rich_html.as_deref(),
            Some(src_rich.as_str())
        );
        assert_eq!(
            app.map.find(clone).unwrap().text,
            app.map.find(a).unwrap().text
        );
        assert!(app.apply_note_panel_edit(
            a,
            "<p>新备注</p><table><tr><td>新备注格</td></tr></table>",
            &ctx
        ));
        let src_note = app.map.find(a).unwrap().note_html.clone().unwrap();
        assert!(src_note.contains("新备注格"));
        assert_eq!(
            app.map.find(clone).unwrap().note_html.as_deref(),
            Some(src_note.as_str())
        );
        assert_eq!(
            app.map.find(clone).unwrap().note,
            app.map.find(a).unwrap().note
        );
        // T41：两侧 modified 都被更新且保持原 created（各成员自身生命周期）。
        let src = app.map.find(a).unwrap().clone();
        let clo = app.map.find(clone).unwrap().clone();
        assert_eq!(src.created.as_deref(), Some("1000"));
        assert_eq!(clo.created.as_deref(), Some("1000"));
        assert_ne!(src.modified.as_deref(), Some("1000"));
        assert_eq!(src.modified, clo.modified, "同一次同步两侧修改时间一致");
        // 历史指纹随之变化。
        let h_before = history_node_content_hash(&app.map.find(clone).unwrap().clone());
        assert!(app.apply_note_panel_edit(clone, "<p>克隆侧备注</p>", &ctx));
        assert_eq!(app.map.find(a).unwrap().note.as_deref(), Some("克隆侧备注"));
        assert_eq!(
            app.map.find(a).unwrap().note,
            app.map.find(clone).unwrap().note
        );
        let h_after = history_node_content_hash(&app.map.find(clone).unwrap().clone());
        assert_ne!(h_before, h_after, "克隆同步后的内容变化应反映在历史指纹");
        // 保存重开：富文本/备注完整保留，重开后不再有运行期克隆关系。
        let xml = mm::to_xml(&app.map).unwrap();
        assert!(!xml.contains("freemind-rs-clone"));
        let reopened = mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(reopened.clone_group_count(), 0);
        let with_rich = reopened
            .root
            .children
            .iter()
            .filter(|n| {
                n.rich_html
                    .as_deref()
                    .is_some_and(|h| h.contains("新标题") && h.contains("images/pic.png"))
            })
            .count();
        assert!(with_rich >= 2, "源与克隆重开后都应保留富文本标题与图片引用");
        assert!(reopened
            .root
            .children
            .iter()
            .any(|n| n.note.as_deref() == Some("克隆侧备注")));
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t42_克隆跨标签页隔离且冲突解除保留富文本原数据() {
        let ctx = Context::default();
        let dir = tabs_dir("t42-tabs");
        let fa = write_tab_file(&dir, "a.mm", "A根", &["甲"]);
        let fb = write_tab_file(&dir, "b.mm", "B根", &["乙"]);
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.open_path_with_backup(&fa, &ctx);
        app.open_path_with_backup(&fb, &ctx);
        assert_eq!(app.tabs.active, 1);
        // 在 B 标签页建立克隆组，并放入富文本标题/备注与图片引用。
        let src = app.map.root.children[0].id;
        {
            let n = app.map.find_mut(src).unwrap();
            n.file_id = Some("ID_B_SRC".into());
            n.rich_html = Some(
                "<html><body><p><b>B富文本</b></p><img src=\"images/b.png\"/><table><tr><td>格</td></tr></table></body></html>".into(),
            );
            n.note = Some("B备注".into());
            n.note_html = Some(
                "<html><body><p>B备注</p><table><tr><td>备注格</td></tr></table></body></html>"
                    .into(),
            );
        }
        app.select_only(src);
        app.clone_selected_branch(&ctx);
        let clone = app.selected.expect("应选中克隆");
        assert_eq!(app.map.clone_group_count(), 1);
        // 切到 A 标签页：克隆关系不串用；编辑 A 不影响 B。
        app.switch_tab(0, &ctx);
        assert_eq!(app.map.clone_group_count(), 0);
        let a_child = app.map.root.children[0].id;
        app.start_edit(a_child, false, app.dirty);
        if let Some(ed) = app.editing.as_mut() {
            ed.buf = "A改".into();
        }
        app.commit_edit(&ctx);
        assert_eq!(app.map.find(a_child).unwrap().text, "A改");
        // 切回 B：克隆组与内容仍在，富文本与备注未被 A 标签页或切换破坏。
        app.switch_tab(1, &ctx);
        assert_eq!(app.map.clone_group_count(), 1);
        assert_eq!(app.map.clone_members_of(src).unwrap(), vec![src, clone]);
        assert_eq!(
            app.map.find(clone).unwrap().rich_html,
            app.map.find(src).unwrap().rich_html
        );
        // 两成员同时被改为不同内容：touch 时解除克隆并保留各自富文本/备注（不丢图不丢表）。
        let src_rich = "<html><body><p><b>源侧新富文本</b></p><img src=\"images/src.png\"/><table><tr><td>源表</td></tr></table></body></html>".to_string();
        let clone_rich = "<html><body><p><b>克隆侧新富文本</b></p><img src=\"images/clone.png\"/><table><tr><td>克隆表</td></tr></table></body></html>".to_string();
        let src_note =
            "<html><body><p>源侧备注</p><table><tr><td>源备注格</td></tr></table></body></html>"
                .to_string();
        let clone_note = "<html><body><p>克隆侧备注</p><table><tr><td>克隆备注格</td></tr></table></body></html>".to_string();
        {
            let n = app.map.find_mut(src).unwrap();
            n.rich_html = Some(src_rich.clone());
            n.note = Some("源侧备注".into());
            n.note_html = Some(src_note.clone());
        }
        {
            let n = app.map.find_mut(clone).unwrap();
            n.rich_html = Some(clone_rich.clone());
            n.note = Some("克隆侧备注".into());
            n.note_html = Some(clone_note.clone());
        }
        let nodes_before = app.map.total_nodes();
        app.touch();
        assert_eq!(app.map.clone_group_count(), 0);
        assert!(app.clone_notice.as_deref().unwrap_or("").contains("解除"));
        assert_eq!(
            app.map.total_nodes(),
            nodes_before,
            "冲突解除不得丢节点/子树"
        );
        assert_eq!(
            app.map.find(src).unwrap().rich_html.as_deref(),
            Some(src_rich.as_str())
        );
        assert_eq!(
            app.map.find(src).unwrap().note_html.as_deref(),
            Some(src_note.as_str())
        );
        assert_eq!(
            app.map.find(clone).unwrap().rich_html.as_deref(),
            Some(clone_rich.as_str())
        );
        assert_eq!(
            app.map.find(clone).unwrap().note_html.as_deref(),
            Some(clone_note.as_str())
        );
        // 保存风险仍可汇总（结构失效但没有未解析箭头时为空）；rich 图片引用不被改写。
        assert!(app
            .map
            .find(src)
            .unwrap()
            .rich_html
            .as_deref()
            .unwrap()
            .contains("images/src.png"));
        assert!(app
            .map
            .find(clone)
            .unwrap()
            .rich_html
            .as_deref()
            .unwrap()
            .contains("images/clone.png"));
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t42_克隆同步后条件过滤视图重算() {
        let ctx = Context::default();
        let mut app = test_app();
        let root = app.map.root.id;
        let a = app.map.add_child(root, "源", None).unwrap();
        app.map
            .find_mut(a)
            .unwrap()
            .attributes
            .push(("tag".into(), "hot".into()));
        app.select_only(a);
        app.clone_selected_branch(&ctx);
        let clone = app.selected.expect("应选中克隆");
        app.filter.conditions = vec![FilterCondition::Attribute {
            key: "tag".into(),
            value: Some("hot".into()),
        }];
        app.apply_filter(&ctx);
        assert!(!app.map.find(a).unwrap().filter_hidden);
        assert!(
            !app.map.find(clone).unwrap().filter_hidden,
            "克隆复制属性后应同样匹配过滤"
        );
        // 只改源节点属性：克隆同步后属性一致，过滤重算使两者同时被隐藏。
        app.set_node_attribute(a, "tag", "cold", AttributeDuplicatePolicy::Overwrite, &ctx);
        assert_eq!(
            app.map.find(clone).unwrap().attributes,
            vec![("tag".to_string(), "cold".to_string())]
        );
        assert!(
            app.map.find(a).unwrap().filter_hidden,
            "源节点不再匹配过滤应隐藏"
        );
        assert!(
            app.map.find(clone).unwrap().filter_hidden,
            "克隆同步后不再匹配过滤也应隐藏"
        );
        // 清除过滤恢复可见，克隆组与文本保持一致。
        app.clear_filter(&ctx);
        assert!(!app.map.find(a).unwrap().filter_hidden);
        assert!(!app.map.find(clone).unwrap().filter_hidden);
        assert_eq!(app.map.clone_group_count(), 1);
        assert_eq!(
            app.map.find(a).unwrap().text,
            app.map.find(clone).unwrap().text
        );
    }

    #[test]
    fn t33_t34_t37_克隆复制合并保存保留自定义图标主题样式与未知属性() {
        let ctx = Context::default();
        let dir = tabs_dir("t37-clone");
        let map_dir = dir.join("map");
        std::fs::create_dir_all(&map_dir).unwrap();
        let source_icon = dir.join("badge.png");
        std::fs::write(&source_icon, test_png(16, 16, [200, 80, 40, 255])).unwrap();
        let mut app = test_app();
        app.backup_root = Some(dir.join("backups"));
        app.tabs.session_path_override = Some(dir.join("session.json"));
        app.file_path = Some(map_dir.join("map.mm"));
        let root = app.map.root.id;
        let a = app.map.add_child(root, "甲", None).unwrap();
        let _b = app.map.add_child(root, "乙", None).unwrap();
        // 主题样式（T33/T34 节点外观）、未知属性与自定义图标（T37）。
        {
            let n = app.map.find_mut(a).unwrap();
            n.color = Some("#112233".into());
            n.background = Some("#f0f0f0".into());
            n.style = Some("bubble".into());
            n.max_width = Some(280.0);
            n.wrap = Some(true);
            n.padding_x = Some(10.0);
            n.padding_y = Some(4.0);
            n.border_color = Some("#445566".into());
            n.border_width = Some(2.0);
            n.border_dash = Some("DASHES".into());
            n.cloud = Some("#eeeeee".into());
            n.cloud_shape = Some("STAR".into());
            n.edge = Some(EdgeStyle {
                color: Some("#334455".into()),
                style: Some("bezier".into()),
                width: Some(2.5),
                dash: Some("DASHES".into()),
            });
            n.extra_attrs = vec![
                ("X-CUSTOM".into(), "keep".into()),
                ("data-x".into(), "1".into()),
            ];
            n.attributes = vec![("tag".into(), "v".into())];
            n.file_id = Some("ID_THEME".into());
            n.link = Some("https://example.com/theme".into());
        }
        app.select_only(a);
        let icon_code = app
            .import_custom_icon_file(&source_icon, &ctx)
            .expect("导入自定义图标");
        assert_eq!(icon_code, "user:badge.png");
        assert!(app
            .map
            .find(a)
            .unwrap()
            .icons
            .iter()
            .any(|i| i == "user:badge.png"));
        app.toggle_node_icon(a, "idea", &ctx);
        // 克隆：自定义图标、主题样式与未知属性完整复制。
        app.select_only(a);
        app.clone_selected_branch(&ctx);
        let clone = app.selected.expect("应选中克隆");
        {
            let src = app.map.find(a).unwrap();
            let c = app.map.find(clone).unwrap();
            assert_eq!(c.icons, src.icons);
            assert_eq!(c.extra_attrs, src.extra_attrs);
            assert_eq!(c.attributes, src.attributes);
            assert_eq!(c.edge, src.edge);
            assert_eq!(c.cloud_shape, src.cloud_shape);
            assert_eq!(c.link, src.link);
            assert_ne!(c.file_id, src.file_id, "克隆应使用独立文件内 ID");
        }
        // 源节点修改图标/外观/未知属性，再用公开写入命令触发 touch → 克隆同步。
        app.toggle_node_icon(a, "star", &ctx);
        {
            let n = app.map.find_mut(a).unwrap();
            n.extra_attrs.push(("X-NEW".into(), "克隆也要有".into()));
            n.edge.as_mut().unwrap().dash = Some("DOT".into());
            n.cloud_shape = Some("ARC".into());
            n.border_color = Some("#778899".into());
        }
        app.set_node_background(a, Some("#ffffff"), &ctx);
        {
            let src = app.map.find(a).unwrap();
            let c = app.map.find(clone).unwrap();
            assert!(c.icons.contains(&"star".to_string()));
            assert!(c.icons.contains(&"user:badge.png".to_string()));
            assert_eq!(c.extra_attrs, src.extra_attrs);
            assert_eq!(c.edge, src.edge);
            assert_eq!(c.cloud_shape.as_deref(), Some("ARC"));
            assert_eq!(c.border_color.as_deref(), Some("#778899"));
        }
        // 普通复制/粘贴同样保留自定义图标、主题样式与未知属性（且不带克隆关系）。
        app.select_only(a);
        app.copy_selected(&ctx);
        app.select_only(root);
        app.paste_into_selected(&ctx, None);
        let pasted = app.selected.expect("粘贴后应选中副本");
        assert!(!app.map.is_clone_member(pasted));
        {
            let src = app.map.find(a).unwrap();
            let p = app.map.find(pasted).unwrap();
            assert_eq!(p.icons, src.icons);
            assert_eq!(p.extra_attrs, src.extra_attrs);
            assert_eq!(p.edge, src.edge);
            assert_eq!(p.color, src.color);
            assert_eq!(p.background, src.background);
            assert_eq!(p.file_id, None, "普通粘贴不复制文件内 ID");
        }
        // 合并：保留第一个节点的主题样式/自定义图标/未知属性，图标合并去重。
        let m1 = app.map.add_child(root, "M1", None).unwrap();
        let m2 = app.map.add_child(root, "M2", None).unwrap();
        {
            let n = app.map.find_mut(m1).unwrap();
            n.icons = vec!["user:badge.png".into(), "idea".into()];
            n.background = Some("#aaeecc".into());
            n.border_color = Some("#123456".into());
            n.cloud_shape = Some("ROUND_RECT".into());
            n.extra_attrs = vec![("X-MERGE".into(), "v".into())];
            n.edge = Some(EdgeStyle {
                color: Some("#00aa00".into()),
                style: None,
                width: Some(2.0),
                dash: Some("DASHES".into()),
            });
        }
        {
            let n = app.map.find_mut(m2).unwrap();
            n.icons = vec!["idea".into(), "user:badge.png".into(), "star".into()];
            n.background = Some("#ffdddd".into());
        }
        app.select_only(m1);
        app.toggle_select_node(m2);
        app.merge_selected_siblings(&ctx);
        if app.pending_merge.is_some() {
            app.confirm_merge(&ctx);
        }
        let merged = app.map.find(m1).expect("合并保留第一个节点");
        assert_eq!(merged.text, "M1\nM2");
        assert!(merged.icons.contains(&"user:badge.png".to_string()));
        assert!(merged.icons.contains(&"idea".to_string()));
        assert!(merged.icons.contains(&"star".to_string()));
        assert_eq!(merged.background.as_deref(), Some("#aaeecc"));
        assert_eq!(merged.border_color.as_deref(), Some("#123456"));
        assert_eq!(merged.cloud_shape.as_deref(), Some("ROUND_RECT"));
        assert_eq!(
            merged.extra_attrs,
            vec![("X-MERGE".to_string(), "v".to_string())]
        );
        assert_eq!(
            merged.edge.as_ref().and_then(|e| e.dash.as_deref()),
            Some("DASHES")
        );
        // 保存并重开：自定义图标引用、主题样式与未知属性完整保留。
        let xml = mm::to_xml(&app.map).unwrap();
        let reopened = mm::parse(xml.as_bytes()).unwrap();
        let ra = reopened
            .root
            .children
            .iter()
            .find(|n| n.text == "甲")
            .expect("甲应保留");
        assert!(ra.icons.iter().any(|i| i == "user:badge.png"));
        assert!(ra.icons.iter().any(|i| i == "star"));
        assert_eq!(
            ra.extra_attrs,
            vec![
                ("X-CUSTOM".to_string(), "keep".to_string()),
                ("data-x".to_string(), "1".to_string()),
                ("X-NEW".to_string(), "克隆也要有".to_string()),
            ]
        );
        assert_eq!(
            ra.edge.as_ref().and_then(|e| e.dash.as_deref()),
            Some("DOT")
        );
        assert_eq!(ra.cloud_shape.as_deref(), Some("ARC"));
        assert_eq!(ra.border_color.as_deref(), Some("#778899"));
        assert_eq!(ra.background.as_deref(), Some("#ffffff"));
        // 源、克隆、粘贴副本与合并节点都保留自定义图标引用。
        let with_user_icon = reopened
            .root
            .children
            .iter()
            .filter(|n| n.icons.iter().any(|i| i == "user:badge.png"))
            .count();
        assert!(
            with_user_icon >= 4,
            "源、克隆、粘贴副本与合并节点都应保留自定义图标引用，实际 {with_user_icon}"
        );
        // 自定义图标文件仍在原地图目录（复制/克隆/合并不删除或改写资源）。
        assert!(map_dir.join("icons/badge.png").exists());
        assert!(source_icon.exists());
        app.reset_transient_state();
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
