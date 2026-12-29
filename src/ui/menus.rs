//! 顶栏、标签栏、文件/编辑/视图菜单与底部状态栏。

use super::*;

/// 窄屏/Android 底栏的紧凑布局阈值（egui 逻辑点）。
/// 低于该宽度时隐藏桌面键盘提示，避免提示与缩放控件在同一行叠字。
const COMPACT_BOTTOM_BAR_WIDTH: f32 = 960.0;
const COMPACT_BOTTOM_BAR_BUTTON_HEIGHT: f32 = 38.0;
const COMPACT_BOTTOM_BAR_STEP_WIDTH: f32 = 42.0;
const COMPACT_BOTTOM_BAR_ZOOM_WIDTH: f32 = 48.0;
const COMPACT_BOTTOM_BAR_FIT_WIDTH: f32 = 56.0;
const COMPACT_BOTTOM_BAR_GAP: f32 = 6.0;

/// Android 或窄屏使用紧凑触屏底栏；桌面宽屏保留键盘快捷键提示。
/// 最近打开 / 收藏夹列表显示名：文件名 + 所在目录名，避免不同目录的同名文件无法区分。
fn recent_file_label(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());
    match path
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
    {
        Some(dir) if !dir.is_empty() => format!("{name}  ·  {dir}"),
        _ => name,
    }
}

fn use_compact_bottom_bar(is_android: bool, screen_width: f32) -> bool {
    is_android || screen_width < COMPACT_BOTTOM_BAR_WIDTH
}

/// 紧凑底栏右侧缩放控件组固定宽度（`-`、百分比、`+`、适应）。
fn compact_bottom_bar_controls_width() -> f32 {
    COMPACT_BOTTOM_BAR_STEP_WIDTH * 2.0
        + COMPACT_BOTTOM_BAR_ZOOM_WIDTH
        + COMPACT_BOTTOM_BAR_FIT_WIDTH
        + COMPACT_BOTTOM_BAR_GAP * 3.0
}

