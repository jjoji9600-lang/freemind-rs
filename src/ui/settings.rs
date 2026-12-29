//! 属性管理器、命令面板、首选项与图标选择小窗。

use super::*;

impl FreemindApp {
    /// N-04：属性管理器窗口。
    ///
    /// 管理注册表显示模式、字号、全局属性名限制，以及每个属性名的可见性、
    /// 允许值限制、重命名与删除。只读模式下禁用操作；所有修改走应用层方法
    /// （带一次撤销与只读守卫）。
    pub(crate) fn attribute_manager_window(&mut self, ctx: &Context) {
        if !self.attr_editor.manager.open {
            return;
        }
        // 本帧动作先收集，窗口闭包结束后再修改地图，避免借用冲突。
        enum ManagerAction {
            SetViewMode(&'static str),
            SetFontSize(i32),
            SetGlobalRestricted(bool),
            AddEntry(String),
            SetVisible(String, bool),
            SetRestricted(String, bool),
            Rename(String, String),
            Delete(String),
            AddValue(String, String),
            RemoveValue(String, String),
        }
        let registry = self.map.attribute_registry.clone();
        let names = self.attribute_registry_names();
        let muted = self.prefs.theme.text_muted();
        let writable = !self.prefs.read_only;
        let mut open = true;
        let mut close_clicked = false;
        let mut action: Option<ManagerAction> = None;
        let mut new_name = self.attr_editor.manager.new_name.clone();
        let mut selected = self.attr_editor.manager.selected.clone();
        let mut rename_to = self.attr_editor.manager.rename_to.clone();
        let mut new_value = self.attr_editor.manager.new_value.clone();
        let mut global_restricted = registry.restricted;
        let current_mode = crate::attributes::view_mode(&registry);

        egui::Window::new(crate::i18n::trc("属性管理器"))
            .open(&mut open)
            .default_size([600.0, 560.0])
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::trc(
                        "节点下方属性表使用注册表的显示模式与字号；列宽由节点 attribute_layout 控制（默认 75）。",
                    ))
                    .small()
                    .color(muted),
                );
                if !writable {
                    ui.colored_label(muted, crate::i18n::trc("只读模式：可查看注册表，但不能修改"));
                }
                ui.separator();
                ui.add_enabled_ui(writable, |ui| {
                    // 显示模式、字号与全局属性名限制
                    ui.horizontal_wrapped(|ui| {
                        ui.label(crate::i18n::trc("显示模式"));
                        egui::ComboBox::from_id_salt("attr_manager_view_mode")
                            .selected_text(match current_mode {
                                crate::attributes::AttributeViewMode::All => {
                                    crate::i18n::trc("全部属性")
                                }
                                crate::attributes::AttributeViewMode::Selected => {
                                    crate::i18n::trc("仅可见属性")
                                }
                                crate::attributes::AttributeViewMode::Hide => {
                                    crate::i18n::trc("隐藏属性表")
                                }
                            })
                            .show_ui(ui, |ui| {
                                for (mode, label) in [
                                    (crate::attributes::AttributeViewMode::All, "全部属性"),
                                    (crate::attributes::AttributeViewMode::Selected, "仅可见属性"),
                                    (crate::attributes::AttributeViewMode::Hide, "隐藏属性表"),
                                ] {
                                    if ui
                                        .selectable_label(
                                            current_mode == mode,
                                            crate::i18n::trc(label),
                                        )
                                        .clicked()
                                    {
                                        action = Some(ManagerAction::SetViewMode(mode.as_str()));
                                    }
                                }
                            });
                        ui.separator();
                        ui.label(crate::i18n::trc("属性字号"));
                        egui::ComboBox::from_id_salt("attr_manager_font_size")
                            .selected_text(registry.font_size.to_string())
                            .show_ui(ui, |ui| {
                                for size in [6i32, 8, 10, 12, 14, 16, 18, 20, 24] {
                                    if ui
                                        .selectable_label(registry.font_size == size, size.to_string())
                                        .clicked()
                                    {
                                        action = Some(ManagerAction::SetFontSize(size));
                                    }
                                }
                            });
                    });
                    if ui
                        .checkbox(
                            &mut global_restricted,
                            crate::i18n::trc("限制属性名集合（只能使用已登记属性名）"),
                        )
                        .on_hover_text(crate::i18n::trc(
                            "对应 attribute_registry 的 RESTRICTED；开启后设置属性时只能使用已登记或节点上已有的属性名",
                        ))
                        .changed()
                    {
                        action = Some(ManagerAction::SetGlobalRestricted(global_restricted));
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("新属性名："));
                        ui.add(
                            egui::TextEdit::singleline(&mut new_name)
                                .desired_width(180.0)
                                .hint_text(crate::i18n::trc("属性名")),
                        );
                        if ui.button(crate::i18n::trc("添加属性名")).clicked() {
                            action = Some(ManagerAction::AddEntry(new_name.clone()));
                            new_name.clear();
                        }
                    });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("登记属性名"))
                            .strong(),
                    );
                    if names.is_empty() {
                        ui.label(crate::i18n::trc("（尚无属性）"));
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("attr_manager_names")
                        .max_height(180.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for name in &names {
                                let entry = registry.entry(name);
                                let is_visible = entry.map(|e| e.visible).unwrap_or(false);
                                let is_restricted = entry.map(|e| e.restricted).unwrap_or(false);
                                let is_selected = selected.as_deref() == Some(name.as_str());
                                ui.horizontal_wrapped(|ui| {
                                    if ui.selectable_label(is_selected, name.as_str()).clicked() {
                                        selected = Some(name.clone());
                                        rename_to = name.clone();
                                        new_value.clear();
                                    }
                                    let mut vis = is_visible;
                                    if ui
                                        .checkbox(&mut vis, crate::i18n::trc("可见"))
                                        .changed()
                                    {
                                        action = Some(ManagerAction::SetVisible(
                                            name.clone(),
                                            vis,
                                        ));
                                    }
                                    let mut restricted = is_restricted;
                                    if ui
                                        .checkbox(&mut restricted, crate::i18n::trc("限制值"))
                                        .changed()
                                    {
                                        action = Some(ManagerAction::SetRestricted(
                                            name.clone(),
                                            restricted,
                                        ));
                                    }
                                    if is_restricted {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} {}",
                                                crate::i18n::trc("允许值"),
                                                entry.map(|e| e.values.len()).unwrap_or(0)
                                            ))
                                            .small()
                                            .color(muted),
                                        );
                                    }
                                });
                            }
                        });
                    ui.separator();
                    if let Some(sel) = selected.clone() {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}: {sel}",
                                crate::i18n::trc("当前属性名")
                            ))
                            .strong(),
                        );
                        let entry = registry.entry(&sel);
                        if entry.is_none() {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc(
                                    "该属性名来自节点属性，尚未在注册表中登记；勾选「可见」或「限制值」即可登记。",
                                ))
                                .small()
                                .color(muted),
                            );
                        }
                        ui.horizontal(|ui| {
                            ui.label(crate::i18n::trc("新名称："));
                            ui.add(
                                egui::TextEdit::singleline(&mut rename_to)
                                    .desired_width(160.0)
                                    .hint_text(crate::i18n::trc("属性名")),
                            );
                            if ui.button(crate::i18n::trc("重命名")).clicked() {
                                action = Some(ManagerAction::Rename(sel.clone(), rename_to.clone()));
                            }
                            if ui
                                .button(crate::i18n::trc("删除属性名"))
                                .on_hover_text(crate::i18n::trc(
                                    "从注册表删除该属性名，并删除所有节点上的同名属性（一次撤销）",
                                ))
                                .clicked()
                            {
                                action = Some(ManagerAction::Delete(sel.clone()));
                            }
                        });
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("允许值"))
                                .strong(),
                        );
                        let values: Vec<String> = entry
                            .map(|e| e.values.clone())
                            .unwrap_or_default();
                        if values.is_empty() {
                            ui.label(crate::i18n::trc("（暂无允许值）"));
                        }
                        for value in &values {
                            ui.horizontal(|ui| {
                                ui.label(format!("• {value}"));
                                if ui.small_button(crate::i18n::trc("移除")).clicked() {
                                    action = Some(ManagerAction::RemoveValue(
                                        sel.clone(),
                                        value.clone(),
                                    ));
                                }
                            });
                        }
                        ui.horizontal(|ui| {
                            ui.label(crate::i18n::trc("新值："));
                            ui.add(
                                egui::TextEdit::singleline(&mut new_value)
                                    .desired_width(160.0)
                                    .hint_text(crate::i18n::trc("允许值")),
                            );
                            if ui.button(crate::i18n::trc("添加允许值")).clicked() {
                                action = Some(ManagerAction::AddValue(
                                    sel.clone(),
                                    new_value.clone(),
                                ));
                                new_value.clear();
                            }
                        });
                        ui.label(
                            egui::RichText::new(crate::i18n::trc(
                                "仅受限属性需要允许值；未受限的属性可自由填写值。",
                            ))
                            .small()
                            .color(muted),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc(
                                "选择左侧属性名以管理允许值与重命名",
                            ))
                            .small()
                            .color(muted),
                        );
                    }
                    ui.separator();
                    if ui.button(crate::i18n::trc("关闭")).clicked() {
                        close_clicked = true;
                    }
                });
            });
        if close_clicked {
            open = false;
        }

        // 写回窗口输入状态（即使窗口被关闭也保留未提交文本，直到文档切换/重置）。
        self.attr_editor.manager.new_name = new_name;
        self.attr_editor.manager.selected = selected.clone();
        self.attr_editor.manager.rename_to = rename_to.clone();
        self.attr_editor.manager.new_value = new_value;
        if !open {
            self.attr_editor.manager.open = false;
        }
        if let Some(action) = action {
            match action {
                ManagerAction::SetViewMode(mode) => self.set_attribute_view_mode(mode, ctx),
                ManagerAction::SetFontSize(size) => {
                    self.set_attribute_registry_font_size(size, ctx)
                }
                ManagerAction::SetGlobalRestricted(value) => {
                    self.set_attribute_registry_restricted(value, ctx)
                }
                ManagerAction::AddEntry(name) => self.add_attribute_registry_entry(&name, ctx),
                ManagerAction::SetVisible(name, visible) => {
                    self.set_attribute_entry_visible(&name, visible, ctx)
                }
                ManagerAction::SetRestricted(name, restricted) => {
                    self.set_attribute_entry_restricted(&name, restricted, ctx)
                }
                ManagerAction::Rename(old, new) => {
                    self.rename_attribute_registry_entry(&old, &new, ctx);
                    if self.map.attribute_registry.entry(&new).is_some() {
                        self.attr_editor.manager.selected = Some(new.clone());
                        self.attr_editor.manager.rename_to = new;
                    }
                }
                ManagerAction::Delete(name) => {
                    self.remove_attribute_registry_entry(&name, ctx);
                    if self.map.attribute_registry.entry(&name).is_none() {
                        self.attr_editor.manager.selected = None;
                    }
                }
                ManagerAction::AddValue(name, value) => {
                    self.add_attribute_registry_value(&name, &value, ctx)
                }
                ManagerAction::RemoveValue(name, value) => {
                    self.remove_attribute_registry_value(&name, &value, ctx)
                }
            }
        }
    }

    /// T62：命令面板（Ctrl+Shift+P）。
    ///
    /// - 输入即按命令名称、英文键、分类或当前快捷键过滤；
    /// - ↑↓ 选择，Enter 执行，Esc 或关闭按钮退出；
    /// - 禁用命令仍显示在列表中并标注不可用原因，Enter/点击均不执行；
    /// - 打开期间由 `commands_modal_blocked` 屏蔽其它快捷键，输入框独占键盘。
    pub(crate) fn command_palette_window(&mut self, ctx: &Context) {
        let Some(mut state) = self.palette.take() else {
            return;
        };
        let is_mac = commands::is_macos();
        let lang = self.ui_lang();
        let bindings = self.prefs.bindings();
        let mut open = true;
        let mut close = false;
        let mut execute: Option<CommandId> = None;
        let mut notice = std::mem::take(&mut state.notice);
        let mut clicked_command: Option<CommandId> = None;

        // 先消费导航键：单行输入框不处理 ↑↓/Esc，Enter 也不应送进查询文本。
        let filtered_before = commands::search_commands(&state.query, &bindings, is_mac, lang);
        let (esc, up, down, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        // IME 组合期间的 Enter 是候选确认，不执行命令（与 T16 直接键入规则一致）。
        let ime_active = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))));
        if esc {
            close = true;
        }
        if !filtered_before.is_empty() {
            if up {
                state.selected = if state.selected == 0 {
                    filtered_before.len() - 1
                } else {
                    state.selected - 1
                };
            }
            if down {
                state.selected = (state.selected + 1) % filtered_before.len();
            }
            if state.selected >= filtered_before.len() {
                state.selected = filtered_before.len() - 1;
            }
            if enter && !ime_active && !close {
                let id = filtered_before[state.selected];
                if let Some(reason) = self.command_disabled_reason(id) {
                    notice = tr_fmt(lang, "“{}”不可用：{}", &[id.label_lang(lang), &reason]);
                } else {
                    execute = Some(id);
                    close = true;
                }
            }
        } else if enter {
            notice = tr(lang, "没有匹配的命令").to_string();
        }

        let muted = self.prefs.theme.text_muted();
        let warn = Color32::from_rgb(0xC0, 0x39, 0x2B);
        egui::Window::new(tr(lang, "命令面板"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(600.0)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 72.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr(lang, "命令："));
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut state.query)
                            .id(egui::Id::new("command_palette_input"))
                            .desired_width(400.0)
                            .hint_text(tr(
                                lang,
                                "搜索命令名称、英文键或快捷键，例如：保存、首选项、Ctrl+S…",
                            )),
                    );
                    if state.focus_pending {
                        resp.request_focus();
                        state.focus_pending = false;
                    }
                    if resp.changed() {
                        state.selected = 0;
                        notice.clear();
                    }
                });
                ui.label(
                    egui::RichText::new(tr(
                        lang,
                        "↑↓ 选择 · Enter 执行 · Esc 关闭；灰色项表示不可用并显示原因",
                    ))
                    .small()
                    .color(muted),
                );
                ui.separator();
                // 查询可能在本帧刚变化：按最新查询绘制列表。
                let results = commands::search_commands(&state.query, &bindings, is_mac, lang);
                if state.selected >= results.len() {
                    state.selected = results.len().saturating_sub(1);
                }
                if results.is_empty() {
                    ui.label(
                        egui::RichText::new(tr(lang, "没有匹配的命令"))
                            .color(muted)
                            .italics(),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| {
                            for (index, id) in results.iter().enumerate() {
                                let keys = commands::shortcut_label(&bindings, *id, is_mac);
                                let reason = self.command_disabled_reason(*id);
                                let enabled = reason.is_none();
                                let selected = index == state.selected;
                                ui.horizontal(|ui| {
                                    let resp = ui.add_enabled(
                                        enabled,
                                        egui::Button::new(id.label_lang(lang))
                                            .selected(selected)
                                            .min_size(Vec2::new(210.0, 22.0)),
                                    );
                                    if resp.clicked() {
                                        clicked_command = Some(*id);
                                    }
                                    if !keys.is_empty() {
                                        ui.label(egui::RichText::new(keys).color(muted).small());
                                    }
                                    if let Some(reason) = &reason {
                                        ui.label(
                                            egui::RichText::new(tr_fmt(
                                                lang,
                                                "不可用：{}",
                                                &[reason],
                                            ))
                                            .color(warn)
                                            .small(),
                                        );
                                    }
                                });
                            }
                        });
                }
                if !notice.is_empty() {
                    ui.separator();
                    ui.colored_label(warn, &notice);
                }
            });
        if let Some(id) = clicked_command {
            if execute.is_none() {
                execute = Some(id);
            }
            close = true;
        }

        if !open {
            close = true;
        }
        if close {
            Self::release_text_focus(ctx);
            self.palette = None;
        } else {
            state.notice = notice;
            self.palette = Some(state);
        }
        if let Some(id) = execute {
            // 命令面板关闭后再执行命令，避免执行结果窗口被面板遮挡或编辑器抢占焦点。
            self.execute_command(id, ctx);
        }
    }

    /// T62：首选项窗口（Ctrl+,）。
    ///
    /// 配置字体、折行、备份与视图；快捷键可改绑、显示冲突并重置为 FreeMind 方案。
    /// 编辑草稿，仅“应用”才写回并持久化；取消/关闭窗口不修改任何偏好。
    pub(crate) fn preferences_window(&mut self, ctx: &Context) {
        if !self.show_preferences {
            return;
        }
        let mut draft = self.prefs_edit.take().unwrap_or_else(|| self.prefs.clone());
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        let mut reset_all = false;
        let mut reset_keys = false;
        let mut set_binding: Option<(CommandId, commands::Shortcut)> = None;
        let mut msg = std::mem::take(&mut self.prefs_msg);
        let mut shortcut_target = self.prefs_shortcut_target;
        let mut shortcut_input = std::mem::take(&mut self.prefs_shortcut_input);
        let issues = self.prefs_issues.clone();
        let is_mac = commands::is_macos();
        let lang = draft.language.resolve(crate::i18n::system_locale());
        let warn = Color32::from_rgb(0xC0, 0x39, 0x2B);
        egui::Window::new(tr(lang, "首选项"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([620.0, 660.0])
            .show(ctx, |ui| {
                let muted = draft.theme.text_muted();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if !issues.is_empty() {
                        ui.colored_label(
                            warn,
                            tr_fmt(
                                lang,
                                "启动时发现 {} 项无效偏好，已逐项回退默认：",
                                &[&issues.len().to_string()],
                            ),
                        );
                        for issue in &issues {
                            ui.label(format!("  • {issue}"));
                        }
                        ui.separator();
                    }

                    // 字体与折行
                    ui.strong(tr(lang, "字体与折行"));
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "节点字号："));
                        ui.add(
                            egui::DragValue::new(&mut draft.node_font_size)
                                .range(9.0..=28.0)
                                .speed(0.5)
                                .suffix(" px"),
                        );
                        ui.label(tr(lang, "界面字号："));
                        ui.add(
                            egui::DragValue::new(&mut draft.ui_font_size)
                                .range(11.0..=22.0)
                                .speed(0.5)
                                .suffix(" px"),
                        );
                        ui.label(
                            egui::RichText::new(tr(lang, "主节点 +5 / 一级分支 +1.5"))
                                .color(muted)
                                .small(),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut draft.auto_wrap, tr(lang, "长文本自动折行"));
                        ui.add_enabled_ui(draft.auto_wrap, |ui| {
                            ui.label(tr(lang, "最大宽度："));
                            ui.add(
                                egui::DragValue::new(&mut draft.wrap_width)
                                    .range(120.0..=1200.0)
                                    .speed(5.0)
                                    .suffix(" px"),
                            );
                        });
                        ui.label(
                            egui::RichText::new(tr(lang, "界面字号缩放菜单/面板/弹窗文本"))
                                .color(muted)
                                .small(),
                        );
                    });
                    ui.separator();

                    // 备份
                    ui.strong(tr(lang, "备份与历史版本"));
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "草稿静默备份间隔："));
                        ui.add(
                            egui::DragValue::new(&mut draft.autosave_interval_secs)
                                .range(5..=3600)
                                .speed(5)
                                .suffix(tr(lang, " 秒")),
                        );
                        ui.label(tr(lang, "历史快照间隔："));
                        ui.add(
                            egui::DragValue::new(&mut draft.history_interval_secs)
                                .range(1..=86_400)
                                .speed(5)
                                .suffix(tr(lang, " 秒")),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "每个来源保留历史版本："));
                        ui.add(
                            egui::DragValue::new(&mut draft.history_limit)
                                .range(1..=200)
                                .speed(1)
                                .suffix(tr(lang, " 版")),
                        );
                    });
                    ui.separator();

                    // 视图
                    ui.strong(tr(lang, "视图"));
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "主题："));
                        ui.radio_value(&mut draft.theme, ThemeMode::Light, tr(lang, "浅色纸张"));
                        ui.radio_value(&mut draft.theme, ThemeMode::Dark, tr(lang, "深色护眼"));
                        ui.separator();
                        ui.label(tr(lang, "布局："));
                        ui.radio_value(&mut draft.layout_mode, LayoutMode::MindMap, tr(lang, "双向思维导图"));
                        ui.radio_value(
                            &mut draft.layout_mode,
                            LayoutMode::LogicRight,
                            tr(lang, "逻辑结构图"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "界面语言："));
                        for language in Language::ALL {
                            let label = match language {
                                Language::System => tr(lang, "跟随系统"),
                                Language::ZhCn => tr(lang, "简体中文"),
                                Language::En => tr(lang, "English"),
                            };
                            ui.radio_value(&mut draft.language, language, label);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut draft.show_outline, tr(lang, "左侧大纲面板"));
                        ui.checkbox(&mut draft.show_inspector, tr(lang, "右侧样式属性面板"));
                        ui.checkbox(&mut draft.show_minimap, tr(lang, "右下角缩略图"));
                        ui.checkbox(&mut draft.show_notes_panel, tr(lang, "底部常驻备注面板"));
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut draft.show_dot_grid, tr(lang, "画布点阵背景"));
                        ui.checkbox(
                            &mut draft.minimap_auto_hide,
                            tr(lang, "全图可见时自动收起缩略图"),
                        );
                        ui.checkbox(
                            &mut draft.wheel_pan,
                            tr(lang, "滚轮平移（Ctrl+滚轮缩放）"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "滚轮缩放灵敏度："));
                        ui.add(
                            egui::Slider::new(&mut draft.wheel_zoom_sensitivity, 0.0004..=0.0030)
                                .fixed_decimals(4),
                        )
                        .on_hover_text(tr(
                            lang,
                            "数值越大缩放越快；默认 0.0010（滚轮一格约 13%）",
                        ));
                        ui.label(
                            egui::RichText::new(tr(
                                lang,
                                "滚轮缩放已启用平滑过渡；也可勾选上方“滚轮平移”改为 Ctrl+滚轮缩放",
                            ))
                            .small()
                            .color(muted),
                        );
                    });
                    ui.separator();

                    // 快捷键
                    ui.strong(tr_fmt(lang, "快捷键（方案：{}）", &[tr(lang, commands::SCHEME_NAME)]));
                    let draft_bindings = draft.bindings();
                    let conflicts = commands::conflicts(&draft_bindings);
                    if conflicts.is_empty() {
                        ui.label(
                            egui::RichText::new(tr(
                                lang,
                                "当前无快捷键冲突；修改后点击“应用”写入偏好并立即生效。",
                            ))
                            .color(muted)
                            .small(),
                        );
                    } else {
                        ui.colored_label(
                            warn,
                            tr_fmt(
                                lang,
                                "检测到 {} 处快捷键冲突：冲突组合不会执行任何命令，请修改或恢复默认后再应用。",
                                &[&conflicts.len().to_string()],
                            ),
                        );
                        for conflict in &conflicts {
                            let names = conflict
                                .commands
                                .iter()
                                .map(|id| id.label_lang(lang))
                                .collect::<Vec<_>>()
                                .join("、");
                            ui.label(tr_fmt(
                                lang,
                                "  • {} 同时绑定到：{}",
                                &[&conflict.shortcut.display_text(is_mac), &names],
                            ));
                        }
                    }
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("prefs_shortcut_target")
                            .selected_text(format!(
                                "{}（{}）",
                                shortcut_target.label_lang(lang),
                                shortcut_target.spec().category.label_lang(lang)
                            ))
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for spec in commands::commands() {
                                    ui.selectable_value(
                                        &mut shortcut_target,
                                        spec.id,
                                        format!(
                                            "{}（{}）",
                                            spec.id.label_lang(lang),
                                            spec.category.label_lang(lang)
                                        ),
                                    );
                                }
                            });
                        ui.label(tr(lang, "新快捷键："));
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut shortcut_input)
                                .id(egui::Id::new("prefs_shortcut_input"))
                                .desired_width(140.0)
                                .hint_text(tr(lang, "如 Ctrl+Shift+P")),
                        );
                        let enter =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.button(tr(lang, "设置")).clicked() || enter {
                            let text = shortcut_input.trim().to_string();
                            if text.is_empty() {
                                msg = tr(lang, "请输入组合键，例如 Ctrl+Shift+P（留空不修改）").to_string();
                            } else {
                                match commands::Shortcut::parse(&text) {
                                    Err(e) => msg = tr_fmt(lang, "快捷键无效：{}", &[&e]),
                                    Ok(combo) => {
                                        // 先在草稿副本上检测冲突，避免写入冲突绑定。
                                        let mut probe = draft.clone();
                                        probe.key_bindings.insert(shortcut_target, combo);
                                        if let Some(c) =
                                            probe.conflicts().into_iter().find(|c| c.shortcut == combo)
                                        {
                                            let names = c
                                                .commands
                                                .iter()
                                                .map(|id| id.label_lang(lang))
                                                .collect::<Vec<_>>()
                                                .join("、");
                                            msg = tr_fmt(
                                                lang,
                                                "冲突：{} 已绑定到 {}，未修改；请先为其它命令改键或恢复默认",
                                                &[&combo.display_text(is_mac), &names],
                                            );
                                        } else {
                                            set_binding = Some((shortcut_target, combo));
                                            shortcut_input.clear();
                                            msg = tr_fmt(
                                                lang,
                                                "已修改“{}”为 {}（点击“应用”后生效）",
                                                &[
                                                    shortcut_target.label_lang(lang),
                                                    &combo.display_text(is_mac),
                                                ],
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .button(tr_fmt(
                                lang,
                                "恢复默认快捷键（{}）",
                                &[tr(lang, commands::SCHEME_NAME)],
                            ))
                            .clicked()
                        {
                            reset_keys = true;
                        }
                        if shortcut_target.spec().defaults.is_empty() {
                            ui.label(
                                egui::RichText::new(tr(lang, "该命令默认无快捷键；设置后覆盖默认"))
                                    .color(muted)
                                    .small(),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}{}",
                                    tr(lang, "默认："),
                                    commands::shortcut_label(
                                        &commands::default_bindings(),
                                        shortcut_target,
                                        is_mac
                                    )
                                ))
                                .color(muted)
                                .small(),
                            );
                        }
                    });
                    egui::CollapsingHeader::new(tr(lang, "当前快捷键一览"))
                        .default_open(false)
                        .show(ui, |ui| {
                            egui::Grid::new("prefs_bindings_grid")
                                .num_columns(3)
                                .striped(true)
                                .spacing([12.0, 2.0])
                                .show(ui, |ui| {
                                    ui.strong(tr(lang, "命令"));
                                    ui.strong(tr(lang, "快捷键"));
                                    ui.strong(tr(lang, "来源"));
                                    ui.end_row();
                                    for spec in commands::commands() {
                                        let keys = commands::shortcut_label(
                                            &draft_bindings,
                                            spec.id,
                                            is_mac,
                                        );
                                        ui.label(spec.id.label_lang(lang));
                                        ui.label(if keys.is_empty() {
                                            tr(lang, "（未绑定）").to_string()
                                        } else {
                                            keys
                                        });
                                        let custom = draft.key_bindings.contains_key(&spec.id);
                                        ui.label(if custom {
                                            tr(lang, "自定义")
                                        } else if spec.defaults.is_empty() {
                                            "—"
                                        } else {
                                            tr(lang, "默认")
                                        });
                                        ui.end_row();
                                    }
                                });
                        });
                    if !msg.is_empty() {
                        ui.separator();
                        ui.label(msg.as_str());
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(tr(lang, "应用")).clicked() {
                            apply = true;
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                        if ui
                            .button(tr(lang, "恢复默认设置（保留最近/收藏/预设）"))
                            .clicked()
                        {
                            reset_all = true;
                        }
                    });
                });
            });

        // 窗口闭包外统一结算操作，避免与界面借用冲突。
        self.prefs_shortcut_target = shortcut_target;
        self.prefs_shortcut_input = shortcut_input;
        if let Some((id, combo)) = set_binding {
            draft.key_bindings.insert(id, combo);
        }
        if reset_keys {
            draft.key_bindings.clear();
            msg = tr_fmt(
                lang,
                "已恢复默认快捷键（{}），点击“应用”后生效",
                &[tr(lang, commands::SCHEME_NAME)],
            );
        }
        if reset_all {
            draft.reset_configurable();
            msg = "已恢复默认设置（保留最近文件、收藏与过滤预设），点击“应用”后生效".to_string();
        }
        if apply {
            let conflicts = draft.conflicts();
            if !conflicts.is_empty() {
                // 有未解决冲突时拒绝应用，避免把不可执行的配置写入磁盘。
                apply = false;
                let details = conflicts
                    .iter()
                    .map(|c| c.shortcut.display_text(is_mac))
                    .collect::<Vec<_>>()
                    .join("、");
                msg = format!(
                    "存在未解决的快捷键冲突（{details}）：请修改冲突命令的快捷键或恢复默认后再应用"
                );
            }
        }
        if apply {
            self.prefs_msg.clear();
            self.prefs_edit = None;
            self.show_preferences = false;
            self.apply_prefs_draft(ctx, draft);
        } else if cancel || !open {
            Self::release_text_focus(ctx);
            self.prefs_edit = None;
            self.show_preferences = false;
            self.prefs_msg.clear();
        } else {
            self.prefs_msg = msg;
            self.prefs_edit = Some(draft);
        }
    }

    /// FreeMind 风格图标选择小窗：单击图标直接对当前选区增删，保持打开可连续点选多个。
    pub(crate) fn icon_picker_window(&mut self, ctx: &Context) {
        if !self.show_icon_picker {
            return;
        }
        let lang = self.ui_lang();
        let selected = self.selected;
        let selected_ids = self.selected_ids();
        let selected_count = selected_ids.len();
        let selected_icon_nodes = selected_ids
            .iter()
            .filter(|id| {
                self.map
                    .find(**id)
                    .map(|n| !n.icons.is_empty())
                    .unwrap_or(false)
            })
            .count();
        let primary_icons: Vec<String> = selected
            .and_then(|id| self.map.find(id))
            .map(|n| n.icons.clone())
            .unwrap_or_default();
        let primary_label = selected
            .and_then(|id| self.map.find(id))
            .map(|n| {
                let mut text = n.text.replace(['\n', '\r'], " ");
                if text.chars().count() > 32 {
                    text = text.chars().take(32).collect::<String>() + "…";
                }
                text
            })
            .unwrap_or_default();
        let icon_base_dir = self.map_base_dir();
        let muted = self.prefs.theme.text_muted();
        let writable = !self.prefs.read_only;
        let doc_uid = self.current_doc_uid();
        // 小窗与右侧面板的选择器状态分域，避免同帧打开时 egui Id 冲突或串检索词。
        let picker_scope = doc_uid ^ 0x4943_4f4e_5049_434b;
        let import_hover = if selected_count > 1 {
            crate::ui_fmt!(
                "导入 PNG/JPG/GIF/WebP/BMP 位图图标到地图 icons/（未保存时暂存），并添加到当前选中的 {} 个节点；\n拒绝 SVG/脚本与超大/损坏文件；不移动或删除用户原件",
                selected_count
            )
        } else {
            tr(
                lang,
                "导入 PNG/JPG/GIF/WebP/BMP 位图图标到地图 icons/（未保存时暂存），并添加到当前节点",
            )
            .to_string()
        };
        // 先收集动作，窗口闭包结束后再写文档，避免借用冲突。
        enum PickerAction {
            ToggleIcon(String),
            RemoveLast,
            ClearAll,
            ImportCustom,
        }
        let mut action: Option<PickerAction> = None;
        let mut open = self.show_icon_picker;
        let title = format!(
            "{}{}",
            tr(lang, "选择图标"),
            self.key_hint(CommandId::ShowIconPicker)
        );
        let screen = ctx.screen_rect();
        egui::Window::new(title)
            .open(&mut open)
            .default_size([336.0, 440.0])
            .default_pos(egui::pos2(
                (screen.right() - 372.0).max(8.0),
                screen.top() + 64.0,
            ))
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                if !writable {
                    ui.label(
                        egui::RichText::new(tr(lang, "只读模式：图标修改会被拒绝；仍可查看"))
                            .small()
                            .color(muted),
                    );
                }
                if selected.is_none() {
                    ui.label(tr(
                        lang,
                        "未选择节点：请先在画布或大纲中选中一个节点，再点击图标",
                    ));
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(tr(
                            lang,
                            "在画布或大纲选中节点后，这个图标小窗会保持打开，直接点击图标即可添加或移除。",
                        ))
                        .small()
                        .color(muted),
                    );
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(tr(lang, "当前节点："))
                            .small()
                            .color(muted),
                    );
                    ui.label(egui::RichText::new(primary_label.as_str()).strong());
                });
                if selected_count > 1 {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "已选 {} 个节点：点击图标将批量应用到全部选中节点（主选节点图标高亮）",
                            selected_count
                        ))
                        .small()
                        .color(muted),
                    );
                }
                ui.separator();
                if let Some(code) = icon_palette_ui(
                    ui,
                    &primary_icons,
                    28.0,
                    icon_base_dir.as_deref(),
                    picker_scope,
                ) {
                    action = Some(PickerAction::ToggleIcon(code));
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            writable && !primary_icons.is_empty(),
                            egui::Button::new(tr(lang, "移除最后图标")),
                        )
                        .on_hover_text(tr(
                            lang,
                            "移除主选节点的最后一个图标（多选时同步移除各节点中同名图标）",
                        ))
                        .clicked()
                    {
                        action = Some(PickerAction::RemoveLast);
                    }
                    let clear_label = if selected_count > 1 {
                        crate::ui_fmt!("清除全部图标（{} 个选中）", selected_count)
                    } else {
                        tr(lang, "清除全部图标").to_string()
                    };
                    if ui
                        .add_enabled(
                            writable && selected_icon_nodes > 0,
                            egui::Button::new(clear_label),
                        )
                        .clicked()
                    {
                        action = Some(PickerAction::ClearAll);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            writable,
                            egui::Button::new(tr(lang, "导入自定义图标…")),
                        )
                        .on_hover_text(import_hover.as_str())
                        .clicked()
                    {
                        action = Some(PickerAction::ImportCustom);
                    }
                    if selected_count > 1 {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "主选 {} 个图标；{} 个选中节点含图标",
                                primary_icons.len(),
                                selected_icon_nodes
                            ))
                            .small()
                            .color(muted),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!("已选 {} 个", primary_icons.len()))
                                .small()
                                .color(muted),
                        );
                    }
                });
                ui.label(
                    egui::RichText::new(tr(
                        lang,
                        "点击图标直接应用到当前选区；全部选中节点已有该图标时点击会移除；小窗保持打开，可连续点选多个，无需重复打开菜单。",
                    ))
                    .small()
                    .color(muted),
                );
            });
        self.show_icon_picker = open;
        let Some(primary) = selected else {
            return;
        };
        match action {
            Some(PickerAction::ToggleIcon(code)) => self.toggle_node_icon(primary, &code, ctx),
            Some(PickerAction::RemoveLast) => {
                if let Some(index) = primary_icons.len().checked_sub(1) {
                    self.remove_node_icon_at(primary, index, ctx);
                }
            }
            Some(PickerAction::ClearAll) => self.clear_node_icons(primary, ctx),
            Some(PickerAction::ImportCustom) => self.import_custom_icon_dialog(ctx),
            None => {}
        }
    }
}
