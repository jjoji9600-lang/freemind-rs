//! 画布绘制、命中测试、三区拖拽、右键菜单、内联编辑、箭头连线拾取与缩略图（Minimap）。

use crate::app::{Dragging, DropTarget, DropZone, FreemindApp, Marquee, PaneSide, View};
use crate::attributes;
use crate::icons;
use crate::layout::{self, Layout, NodeBox, Side};
use crate::model::{arrow_curve_points, ArrowLink, AttributeRegistry, ChildSort, Node, NodeId};
use crate::text;
use crate::theme;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, Context, FontId, Id, Key, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui,
};

/// 当前帧画布悬停状态：驱动节点微高亮、折叠圆点按需显隐与快捷 `+` 按钮绘制。
#[derive(Clone, Copy, Default)]
struct CanvasHoverState {
    hovered_node: Option<NodeId>,
    hovered_fold: Option<NodeId>,
    quick_add_node: Option<NodeId>,
    hovered_quick_add: Option<NodeId>,
}

/// 缩略图小胶囊悬停多久后临时展开（秒）。
const MINIMAP_HOVER_OPEN_DELAY: f64 = 0.12;
/// 指针离开临时展开的缩略图后多久收回小胶囊（秒）。
const MINIMAP_HOVER_CLOSE_DELAY: f64 = 0.40;
/// 节点悬停多久后浮现快捷 `+` 按钮（秒），避免鼠标扫过节点时按钮乱跳、误点。
const QUICK_ADD_HOVER_DELAY: f64 = 0.28;

/// 在画布上绘制与世界坐标对齐的淡点阵背景（自动按缩放调节步长，避免缩小时过密）。
fn paint_dot_grid(
    painter: &egui::Painter,
    canvas: Rect,
    view: View,
    canvas_bg: Color32,
    dark: bool,
) {
    if !canvas.is_finite() || canvas.width() < 20.0 || canvas.height() < 20.0 {
        return;
    }
    let zoom = view.zoom.max(0.05);
    let mut world_step = 24.0_f32;
    while world_step * zoom < 14.0 {
        world_step *= 2.0;
    }
    while world_step * zoom > 56.0 {
        world_step *= 0.5;
    }
    let world_min = view.to_world(canvas, canvas.min);
    let world_max = view.to_world(canvas, canvas.max);
    let start_x = (world_min.x / world_step).floor() as i32;
    let end_x = (world_max.x / world_step).ceil() as i32;
    let start_y = (world_min.y / world_step).floor() as i32;
    let end_y = (world_max.y / world_step).ceil() as i32;
    // 防御极端比例导致过多点数
    if ((end_x - start_x) as i64) * ((end_y - start_y) as i64) > 8000 {
        return;
    }
    // 基于当前画布背景直接混合出不透明柔和点色，避免浅色画布上 alpha 叠加发白。
    let dot_color = if dark {
        theme::mix(canvas_bg, Color32::from_rgb(0x94, 0xA3, 0xB8), 0.22)
    } else {
        theme::mix(canvas_bg, Color32::from_rgb(0x64, 0x74, 0x8B), 0.18)
    };
    let r = (1.05_f32 * zoom.sqrt()).clamp(0.85, 1.35);
    let mut shapes = Vec::with_capacity(((end_x - start_x + 1) * (end_y - start_y + 1)) as usize);
    for gx in start_x..=end_x {
        let wx = gx as f32 * world_step;
        let sx = canvas.center().x + view.pan.x + wx * zoom;
        if sx < canvas.left() - 2.0 || sx > canvas.right() + 2.0 {
            continue;
        }
        for gy in start_y..=end_y {
            let wy = gy as f32 * world_step;
            let sy = canvas.center().y + view.pan.y + wy * zoom;
            if sy < canvas.top() - 2.0 || sy > canvas.bottom() + 2.0 {
                continue;
            }
            shapes.push(egui::Shape::circle_filled(pos2(sx, sy), r, dot_color));
        }
    }
    painter.extend(shapes);
}

/// 节点旁快捷 `+` 按钮的屏幕中心坐标（若节点有可见折叠圆点则自动排在其外侧，避免重叠）。
fn quick_add_center(scr: Rect, side: Side, has_visible_fold: bool, zoom: f32) -> Pos2 {
    let offset = if has_visible_fold { 28.0 } else { 13.0 } * zoom;
    let offset = offset.max(if has_visible_fold { 24.0 } else { 12.0 });
    if side == Side::Left {
        pos2(scr.left() - offset, scr.center().y)
    } else {
        pos2(scr.right() + offset, scr.center().y)
    }
}

/// 缩略图节点色块的跨帧缓存键（T69）。
///
/// 覆盖决定色块形状/颜色的全部输入：布局版本与规模（布局被替换时变化）、地图版本与根节点 id、
/// 视图投影身份（T46/T47 专注临时根/仅路径目标；投影切换后即使边界/节点数恰好相同也不能串用）、
/// 布局外接矩形与缩略图内区矩形（按 f32 位模式比较）、根节点配色（随主题变化）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MinimapCacheKey {
    layout_rev: u64,
    layout_editing: Option<NodeId>,
    map_rev: u64,
    root_id: NodeId,
    focus_root: Option<NodeId>,
    path_only: Option<NodeId>,
    node_count: usize,
    bounds_bits: [u32; 4],
    inner_bits: [u32; 4],
    root_color: [u8; 4],
    /// T34：调色板的八个主分支颜色（导图主题/自定义主题变化后缩略图必须重建配色）。
    branch_colors: [[u8; 4]; 8],
}

/// 缩略图节点色块缓存（T69）：保存上一帧按布局构建的形状，命中时只克隆/提交形状，
/// 不再遍历 `layout.boxes` 重算映射与去重。视口框每次按当前缩放/平移重画，不缓存。
#[derive(Clone)]
pub(crate) struct MinimapCache {
    key: MinimapCacheKey,
    shapes: Vec<egui::Shape>,
    /// 缓存实例序号（仅测试用于区分“复用同一缓存”与“重建新缓存”，不受分配器地址复用影响）。
    #[allow(dead_code)]
    serial: usize,
}

fn next_minimap_serial() -> usize {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as usize
}

#[cfg(test)]
impl MinimapCache {
    /// 缓存的节点色块形状数量（仅测试断言）。
    pub(crate) fn shape_count(&self) -> usize {
        self.shapes.len()
    }

    /// 缓存键记录的（布局版本、地图版本、根节点、节点数）（仅测试断言）。
    pub(crate) fn cached_versions(&self) -> (u64, u64, NodeId, usize) {
        (
            self.key.layout_rev,
            self.key.map_rev,
            self.key.root_id,
            self.key.node_count,
        )
    }

    /// 缓存实例标识（仅测试断言：复用/克隆同一缓存不变，重建新缓存必不同；避免指针地址复用）。
    pub(crate) fn shape_ptr(&self) -> usize {
        self.serial
    }

    /// 缓存键记录的布局边界位模式（仅测试断言：富文本图片尺寸/样式变化后应失效重建）。
    pub(crate) fn cached_bounds_bits(&self) -> [u32; 4] {
        self.key.bounds_bits
    }

    /// 缓存键记录的视图投影身份（T46/T47：专注临时根、仅路径目标；仅测试断言）。
    pub(crate) fn cached_projection(&self) -> (Option<NodeId>, Option<NodeId>) {
        (self.key.focus_root, self.key.path_only)
    }
}

impl MinimapCacheKey {
    #[allow(clippy::too_many_arguments)]
    fn new(
        layout_rev: u64,
        layout_editing: Option<NodeId>,
        map_rev: u64,
        root_id: NodeId,
        focus_root: Option<NodeId>,
        path_only: Option<NodeId>,
        node_count: usize,
        bounds: Rect,
        inner: Rect,
        root_color: Color32,
        branch_colors: [[u8; 4]; 8],
    ) -> Self {
        Self {
            layout_rev,
            layout_editing,
            map_rev,
            root_id,
            focus_root,
            path_only,
            node_count,
            bounds_bits: rect_bits(bounds),
            inner_bits: rect_bits(inner),
            root_color: root_color.to_array(),
            branch_colors,
        }
    }
}

/// 矩形四个分量的位模式（用于缓存键精确比较，不受 NaN/正负零相等语义影响）。
fn rect_bits(r: Rect) -> [u32; 4] {
    [
        r.min.x.to_bits(),
        r.min.y.to_bits(),
        r.max.x.to_bits(),
        r.max.y.to_bits(),
    ]
}

/// 构建缩略图节点色块（2px 网格去重后的矩形形状），供缓存重建使用。
///
/// 行为与原位绘制一致：非根节点按 2px 网格去重（同一格只保留第一个），根节点始终绘制；
/// 色块最小 3×2 像素。`root_color` 为根节点填充色（随主题），其余分支色取主题固定色板。
fn build_minimap_node_shapes(
    layout: &Layout,
    root_id: NodeId,
    palette: &theme::MapPalette,
    inner: Rect,
) -> Vec<egui::Shape> {
    let b = layout.bounds;
    let world_b = b.expand(40.0);
    let scale = (inner.width() / world_b.width())
        .min(inner.height() / world_b.height())
        .max(1e-4);
    let to_mini = |wp: Pos2| -> Pos2 { inner.center() + (wp - world_b.center()) * scale };

    // 大图下成百上千的节点会映射到缩略图同一小块区域，逐个提交形状既慢又互相覆盖。
    // 按 2px 网格去重：同一网格只画第一个非根节点，根节点始终绘制；形状数从节点数降到
    // 网格数上限（176×116 的缩略图约为 4000 格），视觉上重叠色块本来就无法区分。
    const MINIMAP_GRID: f32 = 2.0;
    let grid_w = ((inner.width() / MINIMAP_GRID).ceil() as usize + 1).max(1);
    let grid_h = ((inner.height() / MINIMAP_GRID).ceil() as usize + 1).max(1);
    let mut seen = vec![false; grid_w * grid_h];
    let mut shapes = Vec::new();
    for (id, nb) in &layout.boxes {
        let r = Rect::from_min_max(to_mini(nb.rect.min), to_mini(nb.rect.max));
        let r = Rect::from_center_size(r.center(), r.size().max(vec2(3.0, 2.0)));
        if *id != root_id {
            if let Some(slot) = minimap_grid_slot(r.center(), inner, MINIMAP_GRID, grid_w, grid_h) {
                if seen[slot] {
                    continue;
                }
                seen[slot] = true;
            }
        }
        let c = if *id == root_id {
            palette.root_fill
        } else {
            palette.branch_color(nb.branch)
        };
        shapes.push(egui::Shape::rect_filled(r, 1.0, c));
    }
    shapes
}

impl FreemindApp {
    /// 处理触屏双指捏合缩放与双指平移。
    ///
    /// 返回 `true` 表示当前处于双指手势（或手势后仍有触点未抬起）：此时跳过单指画布
    /// 点击/拖动，避免 egui-winit 把首个触点模拟成鼠标后误拖节点、框选、清空选区或拖动缩略图。
    fn handle_touch_canvas_gesture(
        &mut self,
        ctx: &Context,
        canvas: Rect,
        minimap_rect: Option<Rect>,
    ) -> bool {
        let multi_touch = ctx.input(|i| i.multi_touch());
        // 仅在画布内起手（排除缩略图区域与文字编辑状态）识别手势，避免抢占缩略图或编辑框触摸。
        let pinch_in_canvas = multi_touch.is_some_and(|mt| {
            self.editing.is_none()
                && canvas.contains(mt.start_pos)
                && !minimap_rect.is_some_and(|mr| mr.contains(mt.start_pos))
        });
        if pinch_in_canvas {
            let mt = multi_touch.expect("pinch_in_canvas 已保证双指信息存在");
            if !self.touch_gesture_suppress {
                // 第二根手指落下时取消已开始的单指节点拖动/框选，手势结束后也不提交拖动结果。
                self.drag = None;
                self.tabs.drag_source_uid = None;
                self.tabs.drag_source_focus_root = None;
                self.tabs.drag_source_path_only = None;
                self.drop_target = None;
                self.marquee = None;
            }
            self.touch_gesture_suppress = true;
            // zoom_delta 与 translation_delta 都是 egui 基于相邻触摸帧计算的逐帧增量；
            // 单帧限制倍率，避免触点跳变造成缩放突变。
            let zoom_delta = if mt.zoom_delta.is_finite() {
                mt.zoom_delta.clamp(0.5, 2.0)
            } else {
                1.0
            };
            self.zoom_about(mt.center_pos, canvas, zoom_delta);
            if mt.translation_delta.x.is_finite() && mt.translation_delta.y.is_finite() {
                self.view.pan += mt.translation_delta;
            }
            // 触摸移动事件通常已触发重绘，这里显式请求一帧以保证手势跟手。
            ctx.request_repaint();
        }
        self.touch_gesture_suppress
    }

    /// 单窗格画布入口（既有行为）：等价于左侧焦点窗格的完整画布交互。
    pub(crate) fn canvas_ui(&mut self, ui: &mut Ui, ctx: &Context) {
        self.canvas_pane_ui(ui, ctx, "pane-left", PaneSide::Left, true);
    }

