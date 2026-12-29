//! 右侧属性与样式面板、底部常驻备注面板。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 右侧属性与样式面板
    // -----------------------------------------------------------------------

    pub(crate) fn inspector_panel(&mut self, ctx: &Context) {
        let sel = self.selected;
        let muted = self.prefs.theme.text_muted();
        let is_l1 = sel
            .map(|id| self.map.parent_of(id) == Some(self.map.root.id))
            .unwrap_or(false);
        // 没有显式设置字号时，面板显示该节点按层级实际使用的默认字号
        let default_font_size = sel
            .and_then(|id| self.map.depth_of(id))
            .map(|depth| self.style.font_size(depth))
            .unwrap_or(self.style.node_font);
        let snap = sel.and_then(|id| self.map.find(id).cloned());
        // 颜色输入缓冲随选中节点同步（节点未变时保留用户正在编辑的文本）
        if let Some(node) = &snap {
            self.color_inputs.sync(node);
        } else if sel.is_none() {
            self.color_inputs.node = None;
        }
        let sel_clone_members = sel.and_then(|id| self.map.clone_members_of(id));
        let sel_clone_member_of = sel.and_then(|id| self.map.clone_involvement(id));
        let arrow_labels: Vec<(usize, String, String)> = snap
            .as_ref()
            .map(|n| {
                n.arrowlinks
                    .iter()
                    .enumerate()
                    .map(|(idx, a)| {
                        let (title, missing) = match a.target {
                            Some(t) => match self.map.find(t) {
                                Some(tn) => (tn.text.clone(), false),
                                None => (a.destination.clone(), true),
                            },
                            None => (a.destination.clone(), true),
                        };
                        let target_text = if missing {
                            crate::ui_fmt!("{title}（目标缺失，保留 DESTINATION）")
                        } else {
                            title
                        };
                        // T39：摘要显示方向、颜色、形状、控制点与保留的未知扩展属性数量。
                        let mut parts: Vec<String> = Vec::new();
                        if let Some(dir) = ArrowDirection::from_link(a) {
                            parts.push(dir.label().to_string());
                        } else {
                            parts.push(crate::ui_fmt!(
                                "方向自定义（起点={}，终点={}）",
                                a.start_arrow
                                    .as_deref()
                                    .unwrap_or(crate::i18n::trc("（空）")),
                                a.end_arrow.as_deref().unwrap_or(crate::i18n::trc("（空）"))
                            ));
                        }
                        if let Some(c) = &a.color {
                            parts.push(crate::ui_fmt!("颜色 {c}"));
                        }
                        if let Some(sh) = a.shape() {
                            parts.push(crate::ui_fmt!("形状 {sh}"));
                        }
                        if let Some((x, y)) = a.start_inclination() {
                            parts.push(crate::ui_fmt!("起点控制点 {x};{y}"));
                        }
                        if let Some((x, y)) = a.end_inclination() {
                            parts.push(crate::ui_fmt!("终点控制点 {x};{y}"));
                        }
                        let unknown = a
                            .extra_attrs
                            .iter()
                            .filter(|(k, _)| {
                                !["SHAPE", "STARTINCLINATION", "ENDINCLINATION"]
                                    .iter()
                                    .any(|known| k.eq_ignore_ascii_case(known))
                            })
                            .count();
                        if unknown > 0 {
                            parts.push(crate::ui_fmt!("保留扩展属性 {unknown} 项"));
                        }
                        (idx, target_text, parts.join(" · "))
                    })
                    .collect()
            })
            .unwrap_or_default();

        // 暂存本帧面板动作，避免借用冲突
        // T40：属性编辑器动作先收集，面板绘制结束后再修改地图，避免借用冲突。
        let mut attr_action: Option<AttrPanelAction> = None;
        // 切换选区时清理行内编辑草稿，避免把别的节点的行号套到当前节点。
        if self.attr_editor.node != sel {
            self.attr_editor.node = sel;
            self.attr_editor.edit_index = None;
            self.attr_editor.edit_key.clear();
            self.attr_editor.edit_value.clear();
        }
        let selected_ids_snapshot = self.selected_ids();
        let selected_count = selected_ids_snapshot.len();
        // E-01：多选时图标/外观操作批量应用到全部选中节点；统计含图标的节点数用于标签与按钮。
        let selected_icon_nodes = selected_ids_snapshot
            .iter()
            .filter(|id| {
                self.map
                    .find(**id)
                    .map(|n| !n.icons.is_empty())
                    .unwrap_or(false)
            })
            .count();
        // T37：自定义图标从当前地图目录的 icons/ 读取；未保存文档显示内存暂存。
        let icon_base_dir = self.map_base_dir();
        let custom_icon_usages = icons::collect_custom_icons(&self.map, icon_base_dir.as_deref());
        let mut import_custom_icon = false;
        let mut side_action: Option<&'static str> = None;
        let mut icon_click: Option<String> = None;
        let mut icon_clear = false;
        let mut icon_list_action: Option<(u8, usize)> = None;
        // 节点外观修改闭包：同一帧多次点击合并为一条撤销记录
        let mut look_changes: Vec<NodeLookChange> = Vec::new();
        let mut reset_appearance = false;
        // T33：格式刷动作在同一帧内先收集，再在面板闭包外统一执行。
        let mut copy_style = false;
        let mut apply_style = false;
        let mut apply_style_level = false;
        let mut clear_selected_style = false;
        let mut cancel_style_brush = false;
        let brush_info: Option<(String, usize)> = self
            .style_brush
            .as_ref()
            .map(|b| (b.source_label.clone(), b.source_depth + 1));
        let brush_targets = self.style_brush_targets(false).len();
        let brush_level_targets = self.style_brush_targets(true).len();
        let mut start_link = false;
        let mut edit_arrow: Option<usize> = None;
        let mut del_arrow: Option<usize> = None;
        let mut edit_note = false;
        let mut open_link = false;
        let mut manage_links = false;
        let mut detach_clone = false;
        // N-04：属性显示模式/属性管理器动作先收集，面板闭包结束后再修改地图。
        let registry_snap = self.map.attribute_registry.clone();
        let mut open_attr_manager = false;
        let mut attr_view_action: Option<&'static str> = None;

        egui::SidePanel::right("inspector_panel")
            .resizable(true)
            .default_width(264.0)
            .min_width(210.0)
            .max_width(360.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(crate::i18n::trc("节点样式与属性"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text(crate::i18n::trc("关闭样式面板")).clicked() {
                            self.prefs.show_inspector = false;
                            self.prefs.save();
                        }
                    });
                });
                ui.separator();

                let Some(node) = snap.as_ref() else {
                    ui.label(egui::RichText::new(crate::i18n::trc("请先在画布中选中一个节点")).color(muted));
                    return;
                };

                #[allow(unused_mut)]
                let mut inspector_scroll = egui::ScrollArea::vertical();
                // 截图验证辅助（仅 screenshot 构建）：把样式面板滚动到指定偏移，
                // 便于无交互核对云框/连线/图标等下半部分控件。
                #[cfg(feature = "screenshot")]
                if let Some(offset) = std::env::var("FREEMIND_SCREENSHOT_PANEL_SCROLL")
                    .ok()
                    .and_then(|s| s.parse::<f32>().ok())
                {
                    inspector_scroll = inspector_scroll.vertical_scroll_offset(offset);
                }
                inspector_scroll.show(ui, |ui| {
                    let preview = if node.text.trim().is_empty() {
                        crate::i18n::trc("（空节点）").to_string()
                    } else {
                        node.text.lines().next().unwrap_or("").to_string()
                    };
                    ui.label(egui::RichText::new(preview).strong());
                    // T47：只读模式在面板内明确提示（写入拦截由领域方法 ensure_writable 负责）
                    if self.prefs.read_only {
                        ui.label(
                            egui::RichText::new(
                                crate::i18n::trc("只读模式：外观/图标/属性修改会被告知并拒绝；仍可查看与导出"),
                            )
                            .small()
                            .color(Color32::from_rgb(0xd9, 0x77, 0x06)),
                        );
                    }
                    // E-01：明确多选时在面板内提示面板回显主选、操作批量应用到全部选中节点。
                    if selected_count > 1 {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "已选 {} 个节点：外观/图标修改将批量应用到全部选中节点（面板回显主选节点）",
                                selected_count
                            ))
                            .small()
                            .color(theme::SELECTION),
                        );
                    }
                    // T41：显示创建/修改时间（未记录则显示“未记录”，兼容旧时间戳）。
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "创建：{}",
                            node_time_label(node.created.as_deref())
                        ))
                        .small()
                        .color(muted),
                    );
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "修改：{}",
                            node_time_label(node.modified.as_deref())
                        ))
                        .small()
                        .color(muted),
                    );
                    ui.add_space(6.0);

                    // 分支方向（仅一级节点）
                    if is_l1 {
                        ui.label(egui::RichText::new(crate::i18n::trc("分支方向")).small().color(muted));
                        ui.horizontal(|ui| {
                            let is_left = node.position.as_deref() == Some("left");
                            if ui.selectable_label(is_left, crate::i18n::trc("左侧")).clicked() {
                                side_action = Some("left");
                            }
                            if ui.selectable_label(!is_left, crate::i18n::trc("右侧")).clicked() {
                                side_action = Some("right");
                            }
                        });
                        ui.add_space(6.0);
                    }

                    // 图标：已选列表（排序/移除，未知图标原样保留）+ 可检索/排序的图标网格
                    ui.label(egui::RichText::new(crate::i18n::trc("FreeMind 图标")).small().color(muted));
                    if selected_count > 1 {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc(
                                "主选图标列表；排序/移除会同步到其它选中节点中的同名图标",
                            ))
                            .small()
                            .color(muted),
                        );
                    }
                    if let Some(action) =
                        selected_icons_ui(ui, &node.icons, icon_base_dir.as_deref())
                    {
                        icon_list_action = Some(action);
                    }
                    #[allow(unused_mut)]
                    let mut picker_header = egui::CollapsingHeader::new(
                        crate::i18n::trc("图标选择器（内置 + 自定义，检索 / 排序）"),
                    )
                    // T26：图标选择器展开/检索/排序/滚动状态按当前文档 uid 分域，
                    // 分屏切换焦点窗格或标签页不串检索条件。
                    .id_salt(("fm_icon_palette_header", self.current_doc_uid()))
                    .default_open(false);
                    // 截图验证辅助：默认展开图标选择器（仅 screenshot 构建）
                    #[cfg(feature = "screenshot")]
                    if std::env::var_os("FREEMIND_SCREENSHOT_ICON_PALETTE").is_some() {
                        picker_header = picker_header.default_open(true);
                    }
                    picker_header.show(ui, |ui| {
                        if let Some(code) =
                            icon_palette_ui(
                                ui,
                                &node.icons,
                                26.0,
                                icon_base_dir.as_deref(),
                                self.current_doc_uid(),
                            )
                        {
                            icon_click = Some(code);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let import_hover = if selected_count > 1 {
                            crate::ui_fmt!(
                                "导入 PNG/JPG/GIF/WebP/BMP 位图到地图 icons/（未保存时暂存），并添加到当前选中的 {} 个节点；\n拒绝 SVG/脚本与超大/损坏文件；不移动或删除用户原件",
                                selected_count
                            )
                        } else {
                            crate::i18n::trc(
                                "导入 PNG/JPG/GIF/WebP/BMP 位图到地图 icons/（未保存时暂存），并添加到当前节点；\n拒绝 SVG/脚本与超大/损坏文件；不移动或删除用户原件",
                            )
                            .to_string()
                        };
                        if ui
                            .small_button(crate::i18n::trc("导入自定义图标…"))
                            .on_hover_text(import_hover)
                            .clicked()
                        {
                            import_custom_icon = true;
                        }
                        let has_any_icon = !node.icons.is_empty() || selected_icon_nodes > 0;
                        let clear_label = if selected_count > 1 {
                            crate::ui_fmt!("清除全部图标（{} 个选中）", selected_count)
                        } else {
                            crate::i18n::trc("清除全部图标").to_string()
                        };
                        if has_any_icon && ui.small_button(clear_label).clicked() {
                            icon_clear = true;
                        }
                        if selected_count > 1 {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "主选 {} 个图标；{} 个选中节点含图标",
                                    node.icons.len(),
                                    selected_icon_nodes
                                ))
                                .small()
                                .color(muted),
                            );
                        } else if !node.icons.is_empty() {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!("已选 {} 个", node.icons.len()))
                                    .small()
                                    .color(muted),
                            );
                        }
                    });
                    // T37：当前地图引用的自定义图标清单（本地 / 待保存 / 缺失回退）。
                    if !custom_icon_usages.is_empty() {
                        egui::CollapsingHeader::new(crate::ui_fmt!(
                            "自定义图标（{}）",
                            custom_icon_usages.len()
                        ))
                        .id_salt("fm_custom_icon_usage")
                        .default_open(false)
                        .show(ui, |ui| {
                            for usage in &custom_icon_usages {
                                ui.horizontal_wrapped(|ui| {
                                    let (rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                    icons::paint_node_icon(
                                        ui.ctx(),
                                        ui.painter(),
                                        rect.center(),
                                        14.0,
                                        &usage.code,
                                        icon_base_dir.as_deref(),
                                    );
                                    ui.label(
                                        egui::RichText::new(crate::ui_fmt!(
                                            "{}（{} {} 次）",
                                            usage.name,
                                            usage.state.label(),
                                            usage.references
                                        ))
                                        .small(),
                                    );
                                });
                            }
                            if custom_icon_usages
                                .iter()
                                .any(|u| u.state == icons::CustomIconState::Missing)
                            {
                                ui.label(
                                    egui::RichText::new(
                                        crate::i18n::trc("缺失/非法自定义图标以通用图形回退显示；保存时保留原名与顺序，不阻塞打开/保存"),
                                    )
                                    .small()
                                    .color(theme::SEARCH_MATCH),
                                );
                            }
                            ui.label(
                                egui::RichText::new(
                                    crate::i18n::trc("用户图标随地图目录 icons/ 保存，另存/打包时随资源迁移；图标许可由用户自行确认"),
                                )
                                .small()
                                .color(muted),
                            );
                        });
                    }
                    ui.add_space(6.0);

                    // ------------------- 节点外观（T32） -------------------
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(crate::i18n::trc("节点外观")).small().color(muted));
                        let reset_label = if selected_count > 1 {
                            crate::ui_fmt!("一键重置外观（{} 个选中）", selected_count)
                        } else {
                            crate::i18n::trc("一键重置外观").to_string()
                        };
                        if ui
                            .small_button(reset_label)
                            .on_hover_text(
                                crate::i18n::trc("清除字体、文字色、背景、形状、边框、宽度/折行、内边距、云框与连线样式；\n保留文字、链接、备注、属性、图标与箭头"),
                            )
                            .clicked()
                        {
                            reset_appearance = true;
                        }
                    });
                    // T33：格式刷（复制样式 / 套用到明确选区 / 按层级规则 / 批量清除）
                    ui.label(egui::RichText::new(crate::i18n::trc("格式刷（T33）")).small().color(muted));
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .small_button(crate::i18n::trc("复制样式"))
                            .on_hover_text(
                                crate::i18n::trc("复制当前节点的外观（字体、颜色、背景、形状、边框、宽度/折行、内边距、云框、连线）；\n不复制文字、链接、备注、图标、属性与箭头"),
                            )
                            .clicked()
                        {
                            copy_style = true;
                        }
                        if let Some((label, depth)) = &brush_info {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!("来源：{label}（第 {depth} 层）"))
                                    .small()
                                    .color(muted),
                            );
                            if ui.small_button(crate::i18n::trc("取消")).on_hover_text(crate::i18n::trc("取消已复制的样式")).clicked()
                            {
                                cancel_style_brush = true;
                            }
                        }
                    });
                    if brush_info.is_some() {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(
                                    brush_targets > 0,
                                    egui::Button::new(crate::ui_fmt!(
                                        "套用到选中（{brush_targets}）"
                                    )),
                                )
                                .on_hover_text(
                                    crate::i18n::trc("只作用于当前明确选中的节点；一次撤销；不改文字/链接/备注"),
                                )
                                .clicked()
                            {
                                apply_style = true;
                            }
                            if ui
                                .add_enabled(
                                    brush_level_targets > 0,
                                    egui::Button::new(crate::ui_fmt!(
                                        "按层级套用（{brush_level_targets}）"
                                    )),
                                )
                                .on_hover_text(
                                    crate::i18n::trc("只把样式套用到当前明确选区中与来源同层级的节点；不会触及未选中的兄弟/后代或过滤隐藏节点"),
                                )
                                .clicked()
                            {
                                apply_style_level = true;
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                selected_count > 0,
                                egui::Button::new(crate::ui_fmt!(
                                    "批量清除选中外观（{selected_count}）"
                                )),
                            )
                            .on_hover_text(
                                crate::i18n::trc("清除当前明确选区的字体、颜色、背景、形状、边框、宽度/折行、内边距、云框与连线样式；\n保留文字、链接、备注、属性、图标与箭头；一次撤销"),
                            )
                            .clicked()
                        {
                            clear_selected_style = true;
                        }
                    });

                    // 形状：默认 / 气泡 / 叉形；未知 STYLE 原样保留
                    ui.label(egui::RichText::new(crate::i18n::trc("形状 (STYLE)")).small().color(muted));
                    let shape = theme::node_shape(node);
                    ui.horizontal_wrapped(|ui| {
                        for (label, raw) in [
                            (crate::i18n::trc("默认"), None),
                            (crate::i18n::trc("气泡"), Some("bubble")),
                            (crate::i18n::trc("叉形"), Some("fork")),
                        ] {
                            let active = match raw {
                                None => shape == theme::NodeShape::Default,
                                Some("bubble") => shape == theme::NodeShape::Bubble,
                                _ => shape == theme::NodeShape::Fork,
                            };
                            if ui.selectable_label(active, label).clicked() {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.style = raw.map(str::to_string);
                                }));
                            }
                        }
                    });
                    if shape == theme::NodeShape::Unknown {
                        let raw = node.style.clone().unwrap_or_default();
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "未知样式“{raw}”已保留；界面与 SVG 按默认形状显示"
                            ))
                            .small()
                            .color(theme::SEARCH_MATCH),
                        );
                    }

                    // 边框：颜色（色板 + HEX/RGB）、宽度、线型
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("边框 (BORDER_COLOR / BORDER_WIDTH / BORDER_DASH)"))
                            .small()
                            .color(muted),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for (label, hex) in [
                            (crate::i18n::trc("深灰"), "#334155"),
                            (crate::i18n::trc("蓝"), "#2563eb"),
                            (crate::i18n::trc("红"), "#dc2626"),
                            (crate::i18n::trc("绿"), "#16a34a"),
                            (crate::i18n::trc("橙"), "#ea580c"),
                            (crate::i18n::trc("紫"), "#7c3aed"),
                        ] {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                            if ui
                                .add(
                                    egui::Button::new(" ")
                                        .fill(c)
                                        .min_size(Vec2::new(20.0, 18.0)),
                                )
                                .on_hover_text(format!("{label} {hex}"))
                                .clicked()
                            {
                                let hex = hex.to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.border_color = Some(hex.clone());
                                }));
                            }
                        }
                        if ui.small_button(crate::i18n::trc("默认边框")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.border_color = None;
                                n.border_width = None;
                                n.border_dash = None;
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("颜色"));
                        match color_input_row(
                            ui,
                            &mut self.color_inputs.border,
                            &mut self.color_inputs.border_err,
                            "#RRGGBB / rgb(r,g,b)",
                        ) {
                            Some(ColorSubmit::Apply(Some(hex))) => {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.border_color = Some(hex.clone());
                                }));
                            }
                            Some(ColorSubmit::Apply(None)) => {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    n.border_color = None;
                                }));
                            }
                            Some(ColorSubmit::Invalid) | None => {}
                        }
                    });
                    if self.color_inputs.border_err {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("颜色格式无效：请输入 #RRGGBB 或 rgb(r,g,b)"))
                                .small()
                                .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                        );
                    }
                    ui.horizontal(|ui| {
                        let mut width = node.border_width.unwrap_or(1.0);
                        ui.label(crate::i18n::trc("宽度"));
                        if ui
                            .add(
                                egui::Slider::new(&mut width, 0.5..=6.0)
                                    .step_by(0.5)
                                    // E-01：已有值/默认值可能不在步长上（如 14.5 字号），
                                    // 仅在用户编辑时夹取/对齐，避免首帧自动把值写回节点。
                                    .clamping(egui::SliderClamping::Edits),
                            )
                            .changed()
                        {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                n.border_width = Some(width);
                            }));
                        }
                        if node.border_width.is_some() && ui.small_button(crate::i18n::trc("默认")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.border_width = None;
                            }));
                        }
                    });
                    let border_dash = theme::border_dash(node);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(crate::i18n::trc("线型")).small().color(muted));
                        for kind in theme::DASH_OPTIONS {
                            if ui.selectable_label(border_dash == kind, kind.label()).clicked()
                            {
                                let name = kind.freeplane_name().unwrap_or("SOLID").to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.border_dash = Some(name.clone());
                                }));
                            }
                        }
                    });
                    if border_dash == theme::DashKind::Unknown {
                        let raw = node.border_dash.clone().unwrap_or_default();
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "未知边框线型“{raw}”已保留；按实线显示/导出"
                            ))
                            .small()
                            .color(theme::SEARCH_MATCH),
                        );
                    }

                    // 宽度、折行与内边距
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("宽度/折行/内边距 (MAX_WIDTH / FMR_WRAP / SHAPE_*_MARGIN)"))
                            .small()
                            .color(muted),
                    );
                    let wrap_effective = node.wrap.unwrap_or(self.style.max_text_w.is_some());
                    ui.horizontal_wrapped(|ui| {
                        let mut wrap_on = wrap_effective;
                        if ui.checkbox(&mut wrap_on, crate::i18n::trc("自动折行")).changed() {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                n.wrap = Some(wrap_on);
                            }));
                        }
                        if node.wrap.is_some() && ui.small_button(crate::i18n::trc("跟随全局")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.wrap = None;
                            }));
                        }
                        if node.wrap.is_some() {
                            ui.label(egui::RichText::new(crate::i18n::trc("节点显式设置")).small().color(muted));
                        }
                    });
                    ui.horizontal(|ui| {
                        let mut max_w = node.max_width.or(self.style.max_text_w).unwrap_or(280.0);
                        ui.label(crate::i18n::trc("最大宽度"));
                        if ui
                            .add(
                                egui::Slider::new(&mut max_w, 60.0..=800.0)
                                    .step_by(10.0)
                                    .clamping(egui::SliderClamping::Edits)
                                    .suffix(" px"),
                            )
                            .changed()
                        {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                n.max_width = Some(max_w);
                            }));
                        }
                        if node.max_width.is_some() && ui.small_button(crate::i18n::trc("跟随全局")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.max_width = None;
                            }));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let (mut pad_x, mut pad_y) = self.style.node_pad(node);
                        ui.label(crate::i18n::trc("内边距 水平"));
                        if ui
                            .add(
                                egui::Slider::new(&mut pad_x, 0.0..=40.0)
                                    .step_by(1.0)
                                    .clamping(egui::SliderClamping::Edits),
                            )
                            .changed()
                        {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                n.padding_x = Some(pad_x);
                            }));
                        }
                        ui.label(crate::i18n::trc("垂直"));
                        if ui
                            .add(
                                egui::Slider::new(&mut pad_y, 0.0..=24.0)
                                    .step_by(1.0)
                                    .clamping(egui::SliderClamping::Edits),
                            )
                            .changed()
                        {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                n.padding_y = Some(pad_y);
                            }));
                        }
                        if (node.padding_x.is_some() || node.padding_y.is_some())
                            && ui.small_button(crate::i18n::trc("默认")).clicked()
                        {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.padding_x = None;
                                n.padding_y = None;
                            }));
                        }
                    });
                    ui.add_space(4.0);

                    // 背景色（色板 + HEX/RGB）
                    ui.label(egui::RichText::new(crate::i18n::trc("背景色 (BACKGROUND_COLOR)")).small().color(muted));
                    ui.horizontal_wrapped(|ui| {
                        for (label, hex) in theme::PRESET_COLORS {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                            if ui
                                .add(
                                    egui::Button::new(" ")
                                        .fill(c)
                                        .min_size(Vec2::new(22.0, 20.0)),
                                )
                                .on_hover_text(crate::i18n::trc(label))
                                .clicked()
                            {
                                let hex = hex.to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.background = Some(hex.clone());
                                }));
                            }
                        }
                        if ui.small_button(crate::i18n::trc("默认")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.background = None;
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("HEX/RGB");
                        match color_input_row(
                            ui,
                            &mut self.color_inputs.bg,
                            &mut self.color_inputs.bg_err,
                            "#RRGGBB / rgb(r,g,b)",
                        ) {
                            Some(ColorSubmit::Apply(Some(hex))) => {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.background = Some(hex.clone());
                                }));
                            }
                            Some(ColorSubmit::Apply(None)) => {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    n.background = None;
                                }));
                            }
                            Some(ColorSubmit::Invalid) | None => {}
                        }
                    });
                    if self.color_inputs.bg_err {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("颜色格式无效：请输入 #RRGGBB 或 rgb(r,g,b)"))
                                .small()
                                .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                        );
                    }
                    ui.add_space(4.0);

                    // 文字色（色板 + HEX/RGB）
                    ui.label(egui::RichText::new(crate::i18n::trc("文字色 (COLOR)")).small().color(muted));
                    ui.horizontal_wrapped(|ui| {
                        for (label, hex) in [
                            (crate::i18n::trc("深黑"), "#1f2937"),
                            (crate::i18n::trc("纯白"), "#ffffff"),
                            (crate::i18n::trc("海蓝"), "#1d4ed8"),
                            (crate::i18n::trc("红"), "#dc2626"),
                            (crate::i18n::trc("绿"), "#15803d"),
                            (crate::i18n::trc("紫"), "#7c3aed"),
                        ] {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::BLACK);
                            if ui
                                .add(
                                    egui::Button::new(" ")
                                        .fill(c)
                                        .min_size(Vec2::new(22.0, 20.0)),
                                )
                                .on_hover_text(label)
                                .clicked()
                            {
                                let hex = hex.to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.color = Some(hex.clone());
                                }));
                            }
                        }
                        if ui.small_button(crate::i18n::trc("自动")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.color = None;
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("HEX/RGB");
                        match color_input_row(
                            ui,
                            &mut self.color_inputs.fg,
                            &mut self.color_inputs.fg_err,
                            "#RRGGBB / rgb(r,g,b)",
                        ) {
                            Some(ColorSubmit::Apply(Some(hex))) => {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.color = Some(hex.clone());
                                }));
                            }
                            Some(ColorSubmit::Apply(None)) => {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    n.color = None;
                                }));
                            }
                            Some(ColorSubmit::Invalid) | None => {}
                        }
                    });
                    if self.color_inputs.fg_err {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("颜色格式无效：请输入 #RRGGBB 或 rgb(r,g,b)"))
                                .small()
                                .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                        );
                    }
                    ui.add_space(6.0);

                    // 字体：字体名选择、字号、粗体/斜体、重置
                    ui.label(egui::RichText::new(crate::i18n::trc("字体 (<font>)")).small().color(muted));
                    let current_name = node.font.as_ref().and_then(|f| f.name.clone());
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("字体"));
                        egui::ComboBox::from_id_salt("node_font_name")
                            .selected_text(current_name.as_deref().unwrap_or(crate::i18n::trc("默认（系统字体）")))
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for (label, value) in FONT_PRESETS {
                                    let selected = current_name.as_deref() == *value;
                                    if ui
                                        .selectable_label(selected, crate::i18n::trc(label))
                                        .clicked()
                                    {
                                        let chosen = value.map(str::to_string);
                                        look_changes.push(Box::new(move |n: &mut Node| {
                                            let f = n.font.get_or_insert_with(NodeFont::default);
                                            f.name = chosen.clone();
                                            normalize_font(n);
                                        }));
                                    }
                                }
                            });
                    });
                    let mut size = node
                        .font
                        .as_ref()
                        .and_then(|f| f.size)
                        .unwrap_or(default_font_size);
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("字号"));
                        if ui
                            .add(
                                egui::Slider::new(&mut size, 9.0..=32.0)
                                    .step_by(1.0)
                                    .clamping(egui::SliderClamping::Edits),
                            )
                            .changed()
                        {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                let f = n.font.get_or_insert_with(NodeFont::default);
                                f.size = Some(size);
                                normalize_font(n);
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        let bold = node.font.as_ref().map(|f| f.bold).unwrap_or(false);
                        let italic = node.font.as_ref().map(|f| f.italic).unwrap_or(false);
                        if ui.selectable_label(bold, crate::i18n::trc("粗体")).clicked() {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                let f = n.font.get_or_insert_with(NodeFont::default);
                                f.bold = !bold;
                                normalize_font(n);
                            }));
                        }
                        if ui.selectable_label(italic, crate::i18n::trc("斜体")).clicked() {
                            look_changes.push(Box::new(move |n: &mut Node| {
                                let f = n.font.get_or_insert_with(NodeFont::default);
                                f.italic = !italic;
                                normalize_font(n);
                            }));
                        }
                        if ui.small_button(crate::i18n::trc("重置")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.font = None;
                            }));
                        }
                    });
                    ui.add_space(6.0);

                    // 云框：开关、填色（色板 + HEX/RGB）、形状
                    ui.label(egui::RichText::new(crate::i18n::trc("云框 (<cloud>)")).small().color(muted));
                    let has_cloud = node.cloud.is_some();
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .selectable_label(has_cloud, if has_cloud { crate::i18n::trc("已开启") } else { crate::i18n::trc("关闭") })
                            .clicked()
                        {
                            if has_cloud {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    n.cloud = None;
                                    n.cloud_shape = None;
                                }));
                            } else {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    // E-01 混合状态：只为未开启云框的选中节点补默认云框，
                                    // 保留其它节点原有云框颜色/形状，避免意外覆盖。
                                    if n.cloud.is_none() {
                                        n.cloud = Some(String::new());
                                    }
                                }));
                            }
                        }
                        for (label, hex) in [
                            (crate::i18n::trc("灰蓝"), "#94a3b8"),
                            (crate::i18n::trc("淡蓝"), "#60a5fa"),
                            (crate::i18n::trc("淡绿"), "#34d399"),
                            (crate::i18n::trc("暖黄"), "#fbbf24"),
                            (crate::i18n::trc("淡红"), "#f87171"),
                        ] {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                            if ui
                                .add(
                                    egui::Button::new(" ")
                                        .fill(c)
                                        .min_size(Vec2::new(20.0, 18.0)),
                                )
                                .on_hover_text(crate::ui_fmt!("云框填色：{label} {hex}"))
                                .clicked()
                            {
                                let hex = hex.to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.cloud = Some(hex.clone());
                                }));
                            }
                        }
                        if ui.small_button(crate::i18n::trc("默认色")).clicked() {
                            look_changes.push(Box::new(|n: &mut Node| {
                                n.cloud = Some(String::new());
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("填色"));
                        match color_input_row(
                            ui,
                            &mut self.color_inputs.cloud,
                            &mut self.color_inputs.cloud_err,
                            "#RRGGBB / rgb(r,g,b)",
                        ) {
                            Some(ColorSubmit::Apply(Some(hex))) => {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    n.cloud = Some(hex.clone());
                                }));
                            }
                            Some(ColorSubmit::Apply(None)) => {
                                // 清空颜色输入表示恢复默认云框色，而不是关闭云框
                                look_changes.push(Box::new(|n: &mut Node| {
                                    if n.cloud.is_some() {
                                        n.cloud = Some(String::new());
                                    }
                                }));
                            }
                            Some(ColorSubmit::Invalid) | None => {}
                        }
                    });
                    if self.color_inputs.cloud_err {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("颜色格式无效：请输入 #RRGGBB 或 rgb(r,g,b)"))
                                .small()
                                .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                        );
                    }
                    let cshape = theme::cloud_shape(node);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(crate::i18n::trc("形状")).small().color(muted));
                        for (label, raw) in [
                            (crate::i18n::trc("云弧"), "ARC"),
                            (crate::i18n::trc("星形"), "STAR"),
                            (crate::i18n::trc("矩形"), "RECT"),
                            (crate::i18n::trc("圆角矩形"), "ROUND_RECT"),
                        ] {
                            let active = cshape == theme::cloud_shape_from(Some(raw));
                            if ui.selectable_label(active, label).clicked() {
                                let raw = raw.to_string();
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    if n.cloud.is_none() {
                                        n.cloud = Some(String::new());
                                    }
                                    n.cloud_shape = Some(raw.clone());
                                }));
                            }
                        }
                    });
                    if cshape == theme::CloudShape::Unknown {
                        let raw = node.cloud_shape.clone().unwrap_or_default();
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "未知云框形状“{raw}”已保留；按云弧显示/导出"
                            ))
                            .small()
                            .color(theme::SEARCH_MATCH),
                        );
                    }
                    ui.add_space(6.0);

                    // 连线样式（T35：形状、线型、线宽、颜色；未知样式保留）
                    if sel != Some(self.map.root.id) {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("连线 (<edge>)")).small().color(muted),
                        );
                        let edge_shape = theme::edge_shape(node);
                        ui.horizontal_wrapped(|ui| {
                            for (label, raw) in [
                                (crate::i18n::trc("曲线"), "bezier"),
                                (crate::i18n::trc("直线"), "linear"),
                                (crate::i18n::trc("折线"), "horizontal"),
                                (crate::i18n::trc("隐藏"), "hide_edge"),
                            ] {
                                let active = matches!(
                                    (edge_shape, raw),
                                    (theme::EdgeShape::Bezier, "bezier")
                                        | (theme::EdgeShape::Straight, "linear")
                                        | (theme::EdgeShape::Elbow, "horizontal")
                                        | (theme::EdgeShape::Hidden, "hide_edge")
                                );
                                if ui.selectable_label(active, label).clicked() {
                                    let raw = raw.to_string();
                                    look_changes.push(Box::new(move |n: &mut Node| {
                                        let e = n.edge.get_or_insert_with(Default::default);
                                        e.style = Some(raw.clone());
                                    }));
                                }
                            }
                            if ui.small_button(crate::i18n::trc("默认")).clicked() {
                                look_changes.push(Box::new(|n: &mut Node| {
                                    n.edge = None;
                                }));
                            }
                        });
                        if edge_shape == theme::EdgeShape::Unknown {
                            let raw = node
                                .edge
                                .as_ref()
                                .and_then(|e| e.style.clone())
                                .unwrap_or_default();
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "未知连线样式“{raw}”已保留；按曲线显示/导出"
                                ))
                                .small()
                                .color(theme::SEARCH_MATCH),
                            );
                        }
                        let edge_dash = theme::edge_dash(node);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(crate::i18n::trc("线型")).small().color(muted));
                            for kind in theme::DASH_OPTIONS {
                                if ui.selectable_label(edge_dash == kind, kind.label()).clicked()
                                {
                                    let name =
                                        kind.freeplane_name().unwrap_or("SOLID").to_string();
                                    look_changes.push(Box::new(move |n: &mut Node| {
                                        let e = n.edge.get_or_insert_with(Default::default);
                                        e.dash = Some(name.clone());
                                    }));
                                }
                            }
                        });
                        if edge_dash == theme::DashKind::Unknown {
                            let raw = node
                                .edge
                                .as_ref()
                                .and_then(|e| e.dash.clone())
                                .unwrap_or_default();
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "未知连线线型“{raw}”已保留；按实线显示/导出"
                                ))
                                .small()
                                .color(theme::SEARCH_MATCH),
                            );
                        }
                        let mut width = theme::edge_width_for(node);
                        ui.horizontal(|ui| {
                            ui.label(crate::i18n::trc("线宽"));
                            if ui
                                .add(
                                    egui::Slider::new(&mut width, 1.0..=6.0)
                                        .step_by(0.5)
                                        .clamping(egui::SliderClamping::Edits),
                                )
                                .changed()
                            {
                                look_changes.push(Box::new(move |n: &mut Node| {
                                    let e = n.edge.get_or_insert_with(Default::default);
                                    e.width = Some(width);
                                }));
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            for (label, hex) in [
                                (crate::i18n::trc("蓝"), "#2e86ab"),
                                (crate::i18n::trc("红"), "#d64550"),
                                (crate::i18n::trc("绿"), "#17a398"),
                                (crate::i18n::trc("橙"), "#e4572e"),
                                (crate::i18n::trc("紫"), "#8e5db8"),
                                (crate::i18n::trc("灰"), "#64748b"),
                            ] {
                                let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                                if ui
                                    .add(
                                        egui::Button::new(" ")
                                            .fill(c)
                                            .min_size(Vec2::new(20.0, 18.0)),
                                    )
                                    .on_hover_text(crate::ui_fmt!("连线颜色：{label} {hex}"))
                                    .clicked()
                                {
                                    let hex = hex.to_string();
                                    look_changes.push(Box::new(move |n: &mut Node| {
                                        let e = n.edge.get_or_insert_with(Default::default);
                                        e.color = Some(hex.clone());
                                        normalize_edge(n);
                                    }));
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(crate::i18n::trc("颜色"));
                            match color_input_row(
                                ui,
                                &mut self.color_inputs.edge,
                                &mut self.color_inputs.edge_err,
                                "#RRGGBB / rgb(r,g,b)",
                            ) {
                                Some(ColorSubmit::Apply(Some(hex))) => {
                                    look_changes.push(Box::new(move |n: &mut Node| {
                                        let e = n.edge.get_or_insert_with(Default::default);
                                        e.color = Some(hex.clone());
                                        normalize_edge(n);
                                    }));
                                }
                                Some(ColorSubmit::Apply(None)) => {
                                    look_changes.push(Box::new(|n: &mut Node| {
                                        if let Some(e) = n.edge.as_mut() {
                                            e.color = None;
                                            normalize_edge(n);
                                        }
                                    }));
                                }
                                Some(ColorSubmit::Invalid) | None => {}
                            }
                        });
                        if self.color_inputs.edge_err {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("颜色格式无效：请输入 #RRGGBB 或 rgb(r,g,b)"))
                                    .small()
                                    .color(Color32::from_rgb(0xDC, 0x26, 0x26)),
                            );
                        }
                        ui.add_space(6.0);
                    }

                    // 箭头链接
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("跨分支箭头 (<arrowlink>)"))
                            .small()
                            .color(muted),
                    );
                    if ui.button(crate::i18n::trc("＋ 连接到画布节点…")).clicked() {
                        start_link = true;
                    }
                    if arrow_labels.is_empty() {
                        ui.label(egui::RichText::new(crate::i18n::trc("暂无箭头链接")).small().color(muted));
                    }
                    for (idx, target_text, summary) in &arrow_labels {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("→ {target_text}"));
                            if ui
                                .small_button(crate::i18n::trc("改"))
                                .on_hover_text(crate::i18n::trc("编辑方向 / 颜色 / 形状 / 控制点"))
                                .clicked()
                            {
                                edit_arrow = Some(*idx);
                            }
                            if ui.small_button(crate::i18n::trc("删")).clicked() {
                                del_arrow = Some(*idx);
                            }
                        });
                        ui.label(egui::RichText::new(summary).small().color(muted));
                    }
                    ui.add_space(6.0);

                    // 节点属性（<attribute>；T40）：增删改、顺序、重名策略与批量赋值
                    ui.separator();
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("节点属性 (<attribute>)"))
                            .small()
                            .color(muted),
                    );
                    // N-03/N-04：属性表显示模式与属性管理器入口
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("属性表显示"))
                                .small()
                                .color(muted),
                        );
                        let current_mode = crate::attributes::view_mode(&registry_snap);
                        egui::ComboBox::from_id_salt("attr_view_mode")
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
                                        .selectable_label(current_mode == mode, crate::i18n::trc(label))
                                        .clicked()
                                    {
                                        attr_view_action = Some(mode.as_str());
                                    }
                                }
                            });
                        if ui
                            .small_button(crate::i18n::trc("属性管理器…"))
                            .on_hover_text(crate::i18n::trc(
                                "管理属性名、可见性、受限值与允许值",
                            ))
                            .clicked()
                        {
                            open_attr_manager = true;
                        }
                    });
                    if node.attributes.is_empty() {
                        ui.label(egui::RichText::new(crate::i18n::trc("暂无自定义属性")).small().color(muted));
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("inspector_attributes")
                            .max_height(180.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (idx, (k, v)) in node.attributes.iter().enumerate() {
                                    if self.attr_editor.edit_index == Some(idx) {
                                        let mut edit_key = self.attr_editor.edit_key.clone();
                                        let mut edit_value = self.attr_editor.edit_value.clone();
                                        ui.horizontal(|ui| {
                                            ui.label(format!("{}.", idx + 1));
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut edit_key,
                                                )
                                                .desired_width(68.0)
                                                .hint_text(crate::i18n::trc("键")),
                                            );
                                            let allowed = registry_snap
                                                .allowed_values(edit_key.trim())
                                                .map(|v| v.to_vec());
                                            if let Some(values) = allowed {
                                                egui::ComboBox::from_id_salt("attr_edit_value_allowed")
                                                    .selected_text(if edit_value.is_empty() {
                                                        crate::i18n::trc("（选择允许值）")
                                                    } else {
                                                        edit_value.as_str()
                                                    })
                                                    .show_ui(ui, |ui| {
                                                        for v in &values {
                                                            if ui
                                                                .selectable_label(edit_value == *v, v)
                                                                .clicked()
                                                            {
                                                                edit_value = v.clone();
                                                            }
                                                        }
                                                    });
                                            } else {
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut edit_value)
                                                        .desired_width(80.0)
                                                        .hint_text(crate::i18n::trc("值")),
                                                );
                                            }
                                        });
                                        self.attr_editor.edit_key = edit_key;
                                        self.attr_editor.edit_value = edit_value;
                                        ui.horizontal(|ui| {
                                            if ui.small_button(crate::i18n::trc("保存")).clicked() {
                                                attr_action = Some(AttrPanelAction::Update {
                                                    index: idx,
                                                    key: self.attr_editor.edit_key.clone(),
                                                    value: self.attr_editor.edit_value.clone(),
                                                });
                                            }
                                            if ui.small_button(crate::i18n::trc("取消")).clicked() {
                                                self.attr_editor.edit_index = None;
                                            }
                                        });
                                    } else {
                                        ui.horizontal(|ui| {
                                            ui.label(format!("{}. {k} = {v}", idx + 1));
                                            if ui
                                                .small_button(crate::i18n::trc("改"))
                                                .on_hover_text(crate::i18n::trc("编辑此行（不合并其它同名项）"))
                                                .clicked()
                                            {
                                                self.attr_editor.edit_index = Some(idx);
                                                self.attr_editor.edit_key = k.clone();
                                                self.attr_editor.edit_value = v.clone();
                                            }
                                            if ui
                                                .small_button("↑")
                                                .on_hover_text(crate::i18n::trc("上移属性行"))
                                                .clicked()
                                            {
                                                attr_action = Some(AttrPanelAction::Move {
                                                    index: idx,
                                                    delta: -1,
                                                });
                                            }
                                            if ui
                                                .small_button("↓")
                                                .on_hover_text(crate::i18n::trc("下移属性行"))
                                                .clicked()
                                            {
                                                attr_action = Some(AttrPanelAction::Move {
                                                    index: idx,
                                                    delta: 1,
                                                });
                                            }
                                            if ui
                                                .small_button(crate::i18n::trc("删"))
                                                .on_hover_text(crate::i18n::trc("删除此行"))
                                                .clicked()
                                            {
                                                attr_action =
                                                    Some(AttrPanelAction::Remove { index: idx });
                                            }
                                        });
                                    }
                                }
                            });
                        // 旧文件可能含重名键：提供一次性删除全部同名项（单行删除仍逐行处理）。
                        let mut dup_keys: Vec<String> = Vec::new();
                        for (i, (k, _)) in node.attributes.iter().enumerate() {
                            if node.attributes[i + 1..].iter().any(|(other, _)| other == k)
                                && !dup_keys.contains(k)
                            {
                                dup_keys.push(k.clone());
                            }
                        }
                        for key in dup_keys {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(crate::ui_fmt!("重名键「{key}」"))
                                        .small()
                                        .color(muted),
                                );
                                if ui.small_button(crate::i18n::trc("删除全部同名")).clicked() {
                                    attr_action =
                                        Some(AttrPanelAction::RemoveKey { key: key.clone() });
                                }
                            });
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("新增/更新："));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.attr_editor.new_key)
                                .desired_width(68.0)
                                .hint_text(crate::i18n::trc("键")),
                        );
                        let allowed = registry_snap
                            .allowed_values(self.attr_editor.new_key.trim())
                            .map(|v| v.to_vec());
                        if let Some(values) = allowed {
                            egui::ComboBox::from_id_salt("attr_new_value_allowed")
                                .selected_text(if self.attr_editor.new_value.is_empty() {
                                    crate::i18n::trc("（选择允许值）")
                                } else {
                                    self.attr_editor.new_value.as_str()
                                })
                                .show_ui(ui, |ui| {
                                    for v in &values {
                                        if ui
                                            .selectable_label(
                                                self.attr_editor.new_value == *v,
                                                v,
                                            )
                                            .clicked()
                                        {
                                            self.attr_editor.new_value = v.clone();
                                        }
                                    }
                                });
                        } else {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.attr_editor.new_value)
                                    .desired_width(84.0)
                                    .hint_text(crate::i18n::trc("值")),
                            );
                        }
                    });
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("attr_policy")
                            .selected_text(match self.attr_editor.policy {
                                AttributeDuplicatePolicy::Overwrite => crate::i18n::trc("同名覆盖"),
                                AttributeDuplicatePolicy::Append => crate::i18n::trc("允许重名追加"),
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.attr_editor.policy,
                                    AttributeDuplicatePolicy::Overwrite,
                                    crate::i18n::trc("同名覆盖"),
                                );
                                ui.selectable_value(
                                    &mut self.attr_editor.policy,
                                    AttributeDuplicatePolicy::Append,
                                    crate::i18n::trc("允许重名追加"),
                                );
                            });
                        if ui.button(crate::i18n::trc("设置属性")).clicked() {
                            attr_action = Some(AttrPanelAction::Set {
                                key: self.attr_editor.new_key.clone(),
                                value: self.attr_editor.new_value.clone(),
                                policy: self.attr_editor.policy,
                            });
                        }
                    });
                    ui.collapsing(
                        crate::ui_fmt!("批量赋值（已选 {selected_count} 个节点）"),
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.label(crate::i18n::trc("键"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.attr_editor.batch_key)
                                        .desired_width(70.0),
                                );
                                ui.label(crate::i18n::trc("值"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.attr_editor.batch_value)
                                        .desired_width(84.0),
                                );
                            });
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("attr_batch_policy")
                                    .selected_text(match self.attr_editor.batch_policy {
                                        AttributeDuplicatePolicy::Overwrite => crate::i18n::trc("同名覆盖"),
                                        AttributeDuplicatePolicy::Append => crate::i18n::trc("允许重名追加"),
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.attr_editor.batch_policy,
                                            AttributeDuplicatePolicy::Overwrite,
                                            crate::i18n::trc("同名覆盖"),
                                        );
                                        ui.selectable_value(
                                            &mut self.attr_editor.batch_policy,
                                            AttributeDuplicatePolicy::Append,
                                            crate::i18n::trc("允许重名追加"),
                                        );
                                    });
                                if ui
                                    .add_enabled(
                                        selected_count > 0,
                                        egui::Button::new(crate::ui_fmt!(
                                            "批量赋值到 {selected_count} 个节点"
                                        )),
                                    )
                                    .clicked()
                                {
                                    attr_action = Some(AttrPanelAction::Batch {
                                        key: self.attr_editor.batch_key.clone(),
                                        value: self.attr_editor.batch_value.clone(),
                                        policy: self.attr_editor.batch_policy,
                                    });
                                }
                            });
                            ui.label(
                                egui::RichText::new(
                                    crate::i18n::trc("只作用于当前选中的节点，一次撤销；重名策略同上。"),
                                )
                                .small()
                                .color(muted),
                            );
                        },
                    );
                    ui.add_space(6.0);

                    // 备注与链接入口
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("编辑备注 / 链接")).clicked() {
                            edit_note = true;
                        }
                        if node.primary_link().is_some() && ui.button(crate::i18n::trc("打开链接")).clicked() {
                            open_link = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .button(crate::i18n::trc("管理链接…"))
                            .on_hover_text(crate::i18n::trc("多链接、目标节点选择、复制节点链接、图内/跨图跳转"))
                            .clicked()
                        {
                            manage_links = true;
                        }
                        if !node.extra_links.is_empty() {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "共 {} 条链接（额外 {} 条）",
                                    node.all_links().len(),
                                    node.extra_links.len()
                                ))
                                .small()
                                .color(muted),
                            );
                        }
                    });
                    if let Some(members) = &sel_clone_members {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "克隆节点：与另外 {} 个成员双向同步子树",
                                members.len().saturating_sub(1)
                            ))
                            .small()
                            .color(theme::LINK_BADGE),
                        );
                        if ui
                            .small_button(crate::i18n::trc("解除克隆（转为独立）"))
                            .on_hover_text(crate::i18n::trc("解除后该节点成为独立副本；其余成员继续同步"))
                            .clicked()
                        {
                            detach_clone = true;
                        }
                        ui.label(
                            egui::RichText::new(
                                crate::i18n::trc("保存时写入 FreeMind 克隆 hook；重开后恢复同步；解除/删除成员会更新 hook"),
                            )
                            .small()
                            .color(muted),
                        );
                    } else if let Some(member) = sel_clone_member_of {
                        ui.separator();
                        let member_title = self
                            .map
                            .find(member)
                            .map(node_title_plain)
                            .unwrap_or_default();
                        let brief: String = member_title.chars().take(18).collect();
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "位于克隆子树内：随成员「{brief}」同步（不能单独解除）"
                            ))
                            .small()
                            .color(theme::LINK_BADGE),
                        );
                    }
                });
            });

        let Some(id) = sel else {
            return;
        };
        if let Some(side) = side_action {
            self.set_branch_side(id, side, ctx);
        }
        if let Some((kind, idx)) = icon_list_action {
            match kind {
                0 => self.move_node_icon(id, idx, -1, ctx),
                1 => self.move_node_icon(id, idx, 1, ctx),
                _ => self.remove_node_icon_at(id, idx, ctx),
            }
        }
        if let Some(code) = icon_click {
            self.toggle_node_icon(id, &code, ctx);
        }
        if icon_clear {
            self.clear_node_icons(id, ctx);
        }
        if import_custom_icon {
            self.import_custom_icon_dialog(ctx);
        }
        if !look_changes.is_empty() {
            self.update_node_look(id, crate::i18n::trc("已更新节点外观"), ctx, |n| {
                for f in &look_changes {
                    f(n);
                }
            });
        }
        if reset_appearance {
            self.reset_node_appearance(id, ctx);
        }
        // T33：执行格式刷动作（每个动作至多一次撤销；无变化不写撤销）。
        if copy_style {
            self.copy_node_style(id, ctx);
        }
        if apply_style {
            self.apply_style_to_selected(ctx, false);
        }
        if apply_style_level {
            self.apply_style_to_selected(ctx, true);
        }
        if clear_selected_style {
            self.clear_selected_appearance(ctx);
        }
        if cancel_style_brush {
            self.clear_style_brush(ctx);
        }
        // T40：应用属性编辑器动作（一次动作一次撤销；与其它样式修改共用撤销栈）。
        if let Some(action) = attr_action {
            match action {
                AttrPanelAction::Set { key, value, policy } => {
                    self.set_node_attribute(id, &key, &value, policy, ctx)
                }
                AttrPanelAction::Update { index, key, value } => {
                    self.edit_node_attribute(id, index, &key, &value, ctx)
                }
                AttrPanelAction::Move { index, delta } => {
                    self.move_node_attribute(id, index, delta, ctx)
                }
                AttrPanelAction::Remove { index } => self.remove_node_attribute(id, index, ctx),
                AttrPanelAction::RemoveKey { key } => {
                    self.remove_node_attributes_by_key(id, &key, ctx)
                }
                AttrPanelAction::Batch { key, value, policy } => {
                    self.assign_attribute_to_selected(&key, &value, policy, ctx)
                }
            }
        }
        if start_link {
            self.linking_from = Some(id);
            self.set_status(
                ctx,
                crate::i18n::trc("请点击目标节点创建箭头链接（Esc 取消）"),
            );
        }
        if let Some(idx) = del_arrow {
            self.remove_arrowlink(id, idx, ctx);
        }
        if let Some(idx) = edit_arrow {
            self.open_arrow_editor(id, idx, ctx);
        }
        if edit_note {
            self.open_note_editor(ctx);
        }
        if open_link {
            self.open_link(ctx);
        }
        if manage_links {
            self.open_link_editor(ctx);
        }
        if open_attr_manager {
            self.open_attribute_manager();
        }
        if let Some(mode) = attr_view_action {
            self.set_attribute_view_mode(mode, ctx);
        }
        if detach_clone {
            self.detach_clone_selected(ctx);
        }
    }

    /// 底部常驻富文本备注面板（T28）：可收起；按节点 ID 保存草稿，
    /// 切换选区时不串写；取消/收起丢弃草稿恢复已保存备注；复杂表格只读显示。
    pub(crate) fn notes_panel(&mut self, ctx: &Context) {
        let muted = self.prefs.theme.text_muted();
        let dark = self.prefs.theme.is_dark();
        let base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let selected = self.selected;
        // T47：全局只读模式仅允许查看/选择/导航，备注面板的编辑、保存与格式插入全部禁用。
        let global_read_only = self.prefs.read_only;

        // 选区变化：仅清理上一节点“未修改”的空草稿；已修改草稿仍按原节点 ID 保留，
        // 这样切换选区不会把旧节点的编辑内容写进新节点。
        if self.note_panel.last_selected != selected {
            if let Some(prev) = self.note_panel.last_selected {
                if self
                    .note_panel
                    .drafts
                    .get(&prev)
                    .map(|d| !d.dirty)
                    .unwrap_or(false)
                {
                    self.note_panel.drafts.remove(&prev);
                }
            }
            self.note_panel.last_selected = selected;
            self.note_panel.status.clear();
        }

        let node = selected.and_then(|id| self.map.find(id).cloned());
        let draft = selected.and_then(|id| self.note_panel.drafts.get(&id).cloned());
        let node_label = node
            .as_ref()
            .map(|n| {
                let text = node_title_plain(n).replace(['\n', '\r'], " ");
                let text = text.trim().to_string();
                if text.chars().count() > 20 {
                    text.chars().take(19).collect::<String>() + "…"
                } else {
                    text
                }
            })
            .unwrap_or_default();
        let mut markup = selected
            .and_then(|id| self.note_panel_markup(id))
            .unwrap_or_default();
        let initial_markup = markup.clone();
        let dirty = draft.as_ref().map(|d| d.dirty).unwrap_or(false);
        let mut link_url = self.note_panel.link_url.clone();
        let mut pending_action: Option<RichToolbarAction> = None;
        let mut pending_view_image: Option<String> = None;
        let mut note_edit_id: Option<egui::Id> = None;
        let mut note_focused = false;
        let mut do_save = false;
        let mut do_cancel = false;
        let mut do_close = false;
        let mut read_only = selected
            .map(|id| self.note_panel_read_only(id))
            .unwrap_or(false);

        egui::TopBottomPanel::bottom("notes_panel")
            .resizable(true)
            .default_height(210.0)
            .min_height(110.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(crate::i18n::trc("备注"));
                    if !node_label.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("· {node_label}"))
                                .color(muted)
                                .small(),
                        );
                    }
                    if dirty {
                        ui.label(
                            egui::RichText::new(crate::i18n::trc("（有未保存修改）"))
                                .color(Color32::from_rgb(0xd9, 0x77, 0x06))
                                .small(),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(crate::i18n::trc("收起"))
                            .on_hover_text(crate::i18n::trc("收起面板并丢弃未保存草稿"))
                            .clicked()
                        {
                            do_close = true;
                        }
                        if node.is_some() {
                            if ui
                                .add_enabled(dirty && !read_only, egui::Button::new(crate::i18n::trc("保存")))
                                .clicked()
                            {
                                do_save = true;
                            }
                            if ui.add_enabled(dirty, egui::Button::new(crate::i18n::trc("取消"))).clicked() {
                                do_cancel = true;
                            }
                        }
                    });
                });
                if !self.note_panel.status.is_empty() {
                    ui.label(
                        egui::RichText::new(crate::i18n::tt(&self.note_panel.status))
                            .color(muted)
                            .small(),
                    );
                }
                if node.is_none() {
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("请先选择一个节点查看或编辑备注（原「编辑备注 / 链接」弹窗保留）"),
                        )
                        .color(muted),
                    );
                    return;
                }
                // T28/T47：复杂表格或全局只读模式下仅只读显示预览。
                let complex_table = crate::rich::html_has_complex_table(&markup);
                read_only = global_read_only || complex_table;
                if global_read_only {
                    ui.colored_label(
                        Color32::from_rgb(0xd9, 0x77, 0x06),
                        crate::i18n::trc("只读模式：备注仅可查看；编辑、保存与插入链接/列表/字体等格式均已禁用。"),
                    );
                } else if complex_table {
                    ui.colored_label(
                        Color32::from_rgb(0xd9, 0x77, 0x06),
                        crate::i18n::trc("此备注含复杂表格（合并单元格/嵌套表格等），仅只读显示；不支持在此编辑。"),
                    );
                }
                if let Some(action) = rich_toolbar(ui, &mut link_url, false, !read_only) {
                    pending_action = Some(action);
                }
                let resp = ui.add_enabled(
                    !read_only,
                    egui::TextEdit::multiline(&mut markup)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .hint_text(crate::i18n::trc("在此编辑备注标记，或使用「编辑备注 / 链接」弹窗…")),
                );
                note_edit_id = Some(resp.id);
                note_focused = resp.has_focus();
                if let Some(action) = pending_action.take() {
                    let status = apply_rich_toolbar_action(ctx, &mut markup, resp.id, action);
                    self.note_panel.status = status;
                    resp.request_focus();
                }
                // 实时富文本预览（含表格与局部字体），与画布共用同一套解析和绘制。
                ui.add_space(4.0);
                ui.label(egui::RichText::new(crate::i18n::trc("预览")).small().color(muted));
                let doc = crate::rich::parse_html(&markup);
                let preview_w = (ui.available_width() - 16.0).max(120.0);
                let content_h = crate::rich::measure_doc(
                    ctx,
                    &doc,
                    13.0,
                    Some(preview_w),
                    base_dir.as_deref(),
                    1.0,
                )
                .y;
                let preview_h = (content_h + 16.0).max(40.0);
                let (bg, text_color) = if dark {
                    (
                        Color32::from_rgb(0x1f, 0x24, 0x30),
                        Color32::from_rgb(0xdd, 0xe3, 0xec),
                    )
                } else {
                    (Color32::WHITE, Color32::from_rgb(0x1f, 0x29, 0x37))
                };
                egui::ScrollArea::vertical()
                    .id_salt("notes_panel_preview")
                    .max_height(180.0)
                    .show(ui, |ui| {
                        let (rect, preview_resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), preview_h),
                            Sense::click(),
                        );
                        let p = ui.painter_at(rect);
                        p.rect_filled(rect, 4.0, bg);
                        p.rect_stroke(
                            rect,
                            4.0,
                            Stroke::new(1.0_f32, ui.visuals().weak_text_color()),
                            StrokeKind::Inside,
                        );
                        let inner = rect.shrink(8.0);
                        crate::rich::paint_doc(
                            ctx,
                            &p,
                            &doc,
                            inner.min,
                            13.0,
                            Some(inner.width()),
                            text_color,
                            base_dir.as_deref(),
                            1.0,
                        );
                        // T30：点击备注预览中的图片打开放大查看窗口。
                        if preview_resp.clicked() {
                            if let Some(pos) = preview_resp.interact_pointer_pos() {
                                let images = crate::rich::layout_images(
                                    ctx,
                                    &doc,
                                    inner.min,
                                    13.0,
                                    Some(inner.width()),
                                    base_dir.as_deref(),
                                    1.0,
                                );
                                if let Some(src) = crate::rich::image_at_point(&images, pos) {
                                    pending_view_image = Some(src.to_string());
                                }
                            }
                        }
                    });
            });

        // 窗口关闭后再写回状态/应用动作，避免与闭包内的只读借用冲突。
        self.note_panel.link_url = link_url;
        if let Some(src) = pending_view_image {
            self.open_image_viewer(&src, selected);
        }
        // T29：备注面板输入框聚焦时支持 Ctrl+V 直接粘贴截图或图片文件。
        if node.is_some() && !read_only && note_focused {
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
                for item in items {
                    match self.stage_clipboard_image_item(item) {
                        Ok((src, dims, is_file)) => {
                            let img_markup = crate::rich::image_markup_sized(
                                &src,
                                dims.map(|d| d.0),
                                dims.map(|d| d.1),
                            );
                            let range = note_edit_id
                                .and_then(|tid| egui::text_edit::TextEditState::load(ctx, tid))
                                .and_then(|s| s.cursor.char_range());
                            let (start, end) = super::char_range_bounds(&markup, range);
                            let (new_html, ns, ne) =
                                crate::rich::replace_selection(&markup, start, end, &img_markup);
                            markup = new_html;
                            if let Some(tid) = note_edit_id {
                                super::set_text_cursor(ctx, tid, ns, ne);
                            }
                            self.note_panel.status = if is_file {
                                crate::ui_fmt!("已粘贴图片 {src}")
                            } else {
                                crate::ui_fmt!("已粘贴截图 {src}")
                            };
                        }
                        Err(e) => {
                            self.note_panel.status = crate::ui_fmt!("粘贴图片失败：{e}");
                        }
                    }
                }
            }
        }
        if let Some(id) = selected {
            if markup != initial_markup && !read_only {
                let _ = self.set_note_panel_draft(id, &markup);
            }
            if do_cancel {
                self.cancel_note_panel_edit(id, ctx);
            } else if do_save {
                // 只保存当前选区的节点；旧节点的草稿仍绑定旧节点 ID，不会串写。
                let _ = self.apply_note_panel_edit(id, &markup, ctx);
            }
        }
        if do_close {
            self.close_notes_panel(ctx);
        }
    }
}
