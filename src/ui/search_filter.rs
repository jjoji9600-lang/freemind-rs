//! 浮动搜索条与条件过滤窗口。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 浮动搜索条（Ctrl+F）
    // -----------------------------------------------------------------------

    pub(crate) fn search_bar(&mut self, ctx: &Context) {
        let lang = self.ui_lang();
        egui::Area::new(egui::Id::new("search_bar"))
            .anchor(Align2::RIGHT_TOP, Vec2::new(-16.0, 42.0))
            .show(ctx, |ui| {
                egui::Frame::window(ui.style()).show(ui, |ui| {
                    // 限制搜索条最大宽度，避免长结果标签把浮窗无限撑宽（T22）。
                    ui.set_max_width(560.0);
                    let muted = self.prefs.theme.text_muted();
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, "查找："));
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search.query)
                                .desired_width(190.0)
                                .hint_text(tr(lang, "搜索标题或备注…")),
                        );
                        if self.search.focus_input {
                            resp.request_focus();
                            self.search.focus_input = false;
                        }
                        if resp.changed() {
                            self.search.confirm_lossy = false;
                            self.refresh_search(true);
                        }
                        let scope_before = self.search.scope;
                        egui::ComboBox::from_id_salt("search_scope")
                            .selected_text(match self.search.scope {
                                SearchScope::Both => tr(lang, "标题+备注"),
                                SearchScope::Title => tr(lang, "仅标题"),
                                SearchScope::Note => tr(lang, "仅备注"),
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.search.scope,
                                    SearchScope::Both,
                                    tr(lang, "标题+备注"),
                                );
                                ui.selectable_value(
                                    &mut self.search.scope,
                                    SearchScope::Title,
                                    tr(lang, "仅标题"),
                                );
                                ui.selectable_value(
                                    &mut self.search.scope,
                                    SearchScope::Note,
                                    tr(lang, "仅备注"),
                                );
                            });
                        if self.search.scope != scope_before {
                            self.search.confirm_lossy = false;
                            self.refresh_search(true);
                        }
                        // T22：查找范围（整图 / 当前分支，当前分支含折叠隐藏后代）
                        let range_before = self.search.range;
                        egui::ComboBox::from_id_salt("search_range")
                            .width(80.0)
                            .selected_text(self.search.range.label())
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.search.range,
                                    SearchRange::WholeMap,
                                    tr(lang, "整图"),
                                );
                                ui.selectable_value(
                                    &mut self.search.range,
                                    SearchRange::Branch,
                                    tr(lang, "当前分支"),
                                );
                            });
                        if self.search.range != range_before {
                            self.search.confirm_lossy = false;
                            self.refresh_search(true);
                        }
                        let enter = resp.has_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
                        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
                        if enter {
                            let shift = ctx.input(|i| i.modifiers.shift);
                            self.search_step(!shift);
                        }
                        if esc {
                            // T22：Esc 与 ×/顶栏关闭一致，恢复搜索前的折叠状态。
                            self.close_search();
                        }

                        let count_text = if self.search.error.is_some() {
                            tr(lang, "表达式错误").to_string()
                        } else if self.search.query.trim().is_empty() {
                            "0/0".to_string()
                        } else if self.search.matches.is_empty() {
                            tr(lang, "无匹配").to_string()
                        } else {
                            if lang == UiLocale::En {
                                format!(
                                    "{}/{} · {} matches",
                                    self.search.current + 1,
                                    self.search.matches.len(),
                                    self.search.occurrences
                                )
                            } else {
                                crate::ui_fmt!(
                                    "{}/{} · {} 处",
                                    self.search.current + 1,
                                    self.search.matches.len(),
                                    self.search.occurrences
                                )
                            }
                        };
                        ui.label(
                            egui::RichText::new(count_text)
                                .color(self.prefs.theme.text_muted())
                                .small(),
                        );

                        if ui
                            .add_enabled(!self.search.matches.is_empty(), egui::Button::new("↑"))
                            .on_hover_text(tr(lang, "上一个 (Shift+Enter)"))
                            .clicked()
                        {
                            self.search_step(false);
                        }
                        if ui
                            .add_enabled(!self.search.matches.is_empty(), egui::Button::new("↓"))
                            .on_hover_text(tr(lang, "下一个 (Enter)"))
                            .clicked()
                        {
                            self.search_step(true);
                        }
                        // T22：结果列表开关；关闭列表时恢复临时展开的折叠状态。
                        let results_open = self.search.show_results;
                        let results_label = if results_open {
                            tr(lang, "隐藏结果").to_string()
                        } else if lang == UiLocale::En {
                            format!("Results ({})", self.search.matches.len())
                        } else {
                            crate::ui_fmt!("结果({})", self.search.matches.len())
                        };
                        if ui
                            .selectable_label(results_open, results_label)
                            .on_hover_text(tr(lang, "显示/隐藏匹配结果列表；点击条目可跳转"))
                            .clicked()
                        {
                            self.set_search_results_visible(!results_open);
                        }
                        if ui.button("×").on_hover_text(tr(lang, "关闭 (Esc)")).clicked() {
                            self.close_search();
                        }
                    });
                    // T22：高级查找选项行（区分大小写 / 正则 / 当前分支提示）
                    ui.horizontal(|ui| {
                        let case_before = self.search.case_sensitive;
                        let regex_before = self.search.regex;
                        ui.checkbox(&mut self.search.case_sensitive, tr(lang, "区分大小写"))
                            .on_hover_text(tr(lang, "字面量与正则均按大小写精确匹配"));
                        ui.checkbox(&mut self.search.regex, tr(lang, "正则"))
                            .on_hover_text(if lang == UiLocale::En {
                                crate::i18n::trc("Match with a regular expression, e.g. ^报告\\d+$; invalid patterns show an error")
                            } else {
                                crate::i18n::trc("按正则表达式匹配，例如 ^报告\\d+$；非法表达式会提示")
                            });
                        // T72：拼音与简繁匹配、结果自然排序（均为可选增强，不修改原文）。
                        let pinyin_before = self.search.pinyin;
                        ui.checkbox(&mut self.search.pinyin, tr(lang, "拼音"))
                            .on_hover_text(tr(lang, "全拼与首字母均可匹配：如 xmgl 可找到“项目管理”；仅字面量模式生效"));
                        let traditional_before = self.search.traditional;
                        ui.checkbox(&mut self.search.traditional, tr(lang, "简繁"))
                            .on_hover_text(tr(lang, "简繁匹配：查询与文本统一按简体比较，不修改原文"));
                        let natural_before = self.search.natural_sort;
                        ui.checkbox(&mut self.search.natural_sort, tr(lang, "自然排序"))
                            .on_hover_text(tr(lang, "结果按标题自然排序（拼音序，数字段按数值）"));
                        if case_before != self.search.case_sensitive
                            || regex_before != self.search.regex
                            || pinyin_before != self.search.pinyin
                            || traditional_before != self.search.traditional
                            || natural_before != self.search.natural_sort
                        {
                            self.search.confirm_lossy = false;
                            self.refresh_search(true);
                        }
                        if self.search.range == SearchRange::Branch {
                            let branch_label = match self
                                .search
                                .branch_root
                                .and_then(|id| self.map.find(id))
                            {
                                Some(node) => {
                                    let mut title = node_title_plain(node)
                                        .replace(['\n', '\r'], " ")
                                        .trim()
                                        .to_string();
                                    if title.is_empty() {
                                        title = tr(lang, "（无标题）").to_string();
                                    }
                                    if title.chars().count() > 14 {
                                        title = title.chars().take(13).collect::<String>() + "…";
                                    }
                                    if lang == UiLocale::En {
                                        format!("Branch: {title}")
                                    } else {
                                        crate::ui_fmt!("分支：{title}")
                                    }
                                }
                                None => {
                                    if lang == UiLocale::En {
                                        "Branch: whole map (no valid selection)".to_string()
                                    } else {
                                        crate::i18n::trc("分支：整图（无有效主选）").to_string()
                                    }
                                }
                            };
                            ui.label(
                                egui::RichText::new(branch_label)
                                    .color(muted)
                                    .small(),
                            );
                        }
                    });
                    // T22：非法正则等错误明确显示在搜索栏内，不显示旧匹配。
                    if let Some(error) = self.search.error.clone() {
                        ui.colored_label(
                            Color32::from_rgb(0xdc, 0x26, 0x26),
                            crate::i18n::tt(&error),
                        );
                    }
                    if self.search.open && self.search.replace_open {
                        ui.horizontal(|ui| {
                            ui.label(tr(lang, "替换："));
                            let replace_resp = ui.add(
                                egui::TextEdit::singleline(&mut self.search.replace)
                                    .desired_width(190.0)
                                    .hint_text(tr(lang, "替换为…")),
                            );
                            if replace_resp.changed() {
                                self.search.confirm_lossy = false;
                            }
                            let can_replace = !self.search.query.trim().is_empty()
                                && !self.search.matches.is_empty()
                                && !self.replace_blocked()
                                && !self.prefs.read_only
                                && !self.replace_advanced_disabled();
                            let allow_lossy = self.search.confirm_lossy;
                            let current_label = if allow_lossy {
                                tr(lang, "确认替换当前")
                            } else {
                                tr(lang, "替换当前")
                            };
                            if ui
                                .add_enabled(can_replace, egui::Button::new(current_label))
                                .on_hover_text(tr(lang, "只替换当前命中节点中的第一处"))
                                .clicked()
                            {
                                self.replace_current(ctx, allow_lossy);
                            }
                            let all_label = if allow_lossy {
                                tr(lang, "确认全部替换")
                            } else {
                                tr(lang, "全部替换")
                            };
                            if ui
                                .add_enabled(can_replace, egui::Button::new(all_label))
                                .on_hover_text(tr(lang, "替换当前范围内的全部出现，一步撤销"))
                                .clicked()
                            {
                                self.replace_all(ctx, allow_lossy);
                            }
                        });
                        // T22：高级模式下替换规则与当前查找不一致，明确禁用提示。
                        if self.replace_advanced_disabled() {
                            ui.colored_label(
                                Color32::from_rgb(0xd9, 0x77, 0x06),
                                crate::i18n::trc("高级查找（正则/区分大小写/当前分支）启用时替换不可用；请切回“整图 + 不区分大小写 + 字面量”。"),
                            );
                        }
                        if self.prefs.read_only {
                            ui.colored_label(
                                Color32::from_rgb(0xd9, 0x77, 0x06),
                                crate::i18n::trc("只读模式：查找仍可用，替换已禁用。"),
                            );
                        }
                        if self.search.confirm_lossy {
                            ui.colored_label(
                                Color32::from_rgb(0xd9, 0x77, 0x06),
                                crate::i18n::trc("部分命中含富文本标题或带格式备注，继续替换将只保留纯文本；请再次点击「确认…」按钮。"),
                            );
                        }
                    }
                    // T22：结果列表（虚拟滚动 + 最大高度，匹配很多时也不卡死、不无限撑高）
                    if self.search.show_results && !self.search.query.trim().is_empty() {
                        if self.search.error.is_none() && self.search.matches.is_empty() {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("没有匹配的节点"))
                                    .color(muted)
                                    .small(),
                            );
                        } else if !self.search.matches.is_empty() {
                            ui.separator();
                            let total = self.search.matches.len();
                            let current = self.search.current.min(total.saturating_sub(1));
                            let row_height =
                                ui.text_style_height(&egui::TextStyle::Body)
                                    + ui.spacing().item_spacing.y;
                            let scroll_to_current = self.search.scroll_to_current;
                            let mut goto: Option<usize> = None;
                            {
                                let search = &self.search;
                                egui::ScrollArea::vertical()
                                    .id_salt("search_results")
                                    .max_height(220.0)
                                    .max_width(540.0)
                                    .auto_shrink([false, true])
                                    .show_rows(ui, row_height, total, |ui, row_range| {
                                        for i in row_range {
                                            let label = search
                                                .labels
                                                .get(i)
                                                .map(String::as_str)
                                                .unwrap_or(tr(lang, "（无标题）"));
                                            let item = ui.selectable_label(
                                                i == current,
                                                format!("{}. {}", i + 1, label),
                                            );
                                            if i == current && scroll_to_current {
                                                item.scroll_to_me(Some(egui::Align::Center));
                                            }
                                            if item.clicked() {
                                                goto = Some(i);
                                            }
                                        }
                                    });
                            }
                            self.search.scroll_to_current = false;
                            if let Some(i) = goto {
                                self.search.current = i;
                                if let Some(&id) = self.search.matches.get(i) {
                                    self.search_jump_to(id);
                                }
                            }
                        }
                    }
                });
            });
    }

    // -----------------------------------------------------------------------
    // 条件过滤窗口（T23）
    // -----------------------------------------------------------------------

    pub(crate) fn filter_window(&mut self, ctx: &Context) {
        let muted = self.prefs.theme.text_muted();
        let mut open = self.filter.open;
        let mut action: Option<FilterPanelAction> = None;
        egui::Window::new(crate::i18n::trc("条件过滤"))
            .open(&mut open)
            .resizable(true)
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(
                        crate::i18n::trc("按图标、颜色、时间、属性、文字或当前选区筛选；支持单个/整体 NOT、显示后代与视图展开。"),
                    )
                    .small()
                    .color(muted),
                );
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("组合逻辑："));
                    ui.selectable_value(
                        &mut self.filter.logic,
                        FilterLogic::And,
                        crate::i18n::trc("AND（全部满足）"),
                    );
                    ui.selectable_value(&mut self.filter.logic, FilterLogic::Or, crate::i18n::trc("OR（任一满足）"));
                });
                ui.checkbox(
                    &mut self.filter.negate,
                    crate::i18n::trc("NOT：取反整个过滤结果"),
                )
                .on_hover_text(crate::i18n::trc(
                    "对 AND/OR 组合后的整体结果取反；单个条件取反请用条件行的 NOT",
                ));
                ui.checkbox(
                    &mut self.filter.show_descendants,
                    crate::i18n::trc("显示匹配项的后代"),
                )
                .on_hover_text(crate::i18n::trc(
                    "匹配节点的后代也显示（FreeMind Show Descendants）；祖先仍显示",
                ));
                ui.checkbox(
                    &mut self.filter.unfold_ancestors,
                    crate::i18n::trc("展开过滤节点（仅视图）"),
                )
                .on_hover_text(crate::i18n::trc(
                    "在视图层临时展开过滤祖先/匹配节点；不修改文档折叠、脏标记或撤销栈",
                ));
                ui.separator();
                ui.label(
                    egui::RichText::new(crate::ui_fmt!("条件（{} 项）", self.filter.conditions.len()))
                        .strong(),
                );
                let mut remove_index: Option<usize> = None;
                let mut toggle_not_index: Option<usize> = None;
                for (i, condition) in self.filter.conditions.iter_mut().enumerate() {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            let is_not = matches!(condition, FilterCondition::Not(_));
                            if ui
                                .selectable_label(is_not, "NOT")
                                .on_hover_text(crate::i18n::trc("取反该条件（NOT）"))
                                .clicked()
                            {
                                toggle_not_index = Some(i);
                            }
                            if let FilterCondition::Not(inner) = &*condition {
                                ui.label(format!(
                                    "{} · NOT · {}",
                                    i + 1,
                                    inner.kind_label()
                                ));
                            } else {
                                ui.label(format!("{} · {}", i + 1, condition.kind_label()));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button(crate::i18n::trc("删除")).clicked() {
                                        remove_index = Some(i);
                                    }
                                },
                            );
                        });
                        if matches!(
                            condition,
                            FilterCondition::Text { .. }
                                | FilterCondition::IconNotContained { .. }
                                | FilterCondition::AttributeNotExists { .. }
                                | FilterCondition::AttributeCompare { .. }
                                | FilterCondition::Selected
                        ) {
                            filter_condition_editor_ui(ui, condition, i, 0);
                        } else {
                            match condition {
                            FilterCondition::Icon { icon } => {
                                let selected = if icon.trim() == "*" {
                                    crate::i18n::trc("任意图标").to_string()
                                } else if icon.trim().is_empty() {
                                    crate::i18n::trc("选择图标…").to_string()
                                } else {
                                    icon.clone()
                                };
                                egui::ComboBox::from_id_salt(("filter_icon", i))
                                    .selected_text(selected)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(icon, "*".to_string(), crate::i18n::trc("任意图标"));
                                        for def in icons::CATALOG {
                                            ui.selectable_value(
                                                icon,
                                                def.code.to_string(),
                                                format!("{} ({})", def.label, def.code),
                                            );
                                        }
                                    });
                            }
                            FilterCondition::Color { field, hex } => {
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_id_salt(("filter_color_field", i))
                                        .selected_text(field.label())
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                field,
                                                FilterColorField::Text,
                                                crate::i18n::trc("文字色"),
                                            );
                                            ui.selectable_value(
                                                field,
                                                FilterColorField::Background,
                                                crate::i18n::trc("背景色"),
                                            );
                                            ui.selectable_value(
                                                field,
                                                FilterColorField::Any,
                                                crate::i18n::trc("文字或背景色"),
                                            );
                                        });
                                    ui.add(
                                        egui::TextEdit::singleline(hex)
                                            .desired_width(120.0)
                                            .hint_text(crate::i18n::trc("#ff0000 或颜色名")),
                                    );
                                });
                            }
                            FilterCondition::Time { field, op, days } => {
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_id_salt(("filter_time_field", i))
                                        .selected_text(field.label())
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                field,
                                                FilterTimeField::Modified,
                                                crate::i18n::trc("修改时间"),
                                            );
                                            ui.selectable_value(
                                                field,
                                                FilterTimeField::Created,
                                                crate::i18n::trc("创建时间"),
                                            );
                                        });
                                    egui::ComboBox::from_id_salt(("filter_time_op", i))
                                        .selected_text(op.label())
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                op,
                                                FilterTimeOp::WithinDays,
                                                crate::i18n::trc("最近 N 天内"),
                                            );
                                            ui.selectable_value(
                                                op,
                                                FilterTimeOp::OlderThanDays,
                                                crate::i18n::trc("早于 N 天前"),
                                            );
                                        });
                                    ui.add(
                                        egui::DragValue::new(days)
                                            .range(0..=36500)
                                            .suffix(crate::i18n::trc(" 天")),
                                    );
                                });
                            }
                            FilterCondition::Attribute { key, value } => {
                                ui.horizontal(|ui| {
                                    ui.label(crate::i18n::trc("键"));
                                    ui.add(
                                        egui::TextEdit::singleline(key)
                                            .desired_width(90.0)
                                            .hint_text(crate::i18n::trc("属性名")),
                                    );
                                    ui.label(crate::i18n::trc("值"));
                                    let mut text = value.clone().unwrap_or_default();
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut text)
                                            .desired_width(100.0)
                                            .hint_text(crate::i18n::trc("留空=仅要求存在")),
                                    );
                                    if resp.changed() {
                                        *value = if text.is_empty() { None } else { Some(text) };
                                    }
                                });
                            }
                            FilterCondition::Not(inner) => {
                                ui.label(crate::i18n::trc("NOT：对子条件取反"));
                                match inner.as_mut() {
                                    FilterCondition::Group { logic, conditions } => {
                                        filter_group_summary_ui(ui, *logic, conditions, 1);
                                    }
                                    other => filter_condition_editor_ui(ui, other, i, 1),
                                }
                            }
                            FilterCondition::Group { logic, conditions } => {
                                filter_group_summary_ui(ui, *logic, conditions, 1);
                            }
                            _ => {}
                        }
                        }
                    });
                }
                if let Some(index) = remove_index {
                    if index < self.filter.conditions.len() {
                        self.filter.conditions.remove(index);
                    }
                }
                if let Some(index) = toggle_not_index {
                    if let Some(slot) = self.filter.conditions.get_mut(index) {
                        let current =
                            std::mem::replace(slot, FilterCondition::Selected);
                        *slot = match current {
                            FilterCondition::Not(inner) => *inner,
                            other => FilterCondition::Not(Box::new(other)),
                        };
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button(crate::i18n::trc("＋ 图标条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Icon {
                            icon: "idea".to_string(),
                        });
                    }
                    if ui.button(crate::i18n::trc("＋ 颜色条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Color {
                            field: FilterColorField::Text,
                            hex: "#ff0000".to_string(),
                        });
                    }
                    if ui.button(crate::i18n::trc("＋ 时间条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Time {
                            field: FilterTimeField::Modified,
                            op: FilterTimeOp::WithinDays,
                            days: 7,
                        });
                    }
                    if ui.button(crate::i18n::trc("＋ 属性条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Attribute {
                            key: String::new(),
                            value: None,
                        });
                    }
                    if ui.button(crate::i18n::trc("＋ 文字条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Text {
                            op: FilterCompareOp::Contains,
                            value: String::new(),
                            ignore_case: false,
                        });
                    }
                    if ui.button(crate::i18n::trc("＋ 图标不含")).clicked() {
                        self.filter.conditions
                            .push(FilterCondition::IconNotContained {
                                icon: "idea".to_string(),
                            });
                    }
                    if ui.button(crate::i18n::trc("＋ 属性不存在")).clicked() {
                        self.filter.conditions
                            .push(FilterCondition::AttributeNotExists {
                                key: String::new(),
                            });
                    }
                    if ui.button(crate::i18n::trc("＋ 属性比较")).clicked() {
                        self.filter.conditions
                            .push(FilterCondition::AttributeCompare {
                                key: String::new(),
                                op: FilterCompareOp::Eq,
                                value: String::new(),
                                ignore_case: false,
                            });
                    }
                    if ui.button(crate::i18n::trc("＋ 选区条件")).clicked() {
                        self.filter.conditions.push(FilterCondition::Selected);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::trc("应用过滤")).clicked() {
                        action = Some(FilterPanelAction::Apply);
                    }
                    if ui
                        .add_enabled(self.filter.active, egui::Button::new(crate::i18n::trc("清除过滤")))
                        .clicked()
                    {
                        action = Some(FilterPanelAction::Clear);
                    }
                    if ui
                        .add_enabled(
                            self.filter.active && !self.filter.matches.is_empty(),
                            egui::Button::new(crate::i18n::trc("选中全部匹配")),
                        )
                        .clicked()
                    {
                        action = Some(FilterPanelAction::SelectMatches);
                    }
                });
                let status = if self.filter.active {
                    if self.filter.matches.is_empty() {
                        crate::i18n::trc("已生效：没有匹配节点（仅显示根节点）；可调整条件后重新应用或清除。")
                            .to_string()
                    } else {
                        crate::ui_fmt!(
                            "已生效：{} 个匹配节点（批处理只作用于当前明确选中的节点）。",
                            self.filter.matches.len()
                        )
                    }
                } else {
                    crate::i18n::trc("未应用过滤（编辑条件后点击“应用过滤”）。").to_string()
                };
                ui.label(egui::RichText::new(status).small().color(muted));
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(crate::i18n::trc("加载 .mmfilter…"))
                        .on_hover_text(crate::i18n::trc(
                            "加载 FreeMind 1.0.1 条件过滤文件；损坏文件不修改当前过滤",
                        ))
                        .clicked()
                    {
                        action = Some(FilterPanelAction::LoadMmfilter);
                    }
                    if ui
                        .button(crate::i18n::trc("保存 .mmfilter…"))
                        .on_hover_text(crate::i18n::trc(
                            "导出当前条件为 FreeMind .mmfilter（不含选区/颜色/时间条件）",
                        ))
                        .clicked()
                    {
                        action = Some(FilterPanelAction::SaveMmfilter);
                    }
                    ui.label(
                        egui::RichText::new(crate::i18n::trc(
                            "FreeMind .mmfilter 仅含文字/图标/属性与 AND-OR/NOT；选区、颜色、时间请用本应用预设。",
                        ))
                        .small()
                        .color(muted),
                    );
                });
                ui.separator();
                ui.label(egui::RichText::new(crate::i18n::trc("保存预设")).strong());
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter.preset_name)
                            .desired_width(150.0)
                            .hint_text(crate::i18n::trc("预设名称")),
                    );
                    let name = self.filter.preset_name.trim().to_string();
                    let can_save = !name.is_empty() && !self.filter.conditions.is_empty();
                    if ui
                        .add_enabled(can_save, egui::Button::new(crate::i18n::trc("保存预设")))
                        .clicked()
                    {
                        action = Some(FilterPanelAction::SavePreset(name));
                    }
                });
                if self.prefs.filter_presets.is_empty() {
                    ui.label(egui::RichText::new(crate::i18n::trc("暂无保存的预设")).small().color(muted));
                } else {
                    let presets: Vec<(String, String)> = self
                        .prefs
                        .filter_presets
                        .iter()
                        .map(|preset| {
                            let summary: Vec<String> =
                                preset.conditions.iter().map(|c| c.summary()).collect();
                            let mut flags = String::new();
                            if preset.negate {
                                flags.push_str("NOT ");
                            }
                            if preset.show_descendants {
                                flags.push_str(crate::i18n::trc("显示匹配项的后代"));
                                flags.push(' ');
                            }
                            if preset.unfold_ancestors {
                                flags.push_str(crate::i18n::trc("展开过滤节点（仅视图）"));
                                flags.push(' ');
                            }
                            (
                                preset.name.clone(),
                                format!(
                                    "{}{} · {} · {}",
                                    flags,
                                    preset.logic.label(),
                                    preset.conditions.len(),
                                    summary.join("；")
                                ),
                            )
                        })
                        .collect();
                    for (name, summary) in presets {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{name}：{summary}")).small(),
                            );
                            if ui.small_button(crate::i18n::trc("加载")).clicked() {
                                action = Some(FilterPanelAction::LoadPreset(name.clone()));
                            }
                            if ui.small_button(crate::i18n::trc("删除")).clicked() {
                                action = Some(FilterPanelAction::DeletePreset(name.clone()));
                            }
                        });
                    }
                }
            });
        self.filter.open = open;
        match action {
            Some(FilterPanelAction::Apply) => {
                self.apply_filter(ctx);
            }
            Some(FilterPanelAction::Clear) => self.clear_filter(ctx),
            Some(FilterPanelAction::SelectMatches) => self.select_all_filter_matches(ctx),
            Some(FilterPanelAction::SavePreset(name)) => {
                self.save_filter_preset(&name, ctx);
            }
            Some(FilterPanelAction::LoadPreset(name)) => {
                self.load_filter_preset(&name, ctx);
            }
            Some(FilterPanelAction::DeletePreset(name)) => {
                self.delete_filter_preset(&name, ctx);
            }
            Some(FilterPanelAction::LoadMmfilter) => {
                self.load_filter_mmfilter_dialog(ctx);
            }
            Some(FilterPanelAction::SaveMmfilter) => {
                self.save_filter_mmfilter_dialog(ctx);
            }
            None => {}
        }
    }
}