    /// 分屏画布窗格入口（T26）。
    ///
    /// - `pane_key`：物理窗格标识（"pane-left"/"pane-right"），保证两个窗格的 egui 交互 id 互不冲突；
    /// - `side`：该窗格位于左侧还是右侧；
    /// - `focused`：该窗格是否拥有焦点。非焦点窗格不运行全局快捷键，但在其内部按下鼠标/触摸
    ///   会记录焦点切换请求（帧末由 `apply_pending_pane_focus` 交换焦点窗格）。
    pub(crate) fn canvas_pane_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &Context,
        pane_key: &'static str,
        side: PaneSide,
        focused: bool,
    ) {
        let rect = ui.available_rect_before_wrap();
        self.canvas = rect;

        if focused {
            self.handle_shortcuts(ctx);
        } else {
            // T26：在非焦点窗格内按下指针（点击节点/空白/缩略图或开始拖动）时请求切换焦点。
            let pressed_inside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .press_origin()
                        .map(|p| rect.contains(p))
                        .unwrap_or(false)
            });
            if pressed_inside {
                self.request_pane_focus(side);
            }
        }
        // T47/T46：保证本帧布局使用该窗格文档最新的专注/仅路径视图投影
        // （非焦点窗格渲染前临时换入其文档，此时刷新的是它自己的投影状态）。
        self.refresh_view_projection();

        // 布局：内容或编辑状态变化时才重新计算
        let editing_id = self.editing.as_ref().map(|e| e.id);
        let editing_lines = self
            .editing
            .as_ref()
            .map(|e| e.buf.split('\n').count().max(1))
            .unwrap_or(1);
        // T69+T71：字体回退链/局部字体族/字体定义版本变化也触发重排并失效缩略图，
        // 避免字体变化后继续复用旧节点尺寸缓存。
        let font_epoch = text::font_epoch(ctx);
        if self.layout_rev != self.map_rev
            || self.layout_editing != editing_id
            || self.layout_font_epoch != font_epoch
        {
            if self.layout_font_epoch != font_epoch {
                self.minimap_cache = None;
            }
            let base_dir = self
                .file_path
                .as_ref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf());
            // T46/T47：专注/仅路径投影变化时布局对象换为只读投影副本（节点 id 保留）。
            let layout_map = self.view_projection.as_ref().unwrap_or(&self.map);
            let style_ref = &self.style;
            // T69 增量布局 + T32：在专注/仅路径投影地图上布局，按节点级折行宽度
            // （MAX_WIDTH/FMR_WRAP/全局折行）与字体族测量字体；未变节点复用尺寸。
            layout::layout_cached_into(
                layout_map,
                style_ref,
                &mut self.layout_cache,
                &mut self.layout,
                |n, font| {
                    let wrap_w = style_ref.node_wrap_width(n);
                    layout::with_font_epoch(
                        layout::node_measure_key(
                            n,
                            font,
                            wrap_w,
                            base_dir.as_deref(),
                            if Some(n.id) == editing_id {
                                Some(editing_lines)
                            } else {
                                None
                            },
                        ),
                        font_epoch,
                    )
                },
                |n, font| {
                    let wrap_w = style_ref.node_wrap_width(n);
                    if Some(n.id) == editing_id {
                        let measured = text::measure_node_text(ctx, n, font, wrap_w);
                        // 编辑态不再强制拉宽到 140px：短节点双击/进入编辑时不会横向跳一下；
                        // 最小 80px 与 paint_editor 的编辑框最小宽度保持一致。
                        vec2(
                            measured.x.max(80.0),
                            measured.y.max(font * 1.25 * editing_lines as f32),
                        )
                    } else if n.rich_html.is_some() {
                        // 富文本节点：按渲染结果测量（含图片），拿不到内容时回退纯文本
                        let m =
                            crate::rich::measure_node(ctx, n, font, wrap_w, base_dir.as_deref());
                        if m.y > 0.0 {
                            m
                        } else {
                            text::measure_node_text(ctx, n, font, wrap_w)
                        }
                    } else {
                        text::measure_node_text(ctx, n, font, wrap_w)
                    }
                },
            );
            self.layout_rev = self.map_rev;
            self.layout_editing = editing_id;
            self.layout_font_epoch = font_epoch;
            self.cached_total_nodes = self.map.total_nodes();
            self.cached_visible_nodes = self.map.visible_nodes();
        }

        if self.fit_pending {
            let animate = self.fit_animate;
            self.fit_pending = false;
            self.fit_animate = false;
            if animate {
                let target = self.compute_fit_view(rect);
                self.animate_view_to(target, ctx);
            } else {
                self.fit_view(rect);
            }
        }
        if let Some(id) = self.center_node_pending.take() {
            if let Some(target) = self.compute_center_on_node(id) {
                self.animate_view_to(target, ctx);
            }
        }
        if let Some(id) = self.ensure_visible_pending.take() {
            if let Some(target) = self.compute_ensure_node_visible(id, rect) {
                self.animate_view_to(target, ctx);
            }
        }
        // 推进平滑视口动画（用户主动适应窗口、缩放按钮、大纲/搜索居中定位）
        self.step_view_anim(ctx);

        let painter = ui.painter_at(rect);
        let pal = self.style.map_palette();
        // T34：画布背景由导图主题决定，与界面深浅分离。
        painter.rect_filled(rect, 0.0, pal.canvas_bg);
        if self.prefs.show_dot_grid && !self.png_need_frame {
            paint_dot_grid(&painter, rect, self.view, pal.canvas_bg, pal.dark);
        }

        // 计算缩略图区域与收起态：
        // - 默认收起为右下角小胶囊（悬停片刻临时展开，移开后延时收回）；
        // - 点击胶囊或展开缩略图后固定展开，点右上角“−”再收起；
        // - 手动收起/展开与拖动偏移写入偏好，下次启动保持；
        // - 仅 `minimap_auto_hide` 开启且整张导图完整落在视口内时也自动显示胶囊。
        let minimap_allowed = self.prefs.show_minimap
            && !self.png_need_frame
            && rect.width() > 360.0
            && rect.height() > 260.0;
        let map_bounds = self.layout.bounds;
        let map_fits_in_view = map_bounds.is_finite()
            && map_bounds.width() > 0.0
            && map_bounds.height() > 0.0
            && rect
                .shrink(4.0)
                .contains_rect(self.view.rect_to_screen(rect, map_bounds));
        let now = ctx.input(|i| i.time);
        let pointer_hover = ctx.input(|i| i.pointer.hover_pos());
        let max_dx = (rect.width() - 188.0 - 12.0).max(0.0);
        let max_dy = (rect.height() - 128.0 - 12.0).max(0.0);
        let dx = self.prefs.minimap_dx.clamp(0.0, max_dx);
        let dy = self.prefs.minimap_dy.clamp(0.0, max_dy);
        let minimap_pill_geom = Rect::from_min_size(
            pos2(rect.right() - dx - 88.0, rect.bottom() - dy - 38.0),
            vec2(76.0, 26.0),
        );
        let minimap_full_geom = Rect::from_min_size(
            pos2(rect.right() - dx - 188.0, rect.bottom() - dy - 128.0),
            vec2(176.0, 116.0),
        );
        if !self.prefs.show_minimap || !minimap_allowed {
            self.minimap_force_open = false;
            self.minimap_peek_open = false;
            self.minimap_hover = Default::default();
        }
        if !map_fits_in_view {
            self.minimap_force_open = false;
        }
        let base_pill =
            self.prefs.minimap_collapsed || (self.prefs.minimap_auto_hide && map_fits_in_view);
        if minimap_allowed && base_pill && !self.minimap_force_open {
            let over_pill = pointer_hover.is_some_and(|p| minimap_pill_geom.contains(p));
            let over_full = pointer_hover.is_some_and(|p| minimap_full_geom.contains(p));
            if !self.minimap_peek_open {
                self.minimap_hover.leave_at = None;
                if over_pill {
                    let since = *self.minimap_hover.since.get_or_insert(now);
                    let elapsed = now - since;
                    if elapsed >= MINIMAP_HOVER_OPEN_DELAY {
                        self.minimap_peek_open = true;
                        self.minimap_hover.since = None;
                    } else {
                        ctx.request_repaint_after(std::time::Duration::from_secs_f32(
                            (MINIMAP_HOVER_OPEN_DELAY - elapsed).max(0.01) as f32,
                        ));
                    }
                } else {
                    self.minimap_hover.since = None;
                }
            } else if over_full {
                self.minimap_hover.leave_at = None;
            } else {
                let leave = *self.minimap_hover.leave_at.get_or_insert(now);
                let elapsed = now - leave;
                if elapsed >= MINIMAP_HOVER_CLOSE_DELAY {
                    self.minimap_peek_open = false;
                    self.minimap_hover.leave_at = None;
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f32(
                        (MINIMAP_HOVER_CLOSE_DELAY - elapsed).max(0.01) as f32,
                    ));
                }
            }
        } else if minimap_allowed && (!base_pill || self.minimap_force_open) {
            // 固定展开状态：清理悬停临时态
            self.minimap_peek_open = false;
            self.minimap_hover = Default::default();
        }
        let minimap_expanded =
            minimap_allowed && (!base_pill || self.minimap_force_open || self.minimap_peek_open);
        let minimap_show_pill = minimap_allowed && !minimap_expanded;
        let minimap_pill_rect = minimap_show_pill.then_some(minimap_pill_geom);
        let minimap_rect = minimap_expanded.then_some(minimap_full_geom);
        let minimap_block_rect = minimap_rect.or(minimap_pill_rect);
        let pointer_in_minimap = minimap_block_rect
            .zip(ctx.input(|i| i.pointer.hover_pos()))
            .map(|(mr, p)| mr.contains(p))
            .unwrap_or(false);

        // 双指缩放/平移优先：手势期间及抬手前不响应单指画布指针。
        let suppress_pointer = self.handle_touch_canvas_gesture(ctx, rect, minimap_block_rect);

        // 背景交互：点击空白取消选择/取消连线模式、拖动平移
        let bg = ui.interact(
            rect,
            Id::new((pane_key, "mindmap_canvas")),
            if suppress_pointer {
                Sense::hover()
            } else {
                Sense::click_and_drag()
            },
        );
        if !suppress_pointer && bg.clicked() && !pointer_in_minimap {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            if self.linking_from.take().is_some() {
                self.set_status(ctx, crate::i18n::trc("已取消创建箭头链接"));
            }
            self.clear_selection();
        }
        // 空白处右键菜单：新建节点、粘贴、适应窗口、全部展开/折叠、大纲与主题切换。
        let mut bg_action: Option<BgAction> = None;
        if !suppress_pointer && !pointer_in_minimap {
            let read_only = self.prefs.read_only;
            let outline_on = self.prefs.show_outline;
            let dark_theme = self.prefs.theme.is_dark();
            let minimap_on = self.prefs.show_minimap;
            bg.context_menu(|ui| {
                if ui
                    .add_enabled(
                        !read_only,
                        egui::Button::new(crate::i18n::trc("新建节点（根节点下）")),
                    )
                    .on_hover_text(crate::i18n::trc("也可以直接双击空白处快速新建"))
                    .clicked()
                {
                    bg_action = Some(BgAction::NewChild);
                    ui.close_menu();
                }
                if ui
                    .add_enabled(
                        !read_only,
                        egui::Button::new(crate::i18n::trc("粘贴为子节点 (Ctrl+V)")),
                    )
                    .clicked()
                {
                    bg_action = Some(BgAction::Paste);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(crate::i18n::trc("适应窗口")).clicked() {
                    bg_action = Some(BgAction::FitView);
                    ui.close_menu();
                }
                if ui.button(crate::i18n::trc("展开全部")).clicked() {
                    bg_action = Some(BgAction::ExpandAll);
                    ui.close_menu();
                }
                if ui.button(crate::i18n::trc("折叠全部")).clicked() {
                    bg_action = Some(BgAction::FoldAll);
                    ui.close_menu();
                }
                ui.separator();
                let outline_label = if outline_on {
                    crate::i18n::trc("隐藏左侧大纲")
                } else {
                    crate::i18n::trc("显示左侧大纲")
                };
                if ui.button(outline_label).clicked() {
                    bg_action = Some(BgAction::ToggleOutline);
                    ui.close_menu();
                }
                let minimap_label = if minimap_on {
                    crate::i18n::trc("隐藏右下角缩略图")
                } else {
                    crate::i18n::trc("显示右下角缩略图")
                };
                if ui.button(minimap_label).clicked() {
                    bg_action = Some(BgAction::ToggleMinimap);
                    ui.close_menu();
                }
                let theme_label = if dark_theme {
                    crate::i18n::trc("切换到浅色主题")
                } else {
                    crate::i18n::trc("切换到深色主题")
                };
                if ui.button(theme_label).clicked() {
                    bg_action = Some(BgAction::ToggleTheme);
                    ui.close_menu();
                }
            });
        }
        // 空白处双击：在根节点下快速新建子节点（与右键菜单“新建节点”一致）。
        let blank_double_clicked = !suppress_pointer
            && !pointer_in_minimap
            && self.linking_from.is_none()
            && bg.double_clicked()
            && ctx
                .input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos()))
                .map(|p| !self.node_at_screen(rect, p))
                .unwrap_or(false);
        // T20：Shift + 空白拖动框选；不按 Shift 的空白拖动仍平移，不抢占原有平移。
        let shift_held = ctx.input(|i| i.modifiers.shift);
        if !suppress_pointer
            && bg.drag_started()
            && shift_held
            && !pointer_in_minimap
            && self.marquee.is_none()
            && self.drag.is_none()
        {
            if let Some(origin) = ctx.input(|i| i.pointer.press_origin()) {
                // 指针落点必须在空白处；从节点上开始的 Shift 拖动仍是节点拖拽/范围点选。
                let origin_on_node = self.node_at_screen(rect, origin);
                if !origin_on_node {
                    self.marquee = Some(Marquee {
                        start: origin,
                        current: origin,
                    });
                }
            }
        }
        if !suppress_pointer {
            if let Some(marquee) = self.marquee.as_mut() {
                if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                    marquee.current = pos;
                }
            }
        }
        let mut panning_canvas = false;
        if !suppress_pointer && self.marquee.is_some() && !ctx.input(|i| i.pointer.primary_down()) {
            self.finish_marquee(ctx, rect);
        } else if !suppress_pointer
            && self.marquee.is_none()
            && bg.dragged()
            && !pointer_in_minimap
            && !shift_held
        {
            self.cancel_view_anim();
            self.view.pan += bg.drag_delta();
            panning_canvas = true;
        }
        // 中键拖动平移（在画布内）
        if !suppress_pointer && ctx.input(|i| i.pointer.middle_down()) {
            if let Some(p) = ctx.input(|i| i.pointer.hover_pos()) {
                if rect.contains(p) && !pointer_in_minimap {
                    self.cancel_view_anim();
                    self.view.pan += ctx.input(|i| i.pointer.delta());
                    panning_canvas = true;
                }
            }
        }
        // 滚轮交互：支持默认“滚轮缩放”与偏好“滚轮平移 + Ctrl/Cmd 滚轮缩放”两种模式。
        if let Some(p) = ctx.input(|i| i.pointer.hover_pos()) {
            if rect.contains(p) && !pointer_in_minimap {
                let (delta, cmd) = ctx.input(|i| (i.smooth_scroll_delta, i.modifiers.command));
                if self.prefs.wheel_pan {
                    if cmd {
                        if delta.y.abs() > 0.1 {
                            self.wheel_zoom_at(p, rect, delta.y, ctx);
                        }
                    } else if delta.x.abs() > 0.1 || delta.y.abs() > 0.1 {
                        self.cancel_view_anim();
                        self.view.pan += delta;
                    }
                } else if delta.y.abs() > 0.1 {
                    self.wheel_zoom_at(p, rect, delta.y, ctx);
                }
            }
        }

        // 节点交互 + 右键上下文菜单
        let mut clicked_node = None;
        let mut dbl_node = None;
        let mut drag_start = None;
        let mut fold_toggle = None;
        let mut quick_add_parent = None;
        let mut hovered_node = None;
        let mut hovered_fold = None;
        let mut hovered_quick_add = None;
        let mut quick_add_candidate = None;
        let mut quick_add_hover_next: Option<(NodeId, f64)> = None;
        let pointer_hover_pos = ctx.input(|i| i.pointer.hover_pos());
        let is_linking = self.linking_from.is_some();
        let allow_quick_add = !self.prefs.read_only
            && editing_id.is_none()
            && self.drag.is_none()
            && !is_linking
            && !suppress_pointer
            && !pointer_in_minimap
            && !self.png_need_frame;
        let mut context_action: Option<ContextAction> = None;
        // T08/T09：选区在帧开始时取一次，供节点右键菜单的批量入口使用
        let selection_ids = self.selected_ids();
        let selection_count = selection_ids.len();
        // E-01：多选右键菜单中“清除图标”需在任一选中节点含图标时可用（主选可能为空）。
        let selection_has_icons = selection_ids.iter().any(|id| {
            self.map
                .find(*id)
                .map(|n| !n.icons.is_empty())
                .unwrap_or(false)
        });
        // T37：自定义图标从当前地图目录的 icons/ 加载；未保存文档仅显示内存暂存图标。
        let icon_base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        {
            let view = self.view;
            let root_id = self.display_map().root.id;
            // T69：先按视口裁剪收集真正与画布相交的节点（文档顺序；整棵屏幕外子树由
            // `NodeBox::subtree_bounds` 跳过），再只对它们注册交互与右键菜单。旧实现遍历
            // 全部 layout.boxes，并对每个可见节点反复 `MindMap::find`/`parent_of`/`index_of`
            // （均为 O(N) 线性查找），100k 宽树上退化成 O(可见节点数 × 节点总数)；现在节点
            // 数据直接取自遍历到的 `&Node` 与同级下标。
            let mut visible_nodes: Vec<(&Node, &NodeBox, usize)> = Vec::new();
            let vp = Viewport {
                view,
                canvas: rect,
                query: rect,
                margin: 0.0,
            };
            visit_visible_nodes(
                &self.display_map().root,
                0,
                &self.layout,
                vp,
                &mut |node, nb, index| visible_nodes.push((node, nb, index)),
            );
            for (node, nb, index) in visible_nodes {
                if suppress_pointer {
                    continue;
                }
                let nid = node.id;
                if Some(nid) == editing_id {
                    continue;
                }
                let scr = view.rect_to_screen(rect, nb.rect);
                let hit_scr = nb
                    .attr_rect
                    .map(|ar| scr.union(view.rect_to_screen(rect, ar)))
                    .unwrap_or(scr);
                let resp = ui.interact(
                    hit_scr,
                    Id::new((pane_key, "node", nid)),
                    Sense::click_and_drag(),
                );
                if resp.hovered() {
                    hovered_node = Some(nid);
                }
                if resp.clicked() {
                    clicked_node = Some(nid);
                }
                if resp.double_clicked() && !is_linking {
                    // 双击属性表不进入节点文字编辑（属性在右侧面板/管理器中编辑）
                    let on_bubble = ctx
                        .input(|i| i.pointer.interact_pos())
                        .map(|p| scr.contains(p))
                        .unwrap_or(true);
                    if on_bubble {
                        dbl_node = Some(nid);
                    }
                }
                if resp.drag_started() && !is_linking {
                    drag_start = Some((
                        nid,
                        ctx.input(|i| i.pointer.interact_pos())
                            .unwrap_or(scr.center()),
                    ));
                }

                // 节点右键上下文菜单
                let is_root = nid == root_id;
                let is_l1 = nb.depth == 1;
                let node_has_link = node
                    .link
                    .as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
                let node_has_cloud = node.cloud.is_some();
                let node_icons = node.icons.clone();
                let node_has_rich = node.rich_html.is_some();
                // 与 MindMap::can_promote / can_demote 等价：深度 >= 2 才可升一级；
                // 存在前一个同级节点（同级下标 > 0）才可降一级。
                let node_can_promote = nb.depth >= 2;
                let node_can_demote = index > 0;
                let node_in_selection = selection_ids.contains(&nid);
                let batch_context = node_in_selection && selection_count > 1;
                let node_is_clone_member = self.map.is_clone_member(nid);
                resp.context_menu(|ui| {
                    if ui
                        .button(crate::i18n::trc("＋ 添加子节点 (Tab / Insert)"))
                        .clicked()
                    {
                        context_action = Some(ContextAction::AddChild(nid));
                        ui.close_menu();
                    }
                    if !is_root
                        && ui
                            .button(crate::i18n::trc("＋ 添加兄弟节点 (Enter)"))
                            .clicked()
                    {
                        context_action = Some(ContextAction::AddSibling(nid));
                        ui.close_menu();
                    }
                    if !is_root
                        && ui
                            .button(crate::i18n::trc("＋ 在上方插入兄弟节点 (Shift+Enter)"))
                            .clicked()
                    {
                        context_action = Some(ContextAction::AddSiblingBefore(nid));
                        ui.close_menu();
                    }
                    ui.separator();
                    let insert_parent_label = if batch_context {
                        crate::ui_fmt!("插入共同父节点（{selection_count} 个选中）")
                    } else {
                        crate::i18n::trc("插入父节点").to_string()
                    };
                    if ui
                        .add_enabled(!is_root, egui::Button::new(insert_parent_label))
                        .clicked()
                    {
                        context_action = Some(ContextAction::InsertParent(nid));
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(
                            node_can_promote,
                            egui::Button::new(crate::i18n::trc("升一级 (Alt+←)")),
                        )
                        .clicked()
                    {
                        context_action = Some(ContextAction::Promote(nid));
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(
                            node_can_demote,
                            egui::Button::new(crate::i18n::trc("降一级 (Alt+→)")),
                        )
                        .clicked()
                    {
                        context_action = Some(ContextAction::Demote(nid));
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button(crate::i18n::trc("重命名 (F2)")).clicked() {
                        context_action = Some(ContextAction::Rename(nid));
                        ui.close_menu();
                    }
                    if ui.button(crate::i18n::trc("编辑富文本…")).clicked() {
                        context_action = Some(ContextAction::EditRich(nid));
                        ui.close_menu();
                    }
                    if ui
                        .button(crate::i18n::trc("插入当前时间 (UTC) (F5)"))
                        .clicked()
                    {
                        context_action = Some(ContextAction::InsertTime(nid));
                        ui.close_menu();
                    }
                    if node_has_rich && ui.button(crate::i18n::trc("转为纯文本")).clicked() {
                        context_action = Some(ContextAction::ConvertPlain(nid));
                        ui.close_menu();
                    }
                    ui.separator();
                    let copy_label = if batch_context {
                        crate::ui_fmt!("复制选中节点（{selection_count} 个） (Ctrl+C)")
                    } else {
                        crate::i18n::trc("复制子树 (Ctrl+C)").to_string()
                    };
                    if ui.button(copy_label).clicked() {
                        context_action = Some(ContextAction::Copy(nid));
                        ui.close_menu();
                    }
                    if ui
                        .button(crate::i18n::trc("复制节点纯文字 (Ctrl+Shift+C)"))
                        .clicked()
                    {
                        context_action = Some(ContextAction::CopyPlainText(nid));
                        ui.close_menu();
                    }
                    if !is_root
                        && ui
                            .button(crate::i18n::trc("快速复制分支 (Ctrl+D)"))
                            .clicked()
                    {
                        context_action = Some(ContextAction::Duplicate(nid));
                        ui.close_menu();
                    }
                    let cut_label = if batch_context {
                        crate::ui_fmt!("剪切选中节点（{selection_count} 个） (Ctrl+X)")
                    } else {
                        crate::i18n::trc("剪切子树 (Ctrl+X)").to_string()
                    };
                    if !is_root && ui.button(cut_label).clicked() {
                        context_action = Some(ContextAction::Cut(nid));
                        ui.close_menu();
                    }
                    if ui
                        .button(crate::i18n::trc("粘贴为子节点 (Ctrl+V)"))
                        .clicked()
                    {
                        context_action = Some(ContextAction::Paste(nid));
                        ui.close_menu();
                    }
                    if ui.button(crate::i18n::trc("粘贴图片")).clicked() {
                        context_action = Some(ContextAction::PasteImage(nid));
                        ui.close_menu();
                    }
                    if !is_root {
                        ui.separator();
                        if ui.button(crate::i18n::trc("上移 (Alt+↑)")).clicked() {
                            context_action = Some(ContextAction::MoveUp(nid));
                            ui.close_menu();
                        }
                        if ui.button(crate::i18n::trc("下移 (Alt+↓)")).clicked() {
                            context_action = Some(ContextAction::MoveDown(nid));
                            ui.close_menu();
                        }
                        if ui.button(crate::i18n::trc("合并相邻同级节点")).clicked() {
                            context_action = Some(ContextAction::MergeSiblings(nid));
                            ui.close_menu();
                        }
                        ui.menu_button(crate::i18n::trc("排序同级节点"), |ui| {
                            for mode in [ChildSort::Text, ChildSort::Natural, ChildSort::Date] {
                                if ui.button(mode.label()).clicked() {
                                    context_action = Some(ContextAction::SortSiblings(nid, mode));
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                    ui.menu_button(crate::i18n::trc("排序子节点"), |ui| {
                        for mode in [ChildSort::Text, ChildSort::Natural, ChildSort::Date] {
                            if ui.button(mode.label()).clicked() {
                                context_action = Some(ContextAction::SortChildren(nid, mode));
                                ui.close_menu();
                            }
                        }
                    });
                    if is_l1 {
                        ui.separator();
                        if ui.button(crate::i18n::trc("移到左侧分支")).clicked() {
                            context_action = Some(ContextAction::SetSide(nid, "left"));
                            ui.close_menu();
                        }
                        if ui.button(crate::i18n::trc("移到右侧分支")).clicked() {
                            context_action = Some(ContextAction::SetSide(nid, "right"));
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui
                        .button(crate::i18n::trc("编辑备注与链接 (Ctrl+E)"))
                        .clicked()
                    {
                        context_action = Some(ContextAction::EditNote(nid));
                        ui.close_menu();
                    }
                    if node_has_link
                        && ui
                            .button(crate::i18n::trc("打开节点链接 (Ctrl+Enter)"))
                            .clicked()
                    {
                        context_action = Some(ContextAction::OpenLink(nid));
                        ui.close_menu();
                    }
                    if ui.button(crate::i18n::trc("链接管理…")).clicked() {
                        context_action = Some(ContextAction::ManageLinks(nid));
                        ui.close_menu();
                    }
                    if ui
                        .button(crate::i18n::trc("连接到另一节点（箭头）…"))
                        .clicked()
                    {
                        context_action = Some(ContextAction::StartArrowLink(nid));
                        ui.close_menu();
                    }
                    if ui
                        .button(crate::i18n::trc("创建克隆节点（双向同步）"))
                        .clicked()
                    {
                        context_action = Some(ContextAction::CloneNode(nid));
                        ui.close_menu();
                    }
                    if node_is_clone_member
                        && ui
                            .button(crate::i18n::trc("解除克隆（转为独立）"))
                            .clicked()
                    {
                        context_action = Some(ContextAction::DetachClone(nid));
                        ui.close_menu();
                    }
                    ui.separator();
                    let color_label = if node_in_selection && selection_count > 1 {
                        crate::ui_fmt!("批量改色（{} 个选中）", selection_count)
                    } else {
                        crate::i18n::trc("快速配色").to_string()
                    };
                    ui.menu_button(color_label, |ui| {
                        for (label, hex) in theme::PRESET_COLORS {
                            if ui.button(*label).clicked() {
                                context_action = Some(ContextAction::SetBg(nid, Some(*hex)));
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button(crate::i18n::trc("恢复默认颜色")).clicked() {
                            context_action = Some(ContextAction::SetBg(nid, None));
                            ui.close_menu();
                        }
                    });
                    ui.menu_button(crate::i18n::trc("图标"), |ui| {
                        ui.set_max_width(300.0);
                        if batch_context {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "批量应用到 {} 个选中节点",
                                    selection_count
                                ))
                                .small(),
                            );
                        }
                        ui.label(egui::RichText::new(crate::i18n::trc("常用")).small());
                        if let Some(code) =
                            crate::ui::icon_row_ui(ui, icons::COMMON, &node_icons, 24.0)
                        {
                            context_action = Some(ContextAction::ToggleIcon(nid, code.to_string()));
                            ui.close_menu();
                        }
                        ui.separator();
                        if let Some(code) = crate::ui::icon_palette_ui(
                            ui,
                            &node_icons,
                            24.0,
                            icon_base_dir.as_deref(),
                            self.current_doc_uid(),
                        ) {
                            context_action = Some(ContextAction::ToggleIcon(nid, code));
                            ui.close_menu();
                        }
                    });
                    let can_clear_icons = if batch_context {
                        selection_has_icons
                    } else {
                        !node_icons.is_empty()
                    };
                    let clear_icons_label = if batch_context {
                        crate::ui_fmt!("清除节点图标（{} 个选中）", selection_count)
                    } else {
                        crate::i18n::trc("清除节点图标").to_string()
                    };
                    if can_clear_icons && ui.button(clear_icons_label).clicked() {
                        context_action = Some(ContextAction::ClearIcons(nid));
                        ui.close_menu();
                    }
                    let cloud_label = if batch_context {
                        if node_has_cloud {
                            crate::ui_fmt!("移除云框（{} 个选中）", selection_count)
                        } else {
                            crate::ui_fmt!("添加云框（{} 个选中）", selection_count)
                        }
                    } else if node_has_cloud {
                        crate::i18n::trc("移除云框").to_string()
                    } else {
                        crate::i18n::trc("添加云框").to_string()
                    };
                    if ui.button(cloud_label).clicked() {
                        context_action = Some(ContextAction::ToggleCloud(nid));
                        ui.close_menu();
                    }
                    if ui.button(crate::i18n::trc("打开样式属性面板")).clicked() {
                        context_action = Some(ContextAction::OpenInspector(nid));
                        ui.close_menu();
                    }
                    let batch_delete = node_in_selection && selection_count > 1;
                    if !is_root || batch_delete {
                        ui.separator();
                        let delete_label = if batch_delete {
                            crate::ui_fmt!("删除选中节点（{} 个） (Delete)", selection_count)
                        } else {
                            crate::i18n::trc("删除节点 (Delete)").to_string()
                        };
                        if ui.button(delete_label).clicked() {
                            context_action = Some(ContextAction::Delete(nid));
                            ui.close_menu();
                        }
                    }
                    if !is_root
                        && ui
                            .button(crate::i18n::trc("删除节点但保留孩子 (Shift+Delete)"))
                            .on_hover_text(crate::i18n::trc(crate::i18n::trc(
                                "直接把孩子按原顺序提升到该节点位置；根节点不可用",
                            )))
                            .clicked()
                    {
                        context_action = Some(ContextAction::DeleteKeepChildren(nid));
                        ui.close_menu();
                    }
                });

                // 折叠标记（在节点边缘外侧，单独响应点击；放宽热区减少误点）
                let has_fold = Self::has_fold_control(node, nb);
                let node_selected = selection_ids.contains(&nid);
                if has_fold {
                    let z = view.zoom;
                    let c = if nb.side == Side::Left {
                        pos2(scr.left() - 9.0 * z, scr.center().y)
                    } else {
                        pos2(scr.right() + 9.0 * z, scr.center().y)
                    };
                    let mr =
                        Rect::from_center_size(c, vec2(20.0 * z, 20.0 * z).max(vec2(18.0, 18.0)));
                    let fold_resp = ui
                        .interact(mr, Id::new((pane_key, "fold", nid)), Sense::click())
                        .on_hover_text(crate::i18n::trc("折叠/展开节点"));
                    if fold_resp.hovered() {
                        hovered_fold = Some(nid);
                    }
                    if fold_resp.clicked() {
                        fold_toggle = Some(nid);
                    }
                }

                // 节点悬停快捷 `+` 按钮：稳定悬停一小段时间后才浮现，避免鼠标扫过时按钮乱跳；点击直接添加子节点。
                if allow_quick_add {
                    let z = view.zoom;
                    let fold_visible = has_fold
                        && (nb.hidden_children > 0
                            || node_selected
                            || hovered_node == Some(nid)
                            || hovered_fold == Some(nid)
                            || self.hover_quick_add_node == Some(nid));
                    let qc = quick_add_center(scr, nb.side, fold_visible, z);
                    let qr =
                        Rect::from_center_size(qc, vec2(20.0 * z, 20.0 * z).max(vec2(18.0, 18.0)));
                    let bridge = scr.union(qr).expand(6.0);
                    let already_shown = self.hover_quick_add_node == Some(nid);
                    let keep_open = resp.hovered()
                        || hovered_fold == Some(nid)
                        || (already_shown
                            && pointer_hover_pos
                                .map(|p| bridge.contains(p))
                                .unwrap_or(false));
                    if keep_open {
                        let start = match self.quick_add_hover {
                            Some((id, t)) if id == nid => t,
                            _ => now,
                        };
                        let elapsed = (now - start).max(0.0);
                        quick_add_hover_next = Some((nid, start));
                        if already_shown || elapsed >= QUICK_ADD_HOVER_DELAY {
                            quick_add_candidate = Some(nid);
                            let qa_resp = ui
                                .interact(qr, Id::new((pane_key, "quick_add", nid)), Sense::click())
                                .on_hover_text(crate::i18n::trc("添加子节点 (Tab)"));
                            if qa_resp.hovered() {
                                hovered_quick_add = Some(nid);
                            }
                            if qa_resp.clicked() {
                                quick_add_parent = Some(nid);
                            }
                        } else {
                            // 还在稳定悬停等待期：到点后主动重绘，让 `+` 按钮浮现。
                            let remain = (QUICK_ADD_HOVER_DELAY - elapsed).max(0.02) as f32;
                            ctx.request_repaint_after(std::time::Duration::from_secs_f32(remain));
                        }
                    }
                }
            }
        }
        self.hover_quick_add_node = quick_add_candidate;
        self.quick_add_hover = quick_add_hover_next;
        // 执行空白右键菜单动作与双击空白新建
        if let Some(action) = bg_action {
            self.apply_bg_action(action, ctx);
        }
        if blank_double_clicked {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.select_only(self.map.root.id);
            self.add_child_node(ctx);
        }
        // 执行右键菜单动作
        if let Some(action) = context_action {
            self.apply_context_action(action, ctx);
        }

        if let Some(id) = clicked_node {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            let was_linking = self.linking_from.is_some();
            if let Some(from) = self.linking_from.take() {
                self.add_arrowlink(from, id, ctx);
            }
            let mods = ctx.input(|i| i.modifiers);
            if was_linking {
                self.select_only(id);
            } else if mods.command {
                self.toggle_select_node(id);
            } else if mods.shift {
                self.select_range_to(id);
            } else {
                self.select_only(id);
            }
        }
        if let Some(id) = dbl_node {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.select_only(id);
            // T30：双击节点中的图片打开放大查看窗口；其它区域保持打开富文本/重命名。
            let image_hit = ctx
                .pointer_interact_pos()
                .and_then(|pos| self.image_hit_at_screen(ctx, rect, id, pos));
            if let Some(src) = image_hit {
                self.open_image_viewer(&src, Some(id));
            } else {
                self.edit_node(id, ctx);
            }
        }
        if let Some(id) = fold_toggle {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.select_only(id);
            self.toggle_fold(ctx);
        }
        if let Some(id) = quick_add_parent {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.select_only(id);
            self.add_child_node(ctx);
            self.hover_quick_add_node = None;
        }
        if let Some((id, p)) = drag_start {
            // T21：拖动多选中的某个节点时保留多选，由 finish_drag 移动/复制整组；
            // 拖动未选中的节点时恢复单选。
            let keep_multi = self.selected_ids().len() > 1 && self.is_multi_selected(id);
            self.drag = Some(Dragging {
                id,
                pointer: p,
                copy: ctx.input(|i| i.modifiers.command),
            });
            // T26：记录拖拽源文档 uid，用于区分同图移动/复制与跨图复制。
            self.tabs.drag_source_uid = Some(self.current_doc_uid());
            // T26 + T46/T47：记录拖拽启动时源窗格的专注/仅路径视图约束（非焦点窗格渲染时
            // 已让出焦点文档的视图模式，故此处读到的正是源窗格实际显示视图）。
            self.tabs.drag_source_focus_root = self.focus_root;
            self.tabs.drag_source_path_only = self.path_only;
            if !keep_multi {
                self.select_only(id);
            }
        }
        if self.drag.is_some() {
            let pointer = ctx.input(|i| i.pointer.interact_pos());
            if let Some(p) = pointer {
                // 拖到画布边缘时自动平移视口（越靠边越快），便于把节点拖到屏幕外的位置。
                if rect.contains(p) {
                    let margin = (56.0_f32)
                        .min(rect.width() * 0.22)
                        .min(rect.height() * 0.22);
                    if margin > 1.0 {
                        let mut pan = egui::Vec2::ZERO;
                        if p.x < rect.left() + margin {
                            let t = ((rect.left() + margin - p.x) / margin).clamp(0.0, 1.0);
                            pan.x = -t * t * 900.0;
                        } else if p.x > rect.right() - margin {
                            let t = ((p.x - (rect.right() - margin)) / margin).clamp(0.0, 1.0);
                            pan.x = t * t * 900.0;
                        }
                        if p.y < rect.top() + margin {
                            let t = ((rect.top() + margin - p.y) / margin).clamp(0.0, 1.0);
                            pan.y = -t * t * 900.0;
                        } else if p.y > rect.bottom() - margin {
                            let t = ((p.y - (rect.bottom() - margin)) / margin).clamp(0.0, 1.0);
                            pan.y = t * t * 900.0;
                        }
                        if pan != egui::Vec2::ZERO {
                            let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
                            self.cancel_view_anim();
                            self.view.pan += pan * dt;
                            ctx.request_repaint();
                        }
                    }
                }
                if let Some(d) = self.drag.as_mut() {
                    d.pointer = p;
                }
                if rect.contains(p) {
                    self.drop_target = self.drop_target_at(rect, p);
                } else {
                    // 分屏时指针可能位于另一窗格：本窗格没有落点，由指针所在窗格负责结算。
                    self.drop_target = None;
                }
            }
            if ctx.input(|i| i.pointer.any_released()) {
                let inside = pointer.map(|p| rect.contains(p)).unwrap_or(false);
                // 单窗格保持原行为（在画布外释放也结算/取消）；分屏时只在指针所在窗格结算，
                // 指针落在两窗格之外的情况由 update() 末尾统一取消。
                if inside || !self.split_enabled() {
                    self.finish_drag(ctx);
                }
            }
        }

        // 鼠标光标动态反馈：拖动中为抓手，悬停可交互元素为手型，连线模式为十字准星。
        if !suppress_pointer {
            if self.drag.is_some() {
                // 按住 Ctrl/Cmd 拖动为复制：使用复制光标；“复制”徽标由 paint_drag_ghost 绘制。
                if self.drag.as_ref().is_some_and(|d| d.copy) {
                    ctx.set_cursor_icon(egui::CursorIcon::Copy);
                } else {
                    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                }
            } else if panning_canvas {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if self.linking_from.is_some() {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            } else if hovered_quick_add.is_some()
                || hovered_fold.is_some()
                || hovered_node.is_some()
                || pointer_in_minimap
            {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }

        // 绘制（沿树递归，O(N) 复杂度）
        let hover_state = CanvasHoverState {
            hovered_node,
            hovered_fold,
            quick_add_node: quick_add_candidate,
            hovered_quick_add,
        };
        self.paint_edges(&painter, rect);
        self.paint_nodes_rec(&painter, rect, editing_id, hover_state);
        self.paint_arrowlinks(&painter, rect);
        if let Some(marquee) = self.marquee {
            let r = Rect::from_two_pos(marquee.start, marquee.current);
            painter.rect_filled(r, 2.0, theme::with_alpha(theme::SELECTION, 28));
            painter.rect_stroke(
                r,
                2.0,
                Stroke::new(1.0_f32, theme::SELECTION),
                StrokeKind::Inside,
            );
        }
        if let Some(drop) = self.drop_target {
            self.paint_drop_indicator(&painter, rect, drop);
        }
        if let Some(from_id) = self.linking_from {
            self.paint_linking_preview(&painter, ctx, rect, from_id);
        }
        if editing_id.is_some() {
            self.paint_editor(ui, ctx, rect, pane_key);
        }
        if self.drag.is_some() {
            self.paint_drag_ghost(&painter);
        }

        // 空白新导图（仅占位根节点“中心主题”）在根节点下方给出一行淡提示，降低首次上手成本。
        if !self.png_need_frame
            && self.editing.is_none()
            && self.drag.is_none()
            && self.focus_root.is_none()
            && self.path_only.is_none()
            && self.map.root.children.is_empty()
            && self.map.root.text == "中心主题"
        {
            if let Some(nb) = self.layout.boxes.get(&self.map.root.id) {
                let root_rect = self.view.rect_to_screen(rect, nb.rect);
                let hint = crate::i18n::trc("直接输入即可改名 · Tab 添加子节点 · 双击空白也能新建");
                let y = root_rect.bottom() + 24.0 * self.view.zoom.max(0.6);
                if rect.contains(pos2(root_rect.center().x, y)) {
                    painter.text(
                        pos2(root_rect.center().x, y),
                        Align2::CENTER_CENTER,
                        hint,
                        FontId::proportional(12.0),
                        self.prefs.theme.text_muted(),
                    );
                }
            }
        }

        // 悬停预览带备注或链接的节点
        if self.drag.is_none() && self.editing.is_none() && !pointer_in_minimap {
            if let Some(id) = hovered_node {
                if let Some(node) = self.map.find(id) {
                    let note = node
                        .note
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let link = node
                        .link
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    if note.is_some() || link.is_some() {
                        egui::show_tooltip_at_pointer(
                            ctx,
                            ui.layer_id(),
                            Id::new((pane_key, "node_tip", id)),
                            |ui| {
                                ui.set_max_width(360.0);
                                if let Some(l) = link {
                                    ui.colored_label(
                                        theme::LINK_BADGE,
                                        crate::ui_fmt!("链接：{l}"),
                                    );
                                }
                                if let Some(nt) = note {
                                    if link.is_some() {
                                        ui.separator();
                                    }
                                    ui.label(nt);
                                }
                            },
                        );
                    }
                }
            }
        }

        // 右下角缩略图（Minimap）：PNG 截图帧不绘制；智能收起或手动收起时显示右下角小胶囊。
        if let Some(mr) = minimap_rect {
            self.paint_minimap(ui, &painter, rect, mr, !suppress_pointer, pane_key);
        } else if let Some(pr) = minimap_pill_rect {
            let pill_bg = if pal.dark {
                Color32::from_rgba_unmultiplied(0x1E, 0x24, 0x33, 225)
            } else {
                Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 236)
            };
            let pill_border = if pal.dark {
                Color32::from_rgb(0x47, 0x55, 0x69)
            } else {
                Color32::from_rgb(0xCB, 0xD5, 0xE1)
            };
            let pill_resp = ui
                .interact(
                    pr,
                    Id::new((pane_key, "minimap_expand_pill")),
                    if !suppress_pointer {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                )
                .on_hover_text(crate::i18n::trc("展开右下角缩略图"));
            let border = if pill_resp.hovered() {
                theme::SELECTION
            } else {
                pill_border
            };
            painter.rect_filled(pr, 13.0, pill_bg);
            painter.rect_stroke(pr, 13.0, Stroke::new(1.0_f32, border), StrokeKind::Inside);
            painter.text(
                pr.center(),
                Align2::CENTER_CENTER,
                crate::i18n::trc("缩略图"),
                FontId::proportional(11.5),
                if pill_resp.hovered() {
                    theme::SELECTION
                } else {
                    self.prefs.theme.text_muted()
                },
            );
            if !suppress_pointer && pill_resp.clicked() {
                // 点击胶囊 = 固定展开并记住偏好；悬停只是临时预览。
                self.prefs.minimap_collapsed = false;
                self.prefs.save();
                self.minimap_force_open = true;
                self.minimap_peek_open = false;
                self.minimap_hover = Default::default();
            }
        }

        // 截图（导出 PNG）：在完成布局与 fit 的这一帧请求，下一帧拿到图像
        if self.png_need_frame {
            self.png_need_frame = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            ctx.request_repaint();
        }

        // 所有触点/指针都抬起后才解除双指手势抑制，避免抬起最后一根手指时产生误点击。
        if self.touch_gesture_suppress && !ctx.input(|i| i.any_touches() || i.pointer.any_down()) {
            self.touch_gesture_suppress = false;
        }
    }

    /// 屏幕坐标 `pos` 是否落在任一布局节点内（用于判断 Shift 框选起点是否在空白处）。
    ///
    /// 与鼠标命中同理使用视口裁剪，避免每次框选起点都遍历全部节点。
    pub(crate) fn node_at_screen(&self, canvas: Rect, pos: Pos2) -> bool {
        let vp = Viewport {
            view: self.view,
            canvas,
            query: Rect::from_center_size(pos, vec2(0.0, 0.0)),
            margin: 0.0,
        };
        let mut hit = false;
        visit_visible_nodes(
            &self.display_map().root,
            0,
            &self.layout,
            vp,
            &mut |_, nb, _| {
                if vp.screen(nb.rect).contains(pos)
                    || nb
                        .attr_rect
                        .map(|ar| vp.screen(ar).contains(pos))
                        .unwrap_or(false)
                {
                    hit = true;
                }
            },
        );
        hit
    }

    /// 若屏幕点 `pos` 命中节点 `id` 富文本中的某张图片，返回图片地址（T30 放大入口）。
    fn image_hit_at_screen(
        &self,
        ctx: &Context,
        canvas: Rect,
        id: NodeId,
        pos: Pos2,
    ) -> Option<String> {
        let node = self.map.find(id)?;
        let html = node.rich_html.as_deref()?;
        if html.trim().is_empty() {
            return None;
        }
        let nb = self.layout.boxes.get(&id)?;
        let scr = self.view.rect_to_screen(canvas, nb.rect);
        if !scr.contains(pos) {
            return None;
        }
        let z = self.view.zoom;
        let font_size = quantize(self.style.node_font_size(node, nb.depth) * z);
        // 与 paint_node / 导出共用节点级折行宽度与内边距（T32），保证图片点击区域与绘制一致。
        let wrap_w = self
            .style
            .node_wrap_width(node)
            .map(|w| (w * z).max(24.0))
            .unwrap_or(f32::INFINITY);
        let wrap_opt = if wrap_w.is_finite() {
            Some(wrap_w)
        } else {
            None
        };
        let icon_gap = if node.icons.is_empty() { 0.0 } else { 3.0 * z };
        let icons_w = self.style.icons_width(node.icons.len()) * z + icon_gap;
        let (pad_x, _pad_y) = self.style.node_pad(node);
        let left = scr.left() + pad_x * z + icons_w;
        let base_dir = self.file_path.as_ref().and_then(|p| p.parent());
        let doc = crate::rich::parse_html(html);
        let h = crate::rich::measure_doc(ctx, &doc, font_size, wrap_opt, base_dir, z).y;
        let top = scr.center().y - h / 2.0;
        let images = crate::rich::layout_images(
            ctx,
            &doc,
            pos2(left, top),
            font_size,
            wrap_opt,
            base_dir,
            z,
        );
        crate::rich::image_at_point(&images, pos).map(|s| s.to_string())
    }

    /// 命中检测拖拽的三区落点（根节点区分左/右，普通节点区分上插入/子节点/下插入）。
    fn drop_target_at(&self, canvas: Rect, pos: Pos2) -> Option<DropTarget> {
        let drag_id = self.drag.as_ref()?.id;
        // T26：跨图拖放时源节点不在本图，不按运行期 id 排除本图节点（两图 id 可能重号）。
        let same_doc = self
            .tabs
            .drag_source_uid
            .map(|u| u == self.current_doc_uid())
            .unwrap_or(true);
        let drag_group = if same_doc {
            self.drag_group_for(drag_id)
        } else {
            Vec::new()
        };
        // T47/T46：落点只来自目标窗格当前投影（专注/仅路径/过滤）中的可见节点与投影根。
        let root_id = self.display_map().root.id;
        let mut best: Option<(f32, NodeId, Rect)> = None;
        // T69：落点必须包含指针，因此只遍历“子树外接矩形（外扩 4px）包含指针”的节点。
        let vp = Viewport {
            view: self.view,
            canvas,
            query: Rect::from_center_size(pos, vec2(0.0, 0.0)),
            margin: 4.0,
        };
        visit_visible_nodes(
            &self.display_map().root,
            0,
            &self.layout,
            vp,
            &mut |node, nb, _| {
                let id = node.id;
                // 拖拽节点及同一批量组内的节点都不能作为落点（T21）；
                // 跨图时拖拽源节点不在本图，不按运行期 id 排除（两图 id 可能重号）。
                if same_doc && (id == drag_id || drag_group.contains(&id)) {
                    return;
                }
                let scr = vp.screen(nb.rect);
                let area = scr.width() * scr.height();
                if best.map(|(a, _, _)| area < a).unwrap_or(true) {
                    best = Some((area, id, scr));
                }
            },
        );
        let (_, target_id, scr) = best?;
        let zone = if target_id == root_id {
            if pos.x < scr.center().x {
                DropZone::RootLeft
            } else {
                DropZone::RootRight
            }
        } else {
            let rel_y = ((pos.y - scr.top()) / scr.height().max(1.0)).clamp(0.0, 1.0);
            if rel_y < 0.25 {
                DropZone::Before
            } else if rel_y > 0.75 {
                DropZone::After
            } else {
                DropZone::Into
            }
        };
        Some(DropTarget {
            node_id: target_id,
            zone,
        })
    }

    fn apply_context_action(&mut self, action: ContextAction, ctx: &Context) {
        match action {
            ContextAction::AddChild(id) => {
                self.select_only(id);
                self.add_child_node(ctx);
            }
            ContextAction::AddSibling(id) => {
                self.select_only(id);
                self.add_sibling_node(ctx);
            }
            ContextAction::AddSiblingBefore(id) => {
                self.select_only(id);
                self.add_sibling_before_node(ctx);
            }
            ContextAction::InsertParent(id) => {
                let selected = self.selected_ids();
                if !(selected.len() > 1 && self.is_multi_selected(id)) {
                    self.select_only(id);
                }
                self.insert_parent_node(ctx);
            }
            ContextAction::Promote(id) => {
                self.select_only(id);
                self.promote_selected(ctx);
            }
            ContextAction::Demote(id) => {
                self.select_only(id);
                self.demote_selected(ctx);
            }
            ContextAction::Rename(id) => {
                self.edit_node(id, ctx);
            }
            ContextAction::Copy(id) => {
                let selected = self.selected_ids();
                if !(selected.len() > 1 && self.is_multi_selected(id)) {
                    self.select_only(id);
                }
                self.copy_selected(ctx);
            }
            ContextAction::CopyPlainText(id) => {
                self.select_only(id);
                self.copy_selected_text(ctx);
            }
            ContextAction::Duplicate(id) => {
                self.select_only(id);
                self.duplicate_selected_branch(ctx);
            }
            ContextAction::Cut(id) => {
                let selected = self.selected_ids();
                if !(selected.len() > 1 && self.is_multi_selected(id)) {
                    self.select_only(id);
                }
                self.cut_selected(ctx);
            }
            ContextAction::Paste(id) => {
                self.select_only(id);
                self.paste_from_clipboard_or_internal(ctx);
            }
            ContextAction::PasteImage(id) => {
                self.select_only(id);
                self.paste_image_only(ctx);
            }
            ContextAction::MoveUp(id) => {
                self.select_only(id);
                self.move_selected_sibling(ctx, -1);
            }
            ContextAction::MoveDown(id) => {
                self.select_only(id);
                self.move_selected_sibling(ctx, 1);
            }
            ContextAction::MergeSiblings(id) => {
                let selected = self.selected_ids();
                if !(selected.len() > 1 && self.is_multi_selected(id)) {
                    self.select_only(id);
                }
                self.merge_selected_siblings(ctx);
            }
            ContextAction::SortSiblings(id, mode) => {
                self.select_only(id);
                self.sort_siblings(mode, ctx);
            }
            ContextAction::SortChildren(id, mode) => {
                self.select_only(id);
                self.sort_selected_children(mode, ctx);
            }
            ContextAction::SetSide(id, side) => {
                self.set_branch_side(id, side, ctx);
            }
            ContextAction::EditNote(id) => {
                self.select_only(id);
                self.open_note_editor(ctx);
            }
            ContextAction::EditRich(id) => {
                self.select_only(id);
                self.open_rich_editor(id, ctx);
            }
            ContextAction::InsertTime(id) => {
                self.select_only(id);
                self.insert_current_time(ctx);
            }
            ContextAction::ConvertPlain(id) => {
                self.select_only(id);
                self.convert_rich_to_plain(id, ctx);
            }
            ContextAction::OpenLink(id) => {
                self.select_only(id);
                self.open_link(ctx);
            }
            ContextAction::ManageLinks(id) => {
                self.select_only(id);
                self.open_link_editor(ctx);
            }
            ContextAction::CloneNode(id) => {
                self.select_only(id);
                self.clone_selected_branch(ctx);
            }
            ContextAction::DetachClone(id) => {
                self.select_only(id);
                self.detach_clone_selected(ctx);
            }
            ContextAction::StartArrowLink(id) => {
                self.select_only(id);
                self.linking_from = Some(id);
                self.set_status(
                    ctx,
                    crate::i18n::trc("请点击目标节点创建箭头链接（Esc 取消）"),
                );
            }
            ContextAction::SetBg(id, hex) => {
                if self.selected_ids().len() > 1 && self.is_multi_selected(id) {
                    self.set_selected_background(hex, ctx);
                } else {
                    self.set_node_background(id, hex, ctx);
                }
            }
            ContextAction::ToggleIcon(id, icon) => {
                self.toggle_node_icon(id, &icon, ctx);
            }
            ContextAction::ClearIcons(id) => {
                self.clear_node_icons(id, ctx);
            }
            ContextAction::ToggleCloud(id) => {
                let has = self.map.find(id).and_then(|n| n.cloud.as_ref()).is_some();
                let multi = self.selected_ids().len() > 1 && self.is_multi_selected(id);
                if has {
                    // 关闭：选中节点统一移除云框与形状。
                    self.set_node_cloud(id, None, ctx);
                } else if multi {
                    // E-01 混合状态：只为未开启云框的选中节点补默认云框，保留已有云框颜色/形状。
                    self.update_node_look(
                        id,
                        crate::i18n::trc("已更新节点云框"),
                        ctx,
                        |n| {
                            if n.cloud.is_none() {
                                n.cloud = Some(String::new());
                            }
                        },
                    );
                } else {
                    self.set_node_cloud(id, Some(String::new()), ctx);
                }
            }
            ContextAction::OpenInspector(id) => {
                self.select_only(id);
                self.prefs.show_inspector = true;
                self.prefs.save();
            }
            ContextAction::Delete(id) => {
                if self.selected_ids().len() > 1 && self.is_multi_selected(id) {
                    self.delete_selected(ctx);
                } else {
                    self.select_only(id);
                    self.delete_selected(ctx);
                }
            }
            ContextAction::DeleteKeepChildren(id) => {
                self.select_only(id);
                self.delete_selected_keep_children(ctx);
            }
        }
    }

    fn paint_edges(&self, painter: &egui::Painter, canvas: Rect) {
        // T69：边按视口裁剪后批量提交（一次 `painter.extend`），既跳过屏幕外连线，
        // 也避免逐条加形状时反复获取绘制列表锁。父/子节点都在屏幕外但连线穿过画布时
        // 仍会绘制，保持原有视觉行为。
        let mut shapes: Vec<egui::Shape> = Vec::new();
        self.collect_edges_rec(
            &mut shapes,
            &self.display_map().root,
            canvas,
            self.view.zoom,
        );
        if !shapes.is_empty() {
            painter.extend(shapes);
        }
    }

    /// 递归收集需要绘制的树边，追加到 `shapes`（由 `paint_edges` 统一提交）。
    ///
    /// - 整棵子树（含描边余量）在视口外时跳过，不再进入其后代；
    /// - 单条边按两端点包围盒裁剪，屏幕外且不穿过画布的边不构建采样点；
    /// - 父节点在屏幕外但子节点/连线在屏幕内时仍会绘制该边。
    fn collect_edges_rec(
        &self,
        shapes: &mut Vec<egui::Shape>,
        parent: &Node,
        canvas: Rect,
        zoom: f32,
    ) {
        // T34：连线默认颜色跟随导图主题调色板。
        let pal = self.style.map_palette();
        let Some(pb) = self.layout.boxes.get(&parent.id) else {
            return;
        };
        if parent.is_folded_for_view() || parent.children.is_empty() {
            return;
        }
        // 描边宽度随缩放增大，子树裁剪余量按最大边宽（theme 中上限 8.0）计算。
        let margin = (8.0 * zoom).max(2.0);
        let vp = Viewport {
            view: self.view,
            canvas,
            query: canvas,
            margin,
        };
        if !vp.intersects(pb.subtree_bounds) {
            return;
        }
        let p_rect = vp.screen(pb.rect);
        for c in &parent.children {
            let Some(cb) = self.layout.boxes.get(&c.id) else {
                continue;
            };
            let c_rect = vp.screen(cb.rect);
            let (p1, p2) = edge_endpoints(p_rect, c_rect, cb.side);
            let width = (theme::edge_width_for(c) * zoom).max(1.0);
            let shape = theme::edge_shape(c);
            if shape != theme::EdgeShape::Hidden && segment_visible(p1, p2, width.max(2.0), canvas)
            {
                let stroke = Stroke::new(width, theme::edge_color_for_palette(c, cb.branch, &pal));
                let mid = (p2.x - p1.x).abs() * 0.5;
                let s = if cb.side == Side::Left { -1.0 } else { 1.0 };
                let c1 = pos2(p1.x + s * mid, p1.y);
                let c2 = pos2(p2.x - s * mid, p2.y);
                // T35：虚线/点线节拍按缩放换算；实线与未知线型走原折线/曲线绘制。
                let pattern: Vec<f32> = theme::edge_dash(c)
                    .pattern()
                    .iter()
                    .map(|v| (v * zoom).max(1.0))
                    .collect();
                if pattern.is_empty() {
                    match shape {
                        theme::EdgeShape::Straight => {
                            shapes.push(egui::Shape::line_segment([p1, p2], stroke));
                        }
                        theme::EdgeShape::Elbow => {
                            let mx = (p1.x + p2.x) / 2.0;
                            shapes.push(egui::Shape::line(
                                vec![p1, pos2(mx, p1.y), pos2(mx, p2.y), p2],
                                stroke,
                            ));
                        }
                        _ => shapes.push(bezier_shape_culled(
                            p1,
                            c1,
                            c2,
                            p2,
                            stroke,
                            canvas,
                            width.max(2.0),
                        )),
                    }
                } else {
                    let pts: Vec<Pos2> = match shape {
                        theme::EdgeShape::Straight => vec![p1, p2],
                        theme::EdgeShape::Elbow => {
                            let mx = (p1.x + p2.x) / 2.0;
                            vec![p1, pos2(mx, p1.y), pos2(mx, p2.y), p2]
                        }
                        _ => bezier_points_culled_n(p1, c1, c2, p2, canvas, width.max(2.0), 48),
                    };
                    for seg in theme::dash_segments(&pts, &pattern) {
                        shapes.push(egui::Shape::line_segment(seg, stroke));
                    }
                }
            }
            if !c.is_folded_for_view() && vp.intersects(cb.subtree_bounds) {
                self.collect_edges_rec(shapes, c, canvas, zoom);
            }
        }
    }

    /// 节点是否显示折叠/展开控件：已折叠且有隐藏子节点，或展开但仍有可见子节点。
    /// 过滤隐藏的子节点不算；叶子节点不显示控件。
    fn has_fold_control(node: &Node, nb: &NodeBox) -> bool {
        nb.hidden_children > 0 || node.children.iter().any(|c| !c.filter_hidden)
    }

    /// 绘制所有可见节点（视口裁剪；整棵屏幕外子树由 `subtree_bounds` 跳过）。
    fn paint_nodes_rec(
        &self,
        painter: &egui::Painter,
        canvas: Rect,
        editing_id: Option<NodeId>,
        hover: CanvasHoverState,
    ) {
        let vp = Viewport {
            view: self.view,
            canvas,
            query: canvas,
            margin: 24.0,
        };
        visit_visible_nodes(
            &self.display_map().root,
            0,
            &self.layout,
            vp,
            &mut |node, nb, _| {
                self.paint_node(
                    painter,
                    node,
                    nb,
                    canvas,
                    Some(node.id) == editing_id,
                    hover,
                );
            },
        );
    }

    /// 绘制可见节点之间的箭头链接（`<arrowlink>`）。
    fn paint_arrowlinks(&self, painter: &egui::Painter, canvas: Rect) {
        let z = self.view.zoom;
        self.display_map().for_each(|node| {
            // 绝大多数节点没有箭头链接；先判空，避免给每个节点都查一次布局映射。
            if node.arrowlinks.is_empty() {
                return;
            }
            let Some(src) = self.layout.boxes.get(&node.id) else {
                return;
            };
            let src_rect = self.view.rect_to_screen(canvas, src.rect);
            for a in &node.arrowlinks {
                let Some(dst) = a.target.and_then(|t| self.layout.boxes.get(&t)) else {
                    continue;
                };
                let dst_rect = self.view.rect_to_screen(canvas, dst.rect);
                let g = arrow_geometry(a, src_rect, dst_rect, z);
                let color = a
                    .color
                    .as_deref()
                    .and_then(theme::parse_hex)
                    .unwrap_or(theme::DEFAULT_ARROW);
                let stroke = Stroke::new((1.5 * z).max(1.0), theme::with_alpha(color, 210));
                if g.cubic {
                    paint_cubic_dashed(painter, g.p0, g.c1, g.c2, g.p3, stroke);
                } else {
                    paint_line_dashed(painter, g.p0, g.p3, stroke);
                }
                // T39：方向由起点/终点箭头属性决定；缺省保持旧外观（仅终点箭头）。
                let (end_dir, start_dir) = if g.cubic {
                    (g.p3 - g.c2, g.p0 - g.c1)
                } else {
                    (g.p3 - g.p0, g.p0 - g.p3)
                };
                if a.end_arrow_visible() {
                    paint_arrow_head(painter, g.p3, end_dir, color, z);
                }
                if a.start_arrow_visible() {
                    paint_arrow_head(painter, g.p0, start_dir, color, z);
                }
            }
        });
    }

    fn paint_linking_preview(
        &self,
        painter: &egui::Painter,
        ctx: &Context,
        canvas: Rect,
        from_id: NodeId,
    ) {
        let Some(src) = self.layout.boxes.get(&from_id) else {
            return;
        };
        let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let p1 = self.view.to_screen(canvas, src.rect.center());
        let ctrl = pos2((p1.x + ptr.x) * 0.5, (p1.y + ptr.y) * 0.5 - 30.0);
        paint_quad_dashed(
            painter,
            p1,
            ctrl,
            ptr,
            Stroke::new(2.0_f32, theme::DROP_TARGET),
        );
    }

    /// 绘制拖拽三区落点指示（子节点高亮框 / 上下插入横线 / 根左右侧高亮条）。
    fn paint_drop_indicator(&self, painter: &egui::Painter, canvas: Rect, drop: DropTarget) {
        let Some(nb) = self.layout.boxes.get(&drop.node_id) else {
            return;
        };
        let rect = self.view.rect_to_screen(canvas, nb.rect);
        let color = theme::DROP_TARGET;
        let soft = theme::with_alpha(color, 46);
        let strong = theme::with_alpha(color, 120);
        match drop.zone {
            DropZone::Into => {
                // 成为子节点：半透明高亮铺底 + 加粗外框，目标一目了然。
                let r = rect.expand(4.0);
                painter.rect_filled(r, 10.0, soft);
                painter.rect_stroke(r, 10.0, Stroke::new(3.0_f32, color), StrokeKind::Outside);
            }
            DropZone::Before => {
                let y = rect.top() - 5.0;
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(rect.left() - 3.0, y - 5.0),
                        pos2(rect.right() + 3.0, y + 3.0),
                    ),
                    4.0,
                    soft,
                );
                let p1 = pos2(rect.left() - 2.0, y);
                let p2 = pos2(rect.right() + 2.0, y);
                painter.line_segment([p1, p2], Stroke::new(3.5_f32, color));
                painter.circle_filled(p1, 4.5, color);
                painter.circle_filled(p2, 4.5, color);
                painter.circle_filled(p2, 2.0, Color32::WHITE);
            }
            DropZone::After => {
                let y = rect.bottom() + 5.0;
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(rect.left() - 3.0, y - 3.0),
                        pos2(rect.right() + 3.0, y + 5.0),
                    ),
                    4.0,
                    soft,
                );
                let p1 = pos2(rect.left() - 2.0, y);
                let p2 = pos2(rect.right() + 2.0, y);
                painter.line_segment([p1, p2], Stroke::new(3.5_f32, color));
                painter.circle_filled(p1, 4.5, color);
                painter.circle_filled(p2, 4.5, color);
                painter.circle_filled(p2, 2.0, Color32::WHITE);
            }
            DropZone::RootLeft => {
                let x = rect.left() - 8.0;
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(x - 5.0, rect.top() - 3.0),
                        pos2(x + 3.0, rect.bottom() + 3.0),
                    ),
                    4.0,
                    soft,
                );
                let p1 = pos2(x, rect.top() - 2.0);
                let p2 = pos2(x, rect.bottom() + 2.0);
                painter.line_segment([p1, p2], Stroke::new(4.5_f32, color));
                painter.circle_filled(p1, 4.0, color);
                painter.circle_filled(p2, 4.0, color);
                painter.line_segment([p1, p2], Stroke::new(1.5_f32, strong));
            }
            DropZone::RootRight => {
                let x = rect.right() + 8.0;
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(x - 3.0, rect.top() - 3.0),
                        pos2(x + 5.0, rect.bottom() + 3.0),
                    ),
                    4.0,
                    soft,
                );
                let p1 = pos2(x, rect.top() - 2.0);
                let p2 = pos2(x, rect.bottom() + 2.0);
                painter.line_segment([p1, p2], Stroke::new(4.5_f32, color));
                painter.circle_filled(p1, 4.0, color);
                painter.circle_filled(p2, 4.0, color);
                painter.line_segment([p1, p2], Stroke::new(1.5_f32, strong));
            }
        }
    }

    fn paint_node(
        &self,
        painter: &egui::Painter,
        node: &Node,
        nb: &NodeBox,
        canvas: Rect,
        editing: bool,
        hover: CanvasHoverState,
    ) {
        let rect = self.view.rect_to_screen(canvas, nb.rect);
        let z = self.view.zoom;
        let pal = self.style.map_palette();
        let vis = theme::node_visual_with_palette(node, nb.branch, nb.depth, &pal);
        let is_selected = self.is_multi_selected(node.id);
        let is_hovered = hover.hovered_node == Some(node.id);

        // 云框（在节点下层，兼容无 COLOR 属性的 <cloud/>；T35：形状与填色）
        if let Some(cloud_raw) = node.cloud.as_deref() {
            paint_cloud(
                painter,
                rect.expand(6.0 * z),
                theme::cloud_color(cloud_raw),
                theme::cloud_shape(node),
                z,
            );
        }

        // 搜索高亮
        if self.search.open && self.search.matches.contains(&node.id) {
            let is_cur = self.search.matches.get(self.search.current) == Some(&node.id);
            let hl = if is_cur {
                theme::SEARCH_CURRENT
            } else {
                theme::SEARCH_MATCH
            };
            painter.rect_stroke(
                rect.expand(4.0),
                9.0,
                Stroke::new(if is_cur { 3.0_f32 } else { 2.0_f32 }, hl),
                StrokeKind::Outside,
            );
        }

        // 选中高亮 / 悬停微高亮
        if is_selected && !editing {
            painter.rect_stroke(
                rect.expand(2.5),
                (8.5 * z).clamp(4.0, 12.0),
                Stroke::new((2.2 * z).max(1.6), theme::SELECTION),
                StrokeKind::Outside,
            );
        } else if is_hovered && !editing {
            painter.rect_stroke(
                rect.expand(2.0),
                (8.0 * z).clamp(4.0, 11.0),
                Stroke::new((1.5 * z).max(1.2), theme::with_alpha(theme::SELECTION, 115)),
                StrokeKind::Outside,
            );
        }

        // 节点主体（T32：默认圆角 / 气泡胶囊 / 叉形下划线；T35：边框虚线）
        let border_stroke = Stroke::new((vis.border.width * z).max(1.0), vis.border.color);
        let border_pat: Vec<f32> = vis
            .border_dash
            .pattern()
            .iter()
            .map(|v| (v * z).max(1.0))
            .collect();
        match vis.shape {
            theme::NodeShape::Fork => {
                // 叉形：不填充节点矩形，只画底部下划线
                let by = rect.bottom() - 0.5 * z;
                let p1 = pos2(rect.left() + 2.0 * z, by);
                let p2 = pos2(rect.right() - 2.0 * z, by);
                if border_pat.is_empty() {
                    painter.line_segment([p1, p2], border_stroke);
                } else {
                    for seg in theme::dash_segments(&[p1, p2], &border_pat) {
                        painter.line_segment(seg, border_stroke);
                    }
                }
            }
            _ => {
                let radius = match vis.shape {
                    theme::NodeShape::Bubble => (rect.height() * 0.5).max(2.0),
                    _ => (7.5 * z).max(3.0),
                };
                // 极淡柔和投影，赋予节点卡片层次感与呼吸感
                let shadow_alpha = if pal.dark { 58 } else { 22 };
                let shadow_offset = vec2(0.0, (1.8 * z).clamp(1.0, 3.0));
                painter.rect_filled(
                    rect.translate(shadow_offset),
                    radius,
                    Color32::from_black_alpha(shadow_alpha),
                );
                painter.rect_filled(rect, radius, vis.fill);
                if border_pat.is_empty() {
                    painter.rect_stroke(rect, radius, border_stroke, StrokeKind::Inside);
                } else {
                    let pts = theme::rounded_rect_points(rect, radius, 4);
                    for seg in theme::dash_segments(&pts, &border_pat) {
                        painter.line_segment(seg, border_stroke);
                    }
                }
            }
        }

        // 图标
        let (pad_x, _pad_y) = self.style.node_pad(node);
        let icon_r = (7.0 * z).max(2.0);
        let icon_base_dir = self.file_path.as_ref().and_then(|p| p.parent());
        for (i, icon) in node.icons.iter().enumerate() {
            let cx = rect.left() + (pad_x + i as f32 * self.style.icon_w + 7.0) * z;
            icons::paint_node_icon(
                painter.ctx(),
                painter,
                pos2(cx, rect.center().y),
                icon_r * 2.0,
                icon,
                icon_base_dir,
            );
        }

        // 折叠标记：已折叠节点常驻显示隐藏数量；已展开节点仅在悬停/选中时按需显现 `-`，保持画布整洁。
        let has_fold = Self::has_fold_control(node, nb);
        let fold_hovered = hover.hovered_fold == Some(node.id);
        let show_fold_visual = has_fold
            && (nb.hidden_children > 0
                || is_selected
                || (!self.png_need_frame
                    && (is_hovered || fold_hovered || hover.quick_add_node == Some(node.id))));
        if show_fold_visual {
            let c = if nb.side == Side::Left {
                pos2(rect.left() - 9.0 * z, rect.center().y)
            } else {
                pos2(rect.right() + 9.0 * z, rect.center().y)
            };
            let base_r = (7.5 * z).max(4.5);
            let r = if fold_hovered { base_r * 1.12 } else { base_r };
            let accent = if nb.depth == 0 {
                pal.root_fill
            } else {
                pal.branch_color(nb.branch)
            };
            let (fill, text_color) = if fold_hovered {
                (accent, Color32::WHITE)
            } else if pal.dark {
                (Color32::from_rgb(0x1F, 0x24, 0x30), accent)
            } else {
                (Color32::WHITE, accent)
            };
            painter.circle_filled(c, r, fill);
            painter.circle_stroke(c, r, Stroke::new((1.2 * z).max(1.0), accent));
            let label = if nb.hidden_children > 0 {
                nb.hidden_children.to_string()
            } else {
                "−".to_string()
            };
            painter.text(
                c,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional((9.0 * z).max(6.0)),
                text_color,
            );
        }

        // 节点悬停快捷 `+` 按钮：鼠标悬停节点时浮现，点击即可添加子节点
        if hover.quick_add_node == Some(node.id) && !editing && !self.png_need_frame {
            let qa_hovered = hover.hovered_quick_add == Some(node.id);
            let qc = quick_add_center(rect, nb.side, show_fold_visual, z);
            let r = if qa_hovered {
                (8.5 * z).max(7.5)
            } else {
                (7.5 * z).max(6.5)
            };
            let (bg, fg, stroke_c) = if qa_hovered {
                (theme::SELECTION, Color32::WHITE, theme::SELECTION)
            } else if pal.dark {
                (
                    Color32::from_rgb(0x25, 0x2D, 0x3D),
                    Color32::from_rgb(0x93, 0xC5, 0xFD),
                    Color32::from_rgb(0x47, 0x55, 0x69),
                )
            } else {
                (
                    Color32::WHITE,
                    theme::SELECTION,
                    Color32::from_rgb(0xBF, 0xDB, 0xFE),
                )
            };
            painter.circle_filled(qc, r, bg);
            painter.circle_stroke(qc, r, Stroke::new((1.2 * z).max(1.0), stroke_c));
            painter.text(
                qc,
                Align2::CENTER_CENTER,
                "+",
                FontId::proportional((10.5 * z).max(9.0)),
                fg,
            );
        }

        // 文字（支持自动折行；统一位于图标右侧，避免左侧分支重叠）
        if !editing {
            let font_size = quantize(self.style.node_font_size(node, nb.depth) * z);
            let wrap_w = self
                .style
                .node_wrap_width(node)
                .map(|w| (w * z).max(24.0))
                .unwrap_or(f32::INFINITY);
            let icon_gap = if node.icons.is_empty() { 0.0 } else { 3.0 * z };
            let icons_w = self.style.icons_width(node.icons.len()) * z + icon_gap;
            let pad = pad_x * z;
            let left = rect.left() + pad + icons_w;
            if let Some(html) = node.rich_html.as_deref() {
                if !html.trim().is_empty() {
                    let ctx = painter.ctx();
                    let doc = crate::rich::parse_html(html);
                    let base_dir = self.file_path.as_ref().and_then(|p| p.parent());
                    let wrap_width = if wrap_w.is_finite() {
                        Some(wrap_w)
                    } else {
                        None
                    };
                    let h =
                        crate::rich::measure_doc(ctx, &doc, font_size, wrap_width, base_dir, z).y;
                    let top = rect.center().y - h / 2.0;
                    crate::rich::paint_doc(
                        ctx,
                        painter,
                        &doc,
                        pos2(left, top),
                        font_size,
                        wrap_width,
                        vis.text,
                        base_dir,
                        z,
                    );
                }
            } else {
                // 节点文字使用所选字体族；粗体规则与 SVG 导出保持一致
                let font = text::node_font_id(font_size, node, text::node_is_bold(node, nb.depth));
                let galley = painter.layout(node.text.clone(), font, vis.text, wrap_w);
                let pos = pos2(left, rect.center().y - galley.size().y / 2.0);
                painter.galley(pos, galley, vis.text);
            }
        }

        // 右侧备注 / 链接状态徽标
        if !editing {
            let has_note = node
                .note
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            let has_link = node
                .link
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            let mut bx = rect.right() - (pad_x + 5.0) * z;
            let br = (5.0 * z).max(2.5);
            if has_link {
                paint_badge(
                    painter,
                    pos2(bx, rect.center().y),
                    br,
                    theme::LINK_BADGE,
                    "L",
                );
                bx -= 13.0 * z;
            }
            if has_note {
                paint_badge(
                    painter,
                    pos2(bx, rect.center().y),
                    br,
                    theme::NOTE_BADGE,
                    "N",
                );
            }
        }

        // N-03：节点下方属性表（只读绘制；编辑在右侧属性面板/属性管理器中完成）
        if let Some(attr_world) = nb.attr_rect {
            let registry = &self.display_map().attribute_registry;
            let attr_scr = self.view.rect_to_screen(canvas, attr_world);
            paint_attribute_table(painter, node, attr_scr, registry, z, &pal);
        }
    }

    fn paint_editor(&mut self, ui: &mut Ui, ctx: &Context, canvas: Rect, pane_key: &'static str) {
        let Some(editing) = self.editing.as_ref() else {
            return;
        };
        let id = editing.id;
        let mut buf = editing.buf.clone();
        let just_opened = editing.just_opened;
        let select_all_on_open = editing.select_all_on_open;
        let Some(nb) = self.layout.boxes.get(&id).cloned() else {
            return;
        };
        let rect = self.view.rect_to_screen(canvas, nb.rect);
        let node_ref = self.map.find(id);
        let base_font = node_ref
            .map(|n| self.style.node_font_size(n, nb.depth))
            .unwrap_or_else(|| self.style.font_size(nb.depth));
        let font_size = quantize(base_font * self.view.zoom).max(8.0);
        let pal = self.style.map_palette();
        let text_color = node_ref
            .map(|n| theme::node_visual_with_palette(n, nb.branch, nb.depth, &pal).text)
            .unwrap_or(theme::TEXT_DARK);
        let editor_font = node_ref
            .map(|n| text::node_font_id(font_size, n, text::node_is_bold(n, nb.depth)))
            .unwrap_or_else(|| FontId::proportional(font_size));

        // T71：输入法组合/候选确认帧内，Enter（选候选）与 Esc（取消候选）属于 IME，
        // 不能当作节点提交/取消；此时由 egui TextEdit 处理 IME 事件，下一帧再响应 Enter/Esc。
        let ime_composing = ctx.input(|i| {
            i.events
                .iter()
                .any(|event| matches!(event, egui::Event::Ime(_)))
        });
        let enter_without_shift = !just_opened
            && !ime_composing
            && ctx.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
        let esc_pressed =
            !just_opened && !ime_composing && ctx.input(|i| i.key_pressed(Key::Escape));

        if esc_pressed {
            self.cancel_edit(ctx);
            return;
        }

        let lines = buf.split('\n').count().max(1);
        let min_h = (lines as f32 * font_size * 1.4 + 6.0).max(rect.height());
        let edit_rect =
            Rect::from_center_size(rect.center(), vec2((rect.width() - 8.0).max(80.0), min_h));
        let edit_id = Id::new((pane_key, "inline_node_editor", id));
        let resp = ui.put(
            edit_rect,
            egui::TextEdit::multiline(&mut buf)
                .id(edit_id)
                .frame(false)
                .desired_width(edit_rect.width())
                .desired_rows(lines)
                .font(editor_font)
                .text_color(text_color)
                .margin(egui::Margin::same(2)),
        );

        if just_opened {
            resp.request_focus();
            if select_all_on_open {
                // F2 / 双击重命名：首帧全选原文字，直接输入即可覆盖。
                let mut state =
                    egui::text_edit::TextEditState::load(ctx, edit_id).unwrap_or_default();
                let end = buf.chars().count();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(end),
                    )));
                state.store(ctx, edit_id);
            }
            if let Some(e) = self.editing.as_mut() {
                e.buf = buf;
                e.just_opened = false;
                e.select_all_on_open = false;
            }
            return;
        }
        // T29：行内编辑（含 Tab/Enter 新建的空子节点）时直接 Ctrl+V 粘贴截图/图片文件。
        self.paste_detector.sync_frame(ctx);
        let has_non_empty_paste = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Paste(s) if !s.trim().is_empty()))
        });
        let wants_image_paste = !has_non_empty_paste
            && (self.paste_detector.take_empty_paste_shortcut()
                || ctx.input(|i| i.modifiers.command && i.key_pressed(Key::V)));
        if wants_image_paste {
            let items = crate::media::clipboard_images();
            if !items.is_empty() {
                self.paste_clipboard_images_into_editing(buf, edit_id, items, ctx);
                return;
            }
        }
        // T71：IME 组合期间 egui TextEdit 可能因候选操作暂时失焦；
        // 不清空编辑状态并重新请求焦点，保证组合与节点编辑状态连续。
        if ime_composing && resp.lost_focus() {
            resp.request_focus();
        }

        // T17：编辑中 Ctrl+Shift+K 按光标拆分；先读取 TextEdit 在本帧更新后的光标位置。
        if ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(Key::K)) {
            let cursor = egui::text_edit::TextEditState::load(ctx, edit_id)
                .and_then(|state| state.cursor.char_range())
                .map(|range| range.primary.index);
            if let Some(e) = self.editing.as_mut() {
                e.buf = buf.clone();
            }
            if let Some(index) = cursor {
                self.split_editing_at(index, ctx);
            } else {
                self.set_status(ctx, crate::i18n::trc("无法读取光标位置，拆分已取消"));
            }
            return;
        }

        // Enter（不带 Shift）确认：先让 TextEdit 处理完本帧的输入事件再提交，
        // 避免同一帧里“刚输入的字符 + Enter”时丢掉最后的字符（提交时会去掉末尾换行）。
        if enter_without_shift {
            if let Some(e) = self.editing.as_mut() {
                e.buf = buf;
            }
            self.commit_edit(ctx);
            return;
        }

        if resp.lost_focus() && !ime_composing {
            if let Some(e) = self.editing.as_mut() {
                e.buf = buf;
            }
            self.commit_edit(ctx);
            return;
        }
        if let Some(e) = self.editing.as_mut() {
            if e.buf.split('\n').count() != buf.split('\n').count() {
                self.layout_rev = self.layout_rev.wrapping_sub(1);
            }
            e.buf = buf;
        }
    }

    pub(crate) fn paint_drag_ghost(&self, painter: &egui::Painter) {
        let Some(d) = &self.drag else {
            return;
        };
        // T26：分屏时只在拖拽源窗格绘制拖拽幽灵；另一窗格文档里同号运行期 id 不能误当源节点。
        if self
            .tabs
            .drag_source_uid
            .map(|u| u != self.current_doc_uid())
            .unwrap_or(false)
        {
            return;
        }
        let Some(node) = self.map.find(d.id) else {
            return;
        };
        let Some(nb) = self.layout.boxes.get(&d.id) else {
            return;
        };
        let size = nb.rect.size() * self.view.zoom;
        let r = Rect::from_center_size(d.pointer, size);
        let pal = self.style.map_palette();
        let vis = theme::node_visual_with_palette(node, nb.branch, nb.depth, &pal);
        let radius = match vis.shape {
            theme::NodeShape::Bubble => (r.height() * 0.5).max(2.0),
            _ => (6.0 * self.view.zoom).max(2.0),
        };
        painter.rect_filled(r, radius, theme::with_alpha(vis.fill, 180));
        painter.rect_stroke(
            r,
            radius,
            Stroke::new(2.0_f32, theme::DROP_TARGET),
            StrokeKind::Outside,
        );
        // 按住 Ctrl/Cmd 拖动 = 复制：在幽灵右上角显示“复制”徽标，拖动中即可区分移动/复制。
        if d.copy {
            let label = crate::i18n::trc("复制");
            let font = FontId::proportional(11.0);
            let badge_size = vec2(36.0, 18.0);
            let badge_rect = Rect::from_min_size(
                pos2(
                    r.right() - badge_size.x * 0.35,
                    r.top() - badge_size.y * 0.65,
                ),
                badge_size,
            );
            let accent = theme::SELECTION;
            painter.rect_filled(badge_rect, 9.0, accent);
            painter.text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                label,
                font,
                Color32::WHITE,
            );
        }
        let font = text::node_font_id(
            quantize(self.style.node_font_size(node, nb.depth) * self.view.zoom).max(8.0),
            node,
            text::node_is_bold(node, nb.depth),
        );
        let wrap_w = self
            .style
            .node_wrap_width(node)
            .map(|w| (w * self.view.zoom).max(24.0))
            .unwrap_or(f32::INFINITY);
        let galley = painter.layout(node.text.clone(), font, vis.text, wrap_w);
        painter.galley(r.center() - galley.size() / 2.0, galley, vis.text);
    }

    /// 右下角缩略图（Minimap）：显示全图节点分布与当前视口范围，支持点击/拖动定位。
    fn paint_minimap(
        &mut self,
        ui: &mut Ui,
        painter: &egui::Painter,
        canvas: Rect,
        mr: Rect,
        interactive: bool,
        pane_key: &'static str,
    ) {
        let b = self.layout.bounds;
        if !b.is_finite() || b.width() < 1.0 || b.height() < 1.0 {
            return;
        }

        let pal = self.style.map_palette();
        let (bg, border) = if pal.dark {
            (
                Color32::from_rgba_unmultiplied(0x1E, 0x24, 0x33, 225),
                Color32::from_rgb(0x47, 0x55, 0x69),
            )
        } else {
            (
                Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 230),
                Color32::from_rgb(0xCB, 0xD5, 0xE1),
            )
        };
        painter.rect_filled(mr, 6.0, bg);
        painter.rect_stroke(mr, 6.0, Stroke::new(1.0_f32, border), StrokeKind::Inside);

        let inner = mr.shrink(8.0);
        let world_b = b.expand(40.0);
        let scale = (inner.width() / world_b.width())
            .min(inner.height() / world_b.height())
            .max(1e-4);
        let to_mini = |wp: Pos2| -> Pos2 {
            let offset = (wp - world_b.center()) * scale;
            inner.center() + offset
        };

        // 画节点色块（T69：跨帧缓存；T46/T47 视图投影身份也纳入键，专注/仅路径切换时重建）
        // 布局由投影图计算，根节点 id 取当前显示图（专注临时根或原根）。
        let root_id = self.display_map().root.id;
        let root_color = pal.root_fill;
        let key = MinimapCacheKey::new(
            self.layout_rev,
            self.layout_editing,
            self.map_rev,
            root_id,
            self.focus_root,
            self.path_only,
            self.layout.boxes.len(),
            b,
            inner,
            root_color,
            pal.branch_colors.map(|c| c.to_array()),
        );
        let needs_rebuild = !matches!(&self.minimap_cache, Some(cache) if cache.key == key);
        if needs_rebuild {
            let shapes = build_minimap_node_shapes(&self.layout, root_id, &pal, inner);
            self.minimap_cache = Some(MinimapCache {
                key,
                shapes,
                serial: next_minimap_serial(),
            });
        }
        if let Some(cache) = &self.minimap_cache {
            // 形状克隆开销很小（通常只有几十到数千个矩形），远低于重新遍历全部节点。
            painter.extend(cache.shapes.iter().cloned());
        }

        // 画当前主画布视口框
        let view_min = self.view.to_world(canvas, canvas.min);
        let view_max = self.view.to_world(canvas, canvas.max);
        let vp = Rect::from_min_max(to_mini(view_min), to_mini(view_max)).intersect(inner);
        if vp.width() > 2.0 && vp.height() > 2.0 {
            painter.rect_filled(vp, 2.0, theme::with_alpha(theme::SELECTION, 28));
            painter.rect_stroke(
                vp,
                2.0,
                Stroke::new(1.5_f32, theme::SELECTION),
                StrokeKind::Inside,
            );
        }

        // 缩略图整体点击/拖动：平移主画布到对应世界坐标。先注册整体交互，
        // 再注册右上角收起与左上角拖动手柄，让后两者优先接收指针（避免被整体拖动抢走）。
        let resp = ui.interact(
            mr,
            Id::new((pane_key, "mindmap_minimap")),
            if interactive {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );

        // 右上角一键收起缩略图按钮
        let collapse_rect =
            Rect::from_min_size(pos2(mr.right() - 20.0, mr.top() + 4.0), vec2(16.0, 16.0));
        let collapse_resp = ui
            .interact(
                collapse_rect,
                Id::new((pane_key, "mindmap_minimap_collapse")),
                if interactive {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            )
            .on_hover_text(crate::i18n::trc("收起缩略图"));
        if collapse_resp.hovered() {
            painter.rect_filled(
                collapse_rect,
                4.0,
                if pal.dark {
                    Color32::from_rgba_unmultiplied(0x47, 0x55, 0x69, 140)
                } else {
                    Color32::from_rgba_unmultiplied(0xE2, 0xE8, 0xF0, 210)
                },
            );
        }
        painter.text(
            collapse_rect.center(),
            Align2::CENTER_CENTER,
            "−",
            FontId::proportional(11.0),
            self.prefs.theme.text_muted(),
        );
        if interactive && collapse_resp.clicked() {
            self.prefs.minimap_collapsed = true;
            self.prefs.save();
            self.minimap_force_open = false;
            self.minimap_peek_open = false;
            self.minimap_hover = Default::default();
            return;
        }

        // 左上角拖动手柄：按住拖动可把缩略图挪到画布任意位置（偏移持久化，自动限制在画布内）。
        let grip_rect = Rect::from_min_size(mr.min, vec2(18.0, 16.0));
        let grip_resp = ui.interact(
            grip_rect,
            Id::new((pane_key, "mindmap_minimap_grip")),
            if interactive {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );
        let grip_active = interactive && (grip_resp.hovered() || grip_resp.dragged());
        if grip_active {
            painter.rect_filled(
                grip_rect,
                5.0,
                if pal.dark {
                    Color32::from_rgba_unmultiplied(0x47, 0x55, 0x69, 150)
                } else {
                    Color32::from_rgba_unmultiplied(0xE2, 0xE8, 0xF0, 220)
                },
            );
        }
        let dot_color = self.prefs.theme.text_muted();
        for row in 0..3 {
            for col in 0..2 {
                let c = pos2(
                    grip_rect.left() + 6.0 + col as f32 * 5.0,
                    grip_rect.top() + 4.0 + row as f32 * 4.0,
                );
                painter.circle_filled(c, 1.1, dot_color);
            }
        }
        if interactive && grip_resp.dragged() {
            let delta = ui.ctx().input(|i| i.pointer.delta());
            let max_dx = (canvas.width() - 188.0 - 12.0).max(0.0);
            let max_dy = (canvas.height() - 128.0 - 12.0).max(0.0);
            self.prefs.minimap_dx = (self.prefs.minimap_dx - delta.x).clamp(0.0, max_dx);
            self.prefs.minimap_dy = (self.prefs.minimap_dy - delta.y).clamp(0.0, max_dy);
        }
        if interactive && grip_resp.drag_stopped() {
            self.prefs.save();
        }
        if grip_active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }

        // 点击或拖动缩略图，直接平移主画布到对应世界坐标（收起按钮与拖动手柄区域除外）
        if interactive && (resp.clicked() || resp.dragged()) {
            if let Some(pos) = resp.interact_pointer_pos() {
                if !collapse_rect.contains(pos) && !grip_rect.contains(pos) {
                    self.cancel_view_anim();
                    let target_world = world_b.center() + (pos - inner.center()) / scale;
                    self.view.pan = -(target_world.to_vec2() * self.view.zoom);
                }
            }
        }
    }
}

