//! 应用核心状态、命令逻辑、剪贴板、搜索、偏好持久化与文件操作。
//!
//! 界面拆分结构：
//! - `app.rs`：状态与领域命令（撤销、剪贴板、搜索、文件/导入导出、样式编辑）
//! - `canvas.rs`：画布渲染、三区拖拽、右键菜单、内联编辑、箭头连线拾取与缩略图
//! - `ui.rs`：菜单栏、工具栏、搜索条、左侧大纲面板、右侧样式面板、状态栏与弹窗

use crate::export;
use crate::import;
use crate::layout::{self, Layout, LayoutMode, LayoutStyle};
use crate::mm;
use crate::model::{ArrowLink, EdgeStyle, MindMap, Node, NodeFont, NodeId};
use crate::text;
use crate::theme::ThemeMode;
use eframe::egui::{self, Context, Key, Pos2, Rect, Vec2};
use std::path::{Path, PathBuf};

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

/// 拖拽中的节点。
pub(crate) struct Dragging {
    pub(crate) id: NodeId,
    pub(crate) pointer: Pos2,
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
}

/// 富文本编辑对话框状态（编辑 `<body>` 内部的 HTML 标记）。
pub(crate) struct RichEditor {
    pub(crate) id: NodeId,
    /// 编辑中的 HTML 片段
    pub(crate) html: String,
    /// 对话框内的操作提示
    pub(crate) status: String,
}

/// 搜索栏状态（`Ctrl+F`）。
#[derive(Default)]
pub(crate) struct SearchState {
    pub(crate) open: bool,
    pub(crate) query: String,
    pub(crate) matches: Vec<NodeId>,
    pub(crate) current: usize,
    pub(crate) focus_input: bool,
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
#[derive(Clone, Copy, Debug)]
pub(crate) enum ExportKind {
    Png,
    Svg,
    Opml,
    Markdown,
}

/// 导入类型。
#[derive(Clone, Copy, Debug)]
pub(crate) enum ImportKind {
    Markdown,
    Opml,
}

/// 持久化偏好与最近打开的文件列表（零额外依赖的轻量纯文本存储）。
#[derive(Clone, Debug)]
pub(crate) struct AppPrefs {
    pub(crate) theme: ThemeMode,
    pub(crate) layout_mode: LayoutMode,
    pub(crate) auto_wrap: bool,
    pub(crate) show_outline: bool,
    pub(crate) show_inspector: bool,
    pub(crate) show_minimap: bool,
    pub(crate) recent_files: Vec<PathBuf>,
}

impl Default for AppPrefs {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Light,
            layout_mode: LayoutMode::MindMap,
            auto_wrap: true,
            show_outline: false,
            show_inspector: false,
            show_minimap: true,
            recent_files: Vec::new(),
        }
    }
}

impl AppPrefs {
    fn config_path() -> Option<PathBuf> {
        #[cfg(windows)]
        let base = std::env::var_os("APPDATA").map(PathBuf::from);
        #[cfg(not(windows))]
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
        base.map(|b| b.join("freemind-rs").join("prefs.txt"))
    }

    pub(crate) fn load() -> Self {
        let mut prefs = Self::default();
        let Some(path) = Self::config_path() else {
            return prefs;
        };
        let Ok(content) = std::fs::read_to_string(path) else {
            return prefs;
        };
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
                "recent" => {
                    let p = PathBuf::from(v.trim());
                    if !v.trim().is_empty() && !prefs.recent_files.contains(&p) {
                        prefs.recent_files.push(p);
                    }
                }
                _ => {}
            }
        }
        prefs.recent_files.truncate(10);
        prefs
    }

    pub(crate) fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut out = String::new();
        out.push_str(&format!(
            "theme={}\n",
            if self.theme.is_dark() {
                "dark"
            } else {
                "light"
            }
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
        for p in self.recent_files.iter().take(10) {
            out.push_str(&format!("recent={}\n", p.display()));
        }
        let _ = write_file_atomic(&path, out.as_bytes());
    }

    pub(crate) fn record_recent(&mut self, path: &Path) {
        let pb = path.to_path_buf();
        self.recent_files.retain(|p| p != &pb);
        self.recent_files.insert(0, pb);
        self.recent_files.truncate(10);
        self.save();
    }
}

