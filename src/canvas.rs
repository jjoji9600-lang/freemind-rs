//! 画布绘制、命中测试、三区拖拽、右键菜单、内联编辑、箭头连线拾取与缩略图（Minimap）。

use crate::app::{Dragging, DropTarget, DropZone, FreemindApp};
use crate::icons;
use crate::layout::{self, NodeBox, Side};
use crate::model::{Node, NodeId};
use crate::text;
use crate::theme;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, Context, FontId, Id, Key, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui,
};

impl FreemindApp {
    pub(crate) fn canvas_ui(&mut self, ui: &mut Ui, ctx: &Context) {
        let rect = ui.available_rect_before_wrap();
        self.canvas = rect;

        self.handle_shortcuts(ctx);

        // 布局：内容或编辑状态变化时才重新计算
        let editing_id = self.editing.as_ref().map(|e| e.id);
        let editing_lines = self
            .editing
            .as_ref()
            .map(|e| e.buf.split('\n').count().max(1))
            .unwrap_or(1);
        if self.layout_rev != self.map_rev || self.layout_editing != editing_id {
            let max_w = self.style.max_text_w;
            let base_dir = self
                .file_path
                .as_ref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf());
            let l = layout::layout(&self.map, &self.style, |n, font| {
                if Some(n.id) == editing_id {
                    let measured = text::measure_text(ctx, &n.text, font, max_w);
                    vec2(
                        measured.x.max(140.0),
                        measured.y.max(font * 1.25 * editing_lines as f32),
                    )
                } else if n.rich_html.is_some() {
                    // 富文本节点：按渲染结果测量（含图片），拿不到内容时回退纯文本
                    let m = crate::rich::measure_node(ctx, n, font, max_w, base_dir.as_deref());
                    if m.y > 0.0 {
                        m
                    } else {
                        text::measure_text(ctx, &n.text, font, max_w)
                    }
                } else {
                    text::measure_text(ctx, &n.text, font, max_w)
                }
            });
            self.layout = l;
            self.layout_rev = self.map_rev;
            self.layout_editing = editing_id;
            self.cached_total_nodes = self.map.total_nodes();
            self.cached_visible_nodes = self.map.visible_nodes();
        }

        if self.fit_pending {
            self.fit_view(rect);
            self.fit_pending = false;
        }
        if let Some(id) = self.center_node_pending.take() {
            self.center_on_node(id);
        }
        if let Some(id) = self.ensure_visible_pending.take() {
            self.ensure_node_visible(id, rect);
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, self.prefs.theme.canvas_bg());

        // 计算缩略图区域（用于阻止主画布抢占缩略图交互）
        let minimap_rect = if self.prefs.show_minimap
            && !self.png_need_frame
            && rect.width() > 360.0
            && rect.height() > 260.0
        {
            Some(Rect::from_min_size(
                pos2(rect.right() - 188.0, rect.bottom() - 128.0),
                vec2(176.0, 116.0),
            ))
        } else {
            None
        };
        let pointer_in_minimap = minimap_rect
            .zip(ctx.input(|i| i.pointer.hover_pos()))
            .map(|(mr, p)| mr.contains(p))
            .unwrap_or(false);

        // 背景交互：点击空白取消选择/取消连线模式、拖动平移
        let bg = ui.interact(rect, Id::new("mindmap_canvas"), Sense::click_and_drag());
        if bg.clicked() && !pointer_in_minimap {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            if self.linking_from.take().is_some() {
                self.set_status(ctx, "已取消创建箭头链接");
            }
            self.selected = None;
        }
        if bg.dragged() && !pointer_in_minimap {
            self.view.pan += bg.drag_delta();
        }
        // 中键拖动平移（在画布内）
        if ctx.input(|i| i.pointer.middle_down()) {
            if let Some(p) = ctx.input(|i| i.pointer.hover_pos()) {
                if rect.contains(p) && !pointer_in_minimap {
                    self.view.pan += ctx.input(|i| i.pointer.delta());
                }
            }
        }
        // 滚轮缩放（围绕鼠标位置）
        if let Some(p) = ctx.input(|i| i.pointer.hover_pos()) {
            if rect.contains(p) && !pointer_in_minimap && !ctx.input(|i| i.modifiers.command) {
                let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.1 {
                    self.zoom_at(p, rect, scroll);
                }
            }
        }