/// 右键/双击空白画布的菜单动作。
enum BgAction {
    NewChild,
    Paste,
    FitView,
    ExpandAll,
    FoldAll,
    ToggleOutline,
    ToggleMinimap,
    ToggleTheme,
}

impl FreemindApp {
    fn apply_bg_action(&mut self, action: BgAction, ctx: &Context) {
        match action {
            BgAction::NewChild => {
                if self.editing.is_some() {
                    self.commit_edit(ctx);
                }
                self.select_only(self.map.root.id);
                self.add_child_node(ctx);
            }
            BgAction::Paste => {
                if self.selected.is_none() {
                    self.select_only(self.map.root.id);
                }
                self.paste_from_clipboard_or_internal(ctx);
            }
            BgAction::FitView => self.request_fit_view(),
            BgAction::ExpandAll => self.set_all_folded(false, ctx),
            BgAction::FoldAll => self.set_all_folded(true, ctx),
            BgAction::ToggleOutline => {
                self.prefs.show_outline = !self.prefs.show_outline;
                self.prefs.save();
            }
            BgAction::ToggleMinimap => {
                self.prefs.show_minimap = !self.prefs.show_minimap;
                if !self.prefs.show_minimap {
                    self.minimap_force_open = false;
                    self.minimap_peek_open = false;
                }
                self.prefs.save();
            }
            BgAction::ToggleTheme => {
                let next = if self.prefs.theme.is_dark() {
                    crate::theme::ThemeMode::Light
                } else {
                    crate::theme::ThemeMode::Dark
                };
                self.set_theme(ctx, next);
            }
        }
    }
}

