//! 左侧大纲面板、专注条与独占大纲编辑。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 左侧大纲面板
    // -----------------------------------------------------------------------

    /// 获取大纲展开行（必要时按 `map_rev`/投影身份/根节点重建缓存），返回行数组与稳定行宽估计。
    ///
    /// T46/T47：侧栏大纲展示当前显示图（专注临时根/仅路径投影；无投影时为完整地图），
    /// 只展开可见节点：折叠节点自身保留、后代不展开，T23 过滤隐藏子树跳过。行数据跨帧复用，
    /// 地图或投影变化时整表重建一次；每帧渲染交给 `ScrollArea::show_rows` 做视口虚拟化。
    pub(in crate::ui) fn outline_rows(&mut self) -> (Arc<Vec<OutlineRow>>, f32) {
        let root_id = self
            .view_projection
            .as_ref()
            .map(|m| m.root.id)
            .unwrap_or(self.map.root.id);
        let stale = !matches!(
            &self.outline_cache,
            Some(cache)
                if cache.map_rev == self.map_rev
                    && cache.root_id == root_id
                    && cache.focus_root == self.focus_root
                    && cache.path_only == self.path_only
        );
        if stale {
            let mut rows = if self.layout_rev == self.map_rev {
                Vec::with_capacity(self.cached_visible_nodes)
            } else {
                Vec::new()
            };
            let display_root = self
                .view_projection
                .as_ref()
                .map(|m| &m.root)
                .unwrap_or(&self.map.root);
            collect_outline_rows(display_root, 0, &mut rows);
            // 估算最大行宽：缩进 + 折叠按钮/占位点 + 标签（与默认字号一致的宽松估计）。
            // 仅用于稳定横向滚动范围，不参与命中测试或导出。
            let max_row_width = outline_max_row_width(&rows);
            self.outline_cache = Some(OutlineCache {
                map_rev: self.map_rev,
                focus_root: self.focus_root,
                path_only: self.path_only,
                root_id,
                rows: Arc::new(rows),
                max_row_width,
            });
        }
        match &self.outline_cache {
            Some(cache) => (Arc::clone(&cache.rows), cache.max_row_width),
            None => (Arc::new(Vec::new()), 0.0),
        }
    }

    /// 独占大纲编辑列表的可见行缓存（T48/T49）：始终基于完整地图（与 `outline_visible_ids`
    /// 的全图语义一致；专注/仅路径投影只影响画布与侧栏大纲，不改变编辑列表范围）。
    /// 复用 `outline_cache`，缓存键包含投影身份 None/None 与根节点，与投影态侧栏缓存互不覆盖。
    pub(in crate::ui) fn outline_editor_rows(&mut self) -> Arc<Vec<OutlineRow>> {
        let root_id = self.map.root.id;
        let stale = !matches!(
            &self.outline_cache,
            Some(cache)
                if cache.map_rev == self.map_rev
                    && cache.root_id == root_id
                    && cache.focus_root.is_none()
                    && cache.path_only.is_none()
        );
        if stale {
            let capacity = if self.layout_rev == self.map_rev {
                self.cached_visible_nodes
            } else {
                0
            };
            let mut rows = Vec::with_capacity(capacity);
            collect_outline_rows(&self.map.root, 0, &mut rows);
            let max_row_width = outline_max_row_width(&rows);
            self.outline_cache = Some(OutlineCache {
                map_rev: self.map_rev,
                focus_root: None,
                path_only: None,
                root_id,
                rows: Arc::new(rows),
                max_row_width,
            });
        }
        Arc::clone(&self.outline_cache.as_ref().unwrap().rows)
    }

    pub(crate) fn outline_panel(&mut self, ctx: &Context) {
        let mut outline_click: Option<(NodeId, bool, bool)> = None;
        let mut toggle_fold_id: Option<NodeId> = None;
        let selected_ids = self.selected_ids();
        let muted = self.prefs.theme.text_muted();
        // T69：行列表按投影身份/地图版本/根节点缓存；每帧只渲染视口内的可见行。
        let (rows, max_row_width) = self.outline_rows();

        egui::SidePanel::left("outline_panel")
            .resizable(true)
            .default_width(230.0)
            .min_width(160.0)
            .max_width(420.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(crate::i18n::trc("大纲视图"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button("×")
                            .on_hover_text(crate::i18n::trc("关闭大纲面板"))
                            .clicked()
                        {
                            self.prefs.show_outline = false;
                            self.prefs.save();
                        }
                    });
                });
                ui.separator();
                if rows.is_empty() {
                    return;
                }
                // 固定行高：折叠按钮/可点选标签/占位点的最大自然高度，所有行等高，
                // 虚拟滚动按行号定位才与实际绘制位置一致。
                let row_height = (ui.text_style_height(&egui::TextStyle::Button)
                    + 2.0 * ui.spacing().button_padding.y)
                    .max(ui.text_style_height(&egui::TextStyle::Body))
                    .max(ui.spacing().interact_size.y);
                let row_width = max_row_width.max(ui.available_width());
                egui::ScrollArea::both().id_salt("outline_rows").show_rows(
                    ui,
                    row_height,
                    rows.len(),
                    |ui, row_range| {
                        for i in row_range {
                            let row = &rows[i];
                            #[cfg(test)]
                            OUTLINE_RENDERED_ROWS.with(|c| c.set(c.get() + 1));
                            ui.allocate_ui_with_layout(
                                Vec2::new(row_width, row_height),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    // 标签不换行：超长内容横向扩展（保留 ScrollArea::both 的
                                    // 横向滚动），避免多行文本撑高行导致虚拟滚动错位。
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                    // 交互高度与行高一致，使可点选标签的自然高度 = row_height。
                                    ui.spacing_mut().interact_size.y = row_height;
                                    ui.add_space(row.depth as f32 * 14.0);
                                    if row.has_children {
                                        let arrow = if row.folded { "▸" } else { "▾" };
                                        if ui.small_button(arrow).clicked() {
                                            toggle_fold_id = Some(row.id);
                                        }
                                    } else {
                                        ui.label(egui::RichText::new("·").color(muted));
                                    }
                                    let is_sel = selected_ids.contains(&row.id);
                                    if ui.selectable_label(is_sel, &row.label).clicked() {
                                        let mods = ui.input(|i| i.modifiers);
                                        outline_click = Some((row.id, mods.command, mods.shift));
                                    }
                                },
                            );
                        }
                    },
                );
            });

        if let Some(id) = toggle_fold_id {
            self.select_only(id);
            self.toggle_fold(ctx);
        }
        if let Some((id, command, shift)) = outline_click {
            if command {
                self.toggle_select_node(id);
            } else if shift {
                self.select_range_to(id);
            } else {
                self.jump_to_node(id);
            }
        }
    }

    /// 专注模式面包屑与“上级/全图/退出”工具条（T47）。
    pub(crate) fn focus_bar(&mut self, ctx: &Context) {
        let Some(current) = self.focus_root else {
            return;
        };
        let crumbs = self.focus_breadcrumb();
        let mut jump: Option<NodeId> = None;
        let mut action: Option<&'static str> = None;
        egui::TopBottomPanel::top("focus_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong(crate::i18n::trc("专注："));
                for (i, (id, text)) in crumbs.iter().enumerate() {
                    if i > 0 {
                        ui.label("›");
                    }
                    let first = text.lines().next().unwrap_or("").trim();
                    let label = if first.is_empty() {
                        crate::i18n::trc("（空节点）").to_string()
                    } else if first.chars().count() > 12 {
                        let mut s: String = first.chars().take(12).collect();
                        s.push('…');
                        s
                    } else {
                        first.to_string()
                    };
                    if ui
                        .selectable_label(*id == current, label)
                        .on_hover_text(if text.trim().is_empty() {
                            crate::i18n::trc("（空节点）").to_string()
                        } else {
                            text.clone()
                        })
                        .clicked()
                        && *id != current
                    {
                        jump = Some(*id);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::i18n::trc("退出专注 (Esc)")).clicked() {
                        action = Some("exit");
                    }
                    if ui.button(crate::i18n::trc("全图")).clicked() {
                        action = Some("all");
                    }
                    let can_parent = self.map.parent_of(current).is_some();
                    if ui
                        .add_enabled(can_parent, egui::Button::new(crate::i18n::trc("上级")))
                        .on_hover_text(crate::i18n::trc("临时根上移到父节点；父节点为根时退出专注"))
                        .clicked()
                    {
                        action = Some("parent");
                    }
                });
            });
        });
        if let Some(id) = jump {
            self.focus_jump(id, ctx);
        }
        match action {
            Some("exit") | Some("all") => self.exit_focus(ctx),
            Some("parent") => self.focus_to_parent(ctx),
            _ => {}
        }
    }

    /// 独占大纲编辑界面（T48/T49）：行内改名、Enter 新增、Tab/Shift+Tab 升降级、
    /// 多行粘贴、拖动排序、与画布同步的多选/折叠/撤销栈，以及批量备注。
    pub(crate) fn outline_editor_ui(&mut self, ui: &mut Ui, ctx: &Context) {
        let muted = self.prefs.theme.text_muted();

        // --- 1) 编辑中拦截 Enter/Tab/Shift+Tab/Esc，避免 TextEdit 自行处理 ---
        let editing_id_at_start = self.editing.as_ref().map(|e| e.id);
        let mut key_enter = false;
        let mut key_tab: i8 = 0; // 1 = Tab 降一级，-1 = Shift+Tab 升一级
        let mut key_esc = false;
        if editing_id_at_start.is_some() {
            let ime_active =
                ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))));
            if !ime_active {
                let (enter, tab, backtab, esc) = ctx.input(|i| {
                    (
                        i.key_pressed(Key::Enter)
                            && !i.modifiers.shift
                            && !i.modifiers.command
                            && !i.modifiers.alt,
                        i.key_pressed(Key::Tab)
                            && !i.modifiers.shift
                            && !i.modifiers.command
                            && !i.modifiers.alt,
                        i.key_pressed(Key::Tab)
                            && i.modifiers.shift
                            && !i.modifiers.command
                            && !i.modifiers.alt,
                        i.key_pressed(Key::Escape),
                    )
                });
                if enter {
                    ctx.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, Key::Enter);
                    });
                    key_enter = true;
                }
                if tab || backtab {
                    ctx.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, Key::Tab);
                        i.consume_key(egui::Modifiers::SHIFT, Key::Tab);
                    });
                    key_tab = if tab { 1 } else { -1 };
                }
                if esc {
                    ctx.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, Key::Escape);
                    });
                    key_esc = true;
                }
            }
        }

        // --- 2) 非编辑状态下的多行粘贴、键盘动作 ---
        let not_editing = self.editing.is_none();
        let keyboard_free = !ctx.wants_keyboard_input();
        let paste_text = if not_editing && keyboard_free {
            ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Paste(s) => Some(s.clone()),
                    _ => None,
                })
            })
        } else {
            None
        };
        if paste_text.is_some() {
            ctx.input_mut(|i| {
                i.events.retain(|e| !matches!(e, egui::Event::Paste(_)));
            });
        }
        let mut plain_enter = false;
        let mut plain_f2 = false;
        let mut plain_delete = false;
        let mut plain_esc = false;
        let mut ctrl_z = false;
        let mut ctrl_y = false;
        let mut ctrl_a = false;
        let mut ctrl_c = false;
        let mut ctrl_x = false;
        let mut ctrl_d = false;
        if not_editing && keyboard_free {
            ctx.input(|i| {
                let ctrl = i.modifiers.command;
                let shift = i.modifiers.shift;
                if !ctrl && !i.modifiers.alt {
                    if i.key_pressed(Key::Enter) && !shift {
                        plain_enter = true;
                    }
                    if i.key_pressed(Key::F2) {
                        plain_f2 = true;
                    }
                    if i.key_pressed(Key::Delete) {
                        plain_delete = true;
                    }
                    if i.key_pressed(Key::Escape) {
                        plain_esc = true;
                    }
                }
                if ctrl {
                    if i.key_pressed(Key::Z) {
                        if shift {
                            ctrl_y = true;
                        } else {
                            ctrl_z = true;
                        }
                    }
                    if i.key_pressed(Key::Y) {
                        ctrl_y = true;
                    }
                    if i.key_pressed(Key::A) && !shift {
                        ctrl_a = true;
                    }
                    if i.key_pressed(Key::C) && !shift {
                        ctrl_c = true;
                    }
                    if i.key_pressed(Key::X) && !shift {
                        ctrl_x = true;
                    }
                    if i.key_pressed(Key::D) && !shift {
                        ctrl_d = true;
                    }
                }
            });
        }

        // --- 3) 标题与批量操作工具条 ---
        let mut back_to_canvas = false;
        let mut toggle_batch_note = false;
        let mut apply_note = false;
        ui.horizontal(|ui| {
            ui.strong(crate::i18n::trc("独占大纲编辑"));
            if ui
                .button(crate::i18n::trc("返回画布 (Esc)"))
                .on_hover_text(crate::i18n::trc("回到画布；画布 Tab 仍添加子节点"))
                .clicked()
            {
                back_to_canvas = true;
            }
            ui.label(
                egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                    "双击/F2 改名 · Enter 新增 · Tab 降级 / Shift+Tab 升级 · 多行粘贴 · 拖动行排序",
                )))
                .color(muted)
                .small(),
            );
            if self.filter.active {
                ui.label(
                    egui::RichText::new(crate::ui_fmt!(
                        "已按条件过滤（{} 个匹配隐藏其余）",
                        self.filter.matches.len()
                    ))
                    .color(Color32::from_rgb(0xd9, 0x77, 0x06))
                    .small(),
                );
            }
        });
        let selected_ids = self.selected_ids();
        let selected_count = selected_ids.len();
        ui.horizontal(|ui| {
            if self.prefs.read_only {
                ui.label(
                    egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                        "只读模式：只能查看/选择，不能改名或改备注",
                    )))
                    .color(Color32::from_rgb(0xd9, 0x77, 0x06)),
                );
            }
            ui.label(crate::ui_fmt!("已选 {selected_count} 个节点"));
            if ui
                .selectable_label(self.outline_batch_note_open, crate::i18n::trc("批量备注…"))
                .on_hover_text(crate::i18n::trc(crate::i18n::trc(
                    "为当前选中的全部节点设置同一备注（一次撤销）",
                )))
                .clicked()
            {
                toggle_batch_note = true;
            }
            if self.outline_batch_note_open {
                if ui
                    .button(crate::ui_fmt!("应用备注到 {selected_count} 个节点"))
                    .clicked()
                {
                    apply_note = true;
                }
                if ui.small_button(crate::i18n::trc("清空")).clicked() {
                    self.outline_batch_note.clear();
                }
            }
        });
        if self.outline_batch_note_open {
            ui.add(
                egui::TextEdit::multiline(&mut self.outline_batch_note)
                    .id(egui::Id::new("outline_batch_note"))
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text(crate::i18n::trc("备注文本；留空后应用会清除所选节点备注…")),
            );
        }
        ui.separator();

        // --- 4) 行列表（与画布共用折叠状态与选区；T69：缓存可见行，只渲染视口内行） ---
        let rows = self.outline_editor_rows();
        let editing_id = self.editing.as_ref().map(|e| e.id);
        let editing_just_opened = self
            .editing
            .as_ref()
            .map(|e| e.just_opened)
            .unwrap_or(false);
        let pending_focus = self.outline_pending_focus;
        let mut edit_buf = self.editing.as_ref().map(|e| e.buf.clone());
        let mut clicked: Option<(NodeId, bool, bool)> = None;
        let mut double_clicked: Option<NodeId> = None;
        let mut fold_clicked: Option<NodeId> = None;
        let mut lost_focus: Option<NodeId> = None;
        let mut requested_focus = false;
        let mut row_rects: Vec<(NodeId, egui::Rect)> = Vec::new();
        // 固定行高与侧栏一致：按钮/标签/单行编辑框/「备注」标记取最大自然高度，
        // 使 show_rows 的按行虚拟滚动与实际控件位置一致，长文本不换行撑高。
        let row_height = (ui.text_style_height(&egui::TextStyle::Button)
            + 2.0 * ui.spacing().button_padding.y)
            .max(ui.text_style_height(&egui::TextStyle::Body))
            .max(ui.spacing().interact_size.y);
        // 行内编辑开始（或 Enter/Tab 连续编辑）时目标行可能在视口外：显式滚动到该行，
        // 保证 show_rows 渲染它并请求键盘焦点（虚拟滚动只创建可见行）。
        let focus_scroll_offset =
            if editing_id.is_some() && (pending_focus == editing_id || editing_just_opened) {
                editing_id
                    .and_then(|id| rows.iter().position(|r| r.id == id))
                    .map(|idx| {
                        let step = row_height + ui.spacing().item_spacing.y;
                        (idx as f32 * step - row_height * 2.0).max(0.0)
                    })
            } else {
                None
            };
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("outline_editor_scroll")
            .auto_shrink([false, false]);
        if let Some(offset) = focus_scroll_offset {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        scroll.show_rows(ui, row_height, rows.len(), |ui, row_range| {
            for i in row_range {
                let row = &rows[i];
                let Some(node) = self.map.find(row.id) else {
                    continue;
                };
                #[cfg(test)]
                OUTLINE_EDITOR_RENDERED_ROWS.with(|c| c.set(c.get() + 1));
                let note_preview = node.note.as_ref().map(|s| {
                    let first = s.lines().next().unwrap_or("").trim();
                    if first.chars().count() > 80 {
                        let mut p: String = first.chars().take(80).collect();
                        p.push('…');
                        p
                    } else {
                        first.to_string()
                    }
                });
                let resp = ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), row_height),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        // 行内控件统一单行、固定交互高度，避免换行或高度漂移破坏虚拟滚动定位。
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        ui.spacing_mut().interact_size.y = row_height;
                        ui.add_space(row.depth as f32 * 16.0);
                        let has_visible_children = node.children.iter().any(|c| !c.filter_hidden);
                        if has_visible_children {
                            // 使用 +/- 文本而非撞字体缺字的三角符号，折叠状态与画布/侧栏同步。
                            let arrow = if node.is_folded_for_view() { "+" } else { "-" };
                            if ui
                                .small_button(arrow)
                                .on_hover_text(crate::i18n::trc("折叠/展开（与画布同步）"))
                                .clicked()
                            {
                                fold_clicked = Some(row.id);
                            }
                        } else {
                            ui.label(egui::RichText::new("·").color(muted));
                        }
                        if editing_id == Some(row.id) {
                            let edit_id = egui::Id::new(("outline_inline_edit", row.id));
                            let buf = edit_buf.as_mut().expect("大纲编辑缓冲区应存在");
                            let r = ui.add(
                                egui::TextEdit::singleline(buf)
                                    .id(edit_id)
                                    .desired_width(360.0),
                            );
                            if (pending_focus == Some(row.id) || editing_just_opened)
                                && !ctx.memory(|m| m.has_focus(edit_id))
                            {
                                r.request_focus();
                                requested_focus = true;
                            }
                            if r.lost_focus()
                                && !key_enter
                                && key_tab == 0
                                && !key_esc
                                && !editing_just_opened
                                && pending_focus != Some(row.id)
                            {
                                lost_focus = Some(row.id);
                            }
                        } else {
                            let label = if node.text.trim().is_empty() {
                                crate::i18n::trc("（空节点）").to_string()
                            } else if node.text.contains('\n') {
                                format!("{}…", node.text.lines().next().unwrap_or(""))
                            } else {
                                node.text.clone()
                            };
                            let is_sel = selected_ids.contains(&row.id);
                            let mods = ui.input(|i| i.modifiers);
                            // 手动处理点击与拖动：避免 dnd_drag_source 覆盖在行上强制 Grab（Windows 显示为四向移动光标）
                            // 并拦截单击/双击事件。点击选中、双击/Enter 编辑、拖动排序仍全部保留。
                            let row_resp = ui
                                .add(
                                    egui::Button::new(label)
                                        .selected(is_sel)
                                        .frame(false)
                                        .sense(Sense::click_and_drag()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if row_resp.clicked() {
                                clicked = Some((row.id, mods.command, mods.shift));
                            }
                            if row_resp.double_clicked() {
                                double_clicked = Some(row.id);
                            }
                            if row_resp.dragged() {
                                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                            }
                            row_resp.dnd_set_drag_payload(row.id);
                        }
                        if let Some(preview) = &note_preview {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("备注"))
                                    .small()
                                    .color(muted),
                            )
                            .on_hover_text(crate::ui_fmt!("备注：{preview}"));
                        }
                    },
                );
                row_rects.push((row.id, resp.response.rect));
            }
        });
        if let Some(buf) = edit_buf {
            if let Some(e) = self.editing.as_mut() {
                e.buf = buf;
            }
        }
        if requested_focus {
            if let Some(e) = self.editing.as_mut() {
                e.just_opened = false;
            }
            self.outline_pending_focus = None;
        }

        // --- 5) 拖动释放：按行上半/下半决定插到目标前/后 ---
        let mut drag_move: Option<(NodeId, NodeId, bool)> = None;
        if ctx.input(|i| i.pointer.any_released()) {
            if let Some(from) = egui::DragAndDrop::take_payload::<NodeId>(ctx) {
                let from = *from;
                if let Some(pos) = ctx.pointer_interact_pos() {
                    if let Some((target, rect)) = row_rects.iter().find(|(_, r)| r.contains(pos)) {
                        if *target != from {
                            drag_move = Some((from, *target, pos.y > rect.center().y));
                        }
                    }
                }
            }
        }

        // --- 6) 执行界面收集到的动作 ---
        if back_to_canvas {
            self.set_outline_mode(false, ctx);
            return;
        }
        if toggle_batch_note {
            self.outline_batch_note_open = !self.outline_batch_note_open;
        }
        if apply_note && self.apply_batch_note_selected(ctx) {
            self.outline_batch_note_open = false;
            self.outline_batch_note.clear();
        }
        if key_esc {
            self.cancel_edit(ctx);
            self.outline_pending_focus = None;
            Self::release_keyboard_focus(ctx);
        } else if key_enter {
            self.outline_enter_new(ctx);
            Self::release_keyboard_focus(ctx);
        } else if key_tab != 0 {
            self.outline_indent(key_tab > 0, ctx);
            Self::release_keyboard_focus(ctx);
        } else if let Some(lost) = lost_focus {
            if self.editing.as_ref().map(|e| e.id) == Some(lost) {
                self.commit_edit(ctx);
                self.outline_pending_focus = None;
                Self::release_keyboard_focus(ctx);
            }
        }

        if let Some(text) = paste_text {
            if self.editing.is_none() {
                self.outline_paste_multiline(&text, ctx);
            }
        } else if not_editing && keyboard_free {
            self.paste_detector.sync_frame(ctx);
            if self.paste_detector.take_empty_paste_shortcut() {
                self.paste_from_clipboard_or_internal(ctx);
            }
        }
        if let Some((id, command, shift)) = clicked {
            if self.editing.is_some() {
                self.commit_edit(ctx);
                self.outline_pending_focus = None;
                Self::release_keyboard_focus(ctx);
            }
            if command {
                self.toggle_select_node(id);
            } else if shift {
                self.select_range_to(id);
            } else {
                self.select_only(id);
            }
        }
        if let Some(id) = double_clicked {
            self.outline_begin_edit(id, ctx);
        }
        if let Some(id) = fold_clicked {
            if self.editing.is_some() {
                self.commit_edit(ctx);
                self.outline_pending_focus = None;
                Self::release_keyboard_focus(ctx);
            }
            self.select_only(id);
            self.toggle_fold(ctx);
        }
        if let Some((from, target, after)) = drag_move {
            if self.editing.is_some() {
                self.commit_edit(ctx);
                self.outline_pending_focus = None;
                Self::release_keyboard_focus(ctx);
            }
            let group = self.drag_group_for(from);
            self.move_nodes_relative(&group, target, after, ctx);
        }
        if plain_f2 {
            if let Some(id) = self.selected {
                self.outline_begin_edit(id, ctx);
            }
        }
        if plain_enter {
            self.outline_enter_new(ctx);
            Self::release_keyboard_focus(ctx);
        }
        if plain_delete {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.delete_selected(ctx);
        }
        if plain_esc {
            self.set_outline_mode(false, ctx);
        }
        if ctrl_z {
            self.do_undo(ctx);
        }
        if ctrl_y {
            self.do_redo(ctx);
        }
        if ctrl_a {
            self.select_all_nodes(ctx);
        }
        if ctrl_c {
            self.copy_selected(ctx);
        }
        if ctrl_x {
            self.cut_selected(ctx);
        }
        if ctrl_d {
            self.duplicate_selected_branch(ctx);
        }
    }
}