/// 紧凑底栏左侧统计区可用宽度；不足时截断，保证不会与右侧控件重叠。
fn compact_bottom_bar_stats_width(total_width: f32, gap: f32) -> f32 {
    (total_width - compact_bottom_bar_controls_width() - gap).max(0.0)
}

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 顶部菜单栏与工具栏
    // -----------------------------------------------------------------------

    pub(crate) fn top_bar(&mut self, ctx: &Context) {
        let lang = self.ui_lang();
        let dark = self.prefs.theme.is_dark();
        // 顶栏响应式阈值：窗口变窄时按优先级收起次要按钮到「更多」菜单，避免高 DPI / 小屏裁切。
        let screen_width = ctx.screen_rect().width();
        let show_add_buttons = screen_width >= 640.0;
        let show_search_btn = screen_width >= 860.0;
        let show_undo = screen_width >= 900.0;
        let show_redo = screen_width >= 1040.0;
        let show_delete = screen_width >= 1180.0;
        let show_right_extras = screen_width >= 700.0;
        // Android 上把系统状态栏/挖孔安全区计入面板内边距，菜单与工具栏不再被系统 UI 遮挡。
        let mut frame =
            egui::Frame::side_top_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(12, 6));
        crate::platform::apply_safe_area(
            &mut frame,
            crate::platform::safe_area_insets(ctx),
            true,
            false,
        );
        egui::TopBottomPanel::top("toolbar")
            .frame(frame)
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.menu_button(tr(lang, "文件"), |ui| self.file_menu(ui, ctx));
                    ui.menu_button(tr(lang, "编辑"), |ui| self.edit_menu(ui, ctx));
                    ui.menu_button(tr(lang, "视图"), |ui| self.view_menu(ui, ctx));
                    ui.menu_button(tr(lang, "帮助"), |ui| {
                        if ui
                            .button(format!(
                                "{}{}",
                                tr(lang, "快捷键与操作"),
                                self.key_hint(CommandId::Help)
                            ))
                            .clicked()
                        {
                            self.show_help = true;
                            ui.close_menu();
                        }
                        if ui
                            .button(tr(lang, "新手引导"))
                            .on_hover_text(tr(
                                lang,
                                "3 步快速上手：输入改名、Tab 建节点、拖拽/右键与快捷操作条",
                            ))
                            .clicked()
                        {
                            self.open_newbie_guide();
                            ui.close_menu();
                        }
                        if ui
                            .button(tr(lang, "打开入门引导导图"))
                            .on_hover_text(tr(lang, "新建一份带新手操作提示节点的入门示例导图"))
                            .clicked()
                        {
                            self.action_open_welcome(ctx);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button(tr(lang, "关于")).clicked() {
                            self.show_about = true;
                            ui.close_menu();
                        }
                    });

                    ui.separator();
                    // 高频文档操作：未保存时以柔和强调色提醒
                    let save_label = if self.dirty && !self.prefs.read_only {
                        egui::RichText::new(format!("● {}", tr(lang, "保存")))
                            .color(theme::SELECTION)
                            .strong()
                    } else {
                        egui::RichText::new(tr(lang, "保存"))
                    };
                    if ui
                        .add_enabled(
                            !self.prefs.read_only && (self.dirty || self.file_path.is_none()),
                            egui::Button::new(save_label),
                        )
                        .on_hover_text(self.all_keys_text(CommandId::Save))
                        .clicked()
                    {
                        self.save_document_async(ctx);
                    }

                    ui.separator();
                    let has_sel = self.selected.is_some();
                    if show_add_buttons {
                        if ui
                            .add_enabled(
                                has_sel,
                                egui::Button::new(
                                    egui::RichText::new(tr(lang, "＋ 子节点")).strong(),
                                ),
                            )
                            .on_hover_text(self.all_keys_text(CommandId::AddChild))
                            .clicked()
                        {
                            self.add_child_node(ctx);
                        }
                        if ui
                            .add_enabled(
                                has_sel,
                                egui::Button::new(
                                    egui::RichText::new(tr(lang, "＋ 兄弟")).strong(),
                                ),
                            )
                            .on_hover_text(self.key_hint(CommandId::AddSibling))
                            .clicked()
                        {
                            self.add_sibling_node(ctx);
                        }
                    }
                    if show_delete
                        && ui
                            .add_enabled(has_sel, egui::Button::new(tr(lang, "删除")))
                            .on_hover_text("Delete")
                            .clicked()
                    {
                        self.delete_selected(ctx);
                    }

                    if show_undo || show_redo {
                        ui.separator();
                        if show_undo
                            && ui
                                .add_enabled(
                                    !self.undo.is_empty(),
                                    egui::Button::new(tr(lang, "撤销")),
                                )
                                .on_hover_text(self.all_keys_text(CommandId::Undo))
                                .clicked()
                        {
                            self.do_undo(ctx);
                        }
                        if show_redo
                            && ui
                                .add_enabled(
                                    !self.redo.is_empty(),
                                    egui::Button::new(tr(lang, "重做")),
                                )
                                .on_hover_text(self.all_keys_text(CommandId::Redo))
                                .clicked()
                        {
                            self.do_redo(ctx);
                        }
                    }

                    if show_search_btn {
                        ui.separator();
                        if ui
                            .selectable_label(self.search.open, tr(lang, "搜索"))
                            .on_hover_text(tr_fmt(
                                lang,
                                "{} 查找；{} 查找替换",
                                &[
                                    &self.primary_key_text(CommandId::Find),
                                    &self.primary_key_text(CommandId::Replace),
                                ],
                            ))
                            .clicked()
                        {
                            if self.search.open {
                                // T22：关闭搜索时统一恢复临时展开的折叠状态。
                                self.close_search();
                            } else {
                                self.open_search();
                            }
                        }
                    }

                    // 「更多」溢出菜单：承载视图/面板/折叠等低频入口，顶栏保持精简。
                    ui.menu_button(tr(lang, "更多"), |ui| {
                        self.top_bar_more_menu(ui, ctx);
                    });

                    // 右侧：主题一键切换 + 命令面板胶囊入口 + 特殊模式状态徽标（去除与标题栏/标签页重复的文件名）
                    if show_right_extras {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let theme_label = if dark {
                                tr(lang, "浅色")
                            } else {
                                tr(lang, "深色")
                            };
                            let theme_tip = if dark {
                                tr(lang, "切换到浅色纸张主题")
                            } else {
                                tr(lang, "切换到深色护眼主题")
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(theme_label)
                                            .small()
                                            .color(self.prefs.theme.text_muted()),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text(theme_tip)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                let next = if dark {
                                    ThemeMode::Light
                                } else {
                                    ThemeMode::Dark
                                };
                                self.set_theme(ctx, next);
                            }

                            // 命令面板胶囊入口：降低导出、模板、样式模式、分屏等高级功能的发现门槛
                            let pal_key = self.primary_key_text(CommandId::OpenPalette);
                            let pal_bg = if dark {
                                Color32::from_rgb(0x25, 0x2D, 0x3D)
                            } else {
                                Color32::from_rgb(0xF1, 0xF5, 0xF9)
                            };
                            let pal_stroke = if dark {
                                Color32::from_rgb(0x36, 0x41, 0x56)
                            } else {
                                Color32::from_rgb(0xDC, 0xE3, 0xEC)
                            };
                            let pal_text = format!("{}  {}", tr(lang, "命令"), pal_key);
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(pal_text)
                                            .small()
                                            .color(self.prefs.theme.text_muted()),
                                    )
                                    .fill(pal_bg)
                                    .stroke(Stroke::new(1.0_f32, pal_stroke))
                                    .corner_radius(egui::CornerRadius::same(12)),
                                )
                                .on_hover_text(tr(lang, "打开命令面板：快速搜索并执行所有功能"))
                                .clicked()
                            {
                                self.open_command_palette();
                            }

                            if self.prefs.read_only {
                                ui.label(
                                    egui::RichText::new(tr(lang, "只读"))
                                        .color(Color32::from_rgb(0xd9, 0x77, 0x06))
                                        .strong(),
                                )
                                .on_hover_text(tr(
                                    lang,
                                    "只读模式：禁止修改、撤销重做与保存；在「视图」菜单关闭",
                                ));
                            }
                            if self.outline_mode {
                                ui.label(
                                    egui::RichText::new(tr(lang, "大纲编辑"))
                                        .color(theme::SELECTION)
                                        .strong(),
                                );
                            }
                            if self.focus_root.is_some() {
                                ui.label(
                                    egui::RichText::new(tr(lang, "专注"))
                                        .color(theme::SELECTION)
                                        .strong(),
                                );
                            }
                            if self.fullscreen {
                                ui.label(
                                    egui::RichText::new(tr(lang, "全屏"))
                                        .color(self.prefs.theme.text_muted()),
                                );
                            }
                        });
                    }
                });
            });

        // T25：标签页栏紧贴工具栏下方，采用略深的柔和底色衬托圆角标签卡片。
        let tab_bg = if dark {
            Color32::from_rgb(0x15, 0x19, 0x22)
        } else {
            Color32::from_rgb(0xF1, 0xF5, 0xF9)
        };
        let mut tab_frame = egui::Frame::side_top_panel(&ctx.style())
            .fill(tab_bg)
            .inner_margin(egui::Margin::symmetric(10, 4));
        crate::platform::apply_safe_area(
            &mut tab_frame,
            crate::platform::safe_area_insets(ctx),
            false,
            false,
        );
        // 显式锁定标签栏高度（随界面字号自适应），避免内部水平 ScrollArea 首帧高度抖动露出面板底缝。
        let tab_bar_height = (self.prefs.ui_font_size + 19.0).round();
        egui::TopBottomPanel::top("tabbar")
            .frame(tab_frame)
            .exact_height(tab_bar_height)
            .show(ctx, |ui| self.tab_bar(ui, ctx));
    }

    /// 顶栏「更多」溢出菜单：视图/面板/折叠入口（宽窄窗口都可用，避免顶栏按钮堆叠）。
    fn top_bar_more_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        let lang = self.ui_lang();
        if ui
            .selectable_label(self.search.open, tr(lang, "搜索"))
            .on_hover_text(tr_fmt(
                lang,
                "{} 查找；{} 查找替换",
                &[
                    &self.primary_key_text(CommandId::Find),
                    &self.primary_key_text(CommandId::Replace),
                ],
            ))
            .clicked()
        {
            if self.search.open {
                self.close_search();
            } else {
                self.open_search();
            }
            ui.close_menu();
        }
        ui.separator();
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "适应窗口"),
                self.key_hint(CommandId::FitView)
            ))
            .clicked()
        {
            self.request_fit_view();
            ui.close_menu();
        }
        if ui
            .button(tr(lang, "逐层收起"))
            .on_hover_text(tr(
                lang,
                "从最外层开始逐层向内收起一层；多次点击直到只剩根节点展开",
            ))
            .clicked()
        {
            self.fold_one_level(ctx);
            ui.close_menu();
        }
        if ui
            .button(tr(lang, "逐层展开"))
            .on_hover_text(tr(
                lang,
                "从最内侧开始逐层向外展开一层；多次点击可逐层展开整张导图",
            ))
            .clicked()
        {
            self.unfold_one_level(ctx);
            ui.close_menu();
        }
        ui.separator();
        let filter_label = if self.filter.active {
            crate::ui_fmt!("{}·{}", tr(lang, "筛选"), self.filter.matches.len())
        } else {
            tr(lang, "筛选").to_string()
        };
        if ui
            .selectable_label(self.filter.open, filter_label)
            .on_hover_text(tr(lang, "条件过滤：图标 / 颜色 / 时间 / 属性（AND/OR）"))
            .clicked()
        {
            self.filter.open = !self.filter.open;
            ui.close_menu();
        }
        if ui
            .selectable_label(self.prefs.show_outline, tr(lang, "大纲"))
            .on_hover_text(tr(lang, "显示/隐藏左侧大纲树"))
            .clicked()
        {
            self.prefs.show_outline = !self.prefs.show_outline;
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .selectable_label(self.outline_mode, tr(lang, "大纲编辑"))
            .on_hover_text(tr(
                lang,
                "独占大纲编辑（T48）：行内改名、Enter 新增、Tab/Shift+Tab 降/升级、多行粘贴与拖动排序",
            ))
            .clicked()
        {
            self.set_outline_mode(!self.outline_mode, ctx);
            ui.close_menu();
        }
        let can_focus = self.focus_root.is_some()
            || self
                .selected
                .map(|id| id != self.map.root.id && self.map.find(id).is_some())
                .unwrap_or(false);
        if ui
            .add_enabled(
                can_focus,
                egui::Button::new(tr(lang, "专注")).selected(self.focus_root.is_some()),
            )
            .on_hover_text(tr(
                lang,
                "以主选节点为临时根专注查看；不改原树，Esc 退出还原视图",
            ))
            .clicked()
        {
            if self.focus_root.is_some() {
                self.exit_focus(ctx);
            } else {
                self.enter_focus(ctx);
            }
            ui.close_menu();
        }
        ui.separator();
        if ui
            .selectable_label(self.prefs.show_inspector, tr(lang, "样式"))
            .on_hover_text(tr(lang, "显示/隐藏右侧节点属性与样式面板"))
            .clicked()
        {
            self.prefs.show_inspector = !self.prefs.show_inspector;
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .selectable_label(self.prefs.show_notes_panel, crate::i18n::trc("备注"))
            .on_hover_text(crate::i18n::trc("显示/隐藏底部常驻富文本备注面板（T28）"))
            .clicked()
        {
            let visible = !self.prefs.show_notes_panel;
            self.set_notes_panel_visible(visible, ctx);
            ui.close_menu();
        }
        if ui
            .selectable_label(self.show_icon_picker, tr(lang, "图标"))
            .on_hover_text(format!(
                "{}{}",
                tr(
                    lang,
                    "打开图标选择器小窗：点击图标即可添加或移除，可连续点选多个"
                ),
                self.key_hint(CommandId::ShowIconPicker)
            ))
            .clicked()
        {
            self.show_icon_picker = !self.show_icon_picker;
            ui.close_menu();
        }
    }

    /// 标签页栏（T25）：点击切换、拖拽排序、右键固定/关闭、× 关闭、＋ 新建、
    /// ↺ 恢复关闭的标签页。标签显示文件名（未命名为“未命名”）、固定图标与未保存星号。
    pub(crate) fn tab_bar(&mut self, ui: &mut Ui, ctx: &Context) {
        let lang = self.ui_lang();
        #[derive(Clone)]
        struct TabView {
            title: String,
            tooltip: String,
            pinned: bool,
            selected: bool,
            /// T26：该标签页正显示在另一窗格
            other_pane: bool,
        }
        /// 拖拽排序载荷：来源标签页索引。
        #[derive(Clone, Copy)]
        struct TabDrag {
            from: usize,
        }
        // 绘制前收集显示信息；闭包内只操作局部变量，动作在闭包结束后统一执行。
        let other_idx = self.split_other_idx();
        let split_active = self.split_enabled();
        let active_idx = self.tabs.active;
        let views: Vec<TabView> = (0..self.tabs.entries.len())
            .map(|i| {
                let pinned = self.tabs.entries[i].pinned;
                let dirty = self.tab_dirty(i);
                let other_pane = Some(i) == other_idx;
                TabView {
                    title: format!(
                        "{}{}{}{}",
                        if pinned { "📌 " } else { "" },
                        if other_pane { "◧ " } else { "" },
                        self.tab_display_name(i),
                        if dirty { " *" } else { "" }
                    ),
                    tooltip: if other_pane {
                        format!("{}（{}）", self.tab_tooltip(i), tr(lang, "显示在另一窗格"))
                    } else {
                        self.tab_tooltip(i)
                    },
                    pinned,
                    selected: i == self.tabs.active,
                    other_pane,
                }
            })
            .collect();
        let has_closed = !self.tabs.closed.is_empty();
        let close_hint = self.all_keys_hint(CommandId::CloseTab);
        let reopened_hint = self.all_keys_hint(CommandId::ReopenTab);
        let new_hint = self.key_hint(CommandId::New);
        let mut clicked: Option<usize> = None;
        let mut close: Option<usize> = None;
        let mut pin_toggle: Option<usize> = None;
        let mut new_tab = false;
        let mut reopen = false;
        let mut moved: Option<(usize, usize, bool)> = None;
        // T26：标签页右键菜单动作
        let mut other_for_tab: Option<usize> = None;
        let mut toggle_split: Option<bool> = None;
        let mut rects: Vec<egui::Rect> = Vec::new();
        let mut dragging_tab: Option<String> = None;
        ui.spacing_mut().scroll.bar_width = 0.0;
        ui.spacing_mut().scroll.bar_inner_margin = 0.0;
        ui.spacing_mut().scroll.bar_outer_margin = 0.0;
        egui::ScrollArea::horizontal()
            .id_salt("tabbar_scroll")
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                let dark = self.prefs.theme.is_dark();
                let active_fill = if dark {
                    Color32::from_rgb(0x24, 0x2C, 0x3B)
                } else {
                    Color32::WHITE
                };
                let active_stroke = if dark {
                    Color32::from_rgb(0x3B, 0x47, 0x5E)
                } else {
                    Color32::from_rgb(0xD8, 0xE0, 0xEA)
                };
                let inactive_fill = if dark {
                    Color32::from_rgb(0x1B, 0x20, 0x2B)
                } else {
                    Color32::from_rgb(0xE8, 0xEE, 0xF5)
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (i, view) in views.iter().enumerate() {
                        let drag_id = egui::Id::new(("tab_drag", i));
                        let (fill, stroke) = if view.selected {
                            (active_fill, Stroke::new(1.0_f32, active_stroke))
                        } else {
                            (inactive_fill, Stroke::NONE)
                        };
                        // 标签页内容只负责绘制：标题为纯展示标签，关闭按钮单独响应；
                        // 点击切换 / 拖拽排序 / 右键菜单由整块标签区域（不含关闭按钮）的统一交互处理。
                        // 旧实现用 ui.dnd_drag_source 会在整块标签上强制 Grab 光标并拦截标题点击。
                        let mut close_btn_rect: Option<egui::Rect> = None;
                        let frame_resp = egui::Frame::NONE
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let text_color = if view.selected {
                                        if dark {
                                            theme::TEXT_LIGHT
                                        } else {
                                            theme::TEXT_DARK
                                        }
                                    } else {
                                        self.prefs.theme.text_muted()
                                    };
                                    let mut rt = egui::RichText::new(&view.title).color(text_color);
                                    if view.selected {
                                        rt = rt.strong();
                                    }
                                    ui.add(egui::Label::new(rt).selectable(false));
                                    if view.pinned {
                                        ui.label("📌").on_hover_text(tr_fmt(
                                            lang,
                                            "已固定：不会随 {} 关闭，排在最前",
                                            &[&self.primary_key_text(CommandId::CloseTab)],
                                        ));
                                    } else {
                                        let close_resp = ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×")
                                                        .small()
                                                        .color(self.prefs.theme.text_muted()),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text(format!(
                                                "{}{close_hint}",
                                                tr(lang, "关闭标签页")
                                            ))
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        close_btn_rect = Some(close_resp.rect);
                                        if close_resp.clicked() {
                                            close = Some(i);
                                        }
                                    }
                                });
                            });
                        let tab_rect = frame_resp.response.rect;
                        let drag_rect = if let Some(cr) = close_btn_rect {
                            let right = (cr.left() - 3.0).max(tab_rect.left());
                            egui::Rect::from_min_max(
                                tab_rect.min,
                                egui::pos2(right, tab_rect.max.y),
                            )
                        } else {
                            tab_rect
                        };
                        let tab_resp = ui
                            .interact(drag_rect, drag_id, Sense::click_and_drag())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(&view.tooltip);
                        if tab_resp.drag_started() || tab_resp.dragged() {
                            dragging_tab = Some(view.title.clone());
                        }
                        if tab_resp.dragged() {
                            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                        }
                        tab_resp.dnd_set_drag_payload(TabDrag { from: i });
                        if tab_resp.clicked() {
                            clicked = Some(i);
                        }
                        if tab_resp.clicked_by(egui::PointerButton::Middle) {
                            // 中键点击标签页直接关闭（固定标签页仍由 close_tab_request 拒绝并提示）。
                            close = Some(i);
                        }
                        // 右键菜单：固定/取消固定、关闭（固定标签页不可直接关闭，需先取消固定）。
                        let _ = tab_resp.context_menu(|ui| {
                            let pin_label = if view.pinned {
                                tr(lang, "取消固定标签页")
                            } else {
                                tr(lang, "固定标签页")
                            };
                            if ui.button(pin_label).clicked() {
                                pin_toggle = Some(i);
                                ui.close_menu();
                            }
                            if !view.pinned
                                && ui
                                    .button(format!("{}{close_hint}", tr(lang, "关闭标签页")))
                                    .clicked()
                            {
                                close = Some(i);
                                ui.close_menu();
                            }
                            // T26：与分屏交互——把本标签页放到另一窗格显示 / 开启或关闭分屏。
                            ui.separator();
                            if split_active {
                                if i != active_idx
                                    && !view.other_pane
                                    && ui.button(tr(lang, "在另一窗格显示")).clicked()
                                {
                                    other_for_tab = Some(i);
                                    ui.close_menu();
                                }
                                if ui.button(tr(lang, "关闭分屏")).clicked() {
                                    toggle_split = Some(false);
                                    ui.close_menu();
                                }
                            } else if i != active_idx
                                && ui.button(tr(lang, "在另一窗格打开（分屏）")).clicked()
                            {
                                other_for_tab = Some(i);
                                ui.close_menu();
                            } else if i == active_idx
                                && ui.button(tr(lang, "开启左右分屏")).clicked()
                            {
                                toggle_split = Some(true);
                                ui.close_menu();
                            }
                        });
                        rects.push(tab_rect);
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("＋").color(self.prefs.theme.text_muted()),
                            )
                            .frame(false),
                        )
                        .on_hover_text(format!("{}{new_hint}", tr(lang, "新建标签页")))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        new_tab = true;
                    }
                    if has_closed
                        && ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("↺").color(self.prefs.theme.text_muted()),
                                )
                                .frame(false),
                            )
                            .on_hover_text(format!(
                                "{}{reopened_hint}",
                                tr(lang, "恢复关闭的标签页")
                            ))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                    {
                        reopen = true;
                    }
                    // 双击标签栏空白处新建标签页（与“＋”按钮一致）。
                    let remaining = ui.available_rect_before_wrap();
                    if remaining.width() > 8.0 && remaining.height() > 4.0 {
                        let blank_resp = ui
                            .interact(remaining, egui::Id::new("tabbar_empty"), Sense::click())
                            .on_hover_text(tr(lang, "双击空白处新建标签页"));
                        if blank_resp.double_clicked() {
                            new_tab = true;
                        }
                    }
                });
            });
        // 拖动标签页时跟随指针绘制轻量幽灵，明确正在拖拽的是哪个标签。
        if let Some(title) = dragging_tab.as_deref() {
            if let Some(pos) = ctx.pointer_interact_pos() {
                let dark = self.prefs.theme.is_dark();
                let fill = if dark {
                    Color32::from_rgb(0x2A, 0x33, 0x44)
                } else {
                    Color32::WHITE
                };
                let text_color = if dark {
                    theme::TEXT_LIGHT
                } else {
                    theme::TEXT_DARK
                };
                egui::Area::new(egui::Id::new("tab_drag_ghost"))
                    .order(egui::Order::Tooltip)
                    .fixed_pos(pos + egui::vec2(12.0, 10.0))
                    .interactable(false)
                    .show(ctx, |ui| {
                        egui::Frame::NONE
                            .fill(fill)
                            .stroke(Stroke::new(1.0_f32, theme::SELECTION))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .shadow(egui::epaint::Shadow {
                                offset: [0, 4],
                                blur: 10,
                                spread: 0,
                                color: Color32::from_black_alpha(if dark { 90 } else { 30 }),
                            })
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(title).strong().color(text_color));
                            });
                    });
            }
        }
        // 拖拽释放：指针位于标签栏内时按各标签页中心决定插入位置；拖到栏外忽略。
        if ctx.input(|i| i.pointer.any_released()) {
            if let Some(payload) = egui::DragAndDrop::take_payload::<TabDrag>(ctx) {
                if let Some(pos) = ctx.pointer_interact_pos() {
                    if rects.iter().any(|r| r.contains(pos)) {
                        if let Some((to, _)) =
                            rects.iter().enumerate().find(|(_, r)| pos.x < r.center().x)
                        {
                            moved = Some((payload.from, to, false));
                        } else if let Some(to) = rects.len().checked_sub(1) {
                            moved = Some((payload.from, to, true));
                        }
                    }
                }
            }
        }
        if let Some((from, to, after)) = moved {
            self.move_tab(from, to, after, ctx);
        }
        if let Some(i) = pin_toggle {
            let new_pin = !views.get(i).map(|v| v.pinned).unwrap_or(false);
            self.set_tab_pinned(i, new_pin, ctx);
        }
        if let Some(i) = clicked {
            self.switch_tab(i, ctx);
        }
        if let Some(i) = close {
            self.close_tab_request(i, ctx);
        }
        if let Some(i) = other_for_tab {
            // 无分屏时以该标签页作为另一窗格开启分屏；已有分屏时替换另一窗格的文档。
            self.set_split_other_tab(i, ctx);
        }
        if let Some(enabled) = toggle_split {
            self.set_split_enabled(enabled, ctx);
        }
        if new_tab {
            self.action_new(ctx);
        }
        if reopen {
            self.reopen_closed_tab(ctx);
        }
    }

    pub(in crate::ui) fn file_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        let lang = self.ui_lang();
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "新建"),
                self.key_hint(CommandId::New)
            ))
            .clicked()
        {
            self.action_new(ctx);
            ui.close_menu();
        }
        // T34：从内置内容模板新建副本（会议 / 项目 / 学习 / SWOT）。
        ui.menu_button(tr(lang, "从模板新建"), |ui| {
            for kind in TemplateKind::ALL {
                if ui
                    .button(tr(lang, kind.label()))
                    .on_hover_text(tr(lang, "基于内置模板创建一份新副本，不会修改模板"))
                    .clicked()
                {
                    self.action_new_from_template(kind, ctx);
                    ui.close_menu();
                }
            }
        });
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "打开…"),
                self.key_hint(CommandId::Open)
            ))
            .clicked()
        {
            self.action_open(ctx);
            ui.close_menu();
        }
        ui.separator();
        // T25：标签页命令
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "关闭标签页"),
                self.key_hint(CommandId::CloseTab)
            ))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc("关闭当前标签页；有未保存修改时先确认，固定标签页需先取消固定"),
            ))
            .clicked()
        {
            self.close_active_tab(ctx);
            ui.close_menu();
        }
        let has_closed = !self.tabs.closed.is_empty();
        if ui
            .add_enabled(
                has_closed,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "恢复关闭的标签页"),
                    self.key_hint(CommandId::ReopenTab)
                )),
            )
            .on_hover_text(tr(lang, "重新打开最近关闭的标签页"))
            .clicked()
        {
            self.reopen_closed_tab(ctx);
            ui.close_menu();
        }
        let active_pinned = self
            .tabs
            .entries
            .get(self.tabs.active)
            .map(|t| t.pinned)
            .unwrap_or(false);
        if ui
            .button(if active_pinned {
                tr(lang, "取消固定当前标签页")
            } else {
                tr(lang, "固定当前标签页")
            })
            .on_hover_text(tr_fmt(
                lang,
                "固定标签页排在最前，且不会被 {} 直接关闭",
                &[&self.primary_key_text(CommandId::CloseTab)],
            ))
            .clicked()
        {
            self.toggle_pin_active_tab(ctx);
            ui.close_menu();
        }
        ui.separator();
        let recent = self.prefs.recent_files.clone();
        ui.menu_button(tr(lang, "最近打开"), |ui| {
            if recent.is_empty() {
                ui.label(
                    egui::RichText::new(tr(lang, "（暂无记录）"))
                        .color(self.prefs.theme.text_muted())
                        .small(),
                );
            } else {
                for path in &recent {
                    let label = recent_file_label(path);
                    if ui
                        .button(label)
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        // T70：最近/收藏打开走后台线程读取+解析，不阻塞界面。
                        self.open_path_async(path, ctx);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button(tr(lang, "清空最近记录")).clicked() {
                    self.prefs.recent_files.clear();
                    self.prefs.save();
                    ui.close_menu();
                }
            }
        });
        // T25：收藏夹（与最近列表分开保存，不受最近记录清空影响）
        let favorites = self.prefs.favorite_files.clone();
        ui.menu_button(tr(lang, "收藏夹"), |ui| {
            if favorites.is_empty() {
                ui.label(
                    egui::RichText::new(tr(lang, "（暂无收藏；可在下方收藏当前文件）"))
                        .color(self.prefs.theme.text_muted())
                        .small(),
                );
            } else {
                for path in &favorites {
                    let label = recent_file_label(path);
                    if ui
                        .button(format!("★ {label}"))
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        self.open_path_async(path, ctx);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button(tr(lang, "清空收藏")).clicked() {
                    self.prefs.favorite_files.clear();
                    self.prefs.save();
                    ui.close_menu();
                }
            }
        });
        if let Some(current) = self.file_path.clone() {
            let favorite = self.prefs.is_favorite(&current);
            if ui
                .button(if favorite {
                    tr(lang, "取消收藏当前文件")
                } else {
                    tr(lang, "收藏当前文件")
                })
                .on_hover_text(current.display().to_string())
                .clicked()
            {
                self.toggle_favorite_current(ctx);
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.button(tr(lang, "恢复草稿…")).clicked() {
            if !self.reopen_draft_recovery() {
                self.set_status(ctx, tr(lang, "没有发现可恢复的草稿"));
            }
            ui.close_menu();
        }
        if ui.button(tr(lang, "历史版本…")).clicked() {
            self.open_history_view(ctx);
            ui.close_menu();
        }
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "保存"),
                self.key_hint(CommandId::Save)
            ))
            .clicked()
        {
            // T70：保存放入后台线程（资源迁移/风险确认等仍回退同步流程）。
            self.save_document_async(ctx);
            ui.close_menu();
        }
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "另存为…"),
                self.key_hint(CommandId::SaveAs)
            ))
            .clicked()
        {
            self.save_as(ctx);
            ui.close_menu();
        }
        ui.separator();
        ui.menu_button(tr(lang, "导入"), |ui| {
            if ui.button(tr(lang, "Markdown 大纲 (.md)…")).clicked() {
                self.action_import(ctx, ImportKind::Markdown);
                ui.close_menu();
            }
            if ui.button(tr(lang, "OPML 2.0 大纲 (.opml)…")).clicked() {
                self.action_import(ctx, ImportKind::Opml);
                ui.close_menu();
            }
            if ui.button(tr(lang, "JSON 数据 (.json)…")).clicked() {
                self.action_import(ctx, ImportKind::Json);
                ui.close_menu();
            }
            if ui.button(tr(lang, "CSV 表格数据 (.csv)…")).clicked() {
                self.action_import(ctx, ImportKind::Csv);
                ui.close_menu();
            }
            ui.separator();
            if ui.button(tr(lang, "TXT 缩进大纲 (.txt)…")).clicked() {
                self.action_import(ctx, ImportKind::Txt);
                ui.close_menu();
            }
            if ui.button(tr(lang, "结构化 HTML (.html)…")).clicked() {
                self.action_import(ctx, ImportKind::Html);
                ui.close_menu();
            }
            if ui.button(tr(lang, "目录树（预览后导入）…")).clicked() {
                self.action_import(ctx, ImportKind::Directory);
                ui.close_menu();
            }
            if ui.button(tr(lang, "XMind 文件 (.xmind)…")).clicked() {
                self.action_import(ctx, ImportKind::Xmind);
                ui.close_menu();
            }
        });
        ui.menu_button(tr(lang, "导出"), |ui| {
            if ui.button(tr(lang, "PNG 图片…")).clicked() {
                self.open_export_dialog(ExportKind::Png);
                ui.close_menu();
            }
            if ui.button(tr(lang, "JPEG 图片…")).clicked() {
                self.open_export_dialog(ExportKind::Jpeg);
                ui.close_menu();
            }
            if ui.button(tr(lang, "SVG 矢量图…")).clicked() {
                self.open_export_dialog(ExportKind::Svg);
                ui.close_menu();
            }
            // T57：矢量 PDF 导出；文字可选中复制、放大清晰，边/云框/图标为矢量。
            if ui
                .button(tr(lang, "PDF 文档…"))
                .on_hover_text(tr(
                    lang,
                    "单页矢量 PDF：边/云框/图标为矢量，文字可选中复制；嵌入随包 OFL 中文字体子集",
                ))
                .clicked()
            {
                self.open_export_dialog(ExportKind::Pdf);
                ui.close_menu();
            }
            if ui.button(tr(lang, "OPML 大纲…")).clicked() {
                self.open_export_dialog(ExportKind::Opml);
                ui.close_menu();
            }
            if ui.button(tr(lang, "Markdown 文档…")).clicked() {
                self.open_export_dialog(ExportKind::Markdown);
                ui.close_menu();
            }
            if ui.button(tr(lang, "离线 HTML 网页…")).clicked() {
                self.open_export_dialog(ExportKind::Html);
                ui.close_menu();
            }
            ui.separator();
            if ui
                .button(tr(lang, "分支另存为 .mm…"))
                .on_hover_text(tr(lang, "把当前选中分支保存为独立 .mm 文件；不改当前文档"))
                .clicked()
            {
                self.export_selected_branch_mm(ctx);
                ui.close_menu();
            }
            if ui
                .button(tr(lang, "插入导图（.mm）…"))
                .on_hover_text(tr(
                    lang,
                    crate::i18n::trc("把另一个 .mm 文件作为子树插入当前选中节点下；可一步撤销"),
                ))
                .clicked()
            {
                self.insert_map_dialog(ctx);
                ui.close_menu();
            }
        });
        ui.separator();
        // T59/T60：打印预览与系统打印（A4/A3、横纵、边距、单页适配/多页拼接、页码范围与设备选择）
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "打印预览…"),
                self.key_hint(CommandId::PrintPreview)
            ))
            .on_hover_text(tr(
                lang,
                "预览每页真实内容；可输出多页 PDF 或发送到系统打印机（只读文档也可预览）",
            ))
            .clicked()
        {
            self.open_print_preview();
            ui.close_menu();
        }
        ui.separator();
        // T31：附件列表、资源迁移与 ZIP 打包/解包
        if ui
            .button(tr(lang, "图片与附件…"))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc("列出节点与备注引用的图片资源；可放大、重新定位、清理未引用文件、打包或解包 ZIP"),
            ))
            .clicked()
        {
            self.show_resources = true;
            ui.close_menu();
        }
        if ui
            .button(tr(lang, "打包为 ZIP…"))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc("把当前地图与引用的图片资源（相对路径）打包为一个 ZIP"),
            ))
            .clicked()
        {
            self.pack_current_zip(ctx);
            ui.close_menu();
        }
        if ui
            .button(tr(lang, "解包 ZIP…"))
            .on_hover_text(tr(lang, "把 ZIP 解压到新目录并打开其中的 .mm 地图"))
            .clicked()
        {
            self.unpack_zip_dialog(ctx);
            ui.close_menu();
        }
        ui.separator();
        if ui.button(tr(lang, "退出")).clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ui.close_menu();
        }
    }

    pub(in crate::ui) fn edit_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        let lang = self.ui_lang();
        if ui
            .add_enabled(
                !self.replace_blocked(),
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "查找与替换"),
                    self.key_hint(CommandId::Replace)
                )),
            )
            .clicked()
        {
            self.open_replace();
            ui.close_menu();
        }
        ui.separator();
        if ui
            .add_enabled(
                !self.undo.is_empty(),
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "撤销"),
                    self.key_hint(CommandId::Undo)
                )),
            )
            .clicked()
        {
            self.do_undo(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                !self.redo.is_empty(),
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "重做"),
                    self.key_hint(CommandId::Redo)
                )),
            )
            .clicked()
        {
            self.do_redo(ctx);
            ui.close_menu();
        }
        ui.separator();
        let has_sel = self.selected.is_some();
        let not_root = self
            .selected
            .map(|id| !self.map.is_root(id))
            .unwrap_or(false);
        let sel_valid = self.selected.filter(|id| self.map.find(*id).is_some());
        let can_promote = sel_valid
            .map(|id| self.map.can_promote(id))
            .unwrap_or(false);
        let can_demote = sel_valid.map(|id| self.map.can_demote(id)).unwrap_or(false);
        let selected_ids = self.selected_ids();
        let selected_count = selected_ids.len();
        let can_delete = selected_ids.iter().any(|id| !self.map.is_root(*id));
        let insert_parent_count = self.batch_top_level_selected().len();
        let can_insert_parent = insert_parent_count > 0;
        let copy_label = if selected_count > 1 {
            format!(
                "复制选中节点（{selected_count} 个）{}",
                self.key_hint(CommandId::Copy)
            )
        } else {
            format!("复制子树{}", self.key_hint(CommandId::Copy))
        };
        let cut_label = if selected_count > 1 {
            format!(
                "剪切选中节点（{selected_count} 个）{}",
                self.key_hint(CommandId::Cut)
            )
        } else {
            format!("剪切子树{}", self.key_hint(CommandId::Cut))
        };
        let paste_label = if self.clipboard.len() > 1 {
            format!(
                "粘贴 {} 个节点为子节点{}",
                self.clipboard.len(),
                self.key_hint(CommandId::Paste)
            )
        } else {
            format!("粘贴为子节点{}", self.key_hint(CommandId::Paste))
        };
        let insert_parent_label = if insert_parent_count > 1 {
            crate::ui_fmt!("插入共同父节点（{insert_parent_count} 个）")
        } else {
            crate::i18n::trc("插入父节点").to_string()
        };
        ui.menu_button(tr(lang, "选择"), |ui| {
            if ui
                .button(format!(
                    "{}{}",
                    tr(lang, "全选"),
                    self.key_hint(CommandId::SelectAll)
                ))
                .clicked()
            {
                self.select_all_nodes(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(not_root, egui::Button::new(tr(lang, "选同级（全部兄弟）")))
                .clicked()
            {
                self.select_siblings(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(has_sel, egui::Button::new(tr(lang, "直接孩子（仅下一层）")))
                .clicked()
            {
                self.select_direct_children(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    has_sel,
                    egui::Button::new(tr(lang, "整分支（含自身及全部后代）")),
                )
                .clicked()
            {
                self.select_branch(ctx);
                ui.close_menu();
            }
        });
        ui.separator();
        if ui
            .add_enabled(has_sel, egui::Button::new(copy_label))
            .clicked()
        {
            self.copy_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "复制节点纯文字"),
                    self.key_hint(CommandId::CopyText)
                )),
            )
            .clicked()
        {
            self.copy_selected_text(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                not_root,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "快速复制分支"),
                    self.key_hint(CommandId::Duplicate)
                )),
            )
            .clicked()
        {
            self.duplicate_selected_branch(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(can_delete, egui::Button::new(cut_label))
            .clicked()
        {
            self.cut_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new(paste_label))
            .clicked()
        {
            self.paste_from_clipboard_or_internal(ctx);
            ui.close_menu();
        }
        ui.separator();
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "添加子节点"),
                    self.all_keys_hint(CommandId::AddChild)
                )),
            )
            .clicked()
        {
            self.add_child_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "添加兄弟节点"),
                    self.all_keys_hint(CommandId::AddSibling)
                )),
            )
            .clicked()
        {
            self.add_sibling_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "在上方插入兄弟节点"),
                    self.all_keys_hint(CommandId::AddSiblingBefore)
                )),
            )
            .clicked()
        {
            self.add_sibling_before_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(can_insert_parent, egui::Button::new(insert_parent_label))
            .clicked()
        {
            self.insert_parent_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                can_promote,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "升一级"),
                    self.key_hint(CommandId::Promote)
                )),
            )
            .clicked()
        {
            self.promote_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                can_demote,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "降一级"),
                    self.key_hint(CommandId::Demote)
                )),
            )
            .clicked()
        {
            self.demote_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "重命名"),
                    self.key_hint(CommandId::EditNode)
                )),
            )
            .clicked()
        {
            if let Some(id) = self.selected {
                self.edit_node(id, ctx);
            }
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new(tr(lang, "编辑富文本…")))
            .clicked()
        {
            if let Some(id) = self.selected {
                self.open_rich_editor(id, ctx);
            }
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new(tr(lang, "插入图片…")))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc(
                    "把本地图片插入当前选中节点的富文本（也可直接 Ctrl+V 粘贴截图/复制的图片文件，或拖入窗口）",
                ),
            ))
            .clicked()
        {
            if let Some(path) =
                crate::platform::pick_file(tr(lang, "插入图片"), crate::media::IMAGE_EXTS)
            {
                self.insert_image_file_into_selected(&path, ctx);
            }
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new(tr(lang, "粘贴图片 (Ctrl+V)")))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc(
                    "直接从系统剪贴板粘贴 PNG / JPEG / GIF / WebP / BMP 图片或复制的图片文件",
                ),
            ))
            .clicked()
        {
            self.paste_image_only(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "插入当前时间 (UTC)"),
                    self.key_hint(CommandId::InsertTime)
                )),
            )
            .clicked()
        {
            self.insert_current_time(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                not_root,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "上移同级顺序"),
                    self.key_hint(CommandId::MoveUp)
                )),
            )
            .clicked()
        {
            self.move_selected_sibling(ctx, -1);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                not_root,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "下移同级顺序"),
                    self.key_hint(CommandId::MoveDown)
                )),
            )
            .clicked()
        {
            self.move_selected_sibling(ctx, 1);
            ui.close_menu();
        }
        if has_sel && not_root {
            ui.menu_button(tr(lang, "排序同级节点"), |ui| {
                for mode in [ChildSort::Text, ChildSort::Natural, ChildSort::Date] {
                    if ui.button(mode.label()).clicked() {
                        self.sort_siblings(mode, ctx);
                        ui.close_menu();
                    }
                }
            });
        }
        if has_sel {
            ui.menu_button(tr(lang, "排序子节点"), |ui| {
                for mode in [ChildSort::Text, ChildSort::Natural, ChildSort::Date] {
                    if ui.button(mode.label()).clicked() {
                        self.sort_selected_children(mode, ctx);
                        ui.close_menu();
                    }
                }
            });
        }
        if ui
            .add_enabled(has_sel, egui::Button::new(tr(lang, "合并相邻同级节点")))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc(crate::i18n::trc(
                    "单选时与下一个同级合并；多选时合并连续的同级节点；备注冲突先预览",
                )),
            ))
            .clicked()
        {
            self.merge_selected_siblings(ctx);
            ui.close_menu();
        }
        let delete_label = if selected_count > 1 {
            format!(
                "删除选中节点（{} 个）{}",
                selected_count,
                self.key_hint(CommandId::Delete)
            )
        } else {
            format!(
                "{}{}",
                tr(lang, "删除节点"),
                self.key_hint(CommandId::Delete)
            )
        };
        if ui
            .add_enabled(can_delete, egui::Button::new(delete_label))
            .clicked()
        {
            self.delete_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                not_root,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "删除节点但保留孩子"),
                    self.all_keys_hint(CommandId::DeleteKeepChildren)
                )),
            )
            .on_hover_text(tr(
                lang,
                crate::i18n::trc(crate::i18n::trc(
                    "把直接孩子按原顺序提升到该节点位置；仅作用于主选节点，根节点不可用",
                )),
            ))
            .clicked()
        {
            self.delete_selected_keep_children(ctx);
            ui.close_menu();
        }
        if selected_count > 0 {
            ui.menu_button(
                crate::ui_fmt!("批量改色（{} 个）", selected_count),
                |ui| {
                    if ui.button(tr(lang, "恢复默认背景")).clicked() {
                        self.set_selected_background(None, ctx);
                        ui.close_menu();
                    }
                    ui.separator();
                    for (label, hex) in theme::PRESET_COLORS {
                        if ui.button(crate::i18n::trc(label)).clicked() {
                            self.set_selected_background(Some(*hex), ctx);
                            ui.close_menu();
                        }
                    }
                },
            );
        }
        // T33：格式刷与按层级规则入口（与右侧样式面板共用同一领域方法）。
        ui.menu_button(crate::i18n::trc("格式刷"), |ui| {
            let source = self.selected;
            if ui
                .add_enabled(
                    source.is_some(),
                    egui::Button::new(crate::i18n::trc("复制选中节点样式")),
                )
                .clicked()
            {
                if let Some(id) = source {
                    self.copy_node_style(id, ctx);
                }
                ui.close_menu();
            }
            if let Some(brush) = self.style_brush.as_ref() {
                let label = brush.source_label.clone();
                let depth = brush.source_depth + 1;
                ui.label(
                    egui::RichText::new(crate::ui_fmt!("来源：{label}（第 {depth} 层）")).small(),
                );
                let targets = self.style_brush_targets(false).len();
                let level_targets = self.style_brush_targets(true).len();
                if ui
                    .add_enabled(
                        targets > 0,
                        egui::Button::new(crate::ui_fmt!("套用到选中（{targets}）")),
                    )
                    .clicked()
                {
                    self.apply_style_to_selected(ctx, false);
                    ui.close_menu();
                }
                if ui
                    .add_enabled(
                        level_targets > 0,
                        egui::Button::new(crate::ui_fmt!("按层级套用到选中（{level_targets}）")),
                    )
                    .on_hover_text(crate::i18n::trc("只作用于当前明确选区中与来源同层级的节点"))
                    .clicked()
                {
                    self.apply_style_to_selected(ctx, true);
                    ui.close_menu();
                }
                if ui.button(crate::i18n::trc("取消格式刷")).clicked() {
                    self.clear_style_brush(ctx);
                    ui.close_menu();
                }
                ui.separator();
            }
            let selected_count = self.selected_ids().len();
            if ui
                .add_enabled(
                    selected_count > 0,
                    egui::Button::new(crate::ui_fmt!("批量清除选中外观（{selected_count} 个）")),
                )
                .on_hover_text(crate::i18n::trc("只清除当前明确选区的自定义外观，一次撤销"))
                .clicked()
            {
                self.clear_selected_appearance(ctx);
                ui.close_menu();
            }
        });
        // N-01：命名物理样式模式（FreeMind patterns.xml）：菜单列出全部模式，
        // 前 18 个槽位显示命令表快捷键；与 T33 格式刷（临时复制外观）职责分开。
        ui.menu_button(crate::i18n::trc("样式模式"), |ui| {
            let path = self.pattern_store_path();
            let snap = crate::patterns::store_snapshot(ui.ctx(), &path);
            if let Some(err) = &snap.error {
                ui.label(egui::RichText::new(err).small().color(theme::SEARCH_MATCH));
            } else if snap.library.patterns.is_empty() {
                ui.label(
                    egui::RichText::new(crate::i18n::trc("暂无样式模式"))
                        .small()
                        .color(self.prefs.theme.text_muted()),
                );
            } else {
                for (slot, pattern) in snap.library.patterns.iter().enumerate() {
                    let base = crate::ui_fmt!("应用：{}", &pattern.name);
                    let label = match crate::patterns::slot_command(slot) {
                        Some(id) => format!("{}{}", base, self.key_hint(id)),
                        None => base,
                    };
                    if ui.button(label).clicked() {
                        self.apply_pattern_slot(slot, ctx);
                        ui.close_menu();
                    }
                }
                if snap.library.patterns.len() > 18 {
                    ui.label(
                        egui::RichText::new(crate::i18n::trc(
                            "仅前 18 个样式模式有快捷键；更多可在管理窗口查看",
                        ))
                        .small()
                        .color(self.prefs.theme.text_muted()),
                    );
                }
                ui.separator();
            }
            if ui.button(crate::i18n::trc("管理样式模式…")).clicked() {
                crate::patterns::open_manager(ui.ctx(), &self.pattern_store_path());
                ui.close_menu();
            }
        });
        ui.separator();
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "查找节点"),
                self.key_hint(CommandId::Find)
            ))
            .clicked()
        {
            self.open_search();
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "折叠/展开"),
                    self.key_hint(CommandId::ToggleFold)
                )),
            )
            .clicked()
        {
            self.toggle_fold(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "编辑备注与链接"),
                    self.key_hint(CommandId::EditNote)
                )),
            )
            .clicked()
        {
            self.open_note_editor(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel,
                egui::Button::new(format!(
                    "{}{}",
                    tr(lang, "打开节点链接"),
                    self.key_hint(CommandId::OpenLink)
                )),
            )
            .clicked()
        {
            self.open_link(ctx);
            ui.close_menu();
        }
        ui.separator();
        ui.menu_button(tr(lang, "链接与导航"), |ui| {
            if ui
                .add_enabled(has_sel, egui::Button::new(tr(lang, "链接管理…")))
                .clicked()
            {
                self.open_link_editor(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    has_sel,
                    egui::Button::new(tr(lang, "复制节点链接（图内 #ID）")),
                )
                .clicked()
            {
                self.copy_node_link_local(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    has_sel,
                    egui::Button::new(tr(lang, "复制跨图相对链接（文件名.mm#ID）")),
                )
                .clicked()
            {
                self.copy_node_link_cross_map(ctx);
                ui.close_menu();
            }
            ui.separator();
            if ui
                .add_enabled(
                    !self.link_history.back.is_empty(),
                    egui::Button::new(tr(lang, "链接后退 (Ctrl+Shift+←)")),
                )
                .clicked()
            {
                self.link_back(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    !self.link_history.forward.is_empty(),
                    egui::Button::new(tr(lang, "链接前进 (Ctrl+Shift+→)")),
                )
                .clicked()
            {
                self.link_forward(ctx);
                ui.close_menu();
            }
            ui.separator();
            let has_arrows = sel_valid
                .and_then(|id| self.map.find(id))
                .map(|n| !n.arrowlinks.is_empty())
                .unwrap_or(false);
            if ui
                .add_enabled(has_arrows, egui::Button::new(tr(lang, "编辑箭头链接…")))
                .on_hover_text(tr(lang, "编辑首条箭头的方向、颜色、形状与倾斜控制点"))
                .clicked()
            {
                if let Some(id) = sel_valid {
                    self.open_arrow_editor(id, 0, ctx);
                }
                ui.close_menu();
            }
        });
        let clone_member = sel_valid
            .map(|id| self.map.is_clone_member(id))
            .unwrap_or(false);
        if ui
            .add_enabled(
                not_root,
                egui::Button::new(tr(lang, "创建克隆节点（双向同步） (Ctrl+Shift+D)")),
            )
            .on_hover_text(tr(
                lang,
                crate::i18n::trc("与普通复制分开：克隆与源节点双向同步子树；保存时写入 FreeMind 克隆 hook，重开可继续同步"),
            ))
            .clicked()
        {
            self.clone_selected_branch(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                clone_member,
                egui::Button::new(tr(lang, "解除克隆（转为独立节点）")),
            )
            .clicked()
        {
            self.detach_clone_selected(ctx);
            ui.close_menu();
        }
    }

    pub(in crate::ui) fn view_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        let lang = self.ui_lang();
        // T73：界面语言切换只改偏好，不触碰当前文档、选区与撤销栈。
        let current_locale = self.ui_lang();
        let language_label = if current_locale == UiLocale::En {
            "Language"
        } else {
            tr(lang, "界面语言")
        };
        ui.menu_button(language_label, |ui| {
            let system_name = self.ui_lang().menu_label();
            for language in Language::ALL {
                let selected = self.prefs.language == language;
                let label = match language {
                    Language::System => {
                        if lang == UiLocale::En {
                            format!("Follow system (current: {system_name})")
                        } else {
                            crate::ui_fmt!("跟随系统（当前：{system_name}）")
                        }
                    }
                    Language::ZhCn => tr(lang, "简体中文").to_string(),
                    Language::En => tr(lang, "English").to_string(),
                };
                if ui.selectable_label(selected, label).clicked() {
                    self.set_ui_language(language);
                    self.prefs.save();
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "适应窗口"),
                self.key_hint(CommandId::FitView)
            ))
            .clicked()
        {
            self.request_fit_view();
            ui.close_menu();
        }
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "放大"),
                self.key_hint(CommandId::ZoomIn)
            ))
            .clicked()
        {
            self.zoom_by_animated(self.canvas, 1.2, ctx);
            ui.close_menu();
        }
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "缩小"),
                self.key_hint(CommandId::ZoomOut)
            ))
            .clicked()
        {
            self.zoom_by_animated(self.canvas, 1.0 / 1.2, ctx);
            ui.close_menu();
        }
        if ui
            .button(format!(
                "{}{}",
                tr(lang, "实际大小"),
                self.key_hint(CommandId::ZoomReset)
            ))
            .clicked()
        {
            self.set_zoom_animated(self.canvas, 1.0, ctx);
            ui.close_menu();
        }
        ui.separator();
        // T26：左右分屏（双窗格对比）与焦点窗格切换。
        let mut split_enabled = self.split_enabled();
        if ui
            .checkbox(&mut split_enabled, tr(lang, "左右分屏（双窗格对比）"))
            .on_hover_text(tr(
                lang,
                "左右两个窗格各自显示一个标签页文档；焦点窗格决定菜单/快捷键/搜索/撤销/保存作用对象",
            ))
            .changed()
        {
            self.set_split_enabled(split_enabled, ctx);
            ui.close_menu();
        }
        if let Some((left, right)) = self.split_pane_titles() {
            ui.label(
                egui::RichText::new(format!(
                    "{}：{left} · {}：{right}",
                    tr(lang, "左侧"),
                    tr(lang, "右侧")
                ))
                .color(self.prefs.theme.text_muted())
                .small(),
            );
            ui.label(format!(
                "{}：{}",
                tr(lang, "当前焦点"),
                tr(lang, self.focused_pane().label())
            ));
            if ui
                .button(tr(lang, "切换焦点窗格 (F6)"))
                .on_hover_text(tr(lang, "在左右窗格之间切换焦点；也可直接点击另一窗格"))
                .clicked()
            {
                self.toggle_focus_pane(ctx);
                ui.close_menu();
            }
            if ui.button(tr(lang, "关闭分屏")).clicked() {
                self.set_split_enabled(false, ctx);
                ui.close_menu();
            }
        }
        ui.separator();
        // N-03/N-04：属性表显示模式与属性管理器入口
        ui.menu_button(tr(lang, "属性表显示"), |ui| {
            let current = crate::attributes::view_mode(&self.map.attribute_registry);
            for (mode, label) in [
                (crate::attributes::AttributeViewMode::All, "全部属性"),
                (crate::attributes::AttributeViewMode::Selected, "仅可见属性"),
                (crate::attributes::AttributeViewMode::Hide, "隐藏属性表"),
            ] {
                if ui
                    .selectable_label(current == mode, tr(lang, label))
                    .clicked()
                {
                    self.set_attribute_view_mode(mode.as_str(), ctx);
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button(tr(lang, "属性管理器…")).clicked() {
                self.open_attribute_manager();
                ui.close_menu();
            }
        });
        ui.menu_button(tr(lang, "布局模式"), |ui| {
            if ui
                .selectable_label(
                    self.style.mode == LayoutMode::MindMap,
                    tr(lang, "双向思维导图（左右）"),
                )
                .clicked()
            {
                self.set_layout_mode(ctx, LayoutMode::MindMap);
                ui.close_menu();
            }
            if ui
                .selectable_label(
                    self.style.mode == LayoutMode::LogicRight,
                    tr(lang, "逻辑结构图（全向右）"),
                )
                .clicked()
            {
                self.set_layout_mode(ctx, LayoutMode::LogicRight);
                ui.close_menu();
            }
        });
        // T34：界面深浅与导图主题分离为两个独立菜单。
        ui.menu_button(crate::i18n::trc("界面深浅"), |ui| {
            if ui
                .selectable_label(self.prefs.theme == ThemeMode::Light, tr(lang, "浅色纸张"))
                .clicked()
            {
                self.set_theme(ctx, ThemeMode::Light);
                ui.close_menu();
            }
            if ui
                .selectable_label(self.prefs.theme == ThemeMode::Dark, tr(lang, "深色护眼"))
                .clicked()
            {
                self.set_theme(ctx, ThemeMode::Dark);
                ui.close_menu();
            }
        });
        ui.menu_button(crate::i18n::trc("导图主题"), |ui| {
            for theme in MapTheme::ALL {
                let selected = self.style.map_theme == theme;
                if ui
                    .selectable_label(
                        selected,
                        format!("{}（{}）", theme.label(), theme.description()),
                    )
                    .clicked()
                {
                    self.set_map_theme(ctx, theme);
                    ui.close_menu();
                }
            }
            ui.separator();
            ui.label(
                egui::RichText::new(crate::i18n::trc("自定义颜色（修改后自动使用“自定义”主题）"))
                    .small()
                    .color(self.prefs.theme.text_muted()),
            );
            let (bg, root, accent) = self.prefs.custom_map_theme.colors();
            let mut rgb_bg = [bg.r(), bg.g(), bg.b()];
            let mut rgb_root = [root.r(), root.g(), root.b()];
            let mut rgb_accent = [accent.r(), accent.g(), accent.b()];
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.label(crate::i18n::trc("背景"));
                changed |= egui::color_picker::color_edit_button_srgb(ui, &mut rgb_bg).changed();
                ui.label(crate::i18n::trc("根节点"));
                changed |= egui::color_picker::color_edit_button_srgb(ui, &mut rgb_root).changed();
                ui.label(crate::i18n::trc("主色"));
                changed |=
                    egui::color_picker::color_edit_button_srgb(ui, &mut rgb_accent).changed();
            });
            if changed {
                self.set_custom_map_colors(
                    ctx,
                    Color32::from_rgb(rgb_bg[0], rgb_bg[1], rgb_bg[2]),
                    Color32::from_rgb(rgb_root[0], rgb_root[1], rgb_root[2]),
                    Color32::from_rgb(rgb_accent[0], rgb_accent[1], rgb_accent[2]),
                );
            }
            ui.label(
                egui::RichText::new(crate::i18n::trc(
                    "导图主题只影响画布与导出配色；界面深浅独立设置",
                ))
                .small()
                .color(self.prefs.theme.text_muted()),
            );
        });
        let mut wrap = self.prefs.auto_wrap;
        if ui.checkbox(&mut wrap, tr(lang, "长文本自动折行")).changed() {
            self.toggle_auto_wrap(ctx);
            ui.close_menu();
        }
        ui.separator();
        if ui
            .checkbox(&mut self.prefs.show_outline, tr(lang, "左侧大纲面板"))
            .changed()
        {
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .checkbox(&mut self.prefs.show_inspector, tr(lang, "右侧样式属性面板"))
            .changed()
        {
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .checkbox(
                &mut self.prefs.show_minimap,
                tr(lang, "右下角缩略图 (Minimap)"),
            )
            .on_hover_text(tr(
                lang,
                "缩略图默认收起为右下角小胶囊，悬停临时展开；拖动左上角可移动位置",
            ))
            .changed()
        {
            self.prefs.minimap_collapsed = false;
            self.minimap_force_open = false;
            self.minimap_peek_open = false;
            self.minimap_hover = Default::default();
            self.prefs.save();
            ui.close_menu();
        }
        if self.prefs.show_minimap
            && ui
                .checkbox(
                    &mut self.prefs.minimap_auto_hide,
                    tr(lang, "全图可见时自动收起缩略图"),
                )
                .changed()
        {
            self.minimap_force_open = false;
            self.minimap_peek_open = false;
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .checkbox(&mut self.prefs.show_dot_grid, tr(lang, "画布点阵背景"))
            .changed()
        {
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .checkbox(
                &mut self.prefs.wheel_pan,
                tr(lang, "滚轮平移（Ctrl+滚轮缩放）"),
            )
            .on_hover_text(tr(
                lang,
                "开启后滚轮/触控板双指滚动平移画布，按住 Ctrl/Cmd 滚轮缩放",
            ))
            .changed()
        {
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .checkbox(
                &mut self.prefs.show_notes_panel,
                crate::i18n::trc("底部常驻备注面板"),
            )
            .changed()
        {
            if !self.prefs.show_notes_panel {
                self.note_panel.drafts.clear();
                self.note_panel.status.clear();
                self.note_panel.link_url.clear();
            }
            self.prefs.save();
            ui.close_menu();
        }
        ui.separator();
        if ui.button(tr(lang, "折叠全部")).clicked() {
            self.set_all_folded(true, ctx);
            ui.close_menu();
        }
        if ui.button(tr(lang, "展开全部")).clicked() {
            self.set_all_folded(false, ctx);
            ui.close_menu();
        }
        if ui
            .button(tr(lang, "逐层收起"))
            .on_hover_text(tr(
                lang,
                "从最外层开始逐层向内收起一层；多次点击直到只剩根节点展开",
            ))
            .clicked()
        {
            self.fold_one_level(ctx);
            ui.close_menu();
        }
        if ui
            .button(tr(lang, "逐层展开"))
            .on_hover_text(tr(
                lang,
                "从最内侧开始逐层向外展开一层；多次点击可逐层展开整张导图",
            ))
            .clicked()
        {
            self.unfold_one_level(ctx);
            ui.close_menu();
        }
        if ui.button(tr(lang, "左右均衡分配")).clicked() {
            self.balance_sides(ctx);
            ui.close_menu();
        }
        ui.separator();
        // T46：层级折叠、仅路径与恢复原状态。
        let has_sel = self
            .selected
            .map(|id| self.map.find(id).is_some())
            .unwrap_or(false);
        ui.menu_button(tr(lang, "层级折叠 (T46)"), |ui| {
            for (label, levels) in [
                (tr(lang, "展开至 1 层"), 1usize),
                (tr(lang, "展开至 2 层"), 2),
                (tr(lang, "展开至 3 层"), 3),
                (tr(lang, "展开至 4 层"), 4),
            ] {
                if ui.button(label).clicked() {
                    self.fold_to_level_cmd(levels, ctx);
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui
                .add_enabled(has_sel, egui::Button::new(tr(lang, "递归展开当前分支")))
                .clicked()
            {
                self.expand_current_recursive(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(has_sel, egui::Button::new(tr(lang, "折叠其他分支")))
                .clicked()
            {
                self.fold_others_cmd(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(has_sel, egui::Button::new(tr(lang, "仅显示当前路径")))
                .clicked()
            {
                self.show_only_path_cmd(ctx);
                ui.close_menu();
            }
            let can_restore = self.fold_restore.is_some() || self.path_only.is_some();
            if ui
                .add_enabled(can_restore, egui::Button::new(tr(lang, "恢复原状态")))
                .clicked()
            {
                self.restore_fold_state_cmd(ctx);
                ui.close_menu();
            }
        });
        ui.menu_button(tr(lang, "专注与只读 (T47)"), |ui| {
            let can_focus = self
                .selected
                .map(|id| id != self.map.root.id && self.map.find(id).is_some())
                .unwrap_or(false);
            if ui
                .add_enabled(
                    can_focus,
                    egui::Button::new(tr(lang, "专注当前节点（临时根）")),
                )
                .clicked()
            {
                self.enter_focus(ctx);
                ui.close_menu();
            }
            let in_focus = self.focus_root.is_some();
            if ui
                .add_enabled(in_focus, egui::Button::new(tr(lang, "上级（临时根上移）")))
                .clicked()
            {
                self.focus_to_parent(ctx);
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    in_focus,
                    egui::Button::new(tr(lang, "全图 / 退出专注 (Esc)")),
                )
                .clicked()
            {
                self.exit_focus(ctx);
                ui.close_menu();
            }
            if ui.button(tr(lang, "回到根节点 (Home)")).clicked() {
                self.go_home(ctx);
                ui.close_menu();
            }
            ui.separator();
            let mut fullscreen = self.fullscreen;
            if ui
                .checkbox(&mut fullscreen, tr(lang, "全屏 (F11)"))
                .changed()
            {
                self.toggle_fullscreen(ctx);
                ui.close_menu();
            }
            let mut read_only = self.prefs.read_only;
            if ui
                .checkbox(&mut read_only, tr(lang, "只读模式（禁止修改/撤销/保存）"))
                .changed()
            {
                self.toggle_read_only(ctx);
                ui.close_menu();
            }
        });
        if ui
            .selectable_label(self.outline_mode, tr(lang, "独占大纲编辑 (T48)"))
            .on_hover_text(tr(
                lang,
                crate::i18n::trc(crate::i18n::trc(
                    "行内改名、Enter 新增、Tab/Shift+Tab 降/升级、多行粘贴、拖动排序与批量备注",
                )),
            ))
            .clicked()
        {
            self.set_outline_mode(!self.outline_mode, ctx);
            ui.close_menu();
        }

        // T61/T62：命令面板与首选项入口（快捷键来自统一命令表）。
        if ui
            .button(format!(
                "命令面板…{}",
                self.key_hint(CommandId::OpenPalette)
            ))
            .clicked()
        {
            self.open_command_palette();
            ui.close_menu();
        }
        if ui
            .button(format!(
                "首选项…{}",
                self.key_hint(CommandId::OpenPreferences)
            ))
            .clicked()
        {
            self.open_preferences();
            ui.close_menu();
        }
    }

    // -----------------------------------------------------------------------
    // 底部状态栏
    // -----------------------------------------------------------------------

    /// 底栏活动提示（连线/操作状态/克隆/兼容性警告）；无活动提示返回 None。
    fn bottom_bar_active_message(
        &self,
        lang: crate::i18n::UiLocale,
        now: f64,
    ) -> Option<(String, Color32)> {
        if self.linking_from.is_some() {
            Some((
                tr_fmt(
                    lang,
                    "连线模式：点击画布中的目标节点创建箭头链接，按 {} 取消",
                    &[&self.primary_key_text(CommandId::Cancel)],
                ),
                theme::DROP_TARGET,
            ))
        } else if now < self.status_until && !self.status.is_empty() {
            Some((self.status.clone(), theme::SELECTION))
        } else if let Some(notice) = self.clone_notice.clone() {
            // T42：克隆同步因冲突/失效被解除时的提示（不伪装同步成功）。
            Some((notice, Color32::from_rgb(0xd9, 0x77, 0x06)))
        } else {
            // N-02：children-only/嵌套等无法完整支持的 FreeMind 克隆 hook 保护提示。
            self.map
                .clone_compat_warning()
                .map(|warning| (warning, Color32::from_rgb(0xd9, 0x77, 0x06)))
        }
    }

    /// 桌面宽屏底栏的上下文键盘快捷键提示（按当前是否选中节点给出精简引导）。
    fn bottom_bar_keyboard_hint(&self, lang: crate::i18n::UiLocale) -> String {
        if self.selected.is_some() {
            tr_fmt(
                lang,
                "双击编辑 · {} 子节点 · {} 兄弟 · Space 折叠 · 右键样式 · {} 查找 · {} 命令",
                &[
                    &self.primary_key_text(CommandId::AddChild),
                    &self.primary_key_text(CommandId::AddSibling),
                    &self.primary_key_text(CommandId::Find),
                    &self.primary_key_text(CommandId::OpenPalette),
                ],
            )
        } else {
            tr_fmt(
                lang,
                "点击节点选中 · 空白拖动平移 · 滚轮缩放 · {} 查找 · {} 命令",
                &[
                    &self.primary_key_text(CommandId::Find),
                    &self.primary_key_text(CommandId::OpenPalette),
                ],
            )
        }
    }

    pub(crate) fn bottom_bar(&mut self, ctx: &Context) {
        let lang = self.ui_lang();
        let compact =
            use_compact_bottom_bar(cfg!(target_os = "android"), ctx.screen_rect().width());
        // 底部状态栏避开系统栏/手势区；中央画布仍可铺满安全区之外的可视区域。
        let mut frame =
            egui::Frame::side_top_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(10, 4));
        crate::platform::apply_safe_area(
            &mut frame,
            crate::platform::safe_area_insets(ctx),
            false,
            true,
        );
        if compact {
            // 触屏底栏增加上下呼吸空间；底部系统手势安全区仍由 apply_safe_area 叠加。
            frame.inner_margin.top = frame.inner_margin.top.saturating_add(4);
            frame.inner_margin.bottom = frame.inner_margin.bottom.saturating_add(4);
        }
        egui::TopBottomPanel::bottom("status")
            .frame(frame)
            .show(ctx, |ui| {
                if compact {
                    self.bottom_bar_compact(ui, ctx, lang);
                } else {
                    self.bottom_bar_wide(ui, ctx, lang);
                }
            });
    }

    /// 桌面宽屏底栏：左侧上下文提示/消息，右侧可点击缩放控制组、节点统计与布局一键切换。
    fn bottom_bar_wide(&mut self, ui: &mut egui::Ui, ctx: &Context, lang: crate::i18n::UiLocale) {
        ui.horizontal(|ui| {
            let now = ctx.input(|i| i.time);
            if let Some((text, color)) = self.bottom_bar_active_message(lang, now) {
                ui.colored_label(color, text);
            } else {
                ui.label(
                    egui::RichText::new(self.bottom_bar_keyboard_hint(lang))
                        .color(self.prefs.theme.text_muted())
                        .small(),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let touch = ctx.input(|i| i.has_touch_screen());
                let btn_h = if touch { 26.0 } else { 20.0 };
                let step_w = if touch { 32.0 } else { 22.0 };
                let zoom = self.view.zoom;

                // 适应窗口快捷按钮
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(tr(lang, "适应")).small())
                            .frame(false)
                            .min_size(egui::vec2(if touch { 48.0 } else { 32.0 }, btn_h)),
                    )
                    .on_hover_text(self.all_keys_text(CommandId::FitView))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.request_fit_view();
                }

                // 放大按钮
                if ui
                    .add_enabled(
                        zoom < 4.0 - 1e-4,
                        egui::Button::new("+")
                            .frame(false)
                            .min_size(egui::vec2(step_w, btn_h)),
                    )
                    .on_hover_text(self.all_keys_text(CommandId::ZoomIn))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.zoom_by_animated(self.canvas, 1.2, ctx);
                }

                // 可点击缩放百分比：点击弹出快捷比例预设菜单
                let zoom_text = format!("{:.0}%", zoom * 100.0);
                ui.menu_button(egui::RichText::new(zoom_text).small(), |ui| {
                    for pct in [50u32, 75, 100, 125, 150, 200] {
                        let target = pct as f32 / 100.0;
                        let selected = (zoom - target).abs() < 0.02;
                        if ui.selectable_label(selected, format!("{pct}%")).clicked() {
                            self.set_zoom_animated(self.canvas, target, ctx);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button(tr(lang, "适应窗口")).clicked() {
                        self.request_fit_view();
                        ui.close_menu();
                    }
                });

                // 缩小按钮
                if ui
                    .add_enabled(
                        zoom > 0.15 + 1e-4,
                        egui::Button::new("−")
                            .frame(false)
                            .min_size(egui::vec2(step_w, btn_h)),
                    )
                    .on_hover_text(self.all_keys_text(CommandId::ZoomOut))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.zoom_by_animated(self.canvas, 1.0 / 1.2, ctx);
                }

                ui.separator();
                ui.label(
                    egui::RichText::new(crate::ui_fmt!(
                        "节点 {} · 可见 {}",
                        self.cached_total_nodes,
                        self.cached_visible_nodes
                    ))
                    .small()
                    .color(self.prefs.theme.text_muted()),
                );
                ui.separator();
                let mode_label = match self.style.mode {
                    LayoutMode::MindMap => crate::i18n::trc("导图"),
                    LayoutMode::LogicRight => crate::i18n::trc("逻辑图"),
                };
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(mode_label)
                                .color(self.prefs.theme.text_muted())
                                .small(),
                        )
                        .frame(false),
                    )
                    .on_hover_text(tr(lang, "点击切换布局模式（双向思维导图 / 逻辑结构图）"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    let next = match self.style.mode {
                        LayoutMode::MindMap => LayoutMode::LogicRight,
                        LayoutMode::LogicRight => LayoutMode::MindMap,
                    };
                    self.set_layout_mode(ctx, next);
                }
                if self.split_enabled() {
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {} {}",
                            tr(lang, "分屏"),
                            tr(lang, "焦点"),
                            tr(lang, self.focused_pane().label())
                        ))
                        .color(theme::SELECTION)
                        .small(),
                    );
                }
            });
        });
    }

    /// Android/窄屏紧凑底栏：去掉桌面键盘提示，活动消息单独换行；
    /// 下方为节点统计 + 固定宽度触屏缩放控件（`-`、百分比、`+`、适应），避免叠字与裁切。
    fn bottom_bar_compact(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &Context,
        lang: crate::i18n::UiLocale,
    ) {
        let now = ctx.input(|i| i.time);
        if let Some((text, color)) = self.bottom_bar_active_message(lang, now) {
            ui.add(egui::Label::new(egui::RichText::new(text).color(color)).wrap());
            ui.add_space(2.0);
        }
        ui.horizontal(|ui| {
            let height = COMPACT_BOTTOM_BAR_BUTTON_HEIGHT;
            let gap = ui.spacing().item_spacing.x;
            let stats_width = compact_bottom_bar_stats_width(ui.available_width(), gap);
            ui.allocate_ui_with_layout(
                egui::vec2(stats_width, height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let mut stats = crate::ui_fmt!(
                        "节点 {} · 可见 {}",
                        self.cached_total_nodes,
                        self.cached_visible_nodes
                    );
                    if self.split_enabled() {
                        stats.push_str(&format!(
                            " · {} {} {}",
                            tr(lang, "分屏"),
                            tr(lang, "焦点"),
                            tr(lang, self.focused_pane().label())
                        ));
                    }
                    // 极窄屏允许截断统计文字，绝不挤占右侧缩放控件。
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(stats)
                                .small()
                                .color(self.prefs.theme.text_muted()),
                        )
                        .truncate(),
                    );
                },
            );
            let zoom = self.view.zoom;
            let mut zoom_dir = 0i8;
            let mut fit_clicked = false;
            ui.allocate_ui_with_layout(
                egui::vec2(compact_bottom_bar_controls_width(), height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = COMPACT_BOTTOM_BAR_GAP;
                    if ui
                        .add_enabled(
                            zoom > 0.15 + 1e-4,
                            egui::Button::new("-")
                                .min_size(egui::vec2(COMPACT_BOTTOM_BAR_STEP_WIDTH, height)),
                        )
                        .clicked()
                    {
                        zoom_dir = -1;
                    }
                    ui.allocate_ui_with_layout(
                        egui::vec2(COMPACT_BOTTOM_BAR_ZOOM_WIDTH, height),
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| {
                            ui.label(format!("{:.0}%", zoom * 100.0));
                        },
                    );
                    if ui
                        .add_enabled(
                            zoom < 4.0 - 1e-4,
                            egui::Button::new("+")
                                .min_size(egui::vec2(COMPACT_BOTTOM_BAR_STEP_WIDTH, height)),
                        )
                        .clicked()
                    {
                        zoom_dir = 1;
                    }
                    if ui
                        .add(
                            egui::Button::new(crate::i18n::trc("适应"))
                                .min_size(egui::vec2(COMPACT_BOTTOM_BAR_FIT_WIDTH, height)),
                        )
                        .clicked()
                    {
                        fit_clicked = true;
                    }
                },
            );
            if zoom_dir < 0 {
                self.zoom_by(self.canvas, 1.0 / 1.2);
            } else if zoom_dir > 0 {
                self.zoom_by(self.canvas, 1.2);
            }
            if fit_clicked {
                self.fit_pending = true;
            }
        });
    }
}