/// 右键上下文菜单动作。
enum ContextAction {
    AddChild(NodeId),
    AddSibling(NodeId),
    AddSiblingBefore(NodeId),
    InsertParent(NodeId),
    Promote(NodeId),
    Demote(NodeId),
    Rename(NodeId),
    Copy(NodeId),
    CopyPlainText(NodeId),
    Duplicate(NodeId),
    Cut(NodeId),
    Paste(NodeId),
    PasteImage(NodeId),
    MoveUp(NodeId),
    MoveDown(NodeId),
    MergeSiblings(NodeId),
    SortSiblings(NodeId, ChildSort),
    SortChildren(NodeId, ChildSort),
    SetSide(NodeId, &'static str),
    EditNote(NodeId),
    EditRich(NodeId),
    InsertTime(NodeId),
    ConvertPlain(NodeId),
    OpenLink(NodeId),
    ManageLinks(NodeId),
    CloneNode(NodeId),
    DetachClone(NodeId),
    StartArrowLink(NodeId),
    SetBg(NodeId, Option<&'static str>),
    ToggleIcon(NodeId, String),
    ClearIcons(NodeId),
    ToggleCloud(NodeId),
    OpenInspector(NodeId),
    Delete(NodeId),
    DeleteKeepChildren(NodeId),
}

/// 字体大小量化到 0.5，减少字体图集条目。
fn quantize(size: f32) -> f32 {
    (size * 2.0).round() / 2.0
}

/// 视口裁剪上下文（T69）。
///
/// - `view` + `canvas`：把世界坐标变换到屏幕坐标（`canvas` 同时决定屏幕原点，必须始终是真实画布）；
/// - `query`：用于“是否与视口相交/是否命中”的屏幕矩形，通常等于 `canvas`；拖拽落点/框选起点
///   命中检测时是目标点处的零尺寸矩形；
/// - `margin`：把屏幕矩形外扩的像素数（节点绘制留 24px，边留描边余量，命中留 0 或 4px）。
#[derive(Clone, Copy)]
struct Viewport {
    view: View,
    canvas: Rect,
    query: Rect,
    margin: f32,
}

impl Viewport {
    /// 世界坐标矩形变换到屏幕坐标（使用真实画布原点，不受 `query` 影响）。
    fn screen(&self, world: Rect) -> Rect {
        self.view.rect_to_screen(self.canvas, world)
    }

    /// 世界坐标矩形变换到屏幕并外扩 `margin` 后，是否与 `query` 相交。
    fn intersects(&self, world: Rect) -> bool {
        self.screen(world)
            .expand(self.margin)
            .intersects(self.query)
    }
}

/// 按文档顺序遍历与视口可能相交的节点（T69 视口裁剪的统一入口）。
///
/// 用布局阶段记录的 `NodeBox::subtree_bounds` 剪枝：节点及其全部可见后代的并集都在视口外时
/// 整棵子树跳过；否则仅当节点自身矩形（外扩边距）与判定区域相交时回调
/// `f(node, nodebox, 同级下标)`，并继续遍历其后代（父节点在屏幕外但子节点在屏幕内的情况
/// 仍会访问到子节点）。折叠节点的后代不在布局中，直接跳过。
///
/// 调用方不再需要 `MindMap::find`（O(N) 线性查找）获取节点数据。
fn visit_visible_nodes<'a, F>(
    node: &'a Node,
    index: usize,
    layout: &'a Layout,
    vp: Viewport,
    f: &mut F,
) where
    F: FnMut(&'a Node, &'a NodeBox, usize),
{
    let Some(nb) = layout.boxes.get(&node.id) else {
        return;
    };
    if !vp.intersects(nb.subtree_bounds) {
        return;
    }
    if vp.intersects(nb.rect) || nb.attr_rect.map(|ar| vp.intersects(ar)).unwrap_or(false) {
        f(node, nb, index);
    }
    if node.is_folded_for_view() {
        return;
    }
    for (i, c) in node.children.iter().enumerate() {
        visit_visible_nodes(c, i, layout, vp, f);
    }
}

/// 父子节点之间的树边端点（屏幕坐标）：左分支从父节点左侧连到子节点右侧，
/// 其余从父节点右侧连到子节点左侧。
fn edge_endpoints(p_rect: Rect, c_rect: Rect, side: Side) -> (Pos2, Pos2) {
    if side == Side::Left {
        (
            pos2(p_rect.left(), p_rect.center().y),
            pos2(c_rect.right(), c_rect.center().y),
        )
    } else {
        (
            pos2(p_rect.right(), p_rect.center().y),
            pos2(c_rect.left(), c_rect.center().y),
        )
    }
}

/// 连线两端点包围盒外扩 `pad` 像素后是否与画布相交。
/// 贝塞尔控制点落在两端点包围盒内，因此该判定对直线与曲线都成立，可用来跳过屏幕外连线。
fn segment_visible(p1: Pos2, p2: Pos2, pad: f32, canvas: Rect) -> bool {
    Rect::from_two_pos(p1, p2).expand(pad).intersects(canvas)
}

/// 缩略图去重网格：把屏幕点映射到 `inner` 内边长为 `grid` 的格子下标；落在网格外或
/// 网格参数非法时返回 `None`（调用方应直接绘制，不做去重）。
fn minimap_grid_slot(
    center: Pos2,
    inner: Rect,
    grid: f32,
    grid_w: usize,
    grid_h: usize,
) -> Option<usize> {
    if !grid.is_finite() || grid <= 0.0 {
        return None;
    }
    let gx = ((center.x - inner.left()) / grid).floor();
    let gy = ((center.y - inner.top()) / grid).floor();
    if gx < 0.0 || gy < 0.0 {
        return None;
    }
    let (gx, gy) = (gx as usize, gy as usize);
    if gx < grid_w && gy < grid_h {
        Some(gy * grid_w + gx)
    } else {
        None
    }
}

/// 采样树边的三次贝塞尔曲线并做提前停止，返回折线点（用于视口裁剪后的绘制）。
///
/// 树边控制点满足 c1.y = p0.y、c2.y = p3.y 且 c1.x、c2.x 落在两端点之间，因此曲线在
/// x、y 两个坐标上各自单调。某个坐标沿前进方向越过画布（外扩 `pad`）后，剩余采样点
/// 不可能再回到画布内，直接停止采样；被丢弃的部分原本也会被绘制裁剪矩形裁掉，视觉一致。
fn bezier_points_culled(
    p0: Pos2,
    c1: Pos2,
    c2: Pos2,
    p3: Pos2,
    canvas: Rect,
    pad: f32,
) -> Vec<Pos2> {
    bezier_points_culled_n(p0, c1, c2, p3, canvas, pad, 24)
}

/// 与 `bezier_points_culled` 相同，但可指定采样段数（虚线段需要更密的采样点）。
fn bezier_points_culled_n(
    p0: Pos2,
    c1: Pos2,
    c2: Pos2,
    p3: Pos2,
    canvas: Rect,
    pad: f32,
    n: usize,
) -> Vec<Pos2> {
    let n = n.max(1);
    let bounds = canvas.expand(pad);
    let dx = p3.x - p0.x;
    let dy = p3.y - p0.y;
    let mut pts = Vec::with_capacity(n + 1);
    pts.push(p0);
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        let x =
            u * u * u * p0.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * p3.x;
        let y =
            u * u * u * p0.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * p3.y;
        pts.push(pos2(x, y));
        let past_x = (dx > 0.0 && x > bounds.right()) || (dx < 0.0 && x < bounds.left());
        let past_y = (dy > 0.0 && y > bounds.bottom()) || (dy < 0.0 && y < bounds.top());
        if past_x || past_y {
            break;
        }
    }
    pts
}

