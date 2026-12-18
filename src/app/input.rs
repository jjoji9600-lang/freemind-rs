//! 快捷键、系统剪贴板事件与命令分发（含偏好窗口/命令面板入口）。

use super::*;

impl FreemindApp {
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
    pub(in crate::app) fn commands_modal_blocked(&self) -> bool {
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
    pub(in crate::app) fn handle_clipboard_events(&mut self, ctx: &Context) -> bool {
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
    pub(in crate::app) fn dispatch_command_shortcut(
        &mut self,
        ctx: &Context,
        scope: CommandContext,
    ) -> bool {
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
            CommandId::FoldOneLevel => self.fold_one_level(ctx),
            CommandId::UnfoldOneLevel => self.unfold_one_level(ctx),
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
            CommandId::ZoomIn => self.zoom_by_animated(self.canvas, 1.2, ctx),
            CommandId::ZoomOut => self.zoom_by_animated(self.canvas, 1.0 / 1.2, ctx),
            CommandId::ZoomReset => self.set_zoom_animated(self.canvas, 1.0, ctx),
            CommandId::FitView => self.request_fit_view(),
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
}
