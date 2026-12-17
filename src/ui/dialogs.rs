//! 导出设置、打印预览与链接/箭头/克隆窗口。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 弹窗（帮助 / 关于 / 退出确认 / 备注与链接）
    // -----------------------------------------------------------------------

    /// T55/T56 导出设置窗口：范围、折叠、备注与位图参数；确认后才选择保存路径。
    pub(crate) fn export_dialog_window(&mut self, ctx: &Context) {
        if self.export_dialog.is_none() {
            return;
        }
        let selected = self.selected.filter(|id| self.map.find(*id).is_some());
        let selected_title = selected
            .and_then(|id| self.map.find(id))
            .map(node_title_plain);
        // 导出设置只作用于当前活动标签页；切换/关闭标签页时该窗口会由 app 层重置。
        let active_tab_name = self.tab_display_name(self.tabs.active);
        let mut open = true;
        let mut cancel = false;
        let mut confirm = false;
        egui::Window::new(crate::i18n::trc("导出设置"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let Some(state) = self.export_dialog.as_mut() else {
                    return;
                };
                let kind_label = match state.kind {
                    ExportKind::Svg => crate::i18n::trc("SVG 矢量图"),
                    ExportKind::Pdf => crate::i18n::trc("PDF 文档（矢量）"),
                    ExportKind::Opml => crate::i18n::trc("OPML 大纲"),
                    ExportKind::Markdown => crate::i18n::trc("Markdown 文档"),
                    ExportKind::Html => crate::i18n::trc("离线 HTML 网页"),
                    ExportKind::Png => crate::i18n::trc("PNG 图片"),
                    ExportKind::Jpeg => crate::i18n::trc("JPEG 图片"),
                };
                ui.label(crate::ui_fmt!("格式：{kind_label}"));
                ui.label(crate::ui_fmt!("当前标签页：{active_tab_name}"));
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("导出范围："));
                    ui.radio_value(&mut state.branch_only, false, crate::i18n::trc("全图"));
                    let label = match &selected_title {
                        Some(t) => crate::ui_fmt!("选中分支（{}）", export_short_title(t, 16)),
                        None => crate::i18n::trc("选中分支（未选择节点）").to_string(),
                    };
                    ui.add_enabled(
                        selected.is_some(),
                        egui::RadioButton::new(state.branch_only, label),
                    )
                    .on_disabled_hover_text(crate::i18n::trc("请先在画布或大纲中选中一个节点"));
                });
                if state.branch_only && selected.is_none() {
                    state.branch_only = false;
                }
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("折叠处理："));
                    ui.radio_value(&mut state.current_fold, false, crate::i18n::trc("全部展开"));
                    ui.radio_value(
                        &mut state.current_fold,
                        true,
                        crate::i18n::trc("保持当前折叠"),
                    );
                });
                ui.label(crate::i18n::trc(crate::i18n::trc(
                    "“保持当前折叠”保留折叠节点本身，但不导出其折叠隐藏的后代。",
                )));
                ui.checkbox(
                    &mut state.include_notes,
                    crate::i18n::trc("包含备注（大纲备注、备注徽标与备注附录）"),
                );
                if state.kind == ExportKind::Pdf {
                    // T57：PDF 固定为单页矢量输出，页面随内容自适应；打印分页由 T59 负责。
                    ui.label(crate::i18n::trc(
                        "PDF 为单页矢量输出：边、云框、图标保持矢量，文字可选中复制；页面尺寸随内容自适应。",
                    ));
                }

                if matches!(state.kind, ExportKind::Png | ExportKind::Jpeg) {
                    ui.separator();
                    ui.label(crate::i18n::trc(crate::i18n::trc(
                        "位图尺寸（整图离屏渲染，与窗口大小无关）：",
                    )));
                    // 三选一：倍率 / 指定宽度 / 指定高度；用局部状态避免互斥的 Option 被写坏
                    let mut mode = if state.width_px.is_some() {
                        1
                    } else if state.height_px.is_some() {
                        2
                    } else {
                        0
                    };
                    let mut width_val = state.width_px.unwrap_or(2000).clamp(1, 100_000);
                    let mut height_val = state.height_px.unwrap_or(1200).clamp(1, 100_000);
                    let mut scale = state.scale;
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut mode, 0, crate::i18n::trc("按倍率"));
                        ui.radio_value(&mut mode, 1, crate::i18n::trc("按宽度"));
                        ui.radio_value(&mut mode, 2, crate::i18n::trc("按高度"));
                    });
                    match mode {
                        0 => {
                            ui.horizontal(|ui| {
                                ui.label(crate::i18n::trc("倍率："));
                                ui.add(
                                    egui::DragValue::new(&mut scale)
                                        .range(0.1..=16.0)
                                        .speed(0.1)
                                        .suffix("×"),
                                );
                            });
                        }
                        1 => {
                            ui.horizontal(|ui| {
                                ui.label(crate::i18n::trc("输出宽度："));
                                ui.add(
                                    egui::DragValue::new(&mut width_val)
                                        .range(1..=100_000)
                                        .speed(1)
                                        .suffix(" px"),
                                );
                                ui.label(crate::i18n::trc("高度按比例自动计算"));
                            });
                        }
                        _ => {
                            ui.horizontal(|ui| {
                                ui.label(crate::i18n::trc("输出高度："));
                                ui.add(
                                    egui::DragValue::new(&mut height_val)
                                        .range(1..=100_000)
                                        .speed(1)
                                        .suffix(" px"),
                                );
                                ui.label(crate::i18n::trc("宽度按比例自动计算"));
                            });
                        }
                    }
                    state.scale = if scale.is_finite() && scale > 0.0 {
                        scale
                    } else {
                        2.0
                    };
                    match mode {
                        0 => {
                            state.width_px = None;
                            state.height_px = None;
                        }
                        1 => {
                            state.width_px = Some(width_val);
                            state.height_px = None;
                        }
                        _ => {
                            state.height_px = Some(height_val);
                            state.width_px = None;
                        }
                    }
                    if state.kind == ExportKind::Png {
                        ui.checkbox(
                            &mut state.transparent,
                            crate::i18n::trc("透明背景（PNG 保留透明通道）"),
                        );
                    } else {
                        state.transparent = false;
                        ui.label(crate::i18n::trc("JPEG 不支持透明：透明区域会按白色合成。"));
                    }
                    ui.label(crate::ui_fmt!(
                        "上限：单边 {} px、总计 {} 万像素、倍率 {}；超出时会提示可行尺寸。",
                        crate::export::BITMAP_MAX_SIDE,
                        crate::export::BITMAP_MAX_PIXELS / 10_000,
                        crate::export::BITMAP_MAX_SCALE
                    ));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::trc("导出…")).clicked() {
                        confirm = true;
                    }
                    if ui.button(crate::i18n::trc("取消")).clicked() {
                        cancel = true;
                    }
                    ui.label(crate::i18n::trc("导出只读取当前文档，不修改地图或撤销栈。"));
                });
            });
        if !open || cancel {
            self.close_export_dialog();
        } else if confirm {
            self.confirm_export_dialog(ctx);
        }
    }

    /// T59/T60 打印预览窗口：纸张/方向/边距/分页设置、每页真实缩略图、页码范围、
    /// 输出目标（打印到文件或发送到系统打印机）与取消正在进行的打印任务。
    ///
    /// 窗口、菜单与命令表共用入口；预览与输出使用同一份分页计划，缩略图是每页真实内容的
    /// 离屏渲染结果（不是页数占位）。只读模式下同样可预览与输出，不修改文档。
    pub(crate) fn print_dialog_window(&mut self, ctx: &Context) {
        if self.print_dialog.is_none() {
            return;
        }
        // 预览缓存：文档或设置变化时重建真实页缩略图（与输出相同的分页计划与几何）。
        self.ensure_print_preview(ctx);
        let printing = self.print_job_running();
        let mut open = true;
        let mut close = false;
        let mut confirm = false;
        let mut refresh_printers = false;
        let mut cancel_print = false;
        egui::Window::new(crate::i18n::trc("打印预览"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_size([760.0, 660.0])
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let Some(state) = self.print_dialog.as_mut() else {
                    return;
                };
                // ---- 页面设置：纸张、方向、边距 ----
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("纸张："));
                    for paper in crate::print::PaperSize::ALL {
                        ui.radio_value(&mut state.options.paper, paper, paper.label());
                    }
                    ui.separator();
                    ui.label(crate::i18n::trc("方向："));
                    for orientation in crate::print::PrintOrientation::ALL {
                        ui.radio_value(
                            &mut state.options.orientation,
                            orientation,
                            crate::i18n::trc(orientation.label()),
                        );
                    }
                    ui.separator();
                    ui.label(crate::i18n::trc("边距（毫米）："));
                    ui.add(
                        egui::DragValue::new(&mut state.options.margin_mm)
                            .range(0.0..=crate::print::MAX_MARGIN_MM)
                            .speed(0.5)
                            .suffix(" mm"),
                    );
                });
                // ---- 分页方式：单页适配 / 多页拼接 ----
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("分页："));
                    for fit in crate::print::PrintFit::ALL {
                        ui.radio_value(&mut state.options.fit, fit, crate::i18n::trc(fit.label()));
                    }
                    ui.checkbox(
                        &mut state.options.include_notes,
                        crate::i18n::trc("包含备注"),
                    );
                    if state.options.fit == crate::print::PrintFit::Tile {
                        ui.separator();
                        ui.label(crate::i18n::trc("拼接缩放："));
                        ui.add(
                            egui::DragValue::new(&mut state.options.scale)
                                .range(crate::print::MIN_TILE_SCALE..=crate::print::MAX_TILE_SCALE)
                                .speed(0.05)
                                .suffix("×"),
                        );
                        ui.label(crate::i18n::trc("页间重叠（毫米）："));
                        ui.add(
                            egui::DragValue::new(&mut state.options.overlap_mm)
                                .range(0.0..=crate::print::MAX_OVERLAP_MM)
                                .speed(0.5)
                                .suffix(" mm"),
                        );
                    }
                });
                let plan_page_count = state
                    .preview
                    .as_ref()
                    .and_then(|p| p.plan.as_ref())
                    .map(|p| p.page_count());
                if let Some(count) = plan_page_count {
                    ui.label(crate::ui_fmt!(
                        "共 {} 页 · {} {} · 边距 {:.1} mm · {}",
                        count,
                        state.options.paper.label(),
                        crate::i18n::trc(state.options.orientation.label()),
                        state.options.margin_mm,
                        crate::i18n::trc(state.options.fit.label())
                    ));
                } else if let Some(error) = state.preview.as_ref().and_then(|p| p.error.clone()) {
                    ui.colored_label(
                        egui::Color32::from_rgb(0xB0, 0x30, 0x30),
                        crate::i18n::tt(&error),
                    );
                }
                ui.separator();
                // ---- 每页真实内容缩略图（与输出相同的分页几何渲染的位图） ----
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        let Some(preview) = state.preview.as_ref() else {
                            ui.label(crate::i18n::trc("正在生成预览…"));
                            return;
                        };
                        let Some(plan) = preview.plan.as_ref() else {
                            return;
                        };
                        if preview.textures.is_empty() {
                            ui.label(crate::i18n::trc("没有页面可预览"));
                            return;
                        }
                        // 页码范围之外的页面以深灰显示，提示不会被输出；范围非法时不置灰。
                        let selected: Vec<usize> =
                            crate::print::parse_page_range(&state.range, plan.page_count())
                                .unwrap_or_else(|_| (0..plan.page_count()).collect());
                        ui.horizontal_wrapped(|ui| {
                            for (index, texture) in preview.textures.iter().enumerate() {
                                let page = &plan.pages[index];
                                let show_w = 160.0_f32;
                                let show_h = show_w * page.page_h_pt / page.page_w_pt;
                                let in_range = selected.contains(&index);
                                ui.vertical(|ui| {
                                    let caption = if in_range {
                                        crate::ui_fmt!("第 {} 页", page.number())
                                    } else {
                                        crate::ui_fmt!("第 {} 页（不在页码范围）", page.number())
                                    };
                                    ui.label(caption);
                                    let image = egui::Image::new((
                                        texture.id(),
                                        egui::vec2(show_w, show_h),
                                    ))
                                    .tint(if in_range {
                                        egui::Color32::WHITE
                                    } else {
                                        egui::Color32::from_gray(0x90)
                                    });
                                    ui.add(image);
                                });
                            }
                        });
                    });
                ui.separator();
                // ---- 输出目标与页码范围 ----
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("输出目标："));
                    ui.radio_value(
                        &mut state.to_printer,
                        false,
                        crate::i18n::trc("打印到文件（虚拟打印）"),
                    );
                    ui.radio_value(
                        &mut state.to_printer,
                        true,
                        crate::i18n::trc("发送到系统打印机"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::trc("页码范围："));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.range)
                            .hint_text(crate::i18n::trc("例如 1-3,5（留空表示全部）"))
                            .desired_width(180.0),
                    );
                    match plan_page_count {
                        Some(count) => match crate::print::parse_page_range(&state.range, count) {
                            Ok(pages) => {
                                ui.label(crate::ui_fmt!("已选 {} 页", pages.len()));
                            }
                            Err(e) => {
                                ui.colored_label(
                                    egui::Color32::from_rgb(0xB0, 0x30, 0x30),
                                    crate::i18n::tt(&e),
                                );
                            }
                        },
                        None => {
                            ui.label(crate::i18n::trc("预览生成后才可校验页码范围"));
                        }
                    }
                });
                if state.to_printer {
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("打印机："));
                        if state.printers.is_empty() {
                            // 平台诊断（Unix：未安装 CUPS 命令/无队列/枚举失败）；无诊断时回退通用提示。
                            let issue = state.printer_issue.clone().unwrap_or_else(|| {
                                crate::i18n::trc("未检测到可用的系统打印机").to_string()
                            });
                            ui.colored_label(
                                egui::Color32::from_rgb(0xB0, 0x30, 0x30),
                                crate::i18n::tt(&issue),
                            );
                            ui.label(crate::i18n::trc(
                                "可改用“打印到文件（虚拟打印）”输出多页 PDF。",
                            ));
                        } else {
                            let current = state.printer.clone().unwrap_or_default();
                            egui::ComboBox::from_id_salt("freemind-print-device")
                                .selected_text(if current.is_empty() {
                                    crate::i18n::trc("请选择打印机").to_string()
                                } else {
                                    current
                                })
                                .show_ui(ui, |ui| {
                                    for name in &state.printers {
                                        ui.selectable_value(
                                            &mut state.printer,
                                            Some(name.clone()),
                                            name,
                                        );
                                    }
                                });
                        }
                        if ui.button(crate::i18n::trc("刷新设备")).clicked() {
                            refresh_printers = true;
                        }
                    });
                    // 有设备但无默认队列时显示提示（已自动选择第一个可用设备）；Windows 无此提示。
                    if !state.printers.is_empty() {
                        if let Some(issue) = state.printer_issue.clone() {
                            ui.label(crate::i18n::tt(&issue));
                        }
                    }
                    ui.label(crate::i18n::trc(
                        "设备列表来自系统；发送后由系统打印队列管理，应用无法再取消。",
                    ));
                }
                if printing {
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("正在准备打印…"));
                        if ui.button(crate::i18n::trc("取消打印")).clicked() {
                            cancel_print = true;
                        }
                    });
                }
                if let Some(error) = state.error.clone() {
                    ui.colored_label(
                        egui::Color32::from_rgb(0xB0, 0x30, 0x30),
                        crate::i18n::tt(&error),
                    );
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let confirm_label = if state.to_printer {
                        crate::i18n::trc("打印…")
                    } else {
                        crate::i18n::trc("输出打印文件…")
                    };
                    if ui
                        .add_enabled(!printing, egui::Button::new(confirm_label))
                        .clicked()
                    {
                        confirm = true;
                    }
                    if ui.button(crate::i18n::trc("关闭")).clicked() {
                        close = true;
                    }
                    ui.label(crate::i18n::trc(
                        "打印预览只读取当前文档，不修改地图或撤销栈。",
                    ));
                });
            });
        if refresh_printers {
            self.refresh_print_printers();
        }
        if cancel_print {
            self.cancel_print_job(ctx);
        }
        if !open || close {
            self.close_print_dialog();
        } else if confirm {
            self.confirm_print_dialog(ctx);
        }
    }

    // -----------------------------------------------------------------------
    // 链接、箭头与克隆窗口（T38/T39/T42）
    // -----------------------------------------------------------------------

    /// 外部资源确认、链接提示、链接管理与箭头编辑窗口（T38/T39）。
    ///
    /// 窗口绘制期间只收集动作，绘制结束后再调用 app 层命令，避免借用冲突；
    /// 所有确认/取消/校验失败路径都不修改节点上的链接与箭头数据。
    pub(crate) fn link_windows(&mut self, ctx: &Context) {
        let muted = self.prefs.theme.text_muted();
        let warning = Color32::from_rgb(0xd9, 0x77, 0x06);
        let error = Color32::from_rgb(0xb4, 0x1c, 0x1c);

        // 打开外部资源前的确认（T38）：确认前不启动浏览器/系统程序。
        if let Some(pending) = self.pending_link_open.clone() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new(crate::i18n::trc("确认打开外部资源"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    let heading = if pending.kind == LinkOpenKind::Url {
                        crate::i18n::trc("即将在系统浏览器中打开以下外部链接：")
                    } else {
                        crate::i18n::trc("即将交给系统默认程序打开以下本地文件/目录：")
                    };
                    ui.label(heading);
                    ui.add(
                        egui::Label::new(egui::RichText::new(&pending.target).monospace()).wrap(),
                    );
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!("节点上的链接原文：{}", pending.raw))
                            .small()
                            .color(muted),
                    );
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("仅在你确认后才打开；取消不会修改或删除节点上的链接。外部程序的行为由系统及其关联应用决定。"),
                        )
                        .small()
                        .color(muted),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("打开")).clicked() {
                            confirm = true;
                        }
                        if ui.button(crate::i18n::trc("取消")).clicked() {
                            cancel = true;
                        }
                    });
                });
            if !open || cancel {
                self.cancel_link_open(ctx);
            } else if confirm {
                self.confirm_link_open(ctx);
            }
        }

        // 缺失目标 / 危险链接等提示（T38）：只提示，不改写或删除链接。
        if let Some(msg) = self.link_notice.clone() {
            let mut open = true;
            let mut dismiss = false;
            egui::Window::new(crate::i18n::trc("链接提示"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(msg.as_str());
                    ui.label(
                        egui::RichText::new(crate::i18n::trc(
                            "链接本身未被修改或删除；可在「管理链接…」中修正目标。",
                        ))
                        .small()
                        .color(muted),
                    );
                    if ui.button(crate::i18n::trc("知道了")).clicked() {
                        dismiss = true;
                    }
                });
            if !open || dismiss {
                self.dismiss_link_notice();
            }
        }

        // 链接管理窗口（T38）：多链接、目标选择、复制节点链接、打开指定链接。
        if self.link_editor.is_some() {
            let mut open = true;
            let (id, mut new_link, mut target_filter, status) = match self.link_editor.as_ref() {
                Some(e) => (
                    e.id,
                    e.new_link.clone(),
                    e.target_filter.clone(),
                    e.status.clone(),
                ),
                None => (0, String::new(), String::new(), String::new()),
            };
            let node_present = self.map.find(id).is_some();
            let node_title = self.map.find(id).map(node_title_plain).unwrap_or_default();
            let links: Vec<String> = self
                .map
                .find(id)
                .map(|n| n.all_links().into_iter().map(str::to_string).collect())
                .unwrap_or_default();
            let base_dir = self
                .file_path
                .as_ref()
                .and_then(|p| p.parent())
                .map(std::path::Path::to_path_buf);
            let link_kinds: Vec<&'static str> = links
                .iter()
                .map(|l| link_kind_label(classify_link(l, base_dir.as_deref())))
                .collect();
            let mut candidates: Vec<(NodeId, String)> = Vec::new();
            {
                let filter_lower = target_filter.to_lowercase();
                fn walk(
                    n: &Node,
                    depth: usize,
                    self_id: NodeId,
                    filter: &str,
                    out: &mut Vec<(NodeId, String)>,
                ) {
                    if out.len() >= 120 {
                        return;
                    }
                    // T23/T46/T47：目标候选只列当前视图可见节点（跳过条件过滤隐藏项，
                    // 并使用专注/仅路径投影后的根）。
                    if n.filter_hidden {
                        return;
                    }
                    let title = node_title_plain(n);
                    if n.id != self_id
                        && (filter.is_empty() || title.to_lowercase().contains(filter))
                    {
                        let mut label = "· ".repeat(depth.min(6));
                        if title.trim().is_empty() {
                            label.push_str("（空节点）");
                        } else {
                            label.push_str(&title.chars().take(30).collect::<String>());
                        }
                        out.push((n.id, label));
                    }
                    for c in &n.children {
                        walk(c, depth + 1, self_id, filter, out);
                    }
                }
                walk(
                    &self.display_map().root,
                    0,
                    id,
                    &filter_lower,
                    &mut candidates,
                );
            }
            let mut action: Option<LinkWindowAction> = None;
            egui::Window::new(crate::i18n::trc("链接管理"))
                .open(&mut open)
                .default_size([580.0, 540.0])
                .show(ctx, |ui| {
                    if !node_present {
                        ui.label(crate::i18n::trc("节点已不存在，链接管理窗口已失效。"));
                        return;
                    }
                    let shown_title = if node_title.trim().is_empty() {
                        crate::i18n::trc("（空节点）")
                    } else {
                        node_title.as_str()
                    };
                    ui.label(crate::ui_fmt!("节点：{shown_title}"));
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("主链接写入 FreeMind 的 LINK；额外链接保存在 freemind-rs 扩展 <freemind-rs-links> 中（本程序完整往返，FreeMind 1.0 只读取主链接）。"),
                        )
                        .small()
                        .color(muted),
                    );
                    ui.separator();
                    ui.label(egui::RichText::new(crate::i18n::trc("已有链接")).strong());
                    if links.is_empty() {
                        ui.label(egui::RichText::new(crate::i18n::trc("（无链接）")).color(muted));
                    }
                    for (idx, link) in links.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}. [{}] {}",
                                    idx + 1,
                                    link_kinds[idx],
                                    link
                                ))
                                .monospace(),
                            );
                            if ui.small_button(crate::i18n::trc("打开")).clicked() {
                                action = Some(LinkWindowAction::Open(link.clone()));
                            }
                            if idx > 0 && ui.small_button(crate::i18n::trc("设为主链接")).clicked() {
                                action = Some(LinkWindowAction::Promote(idx));
                            }
                            if ui.small_button(crate::i18n::trc("删除")).clicked() {
                                action = Some(LinkWindowAction::Remove(idx));
                            }
                        });
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("新链接："));
                        ui.add(
                            egui::TextEdit::singleline(&mut new_link)
                                .hint_text(crate::i18n::trc("https://…、#ID、相对路径.mm#ID 或本地文件/目录"))
                                .desired_width(320.0),
                        );
                        if ui.button(crate::i18n::trc("添加")).clicked() {
                            action = Some(LinkWindowAction::Add(new_link.trim().to_string()));
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("复制节点链接（图内 #ID）")).clicked() {
                            action = Some(LinkWindowAction::CopyLocal);
                        }
                        if ui.button(crate::i18n::trc("复制跨图相对链接")).clicked() {
                            action = Some(LinkWindowAction::CopyCross);
                        }
                    });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("选择目标节点（添加图内 #ID 链接；目标缺少 ID 时自动分配唯一 ID）"),
                        )
                        .strong(),
                    );
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("筛选："));
                        ui.add(
                            egui::TextEdit::singleline(&mut target_filter)
                                .hint_text(crate::i18n::trc("按标题包含筛选"))
                                .desired_width(200.0),
                        );
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("link_editor_targets")
                        .max_height(170.0)
                        .show(ui, |ui| {
                            for (cid, label) in &candidates {
                                if ui.selectable_label(false, label).clicked() {
                                    action = Some(LinkWindowAction::LinkTo(*cid));
                                }
                            }
                        });
                    if !status.is_empty() {
                        ui.colored_label(error, status.as_str());
                    }
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("关闭")).clicked() {
                            action = Some(LinkWindowAction::Close);
                        }
                    });
                });
            if !open || matches!(action, Some(LinkWindowAction::Close)) {
                self.close_link_editor();
            } else {
                let mut clear_new = false;
                match action {
                    Some(LinkWindowAction::Add(raw)) => {
                        if self.add_node_link(id, &raw, ctx) {
                            clear_new = true;
                        }
                    }
                    Some(LinkWindowAction::Remove(idx)) => {
                        self.remove_node_link(id, idx, ctx);
                    }
                    Some(LinkWindowAction::Promote(idx)) => {
                        self.promote_node_link(id, idx, ctx);
                    }
                    Some(LinkWindowAction::Open(link)) => {
                        self.open_link_value(&link, ctx);
                    }
                    Some(LinkWindowAction::LinkTo(target)) => {
                        self.add_internal_link_to_node(id, target, ctx);
                    }
                    Some(LinkWindowAction::CopyLocal) => {
                        self.select_only(id);
                        self.copy_node_link_local(ctx);
                    }
                    Some(LinkWindowAction::CopyCross) => {
                        self.select_only(id);
                        self.copy_node_link_cross_map(ctx);
                    }
                    Some(LinkWindowAction::Close) | None => {}
                }
                if let Some(e) = self.link_editor.as_mut() {
                    e.new_link = if clear_new { String::new() } else { new_link };
                    e.target_filter = target_filter;
                    e.status = self.status.clone();
                }
            }
        }

        // 箭头编辑窗口（T39）：方向、颜色、形状、控制点均可编辑并回读。
        if self.arrow_editor.is_some() {
            let mut open = true;
            let mut state = match self.arrow_editor.as_ref() {
                Some(e) => e.clone(),
                None => ArrowEditorState::default(),
            };
            let mut save = false;
            let mut cancel = false;
            let target_info = match self
                .map
                .find(state.from)
                .and_then(|n| n.arrowlinks.get(state.index))
            {
                Some(a) => {
                    let title = a
                        .target
                        .and_then(|t| self.map.find(t))
                        .map(node_title_plain);
                    Some((a.destination.clone(), title, a.target.is_none()))
                }
                None => None,
            };
            egui::Window::new(crate::i18n::trc("编辑箭头链接"))
                .open(&mut open)
                .collapsible(false)
                .default_size([500.0, 470.0])
                .show(ctx, |ui| {
                    let Some((destination, target_title, unresolved)) = target_info.as_ref()
                    else {
                        ui.label(crate::i18n::trc("箭头链接已不存在。"));
                        return;
                    };
                    ui.label(crate::ui_fmt!(
                        "目标：{}（DESTINATION={}）",
                        target_title.as_deref().unwrap_or(crate::i18n::trc("（无法解析）")),
                        destination
                    ));
                    if *unresolved {
                        ui.colored_label(
                            warning,
                            crate::i18n::trc("目标无法解析：保留原 DESTINATION，不静默删除；保存前由保存风险提示（T04）列出。"),
                        );
                    }
                    ui.separator();
                    ui.label(egui::RichText::new(crate::i18n::trc("方向（起点 / 终点箭头）")).strong());
                    let probe = ArrowLink {
                        start_arrow: if state.start_arrow.trim().is_empty() {
                            None
                        } else {
                            Some(state.start_arrow.clone())
                        },
                        end_arrow: if state.end_arrow.trim().is_empty() {
                            None
                        } else {
                            Some(state.end_arrow.clone())
                        },
                        ..Default::default()
                    };
                    let current_dir = ArrowDirection::from_link(&probe);
                    ui.horizontal_wrapped(|ui| {
                        for dir in ArrowDirection::all() {
                            if ui.radio(current_dir == Some(dir), dir.label()).clicked() {
                                state.start_arrow = dir.start_arrow().to_string();
                                state.end_arrow = dir.end_arrow().to_string();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("起点箭头："));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.start_arrow)
                                .desired_width(110.0)
                                .hint_text("None / Default"),
                        );
                        ui.label(crate::i18n::trc("终点箭头："));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.end_arrow)
                                .desired_width(110.0)
                                .hint_text("None / Default"),
                        );
                    });
                    ui.separator();
                    ui.label(egui::RichText::new(crate::i18n::trc("颜色（COLOR）")).strong());
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.color)
                                .desired_width(100.0)
                                .hint_text("#rrggbb"),
                        );
                        for (name, hex) in theme::PRESET_COLORS {
                            if ui
                                .small_button(crate::i18n::trc(name))
                                .on_hover_text(*hex)
                                .clicked()
                            {
                                state.color = (*hex).to_string();
                            }
                        }
                        if ui.small_button(crate::i18n::trc("恢复默认颜色")).clicked() {
                            state.color.clear();
                        }
                    });
                    ui.separator();
                    ui.label(egui::RichText::new(crate::i18n::trc("形状（SHAPE）")).strong());
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.shape)
                                .desired_width(140.0)
                                .hint_text("CUBIC_CURVE / LINE / FLOW"),
                        );
                        for (label, value) in [
                            (crate::i18n::trc("默认曲线"), "CUBIC_CURVE"),
                            (crate::i18n::trc("直线"), "LINE"),
                            (crate::i18n::trc("流动"), "FLOW"),
                        ] {
                            if ui.small_button(label).clicked() {
                                state.shape = value.to_string();
                            }
                        }
                        if ui.small_button(crate::i18n::trc("恢复默认形状")).clicked() {
                            state.shape.clear();
                        }
                    });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("控制点 / 倾斜（STARTINCLINATION、ENDINCLINATION）"))
                            .strong(),
                    );
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("格式 “x;y” 或 “x;y;”（地图坐标偏移；留空使用默认曲线控制点）"),
                        )
                        .small()
                        .color(muted),
                    );
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("起点："));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.start_inclination)
                                .desired_width(110.0)
                                .hint_text("x;y"),
                        );
                        ui.label(crate::i18n::trc("终点："));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.end_inclination)
                                .desired_width(110.0)
                                .hint_text("x;y"),
                        );
                    });
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("DESTINATION、运行期目标与未知扩展属性（如箭头 ID）在编辑时原样保留。"),
                        )
                        .small()
                        .color(muted),
                    );
                    if !state.status.is_empty() {
                        ui.colored_label(error, state.status.as_str());
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("保存")).clicked() {
                            save = true;
                        }
                        if ui.button(crate::i18n::trc("取消")).clicked() {
                            cancel = true;
                        }
                    });
                });
            if !open || cancel {
                self.close_arrow_editor();
            } else {
                // 先把本次输入写回窗口状态，校验失败或未保存时不丢输入。
                if let Some(e) = self.arrow_editor.as_mut() {
                    e.start_arrow = state.start_arrow.clone();
                    e.end_arrow = state.end_arrow.clone();
                    e.color = state.color.clone();
                    e.shape = state.shape.clone();
                    e.start_inclination = state.start_inclination.clone();
                    e.end_inclination = state.end_inclination.clone();
                    e.status = state.status.clone();
                }
                if save {
                    let _ = self.apply_arrow_editor_form(ctx, &state);
                }
            }
        }
    }
}