#[cfg(test)]
mod bottom_bar_layout_tests {
    use super::*;

    #[test]
    fn 紧凑底栏在安卓与窄屏启用且缩放控件不挤压统计区() {
        // Android 横屏/竖屏都走紧凑底栏（不显示桌面键盘提示）。
        assert!(use_compact_bottom_bar(true, 1280.0));
        // 窄桌面/小屏同样走紧凑底栏，桌面宽屏保持原布局。
        assert!(use_compact_bottom_bar(false, 392.0));
        assert!(use_compact_bottom_bar(false, 720.0));
        assert!(!use_compact_bottom_bar(false, 1280.0));
        // 控件组宽度：`-` 42 + `%` 48 + `+` 42 + 适应 56 + 3 个 6dp 间距 = 206。
        assert_eq!(compact_bottom_bar_controls_width(), 206.0);
        // 392dp 手机扣掉底栏左右 8dp 边距后，统计区仍有约 162dp。
        let total = 376.0;
        let gap = 8.0;
        let stats = compact_bottom_bar_stats_width(total, gap);
        assert!(stats >= 150.0, "统计区过窄：{stats}");
        assert!((stats + gap + compact_bottom_bar_controls_width() - total).abs() < 0.01);
        // 360dp 手机统计区仍为正，控件与统计区之和不超过可用宽度，不产生重叠。
        let narrow_total = 344.0;
        let narrow_stats = compact_bottom_bar_stats_width(narrow_total, gap);
        assert!(narrow_stats > 0.0);
        assert!(narrow_stats + gap + compact_bottom_bar_controls_width() <= narrow_total + 0.01);
    }
}
