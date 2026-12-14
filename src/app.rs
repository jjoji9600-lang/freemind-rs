//! 应用主体：窗口布局、画布绘制、鼠标键盘交互、文件与导出操作。

use crate::export;
use crate::layout::{self, Layout, LayoutStyle, NodeBox, Side};
use crate::mm;
use crate::model::{MindMap, Node, NodeId};
use crate::text;
use crate::theme;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, Context, FontId, Id, Key, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};
use std::path::{Path, PathBuf};

/// 视图变换：屏幕坐标 = 画布中心 + pan + 世界坐标 * zoom
#[derive(Clone, Copy, Debug)]
struct View {
    pan: Vec2,
    zoom: f32,
}

impl View {
    fn to_screen(&self, canvas: Rect, p: Pos2) -> Pos2 {
        canvas.center() + self.pan + p.to_vec2() * self.zoom
    }

    fn to_world(&self, canvas: Rect, p: Pos2) -> Pos2 {
        ((p - canvas.center() - self.pan) / self.zoom).to_pos2()
    }

    fn rect_to_screen(&self, canvas: Rect, r: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(canvas, r.min), self.to_screen(canvas, r.max))
    }
}

/// 正在编辑的节点。
struct Editing {
    id: NodeId,
    buf: String,
    /// 是否为刚创建的新节点（取消编辑时要删掉）
    is_new: bool,
    /// 是否为刚进入编辑（跳过第一帧的失焦判断）
    just_opened: bool,
}

/// 拖拽中的节点。
struct Dragging {
    id: NodeId,
    pointer: Pos2,
}

/// 备注编辑窗口。
struct NoteEditor {
    id: NodeId,
    buf: String,
    link: String,
}

/// 方向键导航方向。
#[derive(Clone, Copy, Debug)]
enum NavDir {
    Up,
    Down,
    Left,
    Right,
}

/// 应用状态。
pub struct FreemindApp {
    map: MindMap,
    style: LayoutStyle,
    layout: Layout,
    /// 布局对应的地图版本号
    layout_rev: u64,
    /// 地图内容版本号（每次修改 +1，用于触发重新布局）
    map_rev: u64,
    /// 布局时正在编辑的节点（编辑中的节点宽度固定）
    layout_editing: Option<NodeId>,
    view: View,
    selected: Option<NodeId>,
    editing: Option<Editing>,
    drag: Option<Dragging>,
    /// 拖拽时的落点目标节点
    hover_target: Option<NodeId>,
    undo: Vec<MindMap>,
    redo: Vec<MindMap>,
    file_path: Option<PathBuf>,
    dirty: bool,
    status: String,
    status_until: f64,
    show_help: bool,
    show_about: bool,
    show_close_dialog: bool,
    allow_close: bool,
    /// 等待保存的 PNG 路径
    pending_png: Option<PathBuf>,
    /// 下一帧画布渲染完成后请求截图
    png_need_frame: bool,
    note_editor: Option<NoteEditor>,
    canvas: Rect,
    fit_pending: bool,
    font_loaded: Option<String>,
    cached_title: String,
    /// 启动时命令行传入的文件
    initial_path: Option<PathBuf>,
}