/// 绘制节点云框（T35）：填充/描边颜色与 SVG 导出一致；未知形状按 ARC 显示。
fn paint_cloud(
    painter: &egui::Painter,
    rect: Rect,
    color: Color32,
    shape: theme::CloudShape,
    z: f32,
) {
    let fill = theme::cloud_fill_color(color);
    let stroke = Stroke::new(
        (theme::CLOUD_STROKE_WIDTH * z).max(1.0),
        theme::cloud_stroke_color(color),
    );
    match shape {
        theme::CloudShape::Star => {
            let pts =
                theme::star_points(rect.center(), rect.width() / 2.0, rect.height() / 2.0, 10);
            // 星形是非凸多边形：填充拆成以中心为顶点的凸三角形，描边单独闭合绘制
            for i in 0..pts.len() {
                let a = pts[i];
                let b = pts[(i + 1) % pts.len()];
                painter.add(egui::Shape::convex_polygon(
                    vec![rect.center(), a, b],
                    fill,
                    Stroke::NONE,
                ));
            }
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        other => {
            let radius = match other {
                theme::CloudShape::RoundRect => 8.0,
                theme::CloudShape::Rect => 2.0,
                _ => 14.0,
            };
            let r = (radius * z).max(1.0);
            painter.rect_filled(rect, r, fill);
            painter.rect_stroke(rect, r, stroke, StrokeKind::Inside);
        }
    }
}

/// 生成树边的贝塞尔折线形状；只有两个点（多数屏幕外长边在首段就离开画布）时用
/// `Shape::line_segment`，避免为短桩分配点集。
fn bezier_shape_culled(
    p0: Pos2,
    c1: Pos2,
    c2: Pos2,
    p3: Pos2,
    stroke: Stroke,
    canvas: Rect,
    pad: f32,
) -> egui::Shape {
    let pts = bezier_points_culled(p0, c1, c2, p3, canvas, pad);
    if pts.len() == 2 {
        egui::Shape::line_segment([pts[0], pts[1]], stroke)
    } else {
        egui::Shape::line(pts, stroke)
    }
}

/// 画节点右侧状态小徽标（备注 `N` / 链接 `L`）。
fn paint_badge(painter: &egui::Painter, center: Pos2, r: f32, bg: Color32, label: &str) {
    painter.circle_filled(center, r, bg);
    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional((r * 1.4).max(6.0)),
        Color32::WHITE,
    );
}

