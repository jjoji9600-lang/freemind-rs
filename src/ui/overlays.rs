//! 浮层界面：选中节点快捷操作条、首次启动 3 步新手引导、保存/导出等操作反馈 toast。

use super::*;
use crate::app::{NewbieGuide, ToastKind, NEWBIE_GUIDE_STEPS};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SelAction {
    AddChild,
    AddSibling,
    Style,
    Icon,
    Note,
    Link,
    Delete,
}

fn bar_button(ui: &mut Ui, label: &str, tip: &str, enabled: bool, color: Color32) -> bool {
    let resp = ui
        .add_enabled(
            enabled,
            egui::Button::new(egui::RichText::new(label).size(13.0).color(color)).frame(false),
        )
        .on_hover_text(tip);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    } else {
        false
    }
}

impl FreemindApp {
    /// 底部悬浮的选中节点快捷操作条：加子节点/兄弟、样式、图标、备注、链接、删除。
    pub(crate) fn selection_toolbar_ui(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            return;
        };
        if self.map.find(id).is_none() {
            return;
        }
        if self.editing.is_some()
            || self.drag.is_some()
            || self.png_need_frame
            || self.outline_mode
            || self.canvas.width() < 520.0
            || self.newbie_guide.is_some()
            || self.show_help
            || self.show_about
            || self.show_preferences
            || self.show_close_dialog
            || self.palette.is_some()
            || self.search.open
            || self.filter.open
            || self.pending_save.is_some()
            || self.pending_conflict.is_some()
            || self.pending_keep_delete.is_some()
            || self.pending_merge.is_some()
            || self.draft_recovery.is_some()
            || self.history_view.is_some()
            || self.export_dialog.is_some()
            || self.print_dialog.is_some()
            || self.note_editor.is_some()
            || self.rich_editor.is_some()
            || self.image_viewer.is_some()
            || self.link_editor.is_some()
            || self.arrow_editor.is_some()
            || self.show_resources
        {
            return;
        }
        let lang = self.ui_lang();
        let dark = self.prefs.theme.is_dark();
        let (bg, border, text, muted) = if dark {
            (
                Color32::from_rgb(0x23, 0x2B, 0x3A),
                Color32::from_rgb(0x36, 0x41, 0x56),
                Color32::from_rgb(0xE5, 0xEA, 0xF2),
                Color32::from_rgb(0x9C, 0xA3, 0xAF),
            )
        } else {
            (
                Color32::from_rgb(0xFF, 0xFF, 0xFF),
                Color32::from_rgb(0xD8, 0xE0, 0xEA),
                Color32::from_rgb(0x1F, 0x29, 0x37),
                Color32::from_rgb(0x6B, 0x72, 0x80),
            )
        };
        let count = self.selected_ids().len();
        let can_delete = self.selected_ids().iter().any(|id| !self.map.is_root(*id));
        let danger = if dark {
            Color32::from_rgb(0xF8, 0x71, 0x71)
        } else {
            Color32::from_rgb(0xDC, 0x26, 0x26)
        };
        let mut action: Option<SelAction> = None;
        egui::Area::new(egui::Id::new("selection_toolbar"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, [0.0, -46.0])
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0_f32, border))
                    .corner_radius(egui::CornerRadius::same(18))
                    .inner_margin(egui::Margin::symmetric(12, 5))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 14,
                        spread: 0,
                        color: Color32::from_black_alpha(if dark { 90 } else { 28 }),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            if count > 1 {
                                ui.label(
                                    egui::RichText::new(crate::ui_fmt!("已选 {count} 个"))
                                        .size(12.0)
                                        .color(muted),
                                );
                                ui.separator();
                            }
                            if bar_button(
                                ui,
                                tr(lang, "＋ 子节点"),
                                &self.key_hint(CommandId::AddChild),
                                true,
                                text,
                            ) {
                                action = Some(SelAction::AddChild);
                            }
                            if bar_button(
                                ui,
                                tr(lang, "＋ 兄弟"),
                                &self.key_hint(CommandId::AddSibling),
                                true,
                                text,
                            ) {
                                action = Some(SelAction::AddSibling);
                            }
                            ui.separator();
                            if bar_button(
                                ui,
                                tr(lang, "样式"),
                                tr(lang, "打开右侧节点属性与样式面板"),
                                true,
                                text,
                            ) {
                                action = Some(SelAction::Style);
                            }
                            if bar_button(
                                ui,
                                tr(lang, "图标"),
                                tr(lang, "打开图标选择器小窗：点击图标即可添加或移除"),
                                true,
                                text,
                            ) {
                                action = Some(SelAction::Icon);
                            }
                            if bar_button(ui, tr(lang, "备注"), "Ctrl+E", true, text) {
                                action = Some(SelAction::Note);
                            }
                            if bar_button(
                                ui,
                                tr(lang, "链接"),
                                tr(lang, "添加/管理节点链接"),
                                true,
                                text,
                            ) {
                                action = Some(SelAction::Link);
                            }
                            ui.separator();
                            if bar_button(ui, tr(lang, "删除"), "Delete", can_delete, danger) {
                                action = Some(SelAction::Delete);
                            }
                        });
                    });
            });
        match action {
            Some(SelAction::AddChild) => self.add_child_node(ctx),
            Some(SelAction::AddSibling) => self.add_sibling_node(ctx),
            Some(SelAction::Style) => {
                self.prefs.show_inspector = true;
                self.prefs.save();
            }
            Some(SelAction::Icon) => {
                self.show_icon_picker = !self.show_icon_picker;
            }
            Some(SelAction::Note) => self.open_note_editor(ctx),
            Some(SelAction::Link) => self.open_link_editor(ctx),
            Some(SelAction::Delete) => self.delete_selected(ctx),
            None => {}
        }
    }

    /// 首次启动 / 帮助菜单打开的 3 步轻引导（不遮挡画布，不阻止其它操作）。
    pub(crate) fn newbie_guide_ui(&mut self, ctx: &Context) {
        let Some(guide) = self.newbie_guide else {
            return;
        };
        let step = guide.step.min(NEWBIE_GUIDE_STEPS - 1);
        let titles = [
            "直接开始输入",
            "用 Tab / Enter 连续建节点",
            "拖动、右键与快捷操作条",
        ];
        let descriptions = [
            "点击中心主题直接打字即可改名；按 F2 或双击会全选原文字。Esc 取消，Enter 确认。",
            "选中节点按 Tab 添加子节点、Enter 添加兄弟。正在输入时也可以直接按 Tab 提交并继续建子节点；Shift+Enter 换行。",
            "拖动节点可换父节点，拖到画布边缘会自动平移；右键节点或空白处有完整菜单；选中节点后底部会出现快捷操作条，保存/导出结果会在底部提示。",
        ];
        let dark = self.prefs.theme.is_dark();
        let (bg, border, text, muted) = if dark {
            (
                Color32::from_rgb(0x22, 0x2A, 0x39),
                Color32::from_rgb(0x3A, 0x46, 0x5A),
                Color32::from_rgb(0xEC, 0xF1, 0xF8),
                Color32::from_rgb(0xA9, 0xB2, 0xC0),
            )
        } else {
            (
                Color32::from_rgb(0xFF, 0xFF, 0xFF),
                Color32::from_rgb(0xD8, 0xE0, 0xEA),
                Color32::from_rgb(0x1F, 0x29, 0x37),
                Color32::from_rgb(0x5F, 0x6B, 0x7B),
            )
        };
        // Some(None) = 关闭引导；Some(Some(n)) = 跳到第 n 步。
        let mut next: Option<Option<usize>> = None;
        egui::Area::new(egui::Id::new("newbie_guide"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_TOP, [0.0, 96.0])
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0_f32, border))
                    .corner_radius(egui::CornerRadius::same(14))
                    .inner_margin(egui::Margin::same(16))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 6],
                        blur: 20,
                        spread: 0,
                        color: Color32::from_black_alpha(if dark { 110 } else { 34 }),
                    })
                    .show(ui, |ui| {
                        ui.set_width(430.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("新手引导"))
                                    .size(12.0)
                                    .strong()
                                    .color(theme::SELECTION),
                            );
                            ui.label(
                                egui::RichText::new(format!("{}/{}", step + 1, NEWBIE_GUIDE_STEPS))
                                    .size(12.0)
                                    .color(muted),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(crate::i18n::trc("跳过"))
                                                    .size(12.0)
                                                    .color(muted),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        next = Some(None);
                                    }
                                },
                            );
                        });
                        ui.add_space(3.0);
                        ui.label(
                            egui::RichText::new(crate::i18n::trc(titles[step]))
                                .size(16.0)
                                .strong()
                                .color(text),
                        );
                        ui.add_space(3.0);
                        ui.label(
                            egui::RichText::new(crate::i18n::trc(descriptions[step]))
                                .size(13.0)
                                .color(muted),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            for i in 0..NEWBIE_GUIDE_STEPS {
                                let active = i == step;
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(if active { 20.0 } else { 10.0 }, 8.0),
                                    Sense::hover(),
                                );
                                ui.painter().circle_filled(
                                    r.center(),
                                    3.2,
                                    if active {
                                        theme::SELECTION
                                    } else {
                                        theme::with_alpha(muted, 110)
                                    },
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let last = step + 1 >= NEWBIE_GUIDE_STEPS;
                                    let next_label = if last {
                                        crate::i18n::trc("完成")
                                    } else {
                                        crate::i18n::trc("下一步")
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(next_label)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(theme::SELECTION)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(egui::CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        next = Some(if last { None } else { Some(step + 1) });
                                    }
                                    if step > 0
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new(crate::i18n::trc("上一步"))
                                                        .color(text),
                                                )
                                                .fill(Color32::TRANSPARENT)
                                                .stroke(Stroke::new(1.0_f32, border))
                                                .corner_radius(egui::CornerRadius::same(8)),
                                            )
                                            .clicked()
                                    {
                                        next = Some(Some(step - 1));
                                    }
                                },
                            );
                        });
                    });
            });
        if let Some(next) = next {
            self.newbie_guide = next.map(|step| NewbieGuide { step });
        }
    }

    /// 底部居中的操作反馈 toast：保存/导出/打印成功或失败；几秒后自动消失，点击可立即关闭。
    pub(crate) fn toast_ui(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        self.toasts.retain(|t| t.expires_at > now);
        if self.toasts.is_empty() {
            return;
        }
        let dark = self.prefs.theme.is_dark();
        let mut dismiss: Option<usize> = None;
        for (i, toast) in self.toasts.iter().enumerate() {
            let remaining = (toast.expires_at - now).max(0.0);
            let alpha = (remaining / 0.35).clamp(0.0, 1.0) as f32;
            let fade = |c: Color32| {
                Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * alpha) as u8)
            };
            let accent = match toast.kind {
                ToastKind::Success => {
                    if dark {
                        Color32::from_rgb(0x4A, 0xDE, 0x80)
                    } else {
                        Color32::from_rgb(0x16, 0xA3, 0x4A)
                    }
                }
                ToastKind::Info => {
                    if dark {
                        Color32::from_rgb(0x60, 0xA5, 0xFA)
                    } else {
                        theme::SELECTION
                    }
                }
                ToastKind::Error => {
                    if dark {
                        Color32::from_rgb(0xF8, 0x71, 0x71)
                    } else {
                        Color32::from_rgb(0xDC, 0x26, 0x26)
                    }
                }
            };
            let bg = fade(if dark {
                Color32::from_rgb(0x1E, 0x25, 0x33)
            } else {
                Color32::from_rgb(0xFF, 0xFF, 0xFF)
            });
            let border = fade(if dark {
                Color32::from_rgb(0x3A, 0x46, 0x5A)
            } else {
                Color32::from_rgb(0xD8, 0xE0, 0xEA)
            });
            let text_color = fade(if dark {
                Color32::from_rgb(0xEC, 0xF1, 0xF8)
            } else {
                Color32::from_rgb(0x1F, 0x29, 0x37)
            });
            let icon = match toast.kind {
                ToastKind::Success => "✓",
                ToastKind::Info => "ℹ",
                ToastKind::Error => "!",
            };
            let mut clicked = false;
            egui::Area::new(egui::Id::new(("toast", i)))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_BOTTOM, [0.0, -98.0 - i as f32 * 48.0])
                .interactable(true)
                .show(ctx, |ui| {
                    let resp = egui::Frame::new()
                        .fill(bg)
                        .stroke(Stroke::new(1.0_f32, border))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(14, 8))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 4],
                            blur: 14,
                            spread: 0,
                            color: Color32::from_black_alpha(if dark { 90 } else { 26 }),
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(icon)
                                        .size(13.0)
                                        .strong()
                                        .color(fade(accent)),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&toast.message)
                                            .size(13.0)
                                            .color(text_color),
                                    )
                                    .wrap(),
                                );
                            });
                        });
                    let hit = ui.interact(
                        resp.response.rect,
                        egui::Id::new(("toast_click", i)),
                        Sense::click(),
                    );
                    if hit.clicked() {
                        clicked = true;
                    }
                });
            if clicked {
                dismiss = Some(i);
            }
        }
        if let Some(i) = dismiss {
            if i < self.toasts.len() {
                self.toasts.remove(i);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(60));
    }

    /// 启动时发现未忽略草稿：右上角非模态提醒。
    /// “查看”把提醒条目打开为恢复窗口；“忽略”记住草稿哈希，后续启动不再重复提醒（不删除备份文件）。
    pub(crate) fn draft_notice_ui(&mut self, ctx: &Context) {
        // 首次启动引导优先显示，避免顶部引导卡片与草稿提醒在窄窗口重叠；引导关闭后再显示提醒。
        if self.newbie_guide.is_some() {
            return;
        }
        let Some(notice) = self.draft_notice.as_ref() else {
            return;
        };
        let count = notice.entries.len();
        if count == 0 {
            return;
        }
        let latest = notice
            .entries
            .iter()
            .map(|e| e.modified_label.clone())
            .max()
            .unwrap_or_default();
        let lang = self.ui_lang();
        let dark = self.prefs.theme.is_dark();
        let (bg, border, text, muted, warn, warn_soft) = if dark {
            (
                Color32::from_rgb(0x23, 0x2B, 0x3A),
                Color32::from_rgb(0x3A, 0x46, 0x5A),
                Color32::from_rgb(0xEC, 0xF1, 0xF8),
                Color32::from_rgb(0xA9, 0xB2, 0xC0),
                Color32::from_rgb(0xFB, 0xBF, 0x24),
                Color32::from_rgba_unmultiplied(0xFB, 0xBF, 0x24, 40),
            )
        } else {
            (
                Color32::from_rgb(0xFF, 0xFF, 0xFF),
                Color32::from_rgb(0xE3, 0xD8, 0xC3),
                Color32::from_rgb(0x1F, 0x29, 0x37),
                Color32::from_rgb(0x5F, 0x6B, 0x7B),
                Color32::from_rgb(0xB4, 0x53, 0x09),
                Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 36),
            )
        };
        // Some(true) = 查看；Some(false) = 忽略。
        let mut action: Option<bool> = None;
        egui::Area::new(egui::Id::new("draft_notice"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_TOP, [-16.0, 84.0])
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0_f32, border))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 5],
                        blur: 16,
                        spread: 0,
                        color: Color32::from_black_alpha(if dark { 100 } else { 28 }),
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(400.0);
                        ui.horizontal(|ui| {
                            let (badge_rect, _) =
                                ui.allocate_exact_size(egui::vec2(26.0, 26.0), Sense::hover());
                            ui.painter()
                                .circle_filled(badge_rect.center(), 11.0, warn_soft);
                            ui.painter().text(
                                badge_rect.center(),
                                Align2::CENTER_CENTER,
                                "!",
                                egui::FontId::proportional(14.0),
                                warn,
                            );
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new(crate::ui_fmt!(
                                        "发现 {} 份未保存草稿",
                                        count
                                    ))
                                    .size(13.5)
                                    .strong()
                                    .color(text),
                                );
                                ui.label(
                                    egui::RichText::new(tr(
                                        lang,
                                        "上次退出可能未正常完成；可查看恢复，或忽略不再提示",
                                    ))
                                    .size(12.0)
                                    .color(muted),
                                );
                                if !latest.is_empty() {
                                    ui.label(
                                        egui::RichText::new(crate::ui_fmt!("最近草稿：{}", latest))
                                            .size(11.5)
                                            .color(muted),
                                    );
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(tr(lang, "查看"))
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(theme::SELECTION)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(egui::CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                action = Some(true);
                            }
                            if ui
                                .add(egui::Button::new(
                                    egui::RichText::new(tr(lang, "忽略")).color(muted),
                                ))
                                .clicked()
                            {
                                action = Some(false);
                            }
                            ui.label(
                                egui::RichText::new(tr(lang, "忽略不会删除备份文件"))
                                    .size(11.0)
                                    .color(muted),
                            );
                        });
                    });
            });
        match action {
            Some(true) => {
                self.open_draft_notice();
            }
            Some(false) => {
                self.ignore_draft_notice();
            }
            None => {}
        }
    }
}