impl FreemindApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_path: Option<PathBuf>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::light());
        let font_loaded = text::install_fonts(&cc.egui_ctx);
        // 没有中文字体时给出提示，避免界面全是方块
        let now = cc.egui_ctx.input(|i| i.time);
        let (status, status_until) = if font_loaded.is_none() {
            (
                "警告：未找到中文字体（C:\\Windows\\Fonts），中文可能显示为方块".to_string(),
                now + 12.0,
            )
        } else {
            (String::new(), 0.0)
        };
        let map = MindMap::new();
        Self {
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
            hover_target: None,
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
            canvas: Rect::NOTHING,
            fit_pending: true,
            font_loaded,
            cached_title: String::new(),
            initial_path,
        }
    }

    // -----------------------------------------------------------------------
    // 状态与撤销
    // -----------------------------------------------------------------------

    fn set_status(&mut self, ctx: &Context, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_until = ctx.input(|i| i.time) + 6.0;
    }

    /// 修改前保存快照。
    fn push_undo(&mut self) {
        self.undo.push(self.map.clone());
        if self.undo.len() > 120 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// 标记地图已改动。
    fn touch(&mut self) {
        self.map_rev += 1;
        self.dirty = true;
    }

    fn fix_selection(&mut self) {
        if let Some(id) = self.selected {
            if self.map.find(id).is_none() {
                self.selected = Some(self.map.root.id);
            }
        } else {
            self.selected = Some(self.map.root.id);
        }
    }

    // -----------------------------------------------------------------------
    // 文件操作
    // -----------------------------------------------------------------------

    /// 新建/打开前自动备份当前未保存内容（避免误操作丢数据），返回备份路径。
    fn backup_current(&mut self, _ctx: &Context) -> Option<PathBuf> {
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
        std::fs::write(&path, xml).ok()?;
        Some(path)
    }

    fn action_new(&mut self, ctx: &Context) {
        let backup = self.backup_current(ctx);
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

    fn action_open(&mut self, ctx: &Context) {
        let picked = rfd::FileDialog::new()
            .add_filter("FreeMind 思维导图", &["mm", "mindmap"])
            .pick_file();
        if let Some(path) = picked {
            let backup = self.backup_current(ctx);
            self.load_file(&path, ctx);
            if let Some(p) = backup {
                self.set_status(
                    ctx,
                    format!("已打开 {}（旧内容备份到 {}）", path.display(), p.display()),
                );
            }
        }
    }

    fn load_file(&mut self, path: &Path, ctx: &Context) {
        match std::fs::read(path) {
            Ok(bytes) => match mm::parse(&bytes) {
                Ok(map) => {
                    self.map = map;
                    self.map_rev += 1;
                    self.undo.clear();
                    self.redo.clear();
                    self.selected = Some(self.map.root.id);
                    self.file_path = Some(path.to_path_buf());
                    self.dirty = false;
                    self.fit_pending = true;
                    self.set_status(ctx, format!("已打开 {}", path.display()));
                }
                Err(e) => self.set_status(ctx, format!("不是有效的 FreeMind 文件：{e}")),
            },
            Err(e) => self.set_status(ctx, format!("读取文件失败：{e}")),
        }
    }

    /// 保存到当前路径（无路径则弹出另存为），返回是否成功。
    fn save_document(&mut self, ctx: &Context) -> bool {
        match self.file_path.clone() {
            Some(path) => self.write_file(&path, ctx),
            None => self.save_as(ctx),
        }
    }

    fn save_as(&mut self, ctx: &Context) -> bool {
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
        self.write_file(&path, ctx)
    }

    fn write_file(&mut self, path: &Path, ctx: &Context) -> bool {
        match mm::to_xml(&self.map) {
            Ok(xml) => match std::fs::write(path, xml) {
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

    // -----------------------------------------------------------------------
    // 导出
    // -----------------------------------------------------------------------

    fn export_dialog(&mut self, ctx: &Context, kind: ExportKind) {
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
                // 先适应窗口，保证整张图都在截图范围内
                self.fit_pending = true;
                self.png_need_frame = true;
                self.pending_png = Some(path);
                ctx.request_repaint();
            }
            _ => {
                // 导出前按当前字号重新布局，确保坐标是最新的
                let l = layout::layout(&self.map, &self.style, |n, font| {
                    text::measure_text(ctx, &n.text, font)
                });
                let content = match kind {
                    ExportKind::Svg => Ok(export::to_svg(&self.map, &l, &self.style)),
                    ExportKind::Opml => Ok(export::to_opml(&self.map)),
                    ExportKind::Markdown => Ok(export::to_markdown(&self.map)),
                    ExportKind::Png => unreachable!(),
                };
                match content
                    .and_then(|c| std::fs::write(&path, c).map_err(|e| anyhow::anyhow!("{e}")))
                {
                    Ok(_) => self.set_status(ctx, format!("已导出 {}", path.display())),
                    Err(e) => self.set_status(ctx, format!("导出失败：{e}")),
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // 编辑操作
    // -----------------------------------------------------------------------

    fn start_edit(&mut self, id: NodeId, is_new: bool) {
        let text = self
            .map
            .find(id)
            .map(|n| n.text.clone())
            .unwrap_or_default();
        self.editing = Some(Editing {
            id,
            buf: text,
            is_new,
            just_opened: true,
        });
        self.selected = Some(id);
    }

    fn commit_edit(&mut self, ctx: &Context) {
        let Some(ed) = self.editing.take() else {
            return;
        };
        let new_text = ed.buf.trim_end().to_string();
        let old_text = self
            .map
            .find(ed.id)
            .map(|n| n.text.clone())
            .unwrap_or_default();

        // 新建后没输入内容：撤销这次新建
        if ed.is_new && new_text.trim().is_empty() {
            let parent = self.map.parent_of(ed.id);
            self.map.remove_node(ed.id);
            self.touch();
            self.selected = parent.or(Some(self.map.root.id));
            return;
        }
        if new_text != old_text {
            self.push_undo();
            if let Some(n) = self.map.find_mut(ed.id) {
                n.text = new_text;
            }
            self.touch();
            self.set_status(ctx, "已修改节点文字");
        }
        self.selected = Some(ed.id);
    }

    fn cancel_edit(&mut self, _ctx: &Context) {
        let Some(ed) = self.editing.take() else {
            return;
        };
        if ed.is_new {
            let parent = self.map.parent_of(ed.id);
            self.map.remove_node(ed.id);
            self.touch();
            self.selected = parent.or(Some(self.map.root.id));
        } else {
            self.selected = Some(ed.id);
        }
    }

    fn add_child_node(&mut self, ctx: &Context) {
        let parent = self
            .selected
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(self.map.root.id);
        self.push_undo();
        if let Some(id) = self.map.add_child(parent, "", None) {
            self.touch();
            self.start_edit(id, true);
            self.set_status(ctx, "输入子节点文字，Enter 确认，Esc 取消");
        }
    }

    fn add_sibling_node(&mut self, ctx: &Context) {
        let Some(sel) = self.selected else {
            self.add_child_node(ctx);
            return;
        };
        self.push_undo();
        if let Some(id) = self.map.add_sibling(sel, "", true) {
            self.touch();
            self.start_edit(id, true);
            self.set_status(ctx, "输入兄弟节点文字，Enter 确认，Esc 取消");
        }
    }

    fn delete_selected(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            return;
        };
        if self.map.is_root(id) {
            self.set_status(ctx, "根节点不能删除");
            return;
        }
        // 计算删除后应选中的节点：后一个兄弟 > 前一个兄弟 > 父节点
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

    fn toggle_fold(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            return;
        };
        let Some(n) = self.map.find_mut(id) else {
            return;
        };
        if n.children.is_empty() {
            self.set_status(ctx, "该节点没有子节点");
            return;
        }
        n.folded = !n.folded;
        self.touch();
    }

    fn set_all_folded(&mut self, folded: bool, ctx: &Context) {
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

    fn balance_sides(&mut self, ctx: &Context) {
        self.push_undo();
        for (i, c) in self.map.root.children.iter_mut().enumerate() {
            c.position = Some(if i % 2 == 0 { "right" } else { "left" }.to_string());
        }
        self.touch();
        self.set_status(ctx, "已按左右均衡分配主分支");
    }

    fn do_undo(&mut self, ctx: &Context) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.map, prev));
            self.touch();
            self.editing = None;
            self.fix_selection();
            self.set_status(ctx, "已撤销");
        }
    }

    fn do_redo(&mut self, ctx: &Context) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.map, next));
            self.touch();
            self.editing = None;
            self.fix_selection();
            self.set_status(ctx, "已重做");
        }
    }

    fn open_note_editor(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, "请先选择一个节点");
            return;
        };
        let node = self.map.find(id);
        let note = node.and_then(|n| n.note.clone()).unwrap_or_default();
        let link = node.and_then(|n| n.link.clone()).unwrap_or_default();
        self.note_editor = Some(NoteEditor {
            id,
            buf: note,
            link,
        });
    }

    /// 在系统浏览器中打开选中节点的链接。
    fn open_link(&mut self, ctx: &Context) {
        let link = self
            .selected
            .and_then(|id| self.map.find(id))
            .and_then(|n| n.link.clone());
        match link {
            Some(url) => match webbrowser::open(&url) {
                Ok(_) => self.set_status(ctx, format!("已在浏览器打开 {url}")),
                Err(e) => self.set_status(ctx, format!("打开链接失败：{e}")),
            },
            None => self.set_status(ctx, "当前节点没有链接（Ctrl+E 可添加）"),
        }
    }

    // -----------------------------------------------------------------------
    // 视图操作
    // -----------------------------------------------------------------------

    fn fit_view(&mut self, canvas: Rect) {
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

    fn zoom_at(&mut self, pointer: Pos2, canvas: Rect, scroll: f32) {
        let factor = (scroll * 0.0015).exp();
        let new_zoom = (self.view.zoom * factor).clamp(0.15, 4.0);
        if (new_zoom - self.view.zoom).abs() < 1e-4 {
            return;
        }
        let world = self.view.to_world(canvas, pointer);
        self.view.zoom = new_zoom;
        self.view.pan = pointer - canvas.center() - world.to_vec2() * new_zoom;
    }

    fn zoom_by(&mut self, canvas: Rect, factor: f32) {
        let center = canvas.center();
        let world = self.view.to_world(canvas, center);
        let z = (self.view.zoom * factor).clamp(0.15, 4.0);
        self.view.zoom = z;
        self.view.pan = -world.to_vec2() * z;
    }

    fn navigate(&mut self, dir: NavDir) {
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
        }
    }

    // -----------------------------------------------------------------------
    // 拖拽
    // -----------------------------------------------------------------------

    fn drop_target_at(&self, canvas: Rect, pos: Pos2) -> Option<NodeId> {
        let drag_id = self.drag.as_ref()?.id;
        let mut best: Option<(f32, NodeId)> = None;
        for (id, nb) in &self.layout.boxes {
            if *id == drag_id {
                continue;
            }
            let scr = self.view.rect_to_screen(canvas, nb.rect);
            if scr.expand(2.0).contains(pos) {
                let area = scr.width() * scr.height();
                if best.map(|(a, _)| area < a).unwrap_or(true) {
                    best = Some((area, *id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    fn finish_drag(&mut self, ctx: &Context) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let Some(target) = self.hover_target.take() else {
            return;
        };
        if target == drag.id {
            return;
        }
        if self.map.is_descendant_of(target, drag.id) {
            self.set_status(ctx, "不能把节点移动到它自己的子节点下");
            return;
        }
        let index = self.map.find(target).map(|n| n.children.len()).unwrap_or(0);
        self.push_undo();
        if self.map.move_node(drag.id, target, index) {
            self.touch();
            self.selected = Some(drag.id);
            self.set_status(ctx, "已移动节点");
        } else {
            self.undo.pop();
            self.set_status(ctx, "移动失败");
        }
    }

    // -----------------------------------------------------------------------
    // 快捷键
    // -----------------------------------------------------------------------

    fn handle_shortcuts(&mut self, ctx: &Context) {
        if self.editing.is_some() {
            return;
        }
        let ctrl = ctx.input(|i| i.modifiers.command);
        let shift = ctx.input(|i| i.modifiers.shift);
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

        if kp(Key::Tab) {
            self.add_child_node(ctx);
        } else if kp(Key::Enter) {
            self.add_sibling_node(ctx);
        } else if kp(Key::Delete) {
            self.delete_selected(ctx);
        } else if kp(Key::F2) {
            if let Some(id) = self.selected {
                self.start_edit(id, false);
            }
        } else if kp(Key::Space) {
            self.toggle_fold(ctx);
        } else if kp(Key::Escape) {
            self.selected = None;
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
    // 顶部菜单栏
    // -----------------------------------------------------------------------

    fn top_bar(&mut self, ctx: &Context) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("文件", |ui| self.file_menu(ui, ctx));
                ui.menu_button("编辑", |ui| self.edit_menu(ui, ctx));
                ui.menu_button("视图", |ui| self.view_menu(ui, ctx));
                ui.menu_button("帮助", |ui| {
                    if ui.button("快捷键与操作").clicked() {
                        self.show_help = true;
                        ui.close_menu();
                    }
                    if ui.button("关于").clicked() {
                        self.show_about = true;
                        ui.close_menu();
                    }
                });

                ui.separator();
                let has_sel = self.selected.is_some();
                if ui
                    .add_enabled(has_sel, egui::Button::new("＋ 子节点"))
                    .on_hover_text("Tab")
                    .clicked()
                {
                    self.add_child_node(ctx);
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("＋ 兄弟"))
                    .on_hover_text("Enter")
                    .clicked()
                {
                    self.add_sibling_node(ctx);
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("删除"))
                    .on_hover_text("Delete")
                    .clicked()
                {
                    self.delete_selected(ctx);
                }
                ui.separator();
                if ui
                    .add_enabled(!self.undo.is_empty(), egui::Button::new("撤销"))
                    .clicked()
                {
                    self.do_undo(ctx);
                }
                if ui
                    .add_enabled(!self.redo.is_empty(), egui::Button::new("重做"))
                    .clicked()
                {
                    self.do_redo(ctx);
                }
                ui.separator();
                if ui.button("适应窗口").on_hover_text("F").clicked() {
                    self.fit_pending = true;
                }

                // 右侧显示当前文件名
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let name = self
                        .file_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "未命名".to_string());
                    ui.label(
                        egui::RichText::new(if self.dirty {
                            format!("{name} *")
                        } else {
                            name
                        })
                        .color(theme::TEXT_MUTED),
                    );
                });
            });
        });
    }

    fn file_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        if ui.button("新建 (Ctrl+N)").clicked() {
            self.action_new(ctx);
            ui.close_menu();
        }
        if ui.button("打开… (Ctrl+O)").clicked() {
            self.action_open(ctx);
            ui.close_menu();
        }
        if ui.button("保存 (Ctrl+S)").clicked() {
            self.save_document(ctx);
            ui.close_menu();
        }
        if ui.button("另存为… (Ctrl+Shift+S)").clicked() {
            self.save_as(ctx);
            ui.close_menu();
        }
        ui.separator();
        ui.menu_button("导出", |ui| {
            if ui.button("PNG 图片…").clicked() {
                self.export_dialog(ctx, ExportKind::Png);
                ui.close_menu();
            }
            if ui.button("SVG 矢量图…").clicked() {
                self.export_dialog(ctx, ExportKind::Svg);
                ui.close_menu();
            }
            if ui.button("OPML 大纲…").clicked() {
                self.export_dialog(ctx, ExportKind::Opml);
                ui.close_menu();
            }
            if ui.button("Markdown 文档…").clicked() {
                self.export_dialog(ctx, ExportKind::Markdown);
                ui.close_menu();
            }
        });
        ui.separator();
        if ui.button("退出").clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ui.close_menu();
        }
    }

    fn edit_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        if ui
            .add_enabled(!self.undo.is_empty(), egui::Button::new("撤销 (Ctrl+Z)"))
            .clicked()
        {
            self.do_undo(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(!self.redo.is_empty(), egui::Button::new("重做 (Ctrl+Y)"))
            .clicked()
        {
            self.do_redo(ctx);
            ui.close_menu();
        }
        ui.separator();
        let has_sel = self.selected.is_some();
        if ui
            .add_enabled(has_sel, egui::Button::new("添加子节点 (Tab)"))
            .clicked()
        {
            self.add_child_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("添加兄弟节点 (Enter)"))
            .clicked()
        {
            self.add_sibling_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("重命名 (F2)"))
            .clicked()
        {
            if let Some(id) = self.selected {
                self.start_edit(id, false);
            }
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("删除节点 (Delete)"))
            .clicked()
        {
            self.delete_selected(ctx);
            ui.close_menu();
        }
        ui.separator();
        if ui
            .add_enabled(has_sel, egui::Button::new("折叠/展开 (空格)"))
            .clicked()
        {
            self.toggle_fold(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("编辑备注 (Ctrl+E)"))
            .clicked()
        {
            self.open_note_editor(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("打开节点链接 (Ctrl+Enter)"))
            .clicked()
        {
            self.open_link(ctx);
            ui.close_menu();
        }
    }

    fn view_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        if ui.button("适应窗口 (F)").clicked() {
            self.fit_pending = true;
            ui.close_menu();
        }
        if ui.button("放大").clicked() {
            self.zoom_by(self.canvas, 1.2);
            ui.close_menu();
        }
        if ui.button("缩小").clicked() {
            self.zoom_by(self.canvas, 1.0 / 1.2);
            ui.close_menu();
        }
        if ui.button("实际大小").clicked() {
            self.zoom_by(self.canvas, 1.0 / self.view.zoom.max(0.0001));
            ui.close_menu();
        }
        ui.separator();
        if ui.button("折叠全部").clicked() {
            self.set_all_folded(true, ctx);
            ui.close_menu();
        }
        if ui.button("展开全部").clicked() {
            self.set_all_folded(false, ctx);
            ui.close_menu();
        }
        if ui.button("左右均衡分配").clicked() {
            self.balance_sides(ctx);
            ui.close_menu();
        }
    }

    // -----------------------------------------------------------------------
    // 底部状态栏
    // -----------------------------------------------------------------------

    fn bottom_bar(&mut self, ctx: &Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let now = ctx.input(|i| i.time);
                if now < self.status_until && !self.status.is_empty() {
                    ui.colored_label(theme::SELECTION, self.status.as_str());
                } else {
                    ui.label(
                        egui::RichText::new("双击编辑 · Tab 子节点 · Enter 兄弟 · Delete 删除 · 空格折叠 · 滚轮缩放")
                            .color(theme::TEXT_MUTED)
                            .small(),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("缩放 {:.0}%", self.view.zoom * 100.0));
                    ui.separator();
                    ui.label(format!(
                        "节点 {} · 可见 {}",
                        self.map.total_nodes(),
                        self.map.visible_nodes()
                    ));
                });
            });
        });
    }

    // -----------------------------------------------------------------------
    // 画布
    // -----------------------------------------------------------------------

    fn canvas_ui(&mut self, ui: &mut Ui, ctx: &Context) {
        let rect = ui.available_rect_before_wrap();
        self.canvas = rect;

        self.handle_shortcuts(ctx);

        // 布局：内容或编辑状态变化时才重新计算
        let editing_id = self.editing.as_ref().map(|e| e.id);
        if self.layout_rev != self.map_rev || self.layout_editing != editing_id {
            let l = layout::layout(&self.map, &self.style, |n, font| {
                if Some(n.id) == editing_id {
                    // 编辑中固定宽度，避免输入时节点宽度抖动
                    vec2(140.0, font * 1.25)
                } else {
                    text::measure_text(ctx, &n.text, font)
                }
            });
            self.layout = l;
            self.layout_rev = self.map_rev;
            self.layout_editing = editing_id;
        }

        if self.fit_pending {
            self.fit_view(rect);
            self.fit_pending = false;
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::CANVAS_BG);

        // 背景交互：点击空白取消选择、拖动平移
        let bg = ui.interact(rect, Id::new("mindmap_canvas"), Sense::click_and_drag());
        if bg.clicked() {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.selected = None;
        }
        if bg.dragged() {
            self.view.pan += bg.drag_delta();
        }
        // 中键拖动平移（在画布内）
        if ctx.input(|i| i.pointer.middle_down()) {
            if let Some(p) = ctx.input(|i| i.pointer.hover_pos()) {
                if rect.contains(p) {
                    self.view.pan += ctx.input(|i| i.pointer.delta());
                }
            }
        }
        // 滚轮缩放（围绕鼠标位置）
        if let Some(p) = ctx.input(|i| i.pointer.hover_pos()) {
            if rect.contains(p) && !ctx.input(|i| i.modifiers.command) {
                let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.1 {
                    self.zoom_at(p, rect, scroll);
                }
            }
        }

        // 节点交互
        let mut clicked_node = None;
        let mut dbl_node = None;
        let mut drag_start = None;
        let mut fold_toggle = None;
        {
            let view = self.view;
            for (id, nb) in &self.layout.boxes {
                if Some(*id) == editing_id {
                    continue;
                }
                let scr = view.rect_to_screen(rect, nb.rect);
                if !scr.intersects(rect) {
                    continue;
                }
                let resp = ui.interact(scr, Id::new(("node", *id)), Sense::click_and_drag());
                if resp.clicked() {
                    clicked_node = Some(*id);
                }
                if resp.double_clicked() {
                    dbl_node = Some(*id);
                }
                if resp.drag_started() {
                    drag_start = Some((
                        *id,
                        ctx.input(|i| i.pointer.interact_pos())
                            .unwrap_or(scr.center()),
                    ));
                }
                // 折叠标记（在节点边缘外侧，单独响应点击）
                if nb.hidden_children > 0 {
                    let z = view.zoom;
                    let c = if nb.side == Side::Left {
                        pos2(scr.left() - 9.0 * z, scr.center().y)
                    } else {
                        pos2(scr.right() + 9.0 * z, scr.center().y)
                    };
                    let mr =
                        Rect::from_center_size(c, vec2(18.0 * z, 18.0 * z).max(vec2(16.0, 16.0)));
                    if ui
                        .interact(mr, Id::new(("fold", *id)), Sense::click())
                        .clicked()
                    {
                        fold_toggle = Some(*id);
                    }
                }
            }
        }

        if let Some(id) = clicked_node {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.selected = Some(id);
        }
        if let Some(id) = dbl_node {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.selected = Some(id);
            self.start_edit(id, false);
        }
        if let Some(id) = fold_toggle {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.selected = Some(id);
            self.toggle_fold(ctx);
        }
        if let Some((id, p)) = drag_start {
            self.drag = Some(Dragging { id, pointer: p });
            self.selected = Some(id);
        }
        if self.drag.is_some() {
            if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
                if let Some(d) = self.drag.as_mut() {
                    d.pointer = p;
                }
                self.hover_target = self.drop_target_at(rect, p);
            }
            if ctx.input(|i| i.pointer.any_released()) {
                self.finish_drag(ctx);
            }
        }

        // 绘制
        self.paint_edges(&painter, rect);
        for (id, nb) in &self.layout.boxes {
            if let Some(node) = self.map.find(*id) {
                let is_edit = Some(*id) == editing_id;
                self.paint_node(&painter, node, nb, rect, is_edit);
            }
        }
        if editing_id.is_some() {
            self.paint_editor(ui, ctx, rect);
        }
        if self.drag.is_some() {
            self.paint_drag_ghost(&painter);
        }

        // 截图（导出 PNG）：在完成布局与 fit 的这一帧请求，下一帧拿到图像
        if self.png_need_frame {
            self.png_need_frame = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            ctx.request_repaint();
        }
    }

    fn paint_edges(&self, painter: &egui::Painter, canvas: Rect) {
        let zoom = self.view.zoom;
        self.map.for_each(|parent| {
            let Some(pb) = self.layout.boxes.get(&parent.id) else {
                return;
            };
            let p_rect = self.view.rect_to_screen(canvas, pb.rect);
            for c in &parent.children {
                let Some(cb) = self.layout.boxes.get(&c.id) else {
                    continue;
                };
                let c_rect = self.view.rect_to_screen(canvas, cb.rect);
                let (p1, p2) = if cb.side == Side::Left {
                    (
                        pos2(p_rect.left(), p_rect.center().y),
                        pos2(c_rect.right(), c_rect.center().y),
                    )
                } else {
                    (
                        pos2(p_rect.right(), p_rect.center().y),
                        pos2(c_rect.left(), c_rect.center().y),
                    )
                };
                let mid = (p2.x - p1.x).abs() * 0.5;
                let s = if cb.side == Side::Left { -1.0 } else { 1.0 };
                let c1 = pos2(p1.x + s * mid, p1.y);
                let c2 = pos2(p2.x - s * mid, p2.y);
                let stroke = Stroke::new((2.0 * zoom).max(1.0), theme::edge_color(cb.branch));
                paint_bezier(painter, p1, c1, c2, p2, stroke);
            }
        });
    }

    fn paint_node(
        &self,
        painter: &egui::Painter,
        node: &Node,
        nb: &NodeBox,
        canvas: Rect,
        editing: bool,
    ) {
        let rect = self.view.rect_to_screen(canvas, nb.rect);
        let z = self.view.zoom;
        let vis = theme::node_visual(node, nb.branch, nb.depth);

        // 云框（在节点下层）
        if let Some(cloud) = node.cloud.as_deref().and_then(theme::parse_hex) {
            let r = rect.expand(6.0 * z);
            painter.rect_filled(r, (14.0 * z).max(4.0), theme::with_alpha(cloud, 36));
            painter.rect_stroke(
                r,
                (14.0 * z).max(4.0),
                Stroke::new((1.5 * z).max(1.0), theme::with_alpha(cloud, 170)),
                StrokeKind::Inside,
            );
        }

        // 拖拽落点高亮
        if self.hover_target == Some(node.id) {
            painter.rect_stroke(
                rect.expand(3.0),
                8.0,
                Stroke::new(2.5, theme::DROP_TARGET),
                StrokeKind::Outside,
            );
        }
        // 选中高亮
        if self.selected == Some(node.id) && !editing {
            painter.rect_stroke(
                rect.expand(2.0),
                8.0,
                Stroke::new((2.0 * z).max(1.5), theme::SELECTION),
                StrokeKind::Outside,
            );
        }

        // 节点主体
        painter.rect_filled(rect, (6.0 * z).max(2.0), vis.fill);
        painter.rect_stroke(
            rect,
            (6.0 * z).max(2.0),
            Stroke::new((vis.border.width * z).max(1.0), vis.border.color),
            StrokeKind::Inside,
        );

        // 图标
        let icon_r = (5.5 * z).max(2.0);
        for (i, icon) in node.icons.iter().enumerate() {
            let cx = rect.left() + (self.style.pad_x + i as f32 * self.style.icon_w + 5.5) * z;
            paint_icon(painter, pos2(cx, rect.center().y), icon_r, icon);
        }

        // 折叠标记
        if nb.hidden_children > 0 {
            let c = if nb.side == Side::Left {
                pos2(rect.left() - 9.0 * z, rect.center().y)
            } else {
                pos2(rect.right() + 9.0 * z, rect.center().y)
            };
            let r = (8.0 * z).max(4.0);
            painter.circle_filled(c, r, Color32::WHITE);
            painter.circle_stroke(
                c,
                r,
                Stroke::new((1.2 * z).max(1.0), theme::branch_color(nb.branch)),
            );
            painter.text(
                c,
                Align2::CENTER_CENTER,
                nb.hidden_children.to_string(),
                FontId::proportional((9.0 * z).max(6.0)),
                theme::branch_color(nb.branch),
            );
        }

        // 文字（编辑中由 TextEdit 负责显示）
        if !editing {
            let font_size = quantize(self.style.font_size(nb.depth) * z);
            let font = FontId::proportional(font_size);
            let galley = painter.layout_no_wrap(node.text.clone(), font, vis.text);
            let icon_gap = if node.icons.is_empty() { 0.0 } else { 3.0 * z };
            let icons_w = self.style.icons_width(node.icons.len()) * z + icon_gap;
            let pad = self.style.pad_x * z;
            let pos = if nb.side == Side::Left {
                pos2(
                    rect.right() - pad - icons_w - galley.size().x,
                    rect.center().y - galley.size().y / 2.0,
                )
            } else {
                pos2(
                    rect.left() + pad + icons_w,
                    rect.center().y - galley.size().y / 2.0,
                )
            };
            painter.galley(pos, galley, vis.text);
        }
    }

    fn paint_editor(&mut self, ui: &mut Ui, ctx: &Context, canvas: Rect) {
        let Some(editing) = self.editing.as_ref() else {
            return;
        };
        let id = editing.id;
        let mut buf = editing.buf.clone();
        let just_opened = editing.just_opened;
        let Some(nb) = self.layout.boxes.get(&id).cloned() else {
            return;
        };
        let rect = self.view.rect_to_screen(canvas, nb.rect);
        let font_size = quantize(self.style.font_size(nb.depth) * self.view.zoom).max(8.0);
        let text_color = self
            .map
            .find(id)
            .map(|n| theme::node_visual(n, nb.branch, nb.depth).text)
            .unwrap_or(theme::TEXT_DARK);

        let edit_rect = rect.shrink2(vec2(4.0, (rect.height() - font_size * 1.6).max(1.0) / 2.0));
        let resp = ui.put(
            edit_rect,
            egui::TextEdit::singleline(&mut buf)
                .frame(false)
                .desired_width(edit_rect.width())
                .font(FontId::proportional(font_size))
                .text_color(text_color)
                .margin(egui::Margin::same(2)),
        );

        if just_opened {
            resp.request_focus();
            if let Some(e) = self.editing.as_mut() {
                e.buf = buf;
                e.just_opened = false;
            }
            return;
        }

        if resp.lost_focus() {
            let esc = ctx.input(|i| i.key_pressed(Key::Escape));
            if esc {
                self.cancel_edit(ctx);
            } else {
                self.commit_edit(ctx);
            }
            return;
        }
        if let Some(e) = self.editing.as_mut() {
            e.buf = buf;
        }
    }

    fn paint_drag_ghost(&self, painter: &egui::Painter) {
        let Some(d) = &self.drag else {
            return;
        };
        let Some(node) = self.map.find(d.id) else {
            return;
        };
        let Some(nb) = self.layout.boxes.get(&d.id) else {
            return;
        };
        let size = nb.rect.size() * self.view.zoom;
        let r = Rect::from_center_size(d.pointer, size);
        let vis = theme::node_visual(node, nb.branch, nb.depth);
        painter.rect_filled(
            r,
            (6.0 * self.view.zoom).max(2.0),
            theme::with_alpha(vis.fill, 180),
        );
        painter.rect_stroke(
            r,
            (6.0 * self.view.zoom).max(2.0),
            Stroke::new(2.0, theme::DROP_TARGET),
            StrokeKind::Outside,
        );
        let font = FontId::proportional(
            quantize(self.style.font_size(nb.depth) * self.view.zoom).max(8.0),
        );
        let galley = painter.layout_no_wrap(node.text.clone(), font, vis.text);
        painter.galley(r.center() - galley.size() / 2.0, galley, vis.text);
    }

    // -----------------------------------------------------------------------
    // 窗口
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
            match export::save_color_image(img.as_ref(), &path) {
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

    fn show_windows(&mut self, ctx: &Context) {
        if self.show_help {
            let mut open = true;
            egui::Window::new("快捷键与操作")
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.strong("节点");
                    ui.label("双击 / F2：编辑文字");
                    ui.label("Tab：添加子节点；Enter：添加兄弟节点");
                    ui.label("Delete：删除节点；空格：折叠 / 展开");
                    ui.label("方向键：按方向跳到最近的节点");
                    ui.label("拖动节点：挂到另一个节点下面");
                    ui.label("Ctrl+E：编辑选中节点的备注");
                    ui.separator();
                    ui.strong("视图");
                    ui.label("滚轮：缩放；拖动空白处 / 中键拖动：平移");
                    ui.label("F：适应窗口；Ctrl+0：100%");
                    ui.separator();
                    ui.strong("文件");
                    ui.label("Ctrl+N / O / S：新建 / 打开 / 保存");
                    ui.label("Ctrl+Shift+S：另存为；Ctrl+Z / Ctrl+Y：撤销 / 重做");
                    ui.separator();
                    ui.label(
                        egui::RichText::new("导出的 .mm 文件可直接用 FreeMind / Freeplane 打开")
                            .color(theme::TEXT_MUTED)
                            .small(),
                    );
                });
            self.show_help &= open;
        }

        if self.show_about {
            let mut open = true;
            egui::Window::new("关于")
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.heading("freemind-rs");
                    ui.label("用 Rust + egui 编写的 FreeMind 兼容思维导图编辑器。");
                    ui.label(
                        "支持 .mm 文件的读写、自动布局、节点编辑、拖拽、撤销、备注与多格式导出。",
                    );
                    ui.label("渲染字体来自系统字体，导图数据完全保存在本地。");
                    ui.label(
                        egui::RichText::new(format!(
                            "界面字体：{}",
                            self.font_loaded.as_deref().unwrap_or("egui 默认字体")
                        ))
                        .color(theme::TEXT_MUTED)
                        .small(),
                    );
                });
            self.show_about &= open;
        }

        if self.show_close_dialog {
            let mut open = true;
            egui::Window::new("退出确认")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("文档有未保存的修改，退出前要保存吗？");
                    ui.horizontal(|ui| {
                        if ui.button("保存并退出").clicked() {
                            if self.save_document(ctx) {
                                self.allow_close = true;
                                self.show_close_dialog = false;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                        if ui.button("不保存退出").clicked() {
                            self.allow_close = true;
                            self.show_close_dialog = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button("取消").clicked() {
                            self.show_close_dialog = false;
                        }
                    });
                });
            if !open {
                self.show_close_dialog = false;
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
            egui::Window::new("节点备注与链接")
                .open(&mut open)
                .default_size([460.0, 320.0])
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new("备注会保存为 FreeMind 的 richcontent NOTE")
                            .color(theme::TEXT_MUTED)
                            .small(),
                    );
                    ui.add(
                        egui::TextEdit::multiline(&mut buf)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("链接：");
                        ui.add(
                            egui::TextEdit::singleline(&mut link)
                                .hint_text("https://…")
                                .desired_width(f32::INFINITY),
                        );
                    });
                    ui.horizontal(|ui| {
                        if ui.button("保存").clicked() {
                            save = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if !open || cancel {
                self.note_editor = None;
            } else if save {
                self.push_undo();
                if let Some(n) = self.map.find_mut(id) {
                    n.note = if buf.trim().is_empty() {
                        None
                    } else {
                        Some(buf)
                    };
                    let l = link.trim().to_string();
                    n.link = if l.is_empty() { None } else { Some(l) };
                }
                self.touch();
                self.note_editor = None;
                self.set_status(ctx, "备注/链接已更新");
            } else if let Some(e) = self.note_editor.as_mut() {
                // 编辑中的内容实时保留，窗口关闭重开时不丢
                e.buf = buf;
                e.link = link;
            }
        }
    }
}

impl eframe::App for FreemindApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // 无头截图验证模式（EFRAME_SCREENSHOT_TO）：强制持续重绘，
        // 保证 eframe 的"第二帧截图"逻辑一定能执行到。
        if std::env::var_os("EFRAME_SCREENSHOT_TO").is_some() {
            ctx.request_repaint();
        }
        if let Some(path) = self.initial_path.take() {
            self.load_file(&path, ctx);
        }
        // 把 .mm 文件拖进窗口即可打开
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone())) {
            if path.is_file() {
                self.load_file(&path, ctx);
            }
        }
        self.handle_screenshot_events(ctx);
        self.handle_close_request(ctx);
        self.update_title(ctx);
        self.top_bar(ctx);
        self.bottom_bar(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::CANVAS_BG))
            .show(ctx, |ui| self.canvas_ui(ui, ctx));
        self.show_windows(ctx);
    }
}