/// 绘制节点下方属性表（N-03）：行列、字号、列宽与配色由 `attributes` 模块统一计算，
/// 与 SVG/PNG/PDF 导出一致；当前仅只读显示，属性编辑通过右侧面板或属性管理器完成。
fn paint_attribute_table(
    painter: &egui::Painter,
    node: &Node,
    rect: Rect,
    registry: &AttributeRegistry,
    zoom: f32,
    pal: &theme::MapPalette,
) {
    let Some(metrics) = attributes::table_metrics(node, registry) else {
        return;
    };
    let rows = attributes::visible_attributes(node, registry);
    let colors = attributes::table_colors(pal);
    let z = zoom.max(0.01);
    let row_h = metrics.row_height * z;
    let font_size = (metrics.font_size * z).max(1.0);
    let col0 = metrics.col_widths[0] * z;
    let border = Stroke::new(1.0_f32, colors.border);
    for (i, (name, value)) in rows.iter().enumerate() {
        let top = rect.top() + i as f32 * row_h;
        let row_rect = Rect::from_min_max(pos2(rect.left(), top), pos2(rect.right(), top + row_h));
        painter.rect_filled(
            row_rect,
            0.0,
            if i % 2 == 0 {
                colors.cell
            } else {
                colors.cell_alt
            },
        );
        let x_sep = rect.left() + col0;
        painter.line_segment([pos2(x_sep, top), pos2(x_sep, row_rect.bottom())], border);
        painter.line_segment(
            [
                pos2(rect.left(), row_rect.bottom()),
                pos2(rect.right(), row_rect.bottom()),
            ],
            border,
        );
        for (ci, text) in [(0usize, *name), (1usize, *value)] {
            let cell_left = if ci == 0 { rect.left() } else { x_sep };
            let cell_w = metrics.col_widths[ci] * z;
            let cell_rect = Rect::from_min_max(
                pos2(cell_left, top),
                pos2(cell_left + cell_w, row_rect.bottom()),
            );
            let fitted = attributes::fit_cell_text(text, metrics.font_size, metrics.col_widths[ci]);
            let galley =
                painter.layout_no_wrap(fitted, FontId::proportional(font_size), colors.text);
            let pos = pos2(
                cell_left + attributes::ATTR_CELL_PAD_X * z,
                row_rect.center().y - galley.size().y / 2.0,
            );
            painter
                .with_clip_rect(cell_rect.shrink(1.0))
                .galley(pos, galley, colors.text);
        }
    }
    painter.rect_stroke(rect, 0.0, border, StrokeKind::Inside);
}

/// 采样二次贝塞尔曲线并绘制虚线（用于 FreeMind `<arrowlink>`）。
fn paint_quad_dashed(painter: &egui::Painter, p0: Pos2, p1: Pos2, p2: Pos2, stroke: Stroke) {
    const N: usize = 24;
    let mut prev = p0;
    for i in 1..=N {
        let t = i as f32 / N as f32;
        let u = 1.0 - t;
        let cur = pos2(
            u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x,
            u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y,
        );
        if i % 2 == 1 {
            painter.line_segment([prev, cur], stroke);
        }
        prev = cur;
    }
}

/// 箭头连线几何（T39）：`cubic` 为真时是三次贝塞尔 `p0,c1,c2,p3`，否则是直线 `p0→p3`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ArrowGeometry {
    pub(crate) p0: Pos2,
    pub(crate) c1: Pos2,
    pub(crate) c2: Pos2,
    pub(crate) p3: Pos2,
    pub(crate) cubic: bool,
}

/// 安全归一化向量：长度为 0/非有限时回退到水平单位向量，避免箭头方向出现 NaN。
fn safe_direction(v: egui::Vec2) -> egui::Vec2 {
    let len = v.length();
    if len.is_finite() && len > 1e-4 {
        v / len
    } else {
        vec2(1.0, 0.0)
    }
}

/// 根据形状、倾斜控制点与缩放计算箭头曲线（屏幕坐标；T39）。
///
/// - `LINE`：直线（忽略倾斜控制点）；
/// - `FLOW`：水平“流动”三次曲线（默认控制点在两端之间水平延伸）；
/// - 其它/缺省（`CUBIC_CURVE`）：默认使用与旧版一致的弯曲弧度，存在
///   `STARTINCLINATION`/`ENDINCLINATION` 时把对应控制点替换为端点加世界坐标偏移×缩放。
pub(crate) fn arrow_geometry(link: &ArrowLink, src: Rect, dst: Rect, zoom: f32) -> ArrowGeometry {
    let p0 = src.center();
    let p3 = dst.center();
    // 与 SVG/位图导出共用模型层曲线计算，避免画布与导出的箭头外观分叉。
    let c = arrow_curve_points(link, (p0.x, p0.y), (p3.x, p3.y), zoom);
    ArrowGeometry {
        p0: pos2(c.p0.0, c.p0.1),
        c1: pos2(c.c1.0, c.c1.1),
        c2: pos2(c.c2.0, c.c2.1),
        p3: pos2(c.p3.0, c.p3.1),
        cubic: c.cubic,
    }
}

/// 绘制三次贝塞尔虚线（T39 箭头曲线，沿用 24 段间隔虚线的视觉风格）。
fn paint_cubic_dashed(
    painter: &egui::Painter,
    p0: Pos2,
    c1: Pos2,
    c2: Pos2,
    p3: Pos2,
    stroke: Stroke,
) {
    const N: usize = 24;
    let mut prev = p0;
    for i in 1..=N {
        let t = i as f32 / N as f32;
        let u = 1.0 - t;
        let cur = pos2(
            u * u * u * p0.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * p3.x,
            u * u * u * p0.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * p3.y,
        );
        if i % 2 == 1 {
            painter.line_segment([prev, cur], stroke);
        }
        prev = cur;
    }
}

/// 绘制直线虚线（T39 `SHAPE="LINE"`）。
fn paint_line_dashed(painter: &egui::Painter, p0: Pos2, p3: Pos2, stroke: Stroke) {
    const N: usize = 24;
    for i in (0..N).step_by(2) {
        let t0 = i as f32 / N as f32;
        let t1 = (i + 1) as f32 / N as f32;
        let a = pos2(p0.x + (p3.x - p0.x) * t0, p0.y + (p3.y - p0.y) * t0);
        let b = pos2(p0.x + (p3.x - p0.x) * t1, p0.y + (p3.y - p0.y) * t1);
        painter.line_segment([a, b], stroke);
    }
}