        // 节点交互 + 右键上下文菜单
        let mut clicked_node = None;
        let mut dbl_node = None;
        let mut drag_start = None;
        let mut fold_toggle = None;
        let mut hovered_node = None;
        let mut context_action: Option<ContextAction> = None;
        let is_linking = self.linking_from.is_some();

        {
            let view = self.view;
            let root_id = self.map.root.id;
            for (id, nb) in &self.layout.boxes {
                if Some(*id) == editing_id {
                    continue;
                }
                let scr = view.rect_to_screen(rect, nb.rect);
                if !scr.intersects(rect) {
                    continue;
                }
                let resp = ui.interact(scr, Id::new(("node", *id)), Sense::click_and_drag());
                if resp.hovered() {
                    hovered_node = Some(*id);
                }
                if resp.clicked() {
                    clicked_node = Some(*id);
                }
                if resp.double_clicked() && !is_linking {
                    dbl_node = Some(*id);
                }
                if resp.drag_started() && !is_linking {
                    drag_start = Some((
                        *id,
                        ctx.input(|i| i.pointer.interact_pos())
                            .unwrap_or(scr.center()),
                    ));
                }

                // 节点右键上下文菜单
                let nid = *id;
                let is_root = nid == root_id;
                let is_l1 = nb.depth == 1;
                let node_has_link = self
                    .map
                    .find(nid)
                    .and_then(|n| n.link.as_deref())
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
                let node_has_cloud = self.map.find(nid).and_then(|n| n.cloud.as_ref()).is_some();
                let node_icons = self
                    .map
                    .find(nid)
                    .map(|n| n.icons.clone())
                    .unwrap_or_default();
                let node_has_rich = self
                    .map
                    .find(nid)
                    .map(|n| n.rich_html.is_some())
                    .unwrap_or(false);
                resp.context_menu(|ui| {
                    if ui.button("＋ 添加子节点 (Tab)").clicked() {
                        context_action = Some(ContextAction::AddChild(nid));
                        ui.close_menu();
                    }
                    if !is_root && ui.button("＋ 添加兄弟节点 (Enter)").clicked() {
                        context_action = Some(ContextAction::AddSibling(nid));
                        ui.close_menu();
                    }
                    if ui.button("重命名 (F2)").clicked() {
                        context_action = Some(ContextAction::Rename(nid));
                        ui.close_menu();
                    }
                    if ui.button("编辑富文本…").clicked() {
                        context_action = Some(ContextAction::EditRich(nid));
                        ui.close_menu();
                    }
                    if node_has_rich && ui.button("转为纯文本").clicked() {
                        context_action = Some(ContextAction::ConvertPlain(nid));
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("复制子树 (Ctrl+C)").clicked() {
                        context_action = Some(ContextAction::Copy(nid));
                        ui.close_menu();
                    }
                    if !is_root && ui.button("剪切子树 (Ctrl+X)").clicked() {
                        context_action = Some(ContextAction::Cut(nid));
                        ui.close_menu();
                    }
                    if ui.button("粘贴为子节点 (Ctrl+V)").clicked() {
                        context_action = Some(ContextAction::Paste(nid));
                        ui.close_menu();
                    }
                    if !is_root {
                        ui.separator();
                        if ui.button("上移 (Alt+↑)").clicked() {
                            context_action = Some(ContextAction::MoveUp(nid));
                            ui.close_menu();
                        }
                        if ui.button("下移 (Alt+↓)").clicked() {
                            context_action = Some(ContextAction::MoveDown(nid));
                            ui.close_menu();
                        }
                    }
                    if is_l1 {
                        ui.separator();
                        if ui.button("移到左侧分支").clicked() {
                            context_action = Some(ContextAction::SetSide(nid, "left"));
                            ui.close_menu();
                        }
                        if ui.button("移到右侧分支").clicked() {
                            context_action = Some(ContextAction::SetSide(nid, "right"));
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button("编辑备注与链接 (Ctrl+E)").clicked() {
                        context_action = Some(ContextAction::EditNote(nid));
                        ui.close_menu();
                    }
                    if node_has_link && ui.button("打开节点链接 (Ctrl+Enter)").clicked() {
                        context_action = Some(ContextAction::OpenLink(nid));
                        ui.close_menu();
                    }
                    if ui.button("连接到另一节点（箭头）…").clicked() {
                        context_action = Some(ContextAction::StartArrowLink(nid));
                        ui.close_menu();
                    }
                    ui.menu_button("快速配色", |ui| {
                        for (label, hex) in theme::PRESET_COLORS {
                            if ui.button(*label).clicked() {
                                context_action = Some(ContextAction::SetBg(nid, Some(*hex)));
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button("恢复默认颜色").clicked() {
                            context_action = Some(ContextAction::SetBg(nid, None));
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("图标", |ui| {
                        ui.set_max_width(300.0);
                        ui.label(egui::RichText::new("常用").small());
                        if let Some(code) =
                            crate::ui::icon_row_ui(ui, icons::COMMON, &node_icons, 24.0)
                        {
                            context_action = Some(ContextAction::ToggleIcon(nid, code));
                            ui.close_menu();
                        }
                        ui.separator();
                        if let Some(code) = crate::ui::icon_palette_ui(ui, &node_icons, 24.0) {
                            context_action = Some(ContextAction::ToggleIcon(nid, code));
                            ui.close_menu();
                        }
                    });
                    if !node_icons.is_empty() && ui.button("清除节点图标").clicked() {
                        context_action = Some(ContextAction::ClearIcons(nid));
                        ui.close_menu();
                    }
                    if ui
                        .button(if node_has_cloud {
                            "移除云框"
                        } else {
                            "添加云框"
                        })
                        .clicked()
                    {
                        context_action = Some(ContextAction::ToggleCloud(nid));
                        ui.close_menu();
                    }
                    if ui.button("打开样式属性面板").clicked() {
                        context_action = Some(ContextAction::OpenInspector(nid));
                        ui.close_menu();
                    }
                    if !is_root {
                        ui.separator();
                        if ui.button("删除节点 (Delete)").clicked() {
                            context_action = Some(ContextAction::Delete(nid));
                            ui.close_menu();
                        }
                    }
                });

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

        // 执行右键菜单动作
        if let Some(action) = context_action {
            self.apply_context_action(action, ctx);
        }

        if let Some(id) = clicked_node {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            if let Some(from) = self.linking_from.take() {
                self.add_arrowlink(from, id, ctx);
            }
            self.selected = Some(id);
        }
        if let Some(id) = dbl_node {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.selected = Some(id);
            self.edit_node(id, ctx);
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
                self.drop_target = self.drop_target_at(rect, p);
            }
            if ctx.input(|i| i.pointer.any_released()) {
                self.finish_drag(ctx);
            }
        }

        // 绘制（沿树递归，O(N) 复杂度）
        self.paint_edges(&painter, rect);
        self.paint_nodes_rec(&painter, &self.map.root, rect, editing_id);
        self.paint_arrowlinks(&painter, rect);
        if let Some(drop) = self.drop_target {
            self.paint_drop_indicator(&painter, rect, drop);
        }
        if let Some(from_id) = self.linking_from {
            self.paint_linking_preview(&painter, ctx, rect, from_id);
        }
        if editing_id.is_some() {
            self.paint_editor(ui, ctx, rect);
        }
        if self.drag.is_some() {
            self.paint_drag_ghost(&painter);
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
                            Id::new(("node_tip", id)),
                            |ui| {
                                ui.set_max_width(360.0);
                                if let Some(l) = link {
                                    ui.colored_label(theme::LINK_BADGE, format!("链接：{l}"));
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

        // 右下角缩略图（Minimap）：PNG 截图帧不绘制
        if let Some(mr) = minimap_rect {
            self.paint_minimap(ui, &painter, rect, mr);
        }

        // 截图（导出 PNG）：在完成布局与 fit 的这一帧请求，下一帧拿到图像
        if self.png_need_frame {
            self.png_need_frame = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            ctx.request_repaint();
        }
    }

    /// 命中检测拖拽的三区落点（根节点区分左/右，普通节点区分上插入/子节点/下插入）。
    fn drop_target_at(&self, canvas: Rect, pos: Pos2) -> Option<DropTarget> {
        let drag_id = self.drag.as_ref()?.id;
        let root_id = self.map.root.id;
        let mut best: Option<(f32, NodeId, Rect)> = None;
        for (id, nb) in &self.layout.boxes {
            if *id == drag_id {
                continue;
            }
            let scr = self.view.rect_to_screen(canvas, nb.rect);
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

    fn apply_context_action(&mut self, action: ContextAction, ctx: &Context) {
        match action {
            ContextAction::AddChild(id) => {
                self.selected = Some(id);
                self.add_child_node(ctx);
            }
            ContextAction::AddSibling(id) => {
                self.selected = Some(id);
                self.add_sibling_node(ctx);
            }
            ContextAction::Rename(id) => {
                self.edit_node(id, ctx);
            }
            ContextAction::Copy(id) => {
                self.selected = Some(id);
                self.copy_selected(ctx);
            }
            ContextAction::Cut(id) => {
                self.selected = Some(id);
                self.cut_selected(ctx);
            }
            ContextAction::Paste(id) => {
                self.selected = Some(id);
                self.paste_into_selected(ctx, None);
            }
            ContextAction::MoveUp(id) => {
                self.selected = Some(id);
                self.move_selected_sibling(ctx, -1);
            }
            ContextAction::MoveDown(id) => {
                self.selected = Some(id);
                self.move_selected_sibling(ctx, 1);
            }
            ContextAction::SetSide(id, side) => {
                self.set_branch_side(id, side, ctx);
            }
            ContextAction::EditNote(id) => {
                self.selected = Some(id);
                self.open_note_editor(ctx);
            }
            ContextAction::EditRich(id) => {
                self.selected = Some(id);
                self.open_rich_editor(id, ctx);
            }
            ContextAction::ConvertPlain(id) => {
                self.selected = Some(id);
                self.convert_rich_to_plain(id, ctx);
            }
            ContextAction::OpenLink(id) => {
                self.selected = Some(id);
                self.open_link(ctx);
            }
            ContextAction::StartArrowLink(id) => {
                self.selected = Some(id);
                self.linking_from = Some(id);
                self.set_status(ctx, "请点击目标节点创建箭头链接（Esc 取消）");
            }
            ContextAction::SetBg(id, hex) => {
                self.set_node_background(id, hex, ctx);
            }
            ContextAction::ToggleIcon(id, icon) => {
                self.toggle_node_icon(id, icon, ctx);
            }
            ContextAction::ClearIcons(id) => {
                self.clear_node_icons(id, ctx);
            }
            ContextAction::ToggleCloud(id) => {
                let has = self.map.find(id).and_then(|n| n.cloud.as_ref()).is_some();
                let next = if has { None } else { Some(String::new()) };
                self.set_node_cloud(id, next, ctx);
            }
            ContextAction::OpenInspector(id) => {
                self.selected = Some(id);
                self.prefs.show_inspector = true;
                self.prefs.save();
            }
            ContextAction::Delete(id) => {
                self.selected = Some(id);
                self.delete_selected(ctx);
            }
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
                let color = theme::edge_color_for(c, cb.branch);
                let width = (theme::edge_width_for(c) * zoom).max(1.0);
                let stroke = Stroke::new(width, color);
                if theme::edge_is_linear(c) {
                    painter.line_segment([p1, p2], stroke);
                } else {
                    let mid = (p2.x - p1.x).abs() * 0.5;
                    let s = if cb.side == Side::Left { -1.0 } else { 1.0 };
                    let c1 = pos2(p1.x + s * mid, p1.y);
                    let c2 = pos2(p2.x - s * mid, p2.y);
                    paint_bezier(painter, p1, c1, c2, p2, stroke);
                }
            }
        });
    }

    /// 递归绘制所有可见节点（O(N) 复杂度，同时做视口裁剪）。
    fn paint_nodes_rec(
        &self,
        painter: &egui::Painter,
        node: &Node,
        canvas: Rect,
        editing_id: Option<NodeId>,
    ) {
        let Some(nb) = self.layout.boxes.get(&node.id) else {
            return;
        };
        let scr = self.view.rect_to_screen(canvas, nb.rect);
        if scr.expand(24.0).intersects(canvas) {
            self.paint_node(painter, node, nb, canvas, Some(node.id) == editing_id);
        }
        if node.folded {
            return;
        }
        for c in &node.children {
            self.paint_nodes_rec(painter, c, canvas, editing_id);
        }
    }

    /// 绘制可见节点之间的箭头链接（`<arrowlink>`）。
    fn paint_arrowlinks(&self, painter: &egui::Painter, canvas: Rect) {
        let z = self.view.zoom;
        self.map.for_each(|node| {
            let Some(src) = self.layout.boxes.get(&node.id) else {
                return;
            };
            for a in &node.arrowlinks {
                let Some(dst) = a.target.and_then(|t| self.layout.boxes.get(&t)) else {
                    continue;
                };
                let p1 = self.view.to_screen(canvas, src.rect.center());
                let p2 = self.view.to_screen(canvas, dst.rect.center());
                let diff = p2 - p1;
                let len = diff.length().max(1.0);
                let bend = (len * 0.18).clamp(24.0 * z, 90.0 * z);
                let ctrl = pos2(
                    (p1.x + p2.x) * 0.5 - (diff.y / len) * bend,
                    (p1.y + p2.y) * 0.5 + (diff.x / len) * bend,
                );
                let color = a
                    .color
                    .as_deref()
                    .and_then(theme::parse_hex)
                    .unwrap_or(theme::DEFAULT_ARROW);
                let stroke = Stroke::new((1.5 * z).max(1.0), theme::with_alpha(color, 210));
                paint_quad_dashed(painter, p1, ctrl, p2, stroke);

                let tangent = (p2 - ctrl).normalized();
                let head = (8.0 * z).max(5.0);
                let wing = (4.5 * z).max(3.0);
                let perp = vec2(-tangent.y, tangent.x);
                let a1 = p2 - tangent * head + perp * wing;
                let a2 = p2 - tangent * head - perp * wing;
                painter.add(egui::Shape::convex_polygon(
                    vec![p2, a1, a2],
                    color,
                    Stroke::NONE,
                ));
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
        match drop.zone {
            DropZone::Into => {
                painter.rect_stroke(
                    rect.expand(3.0),
                    8.0,
                    Stroke::new(2.5_f32, color),
                    StrokeKind::Outside,
                );
            }
            DropZone::Before => {
                let y = rect.top() - 4.0;
                painter.line_segment(
                    [pos2(rect.left(), y), pos2(rect.right(), y)],
                    Stroke::new(3.0_f32, color),
                );
                painter.circle_filled(pos2(rect.left(), y), 4.0, color);
            }
            DropZone::After => {
                let y = rect.bottom() + 4.0;
                painter.line_segment(
                    [pos2(rect.left(), y), pos2(rect.right(), y)],
                    Stroke::new(3.0_f32, color),
                );
                painter.circle_filled(pos2(rect.left(), y), 4.0, color);
            }
            DropZone::RootLeft => {
                let x = rect.left() - 6.0;
                painter.line_segment(
                    [pos2(x, rect.top()), pos2(x, rect.bottom())],
                    Stroke::new(4.0_f32, color),
                );
            }
            DropZone::RootRight => {
                let x = rect.right() + 6.0;
                painter.line_segment(
                    [pos2(x, rect.top()), pos2(x, rect.bottom())],
                    Stroke::new(4.0_f32, color),
                );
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
    ) {
        let rect = self.view.rect_to_screen(canvas, nb.rect);
        let z = self.view.zoom;
        let vis = theme::node_visual_themed(node, nb.branch, nb.depth, self.prefs.theme);

        // 云框（在节点下层，兼容无 COLOR 属性的 <cloud/>）
        if let Some(cloud_raw) = node.cloud.as_deref() {
            let cloud = theme::cloud_color(cloud_raw);
            let r = rect.expand(6.0 * z);
            painter.rect_filled(r, (14.0 * z).max(4.0), theme::with_alpha(cloud, 36));
            painter.rect_stroke(
                r,
                (14.0 * z).max(4.0),
                Stroke::new((1.5 * z).max(1.0), theme::with_alpha(cloud, 170)),
                StrokeKind::Inside,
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
        let icon_r = (7.0 * z).max(2.0);
        for (i, icon) in node.icons.iter().enumerate() {
            let cx = rect.left() + (self.style.pad_x + i as f32 * self.style.icon_w + 7.0) * z;
            icons::paint(painter, pos2(cx, rect.center().y), icon_r * 2.0, icon);
        }

        // 折叠标记
        if nb.hidden_children > 0 {
            let c = if nb.side == Side::Left {
                pos2(rect.left() - 9.0 * z, rect.center().y)
            } else {
                pos2(rect.right() + 9.0 * z, rect.center().y)
            };
            let r = (8.0 * z).max(4.0);
            let fill = if self.prefs.theme.is_dark() {
                Color32::from_rgb(0x1F, 0x24, 0x30)
            } else {
                Color32::WHITE
            };
            painter.circle_filled(c, r, fill);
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

        // 文字（支持自动折行；统一位于图标右侧，避免左侧分支重叠）
        if !editing {
            let font_size = quantize(self.style.node_font_size(node, nb.depth) * z);
            let wrap_w = self
                .style
                .max_text_w
                .map(|w| (w * z).max(24.0))
                .unwrap_or(f32::INFINITY);
            let icon_gap = if node.icons.is_empty() { 0.0 } else { 3.0 * z };
            let icons_w = self.style.icons_width(node.icons.len()) * z + icon_gap;
            let pad = self.style.pad_x * z;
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
                let font = FontId::proportional(font_size);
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
            let mut bx = rect.right() - (self.style.pad_x + 5.0) * z;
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
        let node_ref = self.map.find(id);
        let base_font = node_ref
            .map(|n| self.style.node_font_size(n, nb.depth))
            .unwrap_or_else(|| self.style.font_size(nb.depth));
        let font_size = quantize(base_font * self.view.zoom).max(8.0);
        let text_color = node_ref
            .map(|n| theme::node_visual_themed(n, nb.branch, nb.depth, self.prefs.theme).text)
            .unwrap_or(theme::TEXT_DARK);

        let enter_without_shift =
            !just_opened && ctx.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
        let esc_pressed = !just_opened && ctx.input(|i| i.key_pressed(Key::Escape));

        if esc_pressed {
            self.cancel_edit(ctx);
            return;
        }

        let lines = buf.split('\n').count().max(1);
        let min_h = (lines as f32 * font_size * 1.4 + 6.0).max(rect.height());
        let edit_rect =
            Rect::from_center_size(rect.center(), vec2((rect.width() - 8.0).max(80.0), min_h));
        let resp = ui.put(
            edit_rect,
            egui::TextEdit::multiline(&mut buf)
                .frame(false)
                .desired_width(edit_rect.width())
                .desired_rows(lines)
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

        // Enter（不带 Shift）确认：先让 TextEdit 处理完本帧的输入事件再提交，
        // 避免同一帧里“刚输入的字符 + Enter”时丢掉最后的字符（提交时会去掉末尾换行）。
        if enter_without_shift {
            if let Some(e) = self.editing.as_mut() {
                e.buf = buf;
            }
            self.commit_edit(ctx);
            return;
        }

        if resp.lost_focus() {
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
        let vis = theme::node_visual_themed(node, nb.branch, nb.depth, self.prefs.theme);
        painter.rect_filled(
            r,
            (6.0 * self.view.zoom).max(2.0),
            theme::with_alpha(vis.fill, 180),
        );
        painter.rect_stroke(
            r,
            (6.0 * self.view.zoom).max(2.0),
            Stroke::new(2.0_f32, theme::DROP_TARGET),
            StrokeKind::Outside,
        );
        let font = FontId::proportional(
            quantize(self.style.node_font_size(node, nb.depth) * self.view.zoom).max(8.0),
        );
        let wrap_w = self
            .style
            .max_text_w
            .map(|w| (w * self.view.zoom).max(24.0))
            .unwrap_or(f32::INFINITY);
        let galley = painter.layout(node.text.clone(), font, vis.text, wrap_w);
        painter.galley(r.center() - galley.size() / 2.0, galley, vis.text);
    }

    /// 右下角缩略图（Minimap）：显示全图节点分布与当前视口范围，支持点击/拖动定位。
    fn paint_minimap(&mut self, ui: &mut Ui, painter: &egui::Painter, canvas: Rect, mr: Rect) {
        let b = self.layout.bounds;
        if !b.is_finite() || b.width() < 1.0 || b.height() < 1.0 {
            return;
        }

        let (bg, border) = if self.prefs.theme.is_dark() {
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

        // 画节点色块
        for (id, nb) in &self.layout.boxes {
            let r = Rect::from_min_max(to_mini(nb.rect.min), to_mini(nb.rect.max));
            let r = Rect::from_center_size(r.center(), r.size().max(vec2(3.0, 2.0)));
            let c = if *id == self.map.root.id {
                self.prefs.theme.root_fill()
            } else {
                theme::branch_color(nb.branch)
            };
            painter.rect_filled(r, 1.0, c);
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

        // 点击或拖动缩略图，直接平移主画布到对应世界坐标
        let resp = ui.interact(mr, Id::new("mindmap_minimap"), Sense::click_and_drag());
        if resp.clicked() || resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let target_world = world_b.center() + (pos - inner.center()) / scale;
                self.view.pan = -(target_world.to_vec2() * self.view.zoom);
            }
        }
    }
}

/// 右键上下文菜单动作。
enum ContextAction {
    AddChild(NodeId),
    AddSibling(NodeId),
    Rename(NodeId),
    Copy(NodeId),
    Cut(NodeId),
    Paste(NodeId),
    MoveUp(NodeId),
    MoveDown(NodeId),
    SetSide(NodeId, &'static str),
    EditNote(NodeId),
    EditRich(NodeId),
    ConvertPlain(NodeId),
    OpenLink(NodeId),
    StartArrowLink(NodeId),
    SetBg(NodeId, Option<&'static str>),
    ToggleIcon(NodeId, &'static str),
    ClearIcons(NodeId),
    ToggleCloud(NodeId),
    OpenInspector(NodeId),
    Delete(NodeId),
}

/// 字体大小量化到 0.5，减少字体图集条目。
fn quantize(size: f32) -> f32 {
    (size * 2.0).round() / 2.0
}

/// 采样三次贝塞尔曲线并绘制。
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