/// 导出类型。
#[derive(Clone, Copy, Debug)]
enum ExportKind {
    Png,
    Svg,
    Opml,
    Markdown,
}

/// 字体大小量化到 0.5，减少字体图集条目。
fn quantize(size: f32) -> f32 {
    (size * 2.0).round() / 2.0
}

/// 采样三次贝塞尔曲线并绘制（避免依赖 egui 的贝塞尔图元细节）。
fn paint_bezier(painter: &egui::Painter, p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, stroke: Stroke) {
    const N: usize = 24;
    let mut pts = Vec::with_capacity(N + 1);
    for i in 0..=N {
        let t = i as f32 / N as f32;
        let u = 1.0 - t;
        let x =
            u * u * u * p0.x + 3.0 * u * u * t * p1.x + 3.0 * u * t * t * p2.x + t * t * t * p3.x;
        let y =
            u * u * u * p0.y + 3.0 * u * u * t * p1.y + 3.0 * u * t * t * p2.y + t * t * t * p3.y;
        pts.push(pos2(x, y));
    }
    painter.add(egui::Shape::line(pts, stroke));
}

/// 画一个小图标（用彩色圆 + 符号代替 FreeMind 内置图标）。
fn paint_icon(painter: &egui::Painter, center: Pos2, r: f32, name: &str) {
    let (bg, glyph) = theme::icon_style(name);
    painter.circle_filled(center, r, bg);
    painter.text(
        center,
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional((r * 1.35).max(6.0)),
        Color32::WHITE,
    );
}