/// 应用状态。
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
    pub(crate) editing: Option<Editing>,
    pub(crate) drag: Option<Dragging>,
    /// 拖拽时的三区落点目标
    pub(crate) drop_target: Option<DropTarget>,
    /// 正在创建跨分支箭头链接的源节点
    pub(crate) linking_from: Option<NodeId>,
    /// 内部节点剪贴板（保留完整元数据与子树）
    pub(crate) clipboard: Option<Node>,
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
    /// 等待保存的 PNG 路径
    pub(crate) pending_png: Option<PathBuf>,
    /// 下一帧画布渲染完成后请求截图（同时在该帧隐藏悬浮覆盖层保证画面纯净）
    pub(crate) png_need_frame: bool,
    pub(crate) note_editor: Option<NoteEditor>,
    /// 富文本编辑器（与备注编辑器互斥使用）
    pub(crate) rich_editor: Option<RichEditor>,
    pub(crate) search: SearchState,
    pub(crate) prefs: AppPrefs,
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
    /// 启动时命令行传入的文件
    pub(crate) initial_path: Option<PathBuf>,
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
        let style = LayoutStyle {
            mode: prefs.layout_mode,
            max_text_w: if prefs.auto_wrap { Some(280.0) } else { None },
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
            editing: None,
            drag: None,
            drop_target: None,
            linking_from: None,
            clipboard: None,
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
            pending_png: None,
            png_need_frame: false,
            note_editor: None,
            rich_editor: None,
            search: SearchState::default(),
            prefs,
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
            initial_path,
        }
    }

    // -----------------------------------------------------------------------
    // 状态、撤销与主题/布局切换
    // -----------------------------------------------------------------------

    pub(crate) fn set_status(&mut self, ctx: &Context, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_until = ctx.input(|i| i.time) + 6.0;
    }

    pub(crate) fn push_undo(&mut self) {
        self.undo.push(self.map.clone());
        if self.undo.len() > 120 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub(crate) fn touch(&mut self) {
        self.map_rev += 1;
        self.dirty = true;
        if self.search.open {
            self.refresh_search(false);
        }
    }

    pub(crate) fn fix_selection(&mut self) {
        if let Some(id) = self.selected {
            if self.map.find(id).is_none() {
                self.selected = Some(self.map.root.id);
            }
        } else {
            self.selected = Some(self.map.root.id);
        }
    }

    pub(crate) fn reset_transient_state(&mut self) {
        self.editing = None;
        self.note_editor = None;
        self.rich_editor = None;
        self.drag = None;
        self.drop_target = None;
        self.linking_from = None;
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

    /// 新建/打开前自动备份当前未保存内容（避免误操作丢数据），返回备份路径。
    pub(crate) fn backup_current(&mut self, _ctx: &Context) -> Option<PathBuf> {
        if !self.dirty {
            return None;
        }
        let xml = mm::to_xml(&self.map).ok()?;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join("freemind-rs-backup");
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("backup-{ts}.mm"));
        write_file_atomic(&path, xml.as_bytes()).ok()?;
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
        if let Ok(xml) = mm::to_xml(&self.map) {
            let dir = std::env::temp_dir().join("freemind-rs-backup");
            if std::fs::create_dir_all(&dir).is_ok() {
                let _ = write_file_atomic(&dir.join("autosave.mm"), xml.as_bytes());
            }
        }
    }

    pub(crate) fn action_new(&mut self, ctx: &Context) {
        let backup = self.backup_current(ctx);
        self.reset_transient_state();
        self.map = MindMap::new();
        self.undo.clear();
        self.redo.clear();
        self.selected = Some(self.map.root.id);
        self.file_path = None;
        self.dirty = false;
        self.map_rev += 1;
        self.fit_pending = true;
        let msg = match backup {
            Some(p) => format!("已新建思维导图（旧内容备份到 {}）", p.display()),
            None => "已新建思维导图".to_string(),
        };
        self.set_status(ctx, msg);
    }

    pub(crate) fn action_open(&mut self, ctx: &Context) {
        let picked = rfd::FileDialog::new()
            .add_filter(
                "思维导图与大纲",
                &["mm", "mindmap", "opml", "md", "markdown"],
            )
            .pick_file();
        if let Some(path) = picked {
            self.open_path_with_backup(&path, ctx);
        }
    }

    /// 打开外部文件（自动识别 `.mm` / `.opml` / `.md`），覆盖前自动备份。
    pub(crate) fn open_path_with_backup(&mut self, path: &Path, ctx: &Context) {
        let backup = self.backup_current(ctx);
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
            if let Some(p) = backup {
                self.set_status(
                    ctx,
                    format!("已打开 {}（旧内容备份到 {}）", path.display(), p.display()),
                );
            }
        }
    }

    pub(crate) fn load_file(&mut self, path: &Path, ctx: &Context) -> bool {
        match std::fs::read(path) {
            Ok(bytes) => match mm::parse(&bytes) {
                Ok(map) => {
                    self.reset_transient_state();
                    self.map = map;
                    self.map_rev += 1;
                    self.undo.clear();
                    self.redo.clear();
                    self.selected = Some(self.map.root.id);
                    self.file_path = Some(path.to_path_buf());
                    self.dirty = false;
                    self.fit_pending = true;
                    self.prefs.record_recent(path);
                    self.set_status(ctx, format!("已打开 {}", path.display()));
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
        let (title, exts): (&str, &[&str]) = match kind {
            ImportKind::Markdown => ("Markdown 大纲", &["md", "markdown", "txt"]),
            ImportKind::Opml => ("OPML 大纲", &["opml", "xml"]),
        };
        let Some(path) = rfd::FileDialog::new().add_filter(title, exts).pick_file() else {
            return;
        };
        let backup = self.backup_current(ctx);
        let ok = match kind {
            ImportKind::Markdown => self.load_markdown_file(&path, ctx),
            ImportKind::Opml => self.load_opml_file(&path, ctx),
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

    fn apply_imported_map(&mut self, map: MindMap) {
        self.reset_transient_state();
        self.map = map;
        self.map_rev += 1;
        self.undo.clear();
        self.redo.clear();
        self.selected = Some(self.map.root.id);
        self.file_path = None;
        self.dirty = true;
        self.fit_pending = true;
    }

    /// 保存到当前路径（无路径则弹出另存为），返回是否成功。
    pub(crate) fn save_document(&mut self, ctx: &Context) -> bool {
        match self.file_path.clone() {
            Some(path) => self.write_file(&path, ctx),
            None => self.save_as(ctx),
        }
    }

    pub(crate) fn save_as(&mut self, ctx: &Context) -> bool {
        let default_name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "未命名.mm".to_string());
        let mut dlg = rfd::FileDialog::new()
            .add_filter("FreeMind 思维导图", &["mm"])
            .set_file_name(default_name);
        if let Some(dir) = self.file_path.as_ref().and_then(|p| p.parent()) {
            dlg = dlg.set_directory(dir);
        }
        let Some(path) = dlg.save_file() else {
            return false;
        };
        let path = if path.extension().is_none() {
            path.with_extension("mm")
        } else {
            path
        };
        self.file_path = Some(path.clone());
        if self.write_file(&path, ctx) {
            self.prefs.record_recent(&path);
            true
        } else {
            false
        }
    }

    fn write_file(&mut self, path: &Path, ctx: &Context) -> bool {
        match mm::to_xml(&self.map) {
            Ok(xml) => match write_file_atomic(path, xml.as_bytes()) {
                Ok(_) => {
                    self.dirty = false;
                    self.set_status(ctx, format!("已保存 {}", path.display()));
                    true
                }
                Err(e) => {
                    self.set_status(ctx, format!("写入失败：{e}"));
                    false
                }
            },
            Err(e) => {
                self.set_status(ctx, format!("序列化失败：{e}"));
                false
            }
        }
    }

    pub(crate) fn export_dialog(&mut self, ctx: &Context, kind: ExportKind) {
        let (filter_name, ext, default_name) = match kind {
            ExportKind::Svg => ("SVG 矢量图", "svg", "思维导图.svg"),
            ExportKind::Opml => ("OPML 大纲", "opml", "思维导图.opml"),
            ExportKind::Markdown => ("Markdown 文档", "md", "思维导图.md"),
            ExportKind::Png => ("PNG 图片", "png", "思维导图.png"),
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter(filter_name, &[ext])
            .set_file_name(default_name)
            .save_file()
        else {
            return;
        };
        let path = if path.extension().is_none() {
            path.with_extension(ext)
        } else {
            path
        };
        match kind {
            ExportKind::Png => {
                // 先适应窗口，并在截图帧隐藏缩略图/搜索浮层，保证 PNG 画面纯净
                self.fit_pending = true;
                self.png_need_frame = true;
                self.pending_png = Some(path);
                ctx.request_repaint();
            }
            _ => {
                let base_dir = self
                    .file_path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(|p| p.to_path_buf());
                let l = layout::layout(&self.map, &self.style, |n, font| {
                    if n.rich_html.is_some() {
                        let m = crate::rich::measure_node(
                            ctx,
                            n,
                            font,
                            self.style.max_text_w,
                            base_dir.as_deref(),
                        );
                        if m.y > 0.0 {
                            m
                        } else {
                            text::measure_text(ctx, &n.text, font, self.style.max_text_w)
                        }
                    } else {
                        text::measure_text(ctx, &n.text, font, self.style.max_text_w)
                    }
                });
                let content = match kind {
                    ExportKind::Svg => Ok(export::to_svg_with_base(
                        &self.map,
                        &l,
                        &self.style,
                        base_dir.as_deref(),
                    )),
                    ExportKind::Opml => Ok(export::to_opml(&self.map)),
                    ExportKind::Markdown => Ok(export::to_markdown(&self.map)),
                    ExportKind::Png => unreachable!(),
                };
                match content.and_then(|c| {
                    write_file_atomic(&path, c.as_bytes()).map_err(|e| anyhow::anyhow!("{e}"))
                }) {
                    Ok(_) => self.set_status(ctx, format!("已导出 {}", path.display())),
                    Err(e) => self.set_status(ctx, format!("导出失败：{e}")),
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // 编辑操作、剪贴板、兄弟排序与样式修改
    // -----------------------------------------------------------------------

    pub(crate) fn start_edit(&mut self, id: NodeId, is_new: bool, prev_dirty: bool) {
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
        self.selected = Some(id);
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
        self.selected = parent
            .filter(|id| self.map.find(*id).is_some())
            .or(Some(self.map.root.id));
    }

    pub(crate) fn commit_edit(&mut self, ctx: &Context) {
        let Some(ed) = self.editing.take() else {
            return;
        };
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
        self.selected = Some(ed.id);
        self.ensure_visible_pending = Some(ed.id);
    }

    pub(crate) fn cancel_edit(&mut self, _ctx: &Context) {
        let Some(ed) = self.editing.take() else {
            return;
        };
        if ed.is_new {
            self.rollback_new_edit(ed);
        } else {
            self.selected = Some(ed.id);
        }
    }

    pub(crate) fn add_child_node(&mut self, ctx: &Context) {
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
        let Some(sel) = self.selected else {
            self.add_child_node(ctx);
            return;
        };
        // 若是根节点的一级子节点，新建兄弟自动继承同一侧方向
        let inherit_pos = if self.map.parent_of(sel) == Some(self.map.root.id) {
            self.map.find(sel).and_then(|n| n.position.clone())
        } else {
            None
        };
        let prev_dirty = self.dirty;
        self.push_undo();
        if let Some(id) = self.map.add_sibling(sel, "", true) {
            if let Some(pos) = inherit_pos {
                if let Some(n) = self.map.find_mut(id) {
                    n.position = Some(pos);
                }
            }
            self.touch();
            self.start_edit(id, true, prev_dirty);
            self.set_status(
                ctx,
                "输入兄弟节点文字，Enter 确认，Shift+Enter 换行，Esc 取消",
            );
        }
    }

    pub(crate) fn delete_selected(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            return;
        };
        if self.map.is_root(id) {
            self.set_status(ctx, "根节点不能删除");
            return;
        }
        let parent = self.map.parent_of(id).unwrap_or(self.map.root.id);
        let next = {
            let idx = self.map.index_of(parent, id).unwrap_or(0);
            let siblings = self.map.find(parent).map(|p| &p.children);
            match siblings {
                Some(list) if idx + 1 < list.len() => Some(list[idx + 1].id),
                Some(list) if idx > 0 => Some(list[idx - 1].id),
                _ => Some(parent),
            }
        };
        self.push_undo();
        if self.map.remove_node(id).is_some() {
            self.touch();
            self.selected = next;
            self.set_status(ctx, "已删除节点");
        }
    }

    /// 上移或下移同级兄弟顺序（`delta < 0` 上移，`delta > 0` 下移）。
    pub(crate) fn move_selected_sibling(&mut self, ctx: &Context, delta: isize) {
        let Some(id) = self.selected else {
            return;
        };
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

    /// 复制选中节点及其子树（同步写入系统剪贴板）。
    pub(crate) fn copy_selected(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            return;
        };
        let Some(node) = self.map.find(id).cloned() else {
            return;
        };
        let text = self.map.subtree_to_indented_text(id).unwrap_or_default();
        self.clipboard = Some(node);
        self.clipboard_text = Some(text.clone());
        ctx.copy_text(text);
        self.set_status(ctx, "已复制节点（含子树）");
    }

    /// 剪切选中节点及其子树。
    pub(crate) fn cut_selected(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            return;
        };
        if self.map.is_root(id) {
            self.set_status(ctx, "根节点不能剪切");
            return;
        }
        self.copy_selected(ctx);
        self.delete_selected(ctx);
        self.set_status(ctx, "已剪切节点（含子树）");
    }

    /// 粘贴到当前选中节点下：优先检测外部剪贴板文本，若与上次内部复制一致则无损粘贴完整子树。
    pub(crate) fn paste_into_selected(&mut self, ctx: &Context, external_text: Option<&str>) {
        let parent = self
            .selected
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(self.map.root.id);

        let use_internal = match (external_text, self.clipboard_text.as_deref()) {
            (None, _) => true,
            (Some(ext), Some(saved)) => ext.trim() == saved.trim(),
            (Some(_), None) => false,
        };

        if use_internal {
            if let Some(sub) = self.clipboard.clone() {
                self.push_undo();
                if let Some(new_id) = self.map.insert_subtree(parent, sub, None) {
                    self.touch();
                    self.selected = Some(new_id);
                    self.ensure_visible_pending = Some(new_id);
                    self.set_status(ctx, "已粘贴子树");
                    return;
                } else {
                    self.undo.pop();
                }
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
                    self.selected = Some(id);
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
        self.touch();
    }

    pub(crate) fn set_all_folded(&mut self, folded: bool, ctx: &Context) {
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
        self.push_undo();
        for (i, c) in self.map.root.children.iter_mut().enumerate() {
            c.position = Some(if i % 2 == 0 { "right" } else { "left" }.to_string());
        }
        self.touch();
        self.set_status(ctx, "已按左右均衡分配主分支");
    }

    /// 设置根节点一级子节点的方向（`left` / `right`）。
    pub(crate) fn set_branch_side(&mut self, id: NodeId, side: &str, ctx: &Context) {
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

    /// 切换节点的内置图标。
    pub(crate) fn toggle_node_icon(&mut self, id: NodeId, icon: &str, ctx: &Context) {
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            if let Some(pos) = n.icons.iter().position(|x| x == icon) {
                n.icons.remove(pos);
            } else {
                n.icons.push(icon.to_string());
            }
        }
        self.touch();
        self.set_status(ctx, "已更新节点图标");
    }

    /// 清除节点上的全部图标。
    pub(crate) fn clear_node_icons(&mut self, id: NodeId, ctx: &Context) {
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.icons.clear();
        }
        self.touch();
        self.set_status(ctx, "已清除节点图标");
    }

    /// 设置节点背景色（`None` 恢复主题默认）。
    pub(crate) fn set_node_background(&mut self, id: NodeId, hex: Option<&str>, ctx: &Context) {
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.background = hex.map(str::to_string);
        }
        self.touch();
        self.set_status(ctx, "已更新节点背景色");
    }

    /// 设置节点文字色（`None` 自动反色）。
    pub(crate) fn set_node_color(&mut self, id: NodeId, hex: Option<&str>, ctx: &Context) {
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.color = hex.map(str::to_string);
        }
        self.touch();
        self.set_status(ctx, "已更新节点文字色");
    }

    /// 开关或修改节点云框。
    pub(crate) fn set_node_cloud(&mut self, id: NodeId, cloud: Option<String>, ctx: &Context) {
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.cloud = cloud;
        }
        self.touch();
        self.set_status(ctx, "已更新节点云框");
    }

    /// 更新节点字体样式。
    pub(crate) fn update_node_font(
        &mut self,
        id: NodeId,
        f: impl FnOnce(&mut NodeFont),
        ctx: &Context,
    ) {
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            let font = n.font.get_or_insert_with(NodeFont::default);
            f(font);
        }
        self.touch();
        self.set_status(ctx, "已更新节点字体");
    }

    /// 重置节点字体样式为默认。
    pub(crate) fn clear_node_font(&mut self, id: NodeId, ctx: &Context) {
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.font = None;
        }
        self.touch();
        self.set_status(ctx, "已恢复默认字体");
    }

    /// 更新节点连线样式。
    pub(crate) fn update_node_edge(
        &mut self,
        id: NodeId,
        f: impl FnOnce(&mut EdgeStyle),
        ctx: &Context,
    ) {
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            let edge = n.edge.get_or_insert_with(EdgeStyle::default);
            f(edge);
        }
        self.touch();
        self.set_status(ctx, "已更新连线样式");
    }

    pub(crate) fn clear_node_edge(&mut self, id: NodeId, ctx: &Context) {
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.edge = None;
        }
        self.touch();
        self.set_status(ctx, "已恢复默认连线样式");
    }

    /// 添加一条从 `from` 指向 `to` 的跨分支箭头链接。
    pub(crate) fn add_arrowlink(&mut self, from: NodeId, to: NodeId, ctx: &Context) {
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
        if let Some(n) = self.map.find_mut(from) {
            n.arrowlinks.push(ArrowLink {
                destination: format!("ID_{to}"),
                target: Some(to),
                start_arrow: Some("None".to_string()),
                end_arrow: Some("Default".to_string()),
                color: None,
            });
        }
        self.map.serialize_ids = true;
        self.touch();
        self.set_status(ctx, "已添加跨分支箭头链接");
    }

    pub(crate) fn remove_arrowlink(&mut self, from: NodeId, index: usize, ctx: &Context) {
        self.push_undo();
        if let Some(n) = self.map.find_mut(from) {
            if index < n.arrowlinks.len() {
                n.arrowlinks.remove(index);
            }
        }
        self.touch();
        self.set_status(ctx, "已删除箭头链接");
    }

    pub(crate) fn do_undo(&mut self, ctx: &Context) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.map, prev));
            self.touch();
            self.editing = None;
            self.fix_selection();
            self.set_status(ctx, "已撤销");
        }
    }

    pub(crate) fn do_redo(&mut self, ctx: &Context) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.map, next));
            self.touch();
            self.editing = None;
            self.fix_selection();
            self.set_status(ctx, "已重做");
        }
    }

    pub(crate) fn open_note_editor(&mut self, ctx: &Context) {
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
        });
    }

    /// 重命名 / F2：富文本节点打开富文本对话框，普通节点走内联编辑。
    pub(crate) fn edit_node(&mut self, id: NodeId, ctx: &Context) {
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
        self.selected = Some(id);
        self.note_editor = None;
        self.rich_editor = Some(RichEditor {
            id,
            html,
            status: String::new(),
        });
    }

    /// 应用富文本编辑器内容：有样式/列表/图片则写 `<richcontent TYPE="NODE">`，否则降级纯文本。
    pub(crate) fn apply_rich_edit(&mut self, id: NodeId, markup: &str, ctx: &Context) {
        if self.map.find(id).is_none() {
            self.rich_editor = None;
            return;
        }
        let inner = crate::rich::body_inner(markup);
        let full = format!("<html><head></head><body>{inner}</body></html>");
        let doc = crate::rich::parse_html(&full);
        let plain = crate::rich::html_to_plain(&full);
        let has_fmt = crate::rich::has_formatting(&doc);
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

    /// 把富文本节点转为纯文本（保留文字回退）。
    pub(crate) fn convert_rich_to_plain(&mut self, id: NodeId, ctx: &Context) {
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

    /// 为富文本编辑器准备图片引用：
    /// - 地图已保存：把图片复制到 `<地图目录>/images/` 并返回相对路径；
    /// - 地图未保存：返回绝对路径（保存后仍可用，但迁移地图不会自动带上）。
    pub(crate) fn rich_image_src(&self, path: &Path) -> Result<String, String> {
        let Some(map_path) = self.file_path.as_ref() else {
            return Ok(path.display().to_string());
        };
        let Some(dir) = map_path.parent() else {
            return Ok(path.display().to_string());
        };
        let images_dir = dir.join("images");
        std::fs::create_dir_all(&images_dir)
            .map_err(|e| format!("无法创建图片目录 {}：{e}", images_dir.display()))?;
        let original = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image.png");
        let file_name = unique_image_name(&images_dir, original);
        let dest = images_dir.join(&file_name);
        std::fs::copy(path, &dest)
            .map_err(|e| format!("复制图片到 {} 失败：{e}", dest.display()))?;
        Ok(format!("images/{file_name}"))
    }

    /// 在系统浏览器中打开选中节点的链接（仅允许 http / https / mailto 协议）。
    pub(crate) fn open_link(&mut self, ctx: &Context) {
        let link = self
            .selected
            .and_then(|id| self.map.find(id))
            .and_then(|n| n.link.clone());
        match link {
            Some(url) => {
                if !is_safe_link(&url) {
                    self.set_status(
                        ctx,
                        format!("出于安全原因，仅支持打开 http/https/mailto 链接（当前：{url}）"),
                    );
                    return;
                }
                match webbrowser::open(&url) {
                    Ok(_) => self.set_status(ctx, format!("已在浏览器打开 {url}")),
                    Err(e) => self.set_status(ctx, format!("打开链接失败：{e}")),
                }
            }
            None => self.set_status(ctx, "当前节点没有链接（Ctrl+E 可添加）"),
        }
    }

    // -----------------------------------------------------------------------
    // 搜索与节点定位
    // -----------------------------------------------------------------------

    pub(crate) fn open_search(&mut self) {
        self.search.open = true;
        self.search.focus_input = true;
        self.refresh_search(false);
    }

    pub(crate) fn refresh_search(&mut self, jump: bool) {
        self.search.matches = self.map.search(&self.search.query);
        if self.search.matches.is_empty() {
            self.search.current = 0;
            return;
        }
        if self.search.current >= self.search.matches.len() {
            self.search.current = 0;
        }
        if jump {
            let id = self.search.matches[self.search.current];
            self.jump_to_node(id);
        }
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
        self.jump_to_node(id);
    }

    /// 跳转到指定节点：自动展开其折叠祖先、选中并在下一帧居中显示。
    pub(crate) fn jump_to_node(&mut self, id: NodeId) {
        if self.map.find(id).is_none() {
            return;
        }
        if self.map.expand_ancestors(id) {
            self.map_rev += 1;
        }
        self.selected = Some(id);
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

    pub(crate) fn zoom_at(&mut self, pointer: Pos2, canvas: Rect, scroll: f32) {
        let factor = (scroll * 0.0015).exp();
        let new_zoom = (self.view.zoom * factor).clamp(0.15, 4.0);
        if (new_zoom - self.view.zoom).abs() < 1e-4 {
            return;
        }
        let world = self.view.to_world(canvas, pointer);
        self.view.zoom = new_zoom;
        self.view.pan = pointer - canvas.center() - world.to_vec2() * new_zoom;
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
            self.selected = Some(self.map.root.id);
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
            self.selected = Some(id);
            self.ensure_visible_pending = Some(id);
        }
    }

    // -----------------------------------------------------------------------
    // 三区拖拽提交
    // -----------------------------------------------------------------------

    pub(crate) fn finish_drag(&mut self, ctx: &Context) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let Some(drop) = self.drop_target.take() else {
            return;
        };
        if drop.node_id == drag.id {
            return;
        }
        if self.map.is_descendant_of(drop.node_id, drag.id) {
            self.set_status(ctx, "不能把节点移动到它自己的子节点下");
            return;
        }

        let (new_parent, index, new_pos) = match drop.zone {
            DropZone::RootLeft => {
                let idx = self.map.root.children.len();
                (self.map.root.id, idx, Some("left".to_string()))
            }
            DropZone::RootRight => {
                let idx = self.map.root.children.len();
                (self.map.root.id, idx, Some("right".to_string()))
            }
            DropZone::Into => {
                let idx = self
                    .map
                    .find(drop.node_id)
                    .map(|n| n.children.len())
                    .unwrap_or(0);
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

        self.push_undo();
        if self.map.move_node(drag.id, new_parent, index) {
            if new_parent == self.map.root.id {
                if let Some(p) = new_pos {
                    if let Some(n) = self.map.find_mut(drag.id) {
                        n.position = Some(p);
                    }
                }
            }
            self.touch();
            self.selected = Some(drag.id);
            self.ensure_visible_pending = Some(drag.id);
            self.set_status(ctx, "已移动节点");
        } else {
            self.undo.pop();
            self.set_status(ctx, "移动失败");
        }
    }

    // -----------------------------------------------------------------------
    // 快捷键与系统剪贴板事件
    // -----------------------------------------------------------------------

    pub(crate) fn handle_shortcuts(&mut self, ctx: &Context) {
        // 允许在任何时候按 Ctrl+F 唤起搜索栏
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::F))
            && self.editing.is_none()
            && self.note_editor.is_none()
            && self.rich_editor.is_none()
            && !self.show_close_dialog
        {
            self.open_search();
            return;
        }

        // 节点编辑、备注弹窗、确认弹窗、帮助/关于或任意输入框聚焦时屏蔽画布全局快捷键
        if self.editing.is_some()
            || self.note_editor.is_some()
            || self.rich_editor.is_some()
            || self.show_close_dialog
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
            self.paste_into_selected(ctx, Some(&text));
            return;
        }

        let ctrl = ctx.input(|i| i.modifiers.command);
        let shift = ctx.input(|i| i.modifiers.shift);
        let alt = ctx.input(|i| i.modifiers.alt);
        let kp = |k: Key| ctx.input(|i| i.key_pressed(k));

        if ctrl {
            if kp(Key::N) {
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
                self.copy_selected(ctx);
            } else if kp(Key::X) {
                self.cut_selected(ctx);
            } else if kp(Key::E) {
                self.open_note_editor(ctx);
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
            }
            return;
        }

        if kp(Key::Tab) {
            self.add_child_node(ctx);
        } else if kp(Key::Enter) {
            self.add_sibling_node(ctx);
        } else if kp(Key::Delete) {
            self.delete_selected(ctx);
        } else if kp(Key::F2) {
            if let Some(id) = self.selected {
                self.edit_node(id, ctx);
            }
        } else if kp(Key::Space) {
            self.toggle_fold(ctx);
        } else if kp(Key::Escape) {
            if self.linking_from.take().is_some() {
                self.set_status(ctx, "已取消创建箭头链接");
            } else if self.search.open {
                self.search.open = false;
            } else {
                self.selected = None;
            }
        } else if kp(Key::F) {
            self.fit_pending = true;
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

    fn handle_close_request(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.dirty {
            self.show_close_dialog = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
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
        if let Some(path) = self.initial_path.take() {
            self.open_path_with_backup(&path, ctx);
        }
        // 截图验证辅助：仅 `screenshot` feature 构建，打开选中富文本节点的编辑框
        #[cfg(feature = "screenshot")]
        if std::env::var_os("FREEMIND_SCREENSHOT_RICH_EDITOR").is_some()
            && self.rich_editor.is_none()
        {
            let is_rich = self
                .selected
                .and_then(|id| self.map.find(id))
                .map(|n| n.rich_html.is_some())
                .unwrap_or(false);
            if let Some(id) = self.selected {
                if is_rich {
                    self.open_rich_editor(id, ctx);
                }
            }
        }
        // 把 .mm / .opml / .md 文件拖进窗口即可打开（覆盖前自动备份）
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone())) {
            if path.is_file() {
                self.open_path_with_backup(&path, ctx);
            }
        }
        self.tick_autosave(ctx);
        self.handle_screenshot_events(ctx);
        self.handle_close_request(ctx);
        self.update_title(ctx);
        self.top_bar(ctx);
        self.bottom_bar(ctx);
        if self.prefs.show_outline && !self.png_need_frame {
            self.outline_panel(ctx);
        }
        if self.prefs.show_inspector && !self.png_need_frame {
            self.inspector_panel(ctx);
        }
        let bg = self.prefs.theme.canvas_bg();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(bg))
            .show(ctx, |ui| self.canvas_ui(ui, ctx));
        if self.search.open && !self.png_need_frame {
            self.search_bar(ctx);
        }
        self.show_windows(ctx);
    }
}