/// 在 `tip` 处按 `dir` 方向画实心三角箭头（T39；起点/终点共用）。
fn paint_arrow_head(
    painter: &egui::Painter,
    tip: Pos2,
    dir: egui::Vec2,
    color: Color32,
    zoom: f32,
) {
    let tangent = safe_direction(dir);
    let head = (8.0 * zoom).max(5.0);
    let wing = (4.5 * zoom).max(3.0);
    let perp = vec2(-tangent.y, tangent.x);
    let back = tip - tangent * head;
    let a1 = back + perp * wing;
    let a2 = back - perp * wing;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, a1, a2],
        color,
        Stroke::NONE,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{AppPrefs, SearchState, Tabs};
    use crate::layout::LayoutStyle;
    use crate::model::MindMap;
    use eframe::egui::Vec2;

    /// 测试用近似文本测量（与 layout.rs 测试一致）：中文按字号宽、ASCII 按 0.55 字号宽，
    /// 行高 = 字号 × 1.2。
    fn fake_measure(n: &Node, font: f32) -> egui::Vec2 {
        let w: f32 = n
            .text
            .chars()
            .map(|c| if c.is_ascii() { font * 0.55 } else { font })
            .sum();
        vec2(w, font * 1.2)
    }

    /// 构造带左右分支、多层子树和折叠分支的测试树；返回地图与折叠节点 id。
    fn sample_map() -> (MindMap, NodeId) {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        let a1 = map.add_child(a, "甲一", None).unwrap();
        map.add_child(a, "甲二", None);
        map.add_child(a1, "甲一子", None);
        let b = map.add_child(1, "乙", None).unwrap();
        map.find_mut(b).unwrap().position = Some("left".into());
        map.add_child(b, "乙一", None);
        let c = map.add_child(1, "丙", None).unwrap();
        map.add_child(c, "丙一", None);
        map.find_mut(c).unwrap().folded = true;
        let d = map.add_child(1, "丁", None).unwrap();
        let d1 = map.add_child(d, "丁一", None).unwrap();
        map.add_child(d1, "丁一子", None);
        (map, c)
    }

    /// T46 回归：展开的有子节点节点也必须有折叠控件，否则用户无法在画布上收起节点。
    #[test]
    fn t46_展开节点也有折叠控件而叶子与过滤后无可见子节点不显示() {
        let mut map = MindMap::with_root_text("根");
        let parent = map.add_child(1, "父", None).unwrap();
        let child = map.add_child(parent, "子", None).unwrap();
        let leaf = map.add_child(1, "叶", None).unwrap();
        let lay = layout::layout(&map, &LayoutStyle::default(), fake_measure);
        assert!(
            FreemindApp::has_fold_control(
                map.find(parent).unwrap(),
                lay.boxes.get(&parent).unwrap()
            ),
            "展开的父节点应显示可点击的收起控件"
        );
        assert!(
            FreemindApp::has_fold_control(map.find(1).unwrap(), lay.boxes.get(&1).unwrap()),
            "有可见子节点的根节点也应显示折叠控件"
        );
        assert!(
            !FreemindApp::has_fold_control(
                map.find(child).unwrap(),
                lay.boxes.get(&child).unwrap()
            ),
            "叶子节点不应显示折叠控件"
        );
        assert!(
            !FreemindApp::has_fold_control(map.find(leaf).unwrap(), lay.boxes.get(&leaf).unwrap()),
            "叶子节点不应显示折叠控件"
        );

        map.find_mut(parent).unwrap().folded = true;
        let lay = layout::layout(&map, &LayoutStyle::default(), fake_measure);
        assert!(
            FreemindApp::has_fold_control(
                map.find(parent).unwrap(),
                lay.boxes.get(&parent).unwrap()
            ),
            "折叠后的父节点应保留展开控件"
        );
        assert_eq!(lay.boxes.get(&parent).unwrap().hidden_children, 1);

        map.find_mut(parent).unwrap().folded = false;
        map.find_mut(child).unwrap().filter_hidden = true;
        let lay = layout::layout(&map, &LayoutStyle::default(), fake_measure);
        assert!(
            !FreemindApp::has_fold_control(
                map.find(parent).unwrap(),
                lay.boxes.get(&parent).unwrap()
            ),
            "所有子节点被过滤隐藏后不应显示折叠控件"
        );
    }

    /// 不做子树剪枝的朴素遍历：所有自身矩形与视口相交的节点（文档顺序、含同级下标）。
    /// 用于核对 `visit_visible_nodes` 的剪枝既不漏也不多。
    #[allow(clippy::too_many_arguments)]
    fn naive_visible(
        node: &Node,
        index: usize,
        layout: &Layout,
        view: View,
        canvas: Rect,
        margin: f32,
        out: &mut Vec<(NodeId, usize)>,
    ) {
        let Some(nb) = layout.boxes.get(&node.id) else {
            return;
        };
        if view
            .rect_to_screen(canvas, nb.rect)
            .expand(margin)
            .intersects(canvas)
        {
            out.push((node.id, index));
        }
        if node.is_folded_for_view() {
            return;
        }
        for (i, c) in node.children.iter().enumerate() {
            naive_visible(c, i, layout, view, canvas, margin, out);
        }
    }

    fn collect_visible(
        map: &MindMap,
        layout: &Layout,
        view: View,
        canvas: Rect,
        margin: f32,
    ) -> Vec<(NodeId, usize)> {
        let vp = Viewport {
            view,
            canvas,
            query: canvas,
            margin,
        };
        let mut got = Vec::new();
        visit_visible_nodes(&map.root, 0, layout, vp, &mut |node, _, index| {
            got.push((node.id, index));
        });
        got
    }

    /// 构造仅用于画布测试的 FreemindApp（字段与 app.rs 测试辅助函数一致）。
    fn test_app(map: MindMap) -> FreemindApp {
        let layout = layout::layout(&map, &LayoutStyle::default(), fake_measure);
        let total = map.total_nodes();
        let visible = map.visible_nodes();
        FreemindApp {
            time_baseline: map.clone(),
            map,
            style: LayoutStyle::default(),
            layout,
            layout_cache: crate::layout::LayoutCache::default(),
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
            paste_detector: crate::app::ClipboardPasteDetector::default(),
            undo: crate::undo::UndoStack::new(),
            redo: crate::undo::UndoStack::new(),
            file_path: None,
            dirty: false,
            status: String::new(),
            status_until: 0.0,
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
            attr_editor: crate::app::AttributeEditor::default(),
            image_viewer: None,
            show_resources: false,
            pending_cleanup: None,
            note_panel: Default::default(),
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
            filter: crate::app::FilterState::default(),
            link_history: crate::app::LinkHistory::default(),
            link_editor: None,
            pending_link_open: None,
            link_notice: None,
            arrow_editor: None,
            clone_notice: None,
            prefs: AppPrefs {
                minimap_auto_hide: false,
                minimap_collapsed: false,
                ..AppPrefs::default()
            },
            color_inputs: crate::app::StyleColorInputs::default(),
            style_brush: None,
            show_preferences: false,
            prefs_edit: None,
            prefs_issues: Vec::new(),
            prefs_msg: String::new(),
            prefs_shortcut_target: crate::commands::CommandId::OpenPreferences,
            prefs_shortcut_input: String::new(),
            palette: None,
            canvas: Rect::NOTHING,
            fit_pending: false,
            fit_animate: false,
            view_anim: None,
            minimap_force_open: false,
            minimap_peek_open: false,
            minimap_hover: Default::default(),
            hover_quick_add_node: None,
            quick_add_hover: None,
            toasts: Vec::new(),
            newbie_guide: None,
            draft_notice: None,
            last_window_save: 0.0,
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
            tabs: Tabs::default(),
            async_tasks: crate::async_task::AsyncTasks::new(),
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
    fn 视口裁剪遍历与朴素过滤一致且保持文档顺序() {
        let (map, folded) = sample_map();
        let lay = layout::layout(&map, &LayoutStyle::default(), fake_measure);
        assert!(lay.boxes.contains_key(&folded), "折叠节点自身仍在布局中");
        // 折叠节点的后继（丙一）不应出现在布局中。
        let hidden = map.find(folded).unwrap().children[0].id;
        assert!(!lay.boxes.contains_key(&hidden));

        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let views = [
            (Vec2::ZERO, 1.0),
            (vec2(180.0, -90.0), 2.0),
            (vec2(-260.0, 60.0), 0.5),
            (Vec2::ZERO, 0.2),
            // 平移让根节点移出画布，靠后的分支仍在视口内
            (vec2(-350.0, 0.0), 1.0),
            // 视口完全在整图之外
            (vec2(5000.0, 5000.0), 1.5),
        ];
        for (pan, zoom) in views {
            let view = View { pan, zoom };
            for margin in [0.0f32, 24.0] {
                let mut naive = Vec::new();
                naive_visible(&map.root, 0, &lay, view, canvas, margin, &mut naive);
                let got = collect_visible(&map, &lay, view, canvas, margin);
                assert_eq!(got, naive, "pan={pan:?} zoom={zoom} margin={margin}");
            }
        }
    }

    #[test]
    fn 父节点在视口外时仍遍历到可见子节点() {
        let mut map = MindMap::with_root_text("根");
        let mut parent = map.root.id;
        for i in 0..6 {
            parent = map
                .add_child(parent, crate::ui_fmt!("链{i}"), None)
                .unwrap();
        }
        let lay = layout::layout(&map, &LayoutStyle::default(), fake_measure);
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0));
        // 平移让根节点落到画布左侧之外；水平排列的链条后段仍进入视口。
        let view = View {
            pan: vec2(-350.0, 0.0),
            zoom: 1.0,
        };
        let vp = Viewport {
            view,
            canvas,
            query: canvas,
            margin: 0.0,
        };
        let mut got = Vec::new();
        visit_visible_nodes(&map.root, 0, &lay, vp, &mut |node, _, _| got.push(node.id));
        assert!(!got.contains(&map.root.id), "根节点应已移出视口");
        assert!(!got.is_empty(), "链条后段应仍有节点位于视口内");
        let mut naive = Vec::new();
        naive_visible(&map.root, 0, &lay, view, canvas, 0.0, &mut naive);
        let naive_ids: Vec<NodeId> = naive.into_iter().map(|(id, _)| id).collect();
        assert_eq!(got, naive_ids);
        // 必然存在“父节点不在视口内但子节点在视口内”的节点，防止子树剪枝漏遍历。
        assert!(got
            .iter()
            .any(|&id| map.parent_of(id).is_some_and(|p| !got.contains(&p))));
    }

    #[test]
    fn 宽树视口裁剪只访问画布附近节点() {
        let mut map = MindMap::with_root_text("根");
        for i in 0..2000 {
            map.add_child(1, crate::ui_fmt!("节点{i}"), None).unwrap();
        }
        let lay = layout::layout(&map, &LayoutStyle::default(), fake_measure);
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 820.0));
        let view = View {
            pan: Vec2::ZERO,
            zoom: 0.2,
        };
        let got = collect_visible(&map, &lay, view, canvas, 0.0);
        let mut naive = Vec::new();
        naive_visible(&map.root, 0, &lay, view, canvas, 0.0, &mut naive);
        assert_eq!(got, naive);
        assert!(got.iter().any(|(id, _)| *id == map.root.id));
        assert!(
            got.len() < 150,
            "视口附近只应有少量节点，实际访问 {} 个",
            got.len()
        );
        // 同一张图平移到屏幕外后一个节点都不应访问。
        let far = collect_visible(
            &map,
            &lay,
            View {
                pan: vec2(0.0, 1_000_000.0),
                zoom: 0.2,
            },
            canvas,
            0.0,
        );
        assert!(far.is_empty(), "整图在屏幕外时不应访问任何节点");
    }

    #[test]
    fn 右键菜单升降级判定与模型方法等价() {
        let (map, _) = sample_map();
        let lay = layout::layout(&map, &LayoutStyle::default(), fake_measure);
        // 画布足够大，让所有可见节点都进入视口，逐一核对。
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(4000.0, 4000.0));
        let view = View {
            pan: Vec2::ZERO,
            zoom: 1.0,
        };
        let vp = Viewport {
            view,
            canvas,
            query: canvas,
            margin: 0.0,
        };
        let mut checked = 0usize;
        let mut checked_promote = 0usize;
        let mut checked_demote = 0usize;
        visit_visible_nodes(&map.root, 0, &lay, vp, &mut |node, nb, index| {
            checked += 1;
            // 右键菜单的“升一级/降一级”可用性：深度 >= 2 ⇔ can_promote；同级下标 > 0 ⇔ can_demote。
            let promote = nb.depth >= 2;
            let demote = index > 0;
            assert_eq!(
                promote,
                map.can_promote(node.id),
                "节点 {} 的升一级可用性不一致",
                node.id
            );
            assert_eq!(
                demote,
                map.can_demote(node.id),
                "节点 {} 的降一级可用性不一致",
                node.id
            );
            checked_promote += usize::from(promote);
            checked_demote += usize::from(demote);
        });
        assert_eq!(checked, lay.boxes.len(), "应覆盖全部布局节点");
        assert!(
            checked_promote > 0 && checked_demote > 0,
            "样例应同时覆盖可升/可降情况"
        );
    }

    #[test]
    fn 树边端点与包围盒裁剪() {
        let p_rect = Rect::from_min_max(pos2(100.0, 100.0), pos2(160.0, 130.0));
        let right = Rect::from_min_max(pos2(250.0, 100.0), pos2(310.0, 130.0));
        let left = Rect::from_min_max(pos2(-100.0, 100.0), pos2(-40.0, 130.0));
        // 右分支：从父节点右侧连到子节点左侧；左分支相反。
        assert_eq!(
            edge_endpoints(p_rect, right, Side::Right),
            (pos2(160.0, 115.0), pos2(250.0, 115.0))
        );
        assert_eq!(
            edge_endpoints(p_rect, left, Side::Left),
            (pos2(100.0, 115.0), pos2(-40.0, 115.0))
        );

        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        // 两端点都在画布内。
        assert!(segment_visible(
            pos2(160.0, 115.0),
            pos2(250.0, 115.0),
            2.0,
            canvas
        ));
        // 两端点都在画布外，但连线穿过画布：不能裁掉。
        assert!(segment_visible(
            pos2(-100.0, 300.0),
            pos2(900.0, 300.0),
            2.0,
            canvas
        ));
        // 整条线都在画布外：裁掉。
        assert!(!segment_visible(
            pos2(1000.0, 700.0),
            pos2(1400.0, 900.0),
            2.0,
            canvas
        ));
        // 描边余量内视为可见，余量外裁掉。
        assert!(segment_visible(
            pos2(801.0, 100.0),
            pos2(805.0, 100.0),
            2.0,
            canvas
        ));
        assert!(!segment_visible(
            pos2(803.0, 100.0),
            pos2(805.0, 100.0),
            2.0,
            canvas
        ));
    }

    /// 完整采样（不做提前停止），用于对照裁剪采样保留了所有可能可见的点。
    fn full_bezier_points(p0: Pos2, c1: Pos2, c2: Pos2, p3: Pos2) -> Vec<Pos2> {
        const N: usize = 24;
        (0..=N)
            .map(|i| {
                let t = i as f32 / N as f32;
                let u = 1.0 - t;
                pos2(
                    u * u * u * p0.x
                        + 3.0 * u * u * t * c1.x
                        + 3.0 * u * t * t * c2.x
                        + t * t * t * p3.x,
                    u * u * u * p0.y
                        + 3.0 * u * u * t * c1.y
                        + 3.0 * u * t * t * c2.y
                        + t * t * t * p3.y,
                )
            })
            .collect()
    }

    #[test]
    fn 树边贝塞尔采样在离开画布后提前停止且保留可见部分() {
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let pad = 2.0;
        // 完全在画布内的小边：不提前停止，保留完整 25 个采样点。
        let p0 = pos2(200.0, 300.0);
        let p3 = pos2(300.0, 300.0);
        let c1 = pos2(240.0, 300.0);
        let c2 = pos2(260.0, 300.0);
        let full = full_bezier_points(p0, c1, c2, p3);
        let culled = bezier_points_culled(p0, c1, c2, p3, canvas, pad);
        assert_eq!(culled, full);
        assert_eq!(culled.len(), 25);

        // 宽树典型长边：起点在画布中心附近，终点远在画布上方；首个采样点已越界，只保留 2 点。
        let p0 = pos2(400.0, 300.0);
        let p3 = pos2(409.2, -420_000.0);
        let mid = (p3.x - p0.x) * 0.5;
        let c1 = pos2(p0.x + mid, p0.y);
        let c2 = pos2(p3.x - mid, p3.y);
        let full = full_bezier_points(p0, c1, c2, p3);
        let culled = bezier_points_culled(p0, c1, c2, p3, canvas, pad);
        assert_eq!(culled.len(), 2);
        assert_eq!(culled[..], full[..2]);

        // 两端点都在画布外但曲线穿过画布（左→右）：裁剪结果是完整采样的前缀，
        // 仍在画布（含描边余量）内的采样点都被保留；丢弃的尾部沿前进方向已越界。
        let p0 = pos2(-100.0, 320.0);
        let p3 = pos2(900.0, 280.0);
        let mid = (p3.x - p0.x) * 0.5;
        let c1 = pos2(p0.x + mid, p0.y);
        let c2 = pos2(p3.x - mid, p3.y);
        let full = full_bezier_points(p0, c1, c2, p3);
        let culled = bezier_points_culled(p0, c1, c2, p3, canvas, pad);
        assert!(culled.len() < full.len());
        assert_eq!(culled[..], full[..culled.len()]);
        let bounds = canvas.expand(pad);
        for pt in &full {
            if bounds.contains(*pt) {
                assert!(
                    culled.contains(pt),
                    "画布内的采样点 {pt:?} 不应被提前停止丢弃"
                );
            }
        }
        for pt in &full[culled.len()..] {
            assert!(pt.x > bounds.right(), "被丢弃的采样点 {pt:?} 应已越过画布");
        }
    }

    #[test]
    fn 缩略图网格去重槽位计算() {
        let inner = Rect::from_min_max(pos2(10.0, 20.0), pos2(170.0, 120.0));
        assert_eq!(
            minimap_grid_slot(pos2(10.0, 20.0), inner, 2.0, 80, 50),
            Some(0)
        );
        assert_eq!(
            minimap_grid_slot(pos2(11.9, 21.9), inner, 2.0, 80, 50),
            Some(0)
        );
        assert_eq!(
            minimap_grid_slot(pos2(12.0, 20.0), inner, 2.0, 80, 50),
            Some(1)
        );
        assert_eq!(
            minimap_grid_slot(pos2(10.0, 22.0), inner, 2.0, 80, 50),
            Some(80)
        );
        // 左/上越界及超出网格宽高时返回 None（调用方照常绘制，不做去重）。
        assert_eq!(minimap_grid_slot(pos2(9.9, 20.0), inner, 2.0, 80, 50), None);
        assert_eq!(
            minimap_grid_slot(pos2(10.0, 19.9), inner, 2.0, 80, 50),
            None
        );
        assert_eq!(
            minimap_grid_slot(pos2(170.0, 120.0), inner, 2.0, 80, 50),
            None
        );
        // 同一格子内的不同点映射到同一槽位。
        assert_eq!(
            minimap_grid_slot(pos2(100.0, 60.0), inner, 2.0, 80, 50),
            minimap_grid_slot(pos2(101.5, 61.5), inner, 2.0, 80, 50)
        );
        // 非法网格边长不做去重。
        assert_eq!(
            minimap_grid_slot(pos2(50.0, 50.0), inner, 0.0, 80, 50),
            None
        );
    }

    #[test]
    fn 缩略图跨帧缓存键覆盖布局区域与配色且形状去重稳定() {
        use crate::theme::{MapPalette, MapTheme};

        let (map, _) = sample_map();
        let lay = layout::layout(&map, &LayoutStyle::default(), fake_measure);
        let inner = Rect::from_min_max(pos2(10.0, 20.0), pos2(170.0, 120.0));
        let root_id = map.root.id;
        // T34：缩略图配色来自导图主题调色板（与界面深浅分离）；经典/打印调色板不同。
        let light_pal = LayoutStyle::default().map_palette();
        let dark_style = LayoutStyle {
            map_theme: MapTheme::Print,
            ..LayoutStyle::default()
        };
        let dark_pal = dark_style.map_palette();
        let light = light_pal.root_fill;
        let dark = dark_pal.root_fill;
        assert_ne!(light, dark);
        let key = |layout_rev: u64,
                   map_rev: u64,
                   node_count: usize,
                   bounds: Rect,
                   inner: Rect,
                   palette: &MapPalette| {
            MinimapCacheKey::new(
                layout_rev,
                None,
                map_rev,
                root_id,
                None,
                None,
                node_count,
                bounds,
                inner,
                palette.root_fill,
                palette.branch_colors.map(|c| c.to_array()),
            )
        };
        let base = key(1, 1, lay.boxes.len(), lay.bounds, inner, &light_pal);
        // 相同输入键稳定；布局/地图版本、节点数、布局边界、缩略图区域、根节点/分支配色任一变化都失效。
        assert_eq!(
            base,
            key(1, 1, lay.boxes.len(), lay.bounds, inner, &light_pal)
        );
        assert_ne!(
            base,
            key(2, 1, lay.boxes.len(), lay.bounds, inner, &light_pal)
        );
        assert_ne!(
            base,
            key(1, 2, lay.boxes.len(), lay.bounds, inner, &light_pal)
        );
        assert_ne!(
            base,
            key(1, 1, lay.boxes.len() + 1, lay.bounds, inner, &light_pal)
        );
        assert_ne!(
            base,
            key(
                1,
                1,
                lay.boxes.len(),
                lay.bounds.expand(1.0),
                inner,
                &light_pal
            )
        );
        assert_ne!(
            base,
            key(
                1,
                1,
                lay.boxes.len(),
                lay.bounds,
                inner.shrink(1.0),
                &light_pal
            )
        );
        assert_ne!(
            base,
            key(1, 1, lay.boxes.len(), lay.bounds, inner, &dark_pal)
        );
        // T34：仅某主分支颜色变化（根色/布局/区域相同）也必须使缩略图缓存失效。
        let mut alt_pal = light_pal.clone();
        alt_pal.branch_colors[0] = Color32::from_rgb(1, 2, 3);
        assert_ne!(
            base,
            key(1, 1, lay.boxes.len(), lay.bounds, inner, &alt_pal)
        );
        // T46/T47：视图投影身份（专注根/仅路径）变化也必须失效，即使布局版本/节点数相同。
        let projected = |focus: Option<NodeId>, path: Option<NodeId>| {
            MinimapCacheKey::new(
                1,
                None,
                1,
                root_id,
                focus,
                path,
                lay.boxes.len(),
                lay.bounds,
                inner,
                light,
                light_pal.branch_colors.map(|c| c.to_array()),
            )
        };
        let base_projected = projected(Some(root_id), None);
        assert_ne!(base, base_projected);
        assert_ne!(base_projected, projected(Some(root_id), Some(root_id)));
        assert_ne!(base_projected, projected(None, Some(root_id)));
        // 同一布局/区域/配色重复构建的形状完全一致（重建结果与缓存内容相同）。
        let shapes = build_minimap_node_shapes(&lay, root_id, &light_pal, inner);
        let again = build_minimap_node_shapes(&lay, root_id, &light_pal, inner);
        assert_eq!(shapes, again);
        assert!(!shapes.is_empty());
        assert!(
            shapes
                .iter()
                .any(|s| matches!(s, egui::Shape::Rect(rs) if rs.fill == light)),
            "根节点色块应使用导图主题根填充色"
        );
        // 切换导图主题只改变配色，形状数量不变。
        let dark_shapes = build_minimap_node_shapes(&lay, root_id, &dark_pal, inner);
        assert_eq!(shapes.len(), dark_shapes.len());
        assert_ne!(shapes, dark_shapes);

        // 宽树 2000 节点：网格去重后形状数受网格上限约束且远小于节点数。
        let mut wide = MindMap::with_root_text("根");
        for i in 0..2000 {
            wide.add_child(1, format!("节点 {i}"), None).unwrap();
        }
        let wlay = layout::layout(&wide, &LayoutStyle::default(), fake_measure);
        let grid_w = ((inner.width() / 2.0).ceil() as usize + 1).max(1);
        let grid_h = ((inner.height() / 2.0).ceil() as usize + 1).max(1);
        let wshapes = build_minimap_node_shapes(&wlay, wide.root.id, &light_pal, inner);
        assert!(wshapes.len() <= grid_w * grid_h);
        assert!(
            wshapes.len() < wlay.boxes.len(),
            "去重后形状数应远小于节点数：{} vs {}",
            wshapes.len(),
            wlay.boxes.len()
        );
    }

    /// 旧实现的全量落点扫描（逐节点 rect_to_screen + contains），用于对照。
    fn naive_drop_target(app: &FreemindApp, canvas: Rect, pos: Pos2) -> Option<DropTarget> {
        let drag_id = app.drag.as_ref()?.id;
        let drag_group = app.drag_group_for(drag_id);
        let root_id = app.map.root.id;
        let mut best: Option<(f32, NodeId, Rect)> = None;
        for (id, nb) in &app.layout.boxes {
            if *id == drag_id || drag_group.contains(id) {
                continue;
            }
            let scr = app.view.rect_to_screen(canvas, nb.rect);
            if scr.expand(4.0).contains(pos) {
                let area = scr.width() * scr.height();
                if best.map(|(a, _, _)| area < a).unwrap_or(true) {
                    best = Some((area, *id, scr));
                }
            }
        }
        let (_, target_id, scr) = best?;
        let zone = if target_id == root_id {
            if pos.x < scr.center().x {
                DropZone::RootLeft
            } else {
                DropZone::RootRight
            }
        } else {
            let rel_y = ((pos.y - scr.top()) / scr.height().max(1.0)).clamp(0.0, 1.0);
            if rel_y < 0.25 {
                DropZone::Before
            } else if rel_y > 0.75 {
                DropZone::After
            } else {
                DropZone::Into
            }
        };
        Some(DropTarget {
            node_id: target_id,
            zone,
        })
    }

    #[test]
    fn 拖拽落点与全量扫描一致且排除拖拽节点() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        let b = map.add_child(1, "乙", None).unwrap();
        let a1 = map.add_child(a, "甲一", None).unwrap();
        map.add_child(b, "乙一", None);
        let mut app = test_app(map);
        app.view = View {
            pan: vec2(-40.0, 25.0),
            zoom: 1.25,
        };
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 640.0));
        let root_id = app.map.root.id;
        app.drag = Some(Dragging {
            id: a,
            pointer: pos2(0.0, 0.0),
            copy: false,
        });
        let screen_of = |id: NodeId| {
            let nb = &app.layout.boxes[&id];
            app.view.rect_to_screen(canvas, nb.rect)
        };
        let b_rect = screen_of(b);
        let probes = [
            screen_of(root_id).center(),
            pos2(
                screen_of(root_id).left() + 4.0,
                screen_of(root_id).center().y,
            ),
            screen_of(a).center(),
            b_rect.center(),
            screen_of(a1).center(),
            pos2(b_rect.center().x, b_rect.top() + 1.0),
            pos2(b_rect.center().x, b_rect.bottom() - 1.0),
            pos2(5.0, 5.0),
            pos2(890.0, 630.0),
        ];
        for pos in probes {
            let got = app.drop_target_at(canvas, pos);
            let expected = naive_drop_target(&app, canvas, pos);
            assert_eq!(got, expected, "pos={pos:?}");
        }
        // 拖拽节点自身不作为落点（该点上没有其它节点覆盖）。
        let self_target = app.drop_target_at(canvas, screen_of(a).center());
        assert_ne!(self_target.map(|t| t.node_id), Some(a));
        // 根节点左/右侧分别给出 RootLeft / RootRight。
        let root_rect = screen_of(root_id);
        let left = app
            .drop_target_at(canvas, pos2(root_rect.left() + 1.0, root_rect.center().y))
            .unwrap();
        let right = app
            .drop_target_at(canvas, pos2(root_rect.right() - 1.0, root_rect.center().y))
            .unwrap();
        assert_eq!(left.zone, DropZone::RootLeft);
        assert_eq!(right.zone, DropZone::RootRight);
    }

    #[test]
    fn 框选起点命中检测与全量矩形判定一致() {
        let (map, _) = sample_map();
        let mut app = test_app(map);
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0));
        for (pan, zoom) in [
            (Vec2::ZERO, 1.0),
            (vec2(-120.0, 80.0), 1.5),
            (Vec2::ZERO, 0.2),
        ] {
            app.view = View { pan, zoom };
            let mut probes = vec![pos2(450.0, 300.0), pos2(3.0, 3.0), pos2(897.0, 597.0)];
            for nb in app.layout.boxes.values() {
                let scr = app.view.rect_to_screen(canvas, nb.rect);
                probes.push(scr.center());
                probes.push(scr.min + vec2(1.0, 1.0));
                probes.push(scr.max - vec2(1.0, 1.0));
            }
            for pos in probes {
                let expected = app
                    .layout
                    .boxes
                    .values()
                    .any(|nb| app.view.rect_to_screen(canvas, nb.rect).contains(pos));
                assert_eq!(
                    app.node_at_screen(canvas, pos),
                    expected,
                    "pan={pan:?} zoom={zoom} pos={pos:?}"
                );
            }
        }
    }

    #[test]
    fn 画布整帧渲染冒烟测试() {
        let (map, _) = sample_map();
        let mut app = test_app(map);
        // 首帧会真实走一次带 egui 字体测量的布局；第二帧走缓存布局与全部绘制路径
        // （树边批量提交、节点视口裁剪、箭头链接、缩略图去重、节点交互遍历）。
        let ctx = egui::Context::default();
        // 画布使用粗体字体族与节点字体族，测试上下文需要先安装字体定义。
        crate::text::install_fonts(&ctx);
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0))),
            ..Default::default()
        };
        let first = ctx.run(input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        assert!(!first.shapes.is_empty(), "首帧画布应产生绘制形状");
        let minimap_ptr = app.minimap_cache.as_ref().map(|c| c.shapes.as_ptr());
        assert!(
            minimap_ptr.is_some(),
            "首帧应建立缩略图节点色块缓存（默认显示缩略图）"
        );
        assert_eq!(
            app.layout_cache.measure_stats(),
            (0, app.map.visible_nodes() as u64),
            "首帧布局应全部未命中并填满测量缓存"
        );
        let second = ctx.run(input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        assert!(
            !second.shapes.is_empty(),
            "缓存布局帧画布应继续产生绘制形状"
        );
        assert!(
            app.layout.boxes.contains_key(&app.map.root.id),
            "根节点应在布局中"
        );
        // 两帧渲染后节点与选区状态不应被意外修改。
        assert_eq!(app.selected, Some(app.map.root.id));
        assert!(app.editing.is_none() && app.drag.is_none());
        assert_eq!(
            app.layout.boxes.len(),
            app.map.visible_nodes(),
            "布局应包含全部可见节点"
        );
        // 第二帧：布局未重算（统计不变），缩略图缓存直接复用上一帧构建的形状。
        assert_eq!(
            app.layout_cache.measure_stats(),
            (0, app.map.visible_nodes() as u64),
            "地图版本未变不应重新布局或重新测量"
        );
        assert_eq!(
            app.minimap_cache.as_ref().map(|c| c.shapes.as_ptr()),
            minimap_ptr,
            "布局/主题/区域未变时缩略图应复用缓存形状"
        );
    }

    /// 逐节点比较两份布局结果（用于画布真实测量路径与旧全量布局对照）。
    fn assert_layout_equal(expected: &Layout, got: &Layout, label: &str) {
        assert_eq!(expected.boxes.len(), got.boxes.len(), "{label}: 节点数不同");
        for (id, eb) in &expected.boxes {
            let gb = got
                .boxes
                .get(id)
                .unwrap_or_else(|| panic!("{label}: 缺少节点 {id}"));
            assert_eq!(eb.rect, gb.rect, "{label}: 节点 {id} 矩形不同");
            assert_eq!(eb.depth, gb.depth, "{label}: 节点 {id} depth 不同");
            assert_eq!(eb.side, gb.side, "{label}: 节点 {id} side 不同");
            assert_eq!(
                eb.hidden_children, gb.hidden_children,
                "{label}: 节点 {id} hidden_children 不同"
            );
            assert_eq!(eb.branch, gb.branch, "{label}: 节点 {id} branch 不同");
            assert_eq!(
                eb.subtree_bounds, gb.subtree_bounds,
                "{label}: 节点 {id} subtree_bounds 不同"
            );
        }
        assert_eq!(expected.bounds, got.bounds, "{label}: bounds 不同");
    }

    #[test]
    fn t69_画布重排在编辑后只重测变化节点并与旧全量布局一致() {
        use crate::app::Editing;

        let (map, _) = sample_map();
        let mut app = test_app(map);
        let ctx = Context::default();
        // T32：画布文字使用粗体/节点字体族，测试上下文需先安装字体定义。
        crate::text::install_fonts(&ctx);
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 820.0))),
            ..Default::default()
        };
        let frame = |app: &mut FreemindApp| {
            let _ = ctx.run(input(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
            });
        };
        let visible = app.map.visible_nodes() as u64;
        // 与 T32/T47 画布测量一致：节点级折行宽度 + measure_node_text（字体族/粗体），
        // 编辑中按编辑行数应用画布编辑高度规则。
        fn expected_layout(
            ctx: &Context,
            map: &MindMap,
            style: &LayoutStyle,
            editing: Option<(NodeId, usize)>,
        ) -> Layout {
            layout::layout(map, style, |n, font| {
                let wrap_w = style.node_wrap_width(n);
                let measured = text::measure_node_text(ctx, n, font, wrap_w);
                if let Some((id, lines)) = editing {
                    if id == n.id {
                        return vec2(
                            measured.x.max(80.0),
                            measured.y.max(font * 1.25 * lines as f32),
                        );
                    }
                }
                measured
            })
        }

        // 首帧：画布走真实 egui 字体测量布局，全部未命中；与旧全量布局逐位一致。
        frame(&mut app);
        assert_eq!(app.layout_cache.measure_stats(), (0, visible));
        let old = expected_layout(&ctx, &app.map, &app.style, None);
        assert_layout_equal(&old, &app.layout, "首帧");

        // 第二帧未改地图：不重算布局，测量统计不变。
        frame(&mut app);
        assert_eq!(app.layout_cache.measure_stats(), (0, visible));

        // 改一个节点文字并递增 map_rev（等价 touch）：只重测该节点，几何与旧实现一致。
        let target = app.map.root.children[0].id;
        app.map.find_mut(target).unwrap().text = "改过的节点文字".into();
        app.map_rev += 1;
        app.layout_cache.reset_measure_stats();
        frame(&mut app);
        assert_eq!(app.layout_cache.measure_stats(), (visible - 1, 1));
        let old = expected_layout(&ctx, &app.map, &app.style, None);
        assert_layout_equal(&old, &app.layout, "改文字后");

        // 进入内联编辑（缓冲区两行）：只重测被编辑节点，并按编辑规则测量高度。
        app.editing = Some(Editing {
            id: target,
            buf: "第一行\n第二行".into(),
            is_new: false,
            prev_dirty: false,
            just_opened: true,
            select_all_on_open: false,
        });
        app.layout_cache.reset_measure_stats();
        frame(&mut app);
        assert_eq!(app.layout_cache.measure_stats(), (visible - 1, 1));
        let old = expected_layout(&ctx, &app.map, &app.style, Some((target, 2)));
        assert_layout_equal(&old, &app.layout, "进入内联编辑");

        // 编辑缓冲区增为三行并触发重排（画布对编辑行数变化会递减 layout_rev）：只重测该节点。
        app.editing.as_mut().unwrap().buf = "第一行\n第二行\n第三行".into();
        app.layout_rev = app.layout_rev.wrapping_sub(1);
        app.layout_cache.reset_measure_stats();
        frame(&mut app);
        assert_eq!(app.layout_cache.measure_stats(), (visible - 1, 1));
        let old = expected_layout(&ctx, &app.map, &app.style, Some((target, 3)));
        assert_layout_equal(&old, &app.layout, "编辑增行");

        // T69+T71：字体定义/回退链版本变化（清空文字缓存或重装字体）必须触发重排、
        // 重测全部可见节点，并重建缩略图缓存；随后无变更帧恢复全部命中。
        app.editing = None;
        app.map_rev += 1;
        app.layout_cache.reset_measure_stats();
        frame(&mut app);
        assert_eq!(
            app.layout_cache.measure_stats(),
            (visible, 0),
            "退出编辑应复用此前非编辑尺寸缓存"
        );
        let old = expected_layout(&ctx, &app.map, &app.style, None);
        assert_layout_equal(&old, &app.layout, "退出编辑");
        app.layout_cache.reset_measure_stats();
        crate::text::clear_measure_cache(&ctx);
        frame(&mut app);
        assert_eq!(
            app.layout_cache.measure_stats(),
            (0, visible),
            "字体版本变化后应重测全部可见节点尺寸"
        );
        let old = expected_layout(&ctx, &app.map, &app.style, None);
        assert_layout_equal(&old, &app.layout, "字体版本变化后");
        let mini = app
            .minimap_cache
            .as_ref()
            .expect("字体版本变化后缩略图缓存应重建");
        assert_eq!(mini.cached_versions().3, visible as usize);
        assert_eq!(mini.cached_projection(), (None, None));
        // 再次强制走布局（内容仍相同）：新字体版本下的尺寸缓存应全部命中。
        app.layout_rev = app.layout_rev.wrapping_sub(1);
        app.layout_cache.reset_measure_stats();
        frame(&mut app);
        assert_eq!(app.layout_cache.measure_stats(), (visible, 0));
    }

    /// T32/T35：气泡/叉形/自定义边框虚线/各类云框/虚线点线连线在画布上可正常绘制。
    #[test]
    fn t32_t35_画布新样式渲染冒烟() {
        let (mut map, _) = sample_map();
        let root = map.root.id;
        {
            let n = map.find_mut(root).unwrap();
            n.style = Some("bubble".into());
            n.background = Some("#eef2ff".into());
            n.border_color = Some("#ff0000".into());
            n.border_width = Some(2.5);
            n.border_dash = Some("DASHES".into());
            n.padding_x = Some(18.0);
            n.padding_y = Some(8.0);
            n.max_width = Some(160.0);
            n.cloud = Some("#60a5fa".into());
            n.cloud_shape = Some("STAR".into());
        }
        let fork = map.add_child(root, "叉形节点", None).unwrap();
        {
            let n = map.find_mut(fork).unwrap();
            n.style = Some("fork".into());
            n.font = Some(crate::model::NodeFont {
                name: Some("Microsoft YaHei".into()),
                size: Some(16.0),
                bold: false,
                italic: true,
            });
            n.border_color = Some("#16a34a".into());
            n.border_width = Some(2.0);
            n.border_dash = Some("DISTANT_DOTS".into());
            n.cloud = Some("#fbbf24".into());
            n.cloud_shape = Some("ROUND_RECT".into());
        }
        let dashed = map.add_child(root, "虚线直线节点", None).unwrap();
        map.find_mut(dashed).unwrap().edge = Some(crate::model::EdgeStyle {
            color: Some("#ff0000".into()),
            style: Some("linear".into()),
            width: Some(3.0),
            dash: Some("DASHES".into()),
        });
        let elbow = map.add_child(root, "点线折线节点", None).unwrap();
        map.find_mut(elbow).unwrap().edge = Some(crate::model::EdgeStyle {
            color: Some("#2e86ab".into()),
            style: Some("horizontal".into()),
            width: Some(2.0),
            dash: Some("DISTANT_DOTS".into()),
        });
        let hidden = map.add_child(root, "隐藏连线节点", None).unwrap();
        map.find_mut(hidden).unwrap().edge = Some(crate::model::EdgeStyle {
            color: Some("#123456".into()),
            style: Some("hide_edge".into()),
            width: None,
            dash: None,
        });
        let unknown = map.add_child(root, "未知样式节点", None).unwrap();
        {
            let n = map.find_mut(unknown).unwrap();
            n.style = Some("flower".into());
            n.cloud = Some("#a78bfa".into());
            n.cloud_shape = Some("HEXAGON".into());
            n.edge = Some(crate::model::EdgeStyle {
                color: Some("#abcdef".into()),
                style: Some("weird_style".into()),
                width: Some(2.0),
                dash: Some("zigzag".into()),
            });
            n.icons = vec!["Mail".into(), "unknown-icon-x".into(), "full-1".into()];
        }
        let mut app = test_app(map);
        let ctx = egui::Context::default();
        crate::text::install_fonts(&ctx);
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1100.0, 800.0))),
            ..Default::default()
        };
        let first = ctx.run(input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        assert!(!first.shapes.is_empty(), "含新样式的首帧画布应产生绘制形状");
        let second = ctx.run(input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        assert!(!second.shapes.is_empty(), "缓存布局帧应继续绘制");
        // 布局已考虑节点内边距：根节点宽度大于纯文字宽度 + 2*18
        let nb = app.layout.boxes.get(&root).unwrap();
        assert!(nb.rect.width() >= 18.0 * 2.0 + 1.0);
        assert_eq!(
            app.map.find(unknown).unwrap().style.as_deref(),
            Some("flower")
        );
    }

    #[test]
    fn 双指捏合缩放平移并抑制单指交互() {
        let (map, _) = sample_map();
        let mut app = test_app(map);
        let ctx = egui::Context::default();
        crate::text::install_fonts(&ctx);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0));
        let raw = |time: f64, events: Vec<egui::Event>| egui::RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            focused: true,
            events,
            ..Default::default()
        };
        let touch = |id: u64, phase: egui::TouchPhase, pos: Pos2| egui::Event::Touch {
            device_id: egui::TouchDeviceId(7),
            id: egui::TouchId(id),
            phase,
            pos,
            force: None,
        };
        let render = |ctx: &egui::Context, app: &mut FreemindApp| {
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        };

        let pointer_button = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };

        // 预热一帧完成布局，取画布中心作为双指中心。
        let _ = ctx.run(raw(0.0, Vec::new()), |ctx| render(ctx, &mut app));
        let zoom_before = app.view.zoom;
        let c = app.canvas.center();
        let start = [c + vec2(-50.0, 0.0), c + vec2(50.0, 0.0)];
        let open = [c + vec2(-100.0, 0.0), c + vec2(100.0, 0.0)];
        let pan_shift = vec2(20.0, 0.0);
        let pan_pos = [open[0] + pan_shift, open[1] + pan_shift];

        // 首指落下；像 egui-winit 一样把首个触点模拟成主指针按下。
        let _ = ctx.run(
            raw(
                1.0,
                vec![
                    touch(1, egui::TouchPhase::Start, start[0]),
                    egui::Event::PointerMoved(start[0]),
                    pointer_button(start[0], true),
                ],
            ),
            |ctx| render(ctx, &mut app),
        );
        assert!(!app.touch_gesture_suppress, "单指不应进入双指手势抑制");
        // 第二指落下：egui 从下一帧开始报告多点触控手势；画布进入单指交互抑制。
        let _ = ctx.run(
            raw(1.05, vec![touch(2, egui::TouchPhase::Start, start[1])]),
            |ctx| render(ctx, &mut app),
        );
        assert!(app.touch_gesture_suppress, "双指落下后应进入单指交互抑制");
        // 两指距离 100 -> 200：应放大 2 倍；模拟的首指指针移动不得额外平移画布。
        let _ = ctx.run(
            raw(
                1.1,
                vec![
                    touch(1, egui::TouchPhase::Move, open[0]),
                    touch(2, egui::TouchPhase::Move, open[1]),
                    egui::Event::PointerMoved(open[0]),
                ],
            ),
            |ctx| render(ctx, &mut app),
        );
        assert!(
            (app.view.zoom - zoom_before * 2.0).abs() < 1e-3,
            "双指张开的缩放倍率应生效：before={zoom_before} after={}",
            app.view.zoom
        );
        assert!(
            app.view.pan.length() < 1e-3,
            "手势期间不得被首要触点拖动平移：pan={:?}",
            app.view.pan
        );
        // 两指同向移动：保持倍率并平移视图。
        let pan_before = app.view.pan;
        let _ = ctx.run(
            raw(
                1.2,
                vec![
                    touch(1, egui::TouchPhase::Move, pan_pos[0]),
                    touch(2, egui::TouchPhase::Move, pan_pos[1]),
                    egui::Event::PointerMoved(pan_pos[0]),
                ],
            ),
            |ctx| render(ctx, &mut app),
        );
        assert!(
            (app.view.pan - pan_before - pan_shift).length() < 1e-3,
            "双指平移应移动画布：pan_before={pan_before:?} pan_after={:?}",
            app.view.pan
        );
        // 抬起所有触点后解除抑制。
        let _ = ctx.run(
            raw(
                1.3,
                vec![
                    touch(1, egui::TouchPhase::End, pan_pos[0]),
                    touch(2, egui::TouchPhase::End, pan_pos[1]),
                    egui::Event::PointerMoved(pan_pos[0]),
                    pointer_button(pan_pos[0], false),
                    egui::Event::PointerGone,
                ],
            ),
            |ctx| render(ctx, &mut app),
        );
        assert!(
            !app.touch_gesture_suppress,
            "所有触点抬起后应解除单指交互抑制"
        );
    }

    /// T71：内联编辑中 IME 组合/候选确认帧的 Enter/Esc 不得提交或取消节点；
    /// 普通 Enter 仍提交节点，IME 事件不改变原文。
    #[test]
    fn t71_内联编辑输入法候选确认不误提交或取消() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "旧", None).unwrap();
        let mut app = test_app(map);
        let ctx = egui::Context::default();
        // T32 起根/一级节点默认使用加粗命名族，测试上下文需先注册字体族回退。
        crate::text::install_fonts(&ctx);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0));
        let raw = |time: f64, events: Vec<egui::Event>| egui::RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            focused: true,
            events,
            ..Default::default()
        };
        let render = |ctx: &egui::Context, app: &mut FreemindApp| {
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        };
        let key = |key: Key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        // 预热布局，然后选中并进入内联编辑（首帧 just_opened 只请求焦点）。
        let _ = ctx.run(raw(0.0, Vec::new()), |ctx| render(ctx, &mut app));
        app.select_only(a);
        app.start_edit(a, false, app.dirty);
        let _ = ctx.run(raw(1.0, Vec::new()), |ctx| render(ctx, &mut app));
        assert!(app.editing.is_some());

        // 输入法组合中按 Enter（确认候选）：仅由 TextEdit 处理 IME，不能提交节点。
        let _ = ctx.run(
            raw(
                2.0,
                vec![
                    egui::Event::Ime(egui::ImeEvent::Preedit("hou".into())),
                    key(Key::Enter),
                ],
            ),
            |ctx| render(ctx, &mut app),
        );
        assert!(
            app.editing.is_some(),
            "IME 候选确认的 Enter 不得提交节点编辑"
        );
        assert_eq!(app.map.find(a).unwrap().text, "旧");
        assert!(app.undo.is_empty(), "候选确认不应产生撤销记录或提交修改");

        // 组合中按 Esc（取消候选）：不得取消节点编辑。
        let _ = ctx.run(
            raw(
                3.0,
                vec![
                    egui::Event::Ime(egui::ImeEvent::Preedit("hou".into())),
                    key(Key::Escape),
                ],
            ),
            |ctx| render(ctx, &mut app),
        );
        assert!(
            app.editing.is_some(),
            "IME 组合中的 Esc 仅取消候选，不得取消节点编辑"
        );

        // 非 IME 帧的 Enter 恢复原有提交行为。
        let _ = ctx.run(raw(4.0, vec![key(Key::Enter)]), |ctx| render(ctx, &mut app));
        assert!(app.editing.is_none(), "普通 Enter 应提交节点编辑");
        assert_eq!(app.map.find(a).unwrap().text, "旧");
    }

    /// T71：125% / 150% / 200% 缩放下节点命中检测与直接键入输入一致准确。
    #[test]
    fn t71_缩放125_150_200下命中与输入准确() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "项目", None).unwrap();
        let _b = map.add_child(1, "任务", None).unwrap();
        let _a1 = map.add_child(a, "子项", None).unwrap();
        let mut app = test_app(map);
        let ctx = egui::Context::default();
        crate::text::install_fonts(&ctx);
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 640.0));
        let raw = |time: f64, events: Vec<egui::Event>| egui::RawInput {
            screen_rect: Some(canvas),
            time: Some(time),
            focused: true,
            events,
            ..Default::default()
        };
        let render = |ctx: &egui::Context, app: &mut FreemindApp| {
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        };
        // 真实字体测量首帧布局。
        let _ = ctx.run(raw(0.0, Vec::new()), |ctx| render(ctx, &mut app));
        for (index, zoom) in [1.25f32, 1.5, 2.0].into_iter().enumerate() {
            app.view = View {
                pan: vec2(-40.0 + index as f32 * 25.0, 25.0),
                zoom,
            };
            // 所有可见节点的中心与四角内缩点均应命中；外扩一点不命中。
            for nb in app.layout.boxes.values() {
                let scr = app.view.rect_to_screen(canvas, nb.rect);
                let probes = [
                    scr.center(),
                    scr.min + vec2(1.5, 1.5),
                    scr.max - vec2(1.5, 1.5),
                    pos2(scr.center().x, scr.top() + 1.5),
                ];
                for pos in probes {
                    assert!(
                        app.node_at_screen(canvas, pos),
                        "zoom={zoom} 节点内点应命中：pos={pos:?}"
                    );
                }
                let outside = [
                    pos2(scr.left() - 2.0, scr.center().y),
                    pos2(scr.right() + 2.0, scr.center().y),
                    pos2(scr.center().x, scr.top() - 2.0),
                    pos2(scr.center().x, scr.bottom() + 2.0),
                ];
                for pos in outside {
                    let expected = app
                        .layout
                        .boxes
                        .values()
                        .any(|other| app.view.rect_to_screen(canvas, other.rect).contains(pos));
                    assert_eq!(
                        app.node_at_screen(canvas, pos),
                        expected,
                        "zoom={zoom} 节点外点与全量命中应一致：pos={pos:?}"
                    );
                }
            }
            // 直接键入在当前缩放下准确追加到主选节点缓冲，不写原文直到提交/取消。
            app.select_only(a);
            app.editing = None;
            let _ = ctx.run(
                raw(1.0 + index as f64, vec![egui::Event::Text("中".into())]),
                |ctx| render(ctx, &mut app),
            );
            let ed = app.editing.as_ref().expect("直接键入应进入编辑");
            assert_eq!(ed.id, a);
            assert_eq!(ed.buf, "项目中", "zoom={zoom} 输入字符应准确追加入口");
            app.cancel_edit(&ctx);
            assert_eq!(app.map.find(a).unwrap().text, "项目");
        }
    }

    #[test]
    fn t39_箭头几何形状控制点与方向() {
        use crate::model::{parse_inclination, ArrowLink};
        let src = Rect::from_min_size(pos2(100.0, 100.0), vec2(80.0, 40.0));
        let dst = Rect::from_min_size(pos2(400.0, 220.0), vec2(80.0, 40.0));
        let link = ArrowLink::default();
        let g = arrow_geometry(&link, src, dst, 1.0);
        assert!(g.cubic);
        assert_eq!(g.p0, src.center());
        assert_eq!(g.p3, dst.center());
        // 默认曲线沿用旧版弯曲控制点（由二次转三次）
        assert!((g.c1 - g.p0).length() > 1.0);
        assert!((g.c2 - g.p3).length() > 1.0);
        // 直线：cubic=false，控制点退化为端点
        let line = ArrowLink {
            extra_attrs: vec![("SHAPE".into(), "LINE".into())],
            ..Default::default()
        };
        let gl = arrow_geometry(&line, src, dst, 1.0);
        assert!(!gl.cubic);
        assert_eq!((gl.p0, gl.p3), (src.center(), dst.center()));
        // FLOW：水平控制点（大小写不敏感）
        let flow = ArrowLink {
            extra_attrs: vec![("SHAPE".into(), "flow".into())],
            ..Default::default()
        };
        let gf = arrow_geometry(&flow, src, dst, 1.0);
        assert!(gf.cubic);
        assert_eq!(gf.c1.y, gf.p0.y);
        assert_eq!(gf.c2.y, gf.p3.y);
        assert_eq!(gf.c1.x, gf.p0.x + (gf.p3.x - gf.p0.x) * 0.45);
        // 倾斜控制点：端点 + 向量 × 缩放
        let incl = ArrowLink {
            extra_attrs: vec![
                ("STARTINCLINATION".into(), "50;10;".into()),
                ("ENDINCLINATION".into(), "-20;-5;".into()),
            ],
            ..Default::default()
        };
        let gi = arrow_geometry(&incl, src, dst, 2.0);
        assert_eq!(gi.c1, gi.p0 + vec2(100.0, 20.0));
        assert_eq!(gi.c2, gi.p3 + vec2(-40.0, -10.0));
        let gi1 = arrow_geometry(&incl, src, dst, 1.0);
        assert_eq!(gi1.c1, gi1.p0 + vec2(50.0, 10.0));
        // 非法倾斜文本不影响几何（按默认曲线），原属性另行保留
        let bad = ArrowLink {
            extra_attrs: vec![("STARTINCLINATION".into(), "oops".into())],
            ..Default::default()
        };
        let gb = arrow_geometry(&bad, src, dst, 1.0);
        assert!((gb.c1 - g.c1).length() < 1e-3);
        // 方向：缺省仅终点箭头；显式设置两端/无箭头
        assert!(!link.start_arrow_visible() && link.end_arrow_visible());
        let backward = ArrowLink {
            start_arrow: Some("Default".into()),
            end_arrow: Some("None".into()),
            ..Default::default()
        };
        assert!(backward.start_arrow_visible() && !backward.end_arrow_visible());
        let both = ArrowLink {
            start_arrow: Some("Default".into()),
            end_arrow: Some("Default".into()),
            ..Default::default()
        };
        assert!(both.start_arrow_visible() && both.end_arrow_visible());
        assert_eq!(parse_inclination("50;10;"), Some((50.0, 10.0)));
    }

    #[test]
    fn t39_箭头目标折叠后恢复且属性不丢失() {
        use crate::model::{ArrowLink, NodeId};
        // 根 -> A（带箭头指向 T）；根 -> C(folded) -> T
        let mut map = MindMap::with_root_text("根");
        let root = map.root.id;
        let a = map.add_child(root, "A", None).unwrap();
        let c = map.add_child(root, "C", None).unwrap();
        let t = map.add_child(c, "T", None).unwrap();
        map.find_mut(c).unwrap().folded = true;
        map.find_mut(a).unwrap().file_id = Some("ID_A".into());
        map.find_mut(t).unwrap().file_id = Some("ID_T".into());
        map.find_mut(a).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_T".into(),
            target: Some(t),
            start_arrow: Some("Default".into()),
            end_arrow: Some("None".into()),
            color: Some("#0ea5e9".into()),
            extra_attrs: vec![
                ("ID".into(), "Arrow_ID_fold".into()),
                ("SHAPE".into(), "FLOW".into()),
                ("STARTINCLINATION".into(), "12;34;".into()),
                ("ENDINCLINATION".into(), "-56;-78;".into()),
                ("CUSTOM".into(), "keep".into()),
            ],
        });
        let mut app = test_app(map);
        let ctx = egui::Context::default();
        // T32：画布文字使用自定义粗体族，渲染测试需先安装字体。
        crate::text::install_fonts(&ctx);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0));
        let input = || egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let render = |app: &mut FreemindApp, ctx: &egui::Context| {
            ctx.run(input(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
            })
        };
        // 折叠时目标节点不在布局中，箭头不绘制但数据完整保留
        let _ = render(&mut app, &ctx);
        assert!(app.layout.boxes.contains_key(&a));
        assert!(
            !app.layout.boxes.contains_key(&t),
            "折叠后目标不应出现在布局中"
        );
        let check_attrs = |app: &FreemindApp| {
            let arrow = &app.map.find(a).unwrap().arrowlinks[0];
            assert_eq!(arrow.destination, "ID_T");
            assert_eq!(arrow.target, Some(t));
            assert_eq!(arrow.color.as_deref(), Some("#0ea5e9"));
            assert_eq!(arrow.shape(), Some("FLOW"));
            assert_eq!(arrow.start_inclination(), Some((12.0, 34.0)));
            assert_eq!(arrow.end_inclination(), Some((-56.0, -78.0)));
            assert_eq!(arrow.extra_value("ID"), Some("Arrow_ID_fold"));
            assert_eq!(arrow.extra_value("CUSTOM"), Some("keep"));
            assert_eq!(arrow.start_arrow.as_deref(), Some("Default"));
            assert_eq!(arrow.end_arrow.as_deref(), Some("None"));
        };
        check_attrs(&app);
        // 展开：目标重新进入布局，箭头属性不变（恢复显示）
        app.map.find_mut(c).unwrap().folded = false;
        app.map_rev += 1;
        let _ = render(&mut app, &ctx);
        assert!(
            app.layout.boxes.contains_key(&t),
            "展开后目标应重新进入布局"
        );
        check_attrs(&app);
        // 折叠回去再次渲染也不丢属性
        app.map.find_mut(c).unwrap().folded = true;
        app.map_rev += 1;
        let _ = render(&mut app, &ctx);
        assert!(!app.layout.boxes.contains_key(&t));
        check_attrs(&app);
        // 多种形状/颜色/双向箭头整帧渲染冒烟
        let root_id: NodeId = app.map.root.id;
        let b = app.map.add_child(root_id, "B", None).unwrap();
        app.map.find_mut(a).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_T".into(),
            target: Some(t),
            start_arrow: Some("Default".into()),
            end_arrow: Some("Default".into()),
            color: Some("#ff0000".into()),
            extra_attrs: vec![("SHAPE".into(), "LINE".into())],
        });
        app.map.find_mut(b).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_A".into(),
            target: Some(a),
            start_arrow: Some("None".into()),
            end_arrow: Some("Default".into()),
            color: Some("#00ff00".into()),
            extra_attrs: vec![("SHAPE".into(), "FLOW".into())],
        });
        app.map_rev += 1;
        let out = render(&mut app, &ctx);
        assert!(!out.shapes.is_empty());
    }

    /// N-03：带属性表的画布整帧渲染冒烟（仅可见模式与隐藏模式），并核对布局中的属性表矩形。
    #[test]
    fn n03_属性表画布渲染冒烟() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        map.find_mut(1).unwrap().attributes = vec![("负责人".into(), "甲".into())];
        map.find_mut(a).unwrap().attributes = vec![
            ("优先级".into(), "高".into()),
            ("隐藏项".into(), "保密".into()),
        ];
        map.attribute_registry.ensure_entry("优先级").visible = true;
        map.attribute_registry.show_attributes = "selected".into();
        let mut app = test_app(map);
        let ctx = egui::Context::default();
        crate::text::install_fonts(&ctx);
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0))),
            ..Default::default()
        };
        let out = ctx.run(input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        assert!(!out.shapes.is_empty());
        // 根节点没有可见属性（负责人未标记可见）；甲只显示“优先级”，仍有属性表占位
        assert!(app.layout.boxes[&1].attr_rect.is_none());
        let a_attr = app.layout.boxes[&a].attr_rect.expect("甲应有可见属性表");
        assert!((a_attr.top() - app.layout.boxes[&a].rect.bottom()).abs() < 0.01);

        // 切换为隐藏：下一帧属性表与布局占位一并消失
        app.set_attribute_view_mode("hide", &ctx);
        let out = ctx.run(input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.canvas_ui(ui, ctx));
        });
        assert!(!out.shapes.is_empty());
        assert!(app.layout.boxes[&a].attr_rect.is_none());
        assert!(app.layout.boxes[&1].attr_rect.is_none());
    }

    /// E-01：右键菜单的图标/云框/分支方向动作在明确多选时批量作用于选区，
    /// 右键未选中节点只作用于目标；一次撤销，主选与选区保留。
    #[test]
    fn e01_右键图标云框分支批量应用而选区外节点不变() {
        let ctx = Context::default();
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "A", None).unwrap();
        let b = map.add_child(1, "B", None).unwrap();
        let c = map.add_child(1, "C", None).unwrap();
        {
            let n = map.find_mut(a).unwrap();
            n.cloud = Some("#60a5fa".into());
            n.cloud_shape = Some("STAR".into());
        }
        let mut app = test_app(map);
        app.select_only(a);
        app.toggle_select_node(b); // 主选 B，选区 [B, A]
        assert_eq!(app.selected_ids(), vec![b, a]);

        // ToggleIcon：A/B 均缺 star → 两者都添加；未选中的 C 不变；一条撤销
        let undo0 = app.undo.len();
        app.apply_context_action(ContextAction::ToggleIcon(b, "star".into()), &ctx);
        assert_eq!(app.undo.len(), undo0 + 1);
        assert_eq!(app.map.find(a).unwrap().icons, vec!["star".to_string()]);
        assert_eq!(app.map.find(b).unwrap().icons, vec!["star".to_string()]);
        assert!(app.map.find(c).unwrap().icons.is_empty());
        assert_eq!(app.selected_ids(), vec![b, a]);
        assert!(app.status.contains("2"), "{}", app.status);

        // ClearIcons：清空 A/B 图标；C 不变；一条撤销
        let undo1 = app.undo.len();
        app.apply_context_action(ContextAction::ClearIcons(b), &ctx);
        assert_eq!(app.undo.len(), undo1 + 1);
        assert!(app.map.find(a).unwrap().icons.is_empty());
        assert!(app.map.find(b).unwrap().icons.is_empty());
        assert!(app.map.find(c).unwrap().icons.is_empty());
        assert_eq!(app.selected_ids(), vec![b, a]);

        // ToggleCloud（点击 B 无云框）：混合状态只为缺少云框的 B 添加默认云框，
        // 保留 A 原有蓝色星云框；C 不变；一条撤销
        let undo2 = app.undo.len();
        app.apply_context_action(ContextAction::ToggleCloud(b), &ctx);
        assert_eq!(app.undo.len(), undo2 + 1);
        assert_eq!(app.map.find(a).unwrap().cloud.as_deref(), Some("#60a5fa"));
        assert_eq!(
            app.map.find(a).unwrap().cloud_shape.as_deref(),
            Some("STAR")
        );
        assert_eq!(app.map.find(b).unwrap().cloud.as_deref(), Some(""));
        assert!(app.map.find(c).unwrap().cloud.is_none());
        assert!(app.status.contains("1"), "{}", app.status);

        // ToggleCloud（点击 B 已有云框）：选区统一关闭云框与形状；C 不变；一条撤销
        let undo3 = app.undo.len();
        app.apply_context_action(ContextAction::ToggleCloud(b), &ctx);
        assert_eq!(app.undo.len(), undo3 + 1);
        assert!(app.map.find(a).unwrap().cloud.is_none());
        assert!(app.map.find(a).unwrap().cloud_shape.is_none());
        assert!(app.map.find(b).unwrap().cloud.is_none());
        assert!(app.map.find(c).unwrap().cloud.is_none());

        // 右键未选中的 C：只对 C 生效，不改变原选区 A/B 与主选 B
        let undo4 = app.undo.len();
        app.apply_context_action(ContextAction::ToggleCloud(c), &ctx);
        assert_eq!(app.undo.len(), undo4 + 1);
        assert_eq!(app.map.find(c).unwrap().cloud.as_deref(), Some(""));
        assert!(app.map.find(a).unwrap().cloud.is_none());
        assert!(app.map.find(b).unwrap().cloud.is_none());
        assert_eq!(app.selected, Some(b));
        assert_eq!(app.selected_ids(), vec![b, a]);

        // SetSide：点击选中的 B（一级）→ A/B 同为一级均设为左侧；未选中的 C 不变；一条撤销
        let undo5 = app.undo.len();
        app.apply_context_action(ContextAction::SetSide(b, "left"), &ctx);
        assert_eq!(app.undo.len(), undo5 + 1);
        assert_eq!(app.map.find(a).unwrap().position.as_deref(), Some("left"));
        assert_eq!(app.map.find(b).unwrap().position.as_deref(), Some("left"));
        assert_eq!(app.map.find(c).unwrap().position, None);
        assert_eq!(app.selected_ids(), vec![b, a]);
        assert!(app.status.contains("2"), "{}", app.status);
        app.do_undo(&ctx);
        assert_eq!(app.map.find(a).unwrap().position, None);
        assert_eq!(app.map.find(b).unwrap().position, None);
    }
}