/// 应用主题视觉设置。
fn apply_visuals(ctx: &Context, mode: ThemeMode) {
    match mode {
        ThemeMode::Light => ctx.set_visuals(egui::Visuals::light()),
        ThemeMode::Dark => ctx.set_visuals(egui::Visuals::dark()),
    }
}

/// 校验外部链接协议白名单，仅允许安全链接（防止恶意 .mm 借 ShellExecute 执行本地程序）。
/// 在 `images/` 目录中生成不冲突的图片文件名（如 `pic.png`、`pic-1.png`）。
fn unique_image_name(dir: &Path, original: &str) -> String {
    let p = Path::new(original);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("png");
    let mut candidate = format!("{stem}.{ext}");
    let mut i = 1;
    while dir.join(&candidate).exists() {
        candidate = format!("{stem}-{i}.{ext}");
        i += 1;
    }
    candidate
}

pub(crate) fn is_safe_link(url: &str) -> bool {
    let s = url.trim();
    if s.is_empty() || s.chars().any(|c| c.is_control()) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
}

/// 原子写文件：先写入同目录临时文件，再替换目标，避免异常中断损坏原文件。
pub(crate) fn write_file_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_file_name(format!(
        ".{}.tmp-{}-{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("mindmap"),
        std::process::id(),
        ts
    ));
    std::fs::write(&tmp, data)?;
    if std::fs::rename(&tmp, path).is_ok() {
        return Ok(());
    }
    let res = std::fs::write(path, data);
    let _ = std::fs::remove_file(&tmp);
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> FreemindApp {
        let map = MindMap::with_root_text("根");
        let total = map.total_nodes();
        let visible = map.visible_nodes();
        FreemindApp {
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
            editing: None,
            drag: None,
            drop_target: None,
            linking_from: None,
            clipboard: None,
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
            pending_png: None,
            png_need_frame: false,
            note_editor: None,
            rich_editor: None,
            search: SearchState::default(),
            prefs: AppPrefs::default(),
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
            initial_path: None,
        }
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
        // 未保存的地图：保留绝对路径
        let abs = app.rich_image_src(&src).unwrap();
        assert_eq!(abs, src.display().to_string());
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
}
