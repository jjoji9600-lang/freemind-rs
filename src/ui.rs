//! 顶部菜单与工具栏、搜索条、左侧大纲面板、右侧样式属性面板、底部状态栏与弹窗。

use crate::app::{ExportKind, FreemindApp, ImportKind};
use crate::icons;
use crate::layout::LayoutMode;
use crate::model::{Node, NodeId};
use crate::theme::{self, ThemeMode};
use eframe::egui::{self, Align2, Color32, Context, Key, Sense, Stroke, StrokeKind, Ui, Vec2};

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 顶部菜单栏与工具栏
    // -----------------------------------------------------------------------

    pub(crate) fn top_bar(&mut self, ctx: &Context) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("文件", |ui| self.file_menu(ui, ctx));
                ui.menu_button("编辑", |ui| self.edit_menu(ui, ctx));
                ui.menu_button("视图", |ui| self.view_menu(ui, ctx));
                ui.menu_button("帮助", |ui| {
                    if ui.button("快捷键与操作").clicked() {
                        self.show_help = true;
                        ui.close_menu();
                    }
                    if ui.button("关于").clicked() {
                        self.show_about = true;
                        ui.close_menu();
                    }
                });

                ui.separator();
                let has_sel = self.selected.is_some();
                if ui
                    .add_enabled(has_sel, egui::Button::new("＋ 子节点"))
                    .on_hover_text("Tab")
                    .clicked()
                {
                    self.add_child_node(ctx);
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("＋ 兄弟"))
                    .on_hover_text("Enter")
                    .clicked()
                {
                    self.add_sibling_node(ctx);
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("删除"))
                    .on_hover_text("Delete")
                    .clicked()
                {
                    self.delete_selected(ctx);
                }
                ui.separator();
                if ui
                    .add_enabled(!self.undo.is_empty(), egui::Button::new("撤销"))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                {
                    self.do_undo(ctx);
                }
                if ui
                    .add_enabled(!self.redo.is_empty(), egui::Button::new("重做"))
                    .on_hover_text("Ctrl+Y")
                    .clicked()
                {
                    self.do_redo(ctx);
                }
                ui.separator();
                if ui.button("适应窗口").on_hover_text("F").clicked() {
                    self.fit_pending = true;
                }
                if ui
                    .selectable_label(self.search.open, "🔍 搜索")
                    .on_hover_text("Ctrl+F")
                    .clicked()
                {
                    if self.search.open {
                        self.search.open = false;
                    } else {
                        self.open_search();
                    }
                }
                if ui
                    .selectable_label(self.prefs.show_outline, "大纲")
                    .on_hover_text("显示/隐藏左侧大纲树")
                    .clicked()
                {
                    self.prefs.show_outline = !self.prefs.show_outline;
                    self.prefs.save();
                }
                if ui
                    .selectable_label(self.prefs.show_inspector, "样式")
                    .on_hover_text("显示/隐藏右侧节点属性与样式面板")
                    .clicked()
                {
                    self.prefs.show_inspector = !self.prefs.show_inspector;
                    self.prefs.save();
                }
                // 常用图标快捷菜单（FreeMind 风格的图标工具条）
                ui.menu_button("图标", |ui| {
                    ui.set_max_width(300.0);
                    let Some(id) = self.selected else {
                        ui.label("请先选择一个节点");
                        return;
                    };
                    let selected_icons = self
                        .map
                        .find(id)
                        .map(|n| n.icons.clone())
                        .unwrap_or_default();
                    if let Some(code) = icon_palette_ui(ui, &selected_icons, 26.0) {
                        self.toggle_node_icon(id, code, ctx);
                        ui.close_menu();
                    }
                    if !selected_icons.is_empty() && ui.button("清除全部图标").clicked() {
                        self.clear_node_icons(id, ctx);
                        ui.close_menu();
                    }
                });

                // 右侧显示当前文件名
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let name = self
                        .file_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "未命名".to_string());
                    ui.label(
                        egui::RichText::new(if self.dirty {
                            format!("{name} *")
                        } else {
                            name
                        })
                        .color(self.prefs.theme.text_muted()),
                    );
                });
            });
        });
    }

    fn file_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        if ui.button("新建 (Ctrl+N)").clicked() {
            self.action_new(ctx);
            ui.close_menu();
        }
        if ui.button("打开… (Ctrl+O)").clicked() {
            self.action_open(ctx);
            ui.close_menu();
        }
        let recent = self.prefs.recent_files.clone();
        ui.menu_button("最近打开", |ui| {
            if recent.is_empty() {
                ui.label(
                    egui::RichText::new("（暂无记录）")
                        .color(self.prefs.theme.text_muted())
                        .small(),
                );
            } else {
                for path in &recent {
                    let label = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string());
                    if ui
                        .button(label)
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        self.open_path_with_backup(path, ctx);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("清空最近记录").clicked() {
                    self.prefs.recent_files.clear();
                    self.prefs.save();
                    ui.close_menu();
                }
            }
        });
        if ui.button("保存 (Ctrl+S)").clicked() {
            self.save_document(ctx);
            ui.close_menu();
        }
        if ui.button("另存为… (Ctrl+Shift+S)").clicked() {
            self.save_as(ctx);
            ui.close_menu();
        }
        ui.separator();
        ui.menu_button("导入", |ui| {
            if ui.button("Markdown 大纲 (.md)…").clicked() {
                self.action_import(ctx, ImportKind::Markdown);
                ui.close_menu();
            }
            if ui.button("OPML 2.0 大纲 (.opml)…").clicked() {
                self.action_import(ctx, ImportKind::Opml);
                ui.close_menu();
            }
        });
        ui.menu_button("导出", |ui| {
            if ui.button("PNG 图片…").clicked() {
                self.export_dialog(ctx, ExportKind::Png);
                ui.close_menu();
            }
            if ui.button("SVG 矢量图…").clicked() {
                self.export_dialog(ctx, ExportKind::Svg);
                ui.close_menu();
            }
            if ui.button("OPML 大纲…").clicked() {
                self.export_dialog(ctx, ExportKind::Opml);
                ui.close_menu();
            }
            if ui.button("Markdown 文档…").clicked() {
                self.export_dialog(ctx, ExportKind::Markdown);
                ui.close_menu();
            }
        });
        ui.separator();
        if ui.button("退出").clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ui.close_menu();
        }
    }

    fn edit_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        if ui
            .add_enabled(!self.undo.is_empty(), egui::Button::new("撤销 (Ctrl+Z)"))
            .clicked()
        {
            self.do_undo(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(!self.redo.is_empty(), egui::Button::new("重做 (Ctrl+Y)"))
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
        if ui
            .add_enabled(has_sel, egui::Button::new("复制子树 (Ctrl+C)"))
            .clicked()
        {
            self.copy_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(not_root, egui::Button::new("剪切子树 (Ctrl+X)"))
            .clicked()
        {
            self.cut_selected(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                has_sel && self.clipboard.is_some(),
                egui::Button::new("粘贴为子节点 (Ctrl+V)"),
            )
            .clicked()
        {
            self.paste_into_selected(ctx, None);
            ui.close_menu();
        }
        ui.separator();
        if ui
            .add_enabled(has_sel, egui::Button::new("添加子节点 (Tab)"))
            .clicked()
        {
            self.add_child_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("添加兄弟节点 (Enter)"))
            .clicked()
        {
            self.add_sibling_node(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("重命名 (F2)"))
            .clicked()
        {
            if let Some(id) = self.selected {
                self.edit_node(id, ctx);
            }
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("编辑富文本…"))
            .clicked()
        {
            if let Some(id) = self.selected {
                self.open_rich_editor(id, ctx);
            }
            ui.close_menu();
        }
        if ui
            .add_enabled(not_root, egui::Button::new("上移同级顺序 (Alt+↑)"))
            .clicked()
        {
            self.move_selected_sibling(ctx, -1);
            ui.close_menu();
        }
        if ui
            .add_enabled(not_root, egui::Button::new("下移同级顺序 (Alt+↓)"))
            .clicked()
        {
            self.move_selected_sibling(ctx, 1);
            ui.close_menu();
        }
        if ui
            .add_enabled(not_root, egui::Button::new("删除节点 (Delete)"))
            .clicked()
        {
            self.delete_selected(ctx);
            ui.close_menu();
        }
        ui.separator();
        if ui.button("查找节点 (Ctrl+F)").clicked() {
            self.open_search();
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("折叠/展开 (空格)"))
            .clicked()
        {
            self.toggle_fold(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("编辑备注与链接 (Ctrl+E)"))
            .clicked()
        {
            self.open_note_editor(ctx);
            ui.close_menu();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("打开节点链接 (Ctrl+Enter)"))
            .clicked()
        {
            self.open_link(ctx);
            ui.close_menu();
        }
    }

    fn view_menu(&mut self, ui: &mut Ui, ctx: &Context) {
        if ui.button("适应窗口 (F)").clicked() {
            self.fit_pending = true;
            ui.close_menu();
        }
        if ui.button("放大 (Ctrl+=)").clicked() {
            self.zoom_by(self.canvas, 1.2);
            ui.close_menu();
        }
        if ui.button("缩小 (Ctrl+-)").clicked() {
            self.zoom_by(self.canvas, 1.0 / 1.2);
            ui.close_menu();
        }
        if ui.button("实际大小 (Ctrl+0)").clicked() {
            self.zoom_by(self.canvas, 1.0 / self.view.zoom.max(0.0001));
            ui.close_menu();
        }
        ui.separator();
        ui.menu_button("布局模式", |ui| {
            if ui
                .selectable_label(
                    self.style.mode == LayoutMode::MindMap,
                    "双向思维导图（左右）",
                )
                .clicked()
            {
                self.set_layout_mode(ctx, LayoutMode::MindMap);
                ui.close_menu();
            }
            if ui
                .selectable_label(
                    self.style.mode == LayoutMode::LogicRight,
                    "逻辑结构图（全向右）",
                )
                .clicked()
            {
                self.set_layout_mode(ctx, LayoutMode::LogicRight);
                ui.close_menu();
            }
        });
        ui.menu_button("主题外观", |ui| {
            if ui
                .selectable_label(self.prefs.theme == ThemeMode::Light, "浅色纸张")
                .clicked()
            {
                self.set_theme(ctx, ThemeMode::Light);
                ui.close_menu();
            }
            if ui
                .selectable_label(self.prefs.theme == ThemeMode::Dark, "深色护眼")
                .clicked()
            {
                self.set_theme(ctx, ThemeMode::Dark);
                ui.close_menu();
            }
        });
        let mut wrap = self.prefs.auto_wrap;
        if ui.checkbox(&mut wrap, "长文本自动折行").changed() {
            self.toggle_auto_wrap(ctx);
            ui.close_menu();
        }
        ui.separator();
        if ui
            .checkbox(&mut self.prefs.show_outline, "左侧大纲面板")
            .changed()
        {
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .checkbox(&mut self.prefs.show_inspector, "右侧样式属性面板")
            .changed()
        {
            self.prefs.save();
            ui.close_menu();
        }
        if ui
            .checkbox(&mut self.prefs.show_minimap, "右下角缩略图 (Minimap)")
            .changed()
        {
            self.prefs.save();
            ui.close_menu();
        }
        ui.separator();
        if ui.button("折叠全部").clicked() {
            self.set_all_folded(true, ctx);
            ui.close_menu();
        }
        if ui.button("展开全部").clicked() {
            self.set_all_folded(false, ctx);
            ui.close_menu();
        }
        if ui.button("左右均衡分配").clicked() {
            self.balance_sides(ctx);
            ui.close_menu();
        }
    }

    // -----------------------------------------------------------------------
    // 浮动搜索条（Ctrl+F）
    // -----------------------------------------------------------------------

    pub(crate) fn search_bar(&mut self, ctx: &Context) {
        egui::Area::new(egui::Id::new("search_bar"))
            .anchor(Align2::RIGHT_TOP, Vec2::new(-16.0, 42.0))
            .show(ctx, |ui| {
                egui::Frame::window(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("查找：");
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search.query)
                                .desired_width(190.0)
                                .hint_text("搜索节点文字或备注…"),
                        );
                        if self.search.focus_input {
                            resp.request_focus();
                            self.search.focus_input = false;
                        }
                        if resp.changed() {
                            self.refresh_search(true);
                        }
                        let enter = resp.has_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
                        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
                        if enter {
                            let shift = ctx.input(|i| i.modifiers.shift);
                            self.search_step(!shift);
                        }
                        if esc {
                            self.search.open = false;
                        }

                        let count_text = if self.search.query.trim().is_empty() {
                            "0/0".to_string()
                        } else if self.search.matches.is_empty() {
                            "无匹配".to_string()
                        } else {
                            format!("{}/{}", self.search.current + 1, self.search.matches.len())
                        };
                        ui.label(
                            egui::RichText::new(count_text)
                                .color(self.prefs.theme.text_muted())
                                .small(),
                        );

                        if ui
                            .add_enabled(!self.search.matches.is_empty(), egui::Button::new("↑"))
                            .on_hover_text("上一个 (Shift+Enter)")
                            .clicked()
                        {
                            self.search_step(false);
                        }
                        if ui
                            .add_enabled(!self.search.matches.is_empty(), egui::Button::new("↓"))
                            .on_hover_text("下一个 (Enter)")
                            .clicked()
                        {
                            self.search_step(true);
                        }
                        if ui.button("×").on_hover_text("关闭 (Esc)").clicked() {
                            self.search.open = false;
                        }
                    });
                });
            });
    }

    // -----------------------------------------------------------------------
    // 左侧大纲面板
    // -----------------------------------------------------------------------

    pub(crate) fn outline_panel(&mut self, ctx: &Context) {
        let mut jump_target: Option<NodeId> = None;
        let mut toggle_fold_id: Option<NodeId> = None;
        let selected = self.selected;
        let muted = self.prefs.theme.text_muted();

        egui::SidePanel::left("outline_panel")
            .resizable(true)
            .default_width(230.0)
            .min_width(160.0)
            .max_width(420.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("大纲视图");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("关闭大纲面板").clicked() {
                            self.prefs.show_outline = false;
                            self.prefs.save();
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::both().show(ui, |ui| {
                    draw_outline_tree(
                        ui,
                        &self.map.root,
                        0,
                        selected,
                        muted,
                        &mut jump_target,
                        &mut toggle_fold_id,
                    );
                });
            });

        if let Some(id) = toggle_fold_id {
            self.selected = Some(id);
            self.toggle_fold(ctx);
        }
        if let Some(id) = jump_target {
            self.jump_to_node(id);
        }
    }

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
        let arrow_labels: Vec<(usize, String)> = snap
            .as_ref()
            .map(|n| {
                n.arrowlinks
                    .iter()
                    .enumerate()
                    .map(|(idx, a)| {
                        let title = a
                            .target
                            .and_then(|t| self.map.find(t))
                            .map(|t| t.text.clone())
                            .unwrap_or_else(|| a.destination.clone());
                        (idx, title)
                    })
                    .collect()
            })
            .unwrap_or_default();

        // 暂存本帧面板动作，避免借用冲突
        let mut act_icon: Option<&'static str> = None;
        let mut act_clear_icons = false;
        let mut act_bg: Option<Option<&'static str>> = None;
        let mut act_fg: Option<Option<&'static str>> = None;
        let mut act_cloud: Option<Option<String>> = None;
        let mut act_font_size: Option<f32> = None;
        let mut act_font_bold: Option<bool> = None;
        let mut act_font_italic: Option<bool> = None;
        let mut act_font_clear = false;
        let mut act_edge_linear: Option<bool> = None;
        let mut act_edge_width: Option<f32> = None;
        let mut act_edge_color: Option<&'static str> = None;
        let mut act_edge_clear = false;
        let mut act_side: Option<&'static str> = None;
        let mut act_start_link = false;
        let mut act_del_arrow: Option<usize> = None;
        let mut act_edit_note = false;
        let mut act_open_link = false;

        egui::SidePanel::right("inspector_panel")
            .resizable(true)
            .default_width(248.0)
            .min_width(210.0)
            .max_width(360.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("节点样式与属性");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("关闭样式面板").clicked() {
                            self.prefs.show_inspector = false;
                            self.prefs.save();
                        }
                    });
                });
                ui.separator();

                let Some(node) = snap.as_ref() else {
                    ui.label(egui::RichText::new("请先在画布中选中一个节点").color(muted));
                    return;
                };

                egui::ScrollArea::vertical().show(ui, |ui| {
                    let preview = if node.text.trim().is_empty() {
                        "（空节点）".to_string()
                    } else {
                        node.text.lines().next().unwrap_or("").to_string()
                    };
                    ui.label(egui::RichText::new(preview).strong());
                    ui.add_space(6.0);

                    // 分支方向（仅一级节点）
                    if is_l1 {
                        ui.label(egui::RichText::new("分支方向").small().color(muted));
                        ui.horizontal(|ui| {
                            let is_left = node.position.as_deref() == Some("left");
                            if ui.selectable_label(is_left, "左侧").clicked() {
                                act_side = Some("left");
                            }
                            if ui.selectable_label(!is_left, "右侧").clicked() {
                                act_side = Some("right");
                            }
                        });
                        ui.add_space(6.0);
                    }

                    // 图标（分类展示，可多选；再点一次取消）
                    ui.label(egui::RichText::new("FreeMind 图标").small().color(muted));
                    if let Some(code) = icon_palette_ui(ui, &node.icons, 26.0) {
                        act_icon = Some(code);
                    }
                    ui.horizontal(|ui| {
                        if !node.icons.is_empty() && ui.small_button("清除全部图标").clicked()
                        {
                            act_clear_icons = true;
                        }
                        if !node.icons.is_empty() {
                            ui.label(
                                egui::RichText::new(format!("已选 {} 个", node.icons.len()))
                                    .small()
                                    .color(muted),
                            );
                        }
                    });
                    ui.add_space(6.0);

                    // 背景色
                    ui.label(egui::RichText::new("背景色").small().color(muted));
                    ui.horizontal_wrapped(|ui| {
                        for (label, hex) in theme::PRESET_COLORS {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                            let btn = egui::Button::new(" ")
                                .fill(c)
                                .min_size(Vec2::new(22.0, 20.0));
                            if ui.add(btn).on_hover_text(*label).clicked() {
                                act_bg = Some(Some(*hex));
                            }
                        }
                        if ui.small_button("默认").clicked() {
                            act_bg = Some(None);
                        }
                    });
                    ui.add_space(4.0);

                    // 文字色
                    ui.label(egui::RichText::new("文字色").small().color(muted));
                    ui.horizontal_wrapped(|ui| {
                        for (label, hex) in [
                            ("深黑", "#1f2937"),
                            ("纯白", "#ffffff"),
                            ("海蓝", "#1d4ed8"),
                            ("红", "#dc2626"),
                            ("绿", "#15803d"),
                            ("紫", "#7c3aed"),
                        ] {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::BLACK);
                            let btn = egui::Button::new(" ")
                                .fill(c)
                                .min_size(Vec2::new(22.0, 20.0));
                            if ui.add(btn).on_hover_text(label).clicked() {
                                act_fg = Some(Some(hex));
                            }
                        }
                        if ui.small_button("自动").clicked() {
                            act_fg = Some(None);
                        }
                    });
                    ui.add_space(6.0);

                    // 字体
                    ui.label(egui::RichText::new("字体").small().color(muted));
                    let mut size = node
                        .font
                        .as_ref()
                        .and_then(|f| f.size)
                        .unwrap_or(default_font_size);
                    ui.horizontal(|ui| {
                        ui.label("字号");
                        if ui
                            .add(egui::Slider::new(&mut size, 9.0..=32.0).step_by(1.0))
                            .changed()
                        {
                            act_font_size = Some(size);
                        }
                    });
                    ui.horizontal(|ui| {
                        let bold = node.font.as_ref().map(|f| f.bold).unwrap_or(false);
                        let italic = node.font.as_ref().map(|f| f.italic).unwrap_or(false);
                        if ui.selectable_label(bold, "粗体").clicked() {
                            act_font_bold = Some(!bold);
                        }
                        if ui.selectable_label(italic, "斜体").clicked() {
                            act_font_italic = Some(!italic);
                        }
                        if ui.small_button("重置").clicked() {
                            act_font_clear = true;
                        }
                    });
                    ui.add_space(6.0);

                    // 云框
                    ui.label(egui::RichText::new("云框 (<cloud>)").small().color(muted));
                    ui.horizontal_wrapped(|ui| {
                        let has_cloud = node.cloud.is_some();
                        if ui
                            .selectable_label(has_cloud, if has_cloud { "已开启" } else { "关闭" })
                            .clicked()
                        {
                            act_cloud = Some(if has_cloud { None } else { Some(String::new()) });
                        }
                        for (label, hex) in [
                            ("灰蓝", "#94a3b8"),
                            ("淡蓝", "#60a5fa"),
                            ("淡绿", "#34d399"),
                            ("暖黄", "#fbbf24"),
                            ("淡红", "#f87171"),
                        ] {
                            let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                            if ui
                                .add(
                                    egui::Button::new(" ")
                                        .fill(c)
                                        .min_size(Vec2::new(20.0, 18.0)),
                                )
                                .on_hover_text(label)
                                .clicked()
                            {
                                act_cloud = Some(Some(hex.to_string()));
                            }
                        }
                    });
                    ui.add_space(6.0);

                    // 连线样式
                    if sel != Some(self.map.root.id) {
                        ui.label(egui::RichText::new("连线 (<edge>)").small().color(muted));
                        let linear = theme::edge_is_linear(node);
                        ui.horizontal(|ui| {
                            if ui.selectable_label(!linear, "曲线").clicked() {
                                act_edge_linear = Some(false);
                            }
                            if ui.selectable_label(linear, "直线").clicked() {
                                act_edge_linear = Some(true);
                            }
                            if ui.small_button("默认").clicked() {
                                act_edge_clear = true;
                            }
                        });
                        let mut width = theme::edge_width_for(node);
                        ui.horizontal(|ui| {
                            ui.label("线宽");
                            if ui
                                .add(egui::Slider::new(&mut width, 1.0..=6.0).step_by(0.5))
                                .changed()
                            {
                                act_edge_width = Some(width);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            for (label, hex) in [
                                ("蓝", "#2e86ab"),
                                ("红", "#d64550"),
                                ("绿", "#17a398"),
                                ("橙", "#e4572e"),
                                ("紫", "#8e5db8"),
                                ("灰", "#64748b"),
                            ] {
                                let c = theme::parse_hex(hex).unwrap_or(Color32::GRAY);
                                if ui
                                    .add(
                                        egui::Button::new(" ")
                                            .fill(c)
                                            .min_size(Vec2::new(20.0, 18.0)),
                                    )
                                    .on_hover_text(label)
                                    .clicked()
                                {
                                    act_edge_color = Some(hex);
                                }
                            }
                        });
                        ui.add_space(6.0);
                    }

                    // 箭头链接
                    ui.label(
                        egui::RichText::new("跨分支箭头 (<arrowlink>)")
                            .small()
                            .color(muted),
                    );
                    if ui.button("＋ 连接到画布节点…").clicked() {
                        act_start_link = true;
                    }
                    for (idx, target_text) in &arrow_labels {
                        ui.horizontal(|ui| {
                            ui.label(format!("→ {target_text}"));
                            if ui.small_button("删").clicked() {
                                act_del_arrow = Some(*idx);
                            }
                        });
                    }
                    ui.add_space(6.0);

                    // 备注与链接入口
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("编辑备注 / 链接").clicked() {
                            act_edit_note = true;
                        }
                        if node.link.is_some() && ui.button("打开链接").clicked() {
                            act_open_link = true;
                        }
                    });
                });
            });

        let Some(id) = sel else {
            return;
        };
        if let Some(side) = act_side {
            self.set_branch_side(id, side, ctx);
        }
        if let Some(code) = act_icon {
            self.toggle_node_icon(id, code, ctx);
        }
        if act_clear_icons {
            self.clear_node_icons(id, ctx);
        }
        if let Some(bg) = act_bg {
            self.set_node_background(id, bg, ctx);
        }
        if let Some(fg) = act_fg {
            self.set_node_color(id, fg, ctx);
        }
        if let Some(cloud) = act_cloud {
            self.set_node_cloud(id, cloud, ctx);
        }
        if let Some(sz) = act_font_size {
            self.update_node_font(id, |f| f.size = Some(sz), ctx);
        }
        if let Some(b) = act_font_bold {
            self.update_node_font(id, |f| f.bold = b, ctx);
        }
        if let Some(it) = act_font_italic {
            self.update_node_font(id, |f| f.italic = it, ctx);
        }
        if act_font_clear {
            self.clear_node_font(id, ctx);
        }
        if let Some(lin) = act_edge_linear {
            self.update_node_edge(
                id,
                |e| e.style = Some(if lin { "linear" } else { "bezier" }.to_string()),
                ctx,
            );
        }
        if let Some(w) = act_edge_width {
            self.update_node_edge(id, |e| e.width = Some(w), ctx);
        }
        if let Some(c) = act_edge_color {
            self.update_node_edge(id, |e| e.color = Some(c.to_string()), ctx);
        }
        if act_edge_clear {
            self.clear_node_edge(id, ctx);
        }
        if act_start_link {
            self.linking_from = Some(id);
            self.set_status(ctx, "请点击目标节点创建箭头链接（Esc 取消）");
        }
        if let Some(idx) = act_del_arrow {
            self.remove_arrowlink(id, idx, ctx);
        }
        if act_edit_note {
            self.open_note_editor(ctx);
        }
        if act_open_link {
            self.open_link(ctx);
        }
    }

    // -----------------------------------------------------------------------
    // 底部状态栏
    // -----------------------------------------------------------------------

    pub(crate) fn bottom_bar(&mut self, ctx: &Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let now = ctx.input(|i| i.time);
                if self.linking_from.is_some() {
                    ui.colored_label(
                        theme::DROP_TARGET,
                        "连线模式：点击画布中的目标节点创建箭头链接，按 Esc 取消",
                    );
                } else if now < self.status_until && !self.status.is_empty() {
                    ui.colored_label(theme::SELECTION, self.status.as_str());
                } else {
                    ui.label(
                        egui::RichText::new(
                            "双击编辑 · Tab 子节点 · Enter 兄弟 · Alt+↑↓ 排序 · 右键样式 · Ctrl+F 查找",
                        )
                        .color(self.prefs.theme.text_muted())
                        .small(),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("缩放 {:.0}%", self.view.zoom * 100.0));
                    ui.separator();
                    ui.label(format!(
                        "节点 {} · 可见 {}",
                        self.cached_total_nodes, self.cached_visible_nodes
                    ));
                    ui.separator();
                    let mode_label = match self.style.mode {
                        LayoutMode::MindMap => "导图",
                        LayoutMode::LogicRight => "逻辑图",
                    };
                    ui.label(
                        egui::RichText::new(mode_label)
                            .color(self.prefs.theme.text_muted())
                            .small(),
                    );
                });
            });
        });
    }

    // -----------------------------------------------------------------------
    // 弹窗（帮助 / 关于 / 退出确认 / 备注与链接）
    // -----------------------------------------------------------------------

    pub(crate) fn show_windows(&mut self, ctx: &Context) {
        let muted = self.prefs.theme.text_muted();

        if self.show_help {
            let mut open = true;
            egui::Window::new("快捷键与操作")
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.strong("节点编辑");
                    ui.label("双击 / F2：编辑文字（Shift+Enter 换行，Enter 确认）；富文本节点会打开富文本编辑器");
                    ui.label("菜单「编辑 → 编辑富文本…」：加粗、斜体、颜色、列表与图片；双击普通节点重命名");
                    ui.label("富文本图片：菜单里插入本地图片，地图已保存时复制到 map 同级的 images/ 目录，SVG 导出会内嵌");
                    ui.label("Tab：添加子节点；Enter：添加兄弟节点");
                    ui.label("Delete：删除节点；空格：折叠 / 展开");
                    ui.label("Alt+↑ / Alt+↓：上移 / 下移同级节点顺序");
                    ui.label("Ctrl+C / X / V：复制 / 剪切 / 粘贴子树（兼容外部多行大纲）");
                    ui.label(
                        "拖动节点：三区插入（节点上方/下方为兄弟，中部为子节点，根左/右换侧）",
                    );
                    ui.label("右键节点：弹出样式、图标、云框、箭头链接等快捷菜单");
                    ui.label(
                        "顶部「图标」菜单或右侧样式面板：按分类给节点添加/移除图标（可叠加多个）",
                    );
                    ui.label("Ctrl+E：编辑选中节点的备注与链接；Ctrl+Enter：安全打开链接");
                    ui.separator();
                    ui.strong("导航与视图");
                    ui.label("方向键：按方位跳转（自动滚动跟随）；Ctrl+F：查找节点");
                    ui.label("滚轮：缩放；拖动空白处 / 中键拖动 / 缩略图拖动：平移");
                    ui.label("F：适应窗口；Ctrl+0 / Ctrl+= / Ctrl+-：100% / 放大 / 缩小");
                    ui.separator();
                    ui.strong("文件");
                    ui.label("Ctrl+N / O / S：新建 / 打开 / 保存；Ctrl+Shift+S：另存为");
                    ui.label("Ctrl+Z / Ctrl+Y：撤销 / 重做；拖入 .mm / .opml / .md 直接打开");
                    ui.separator();
                    ui.label(
                        egui::RichText::new("导出的 .mm 文件可直接用 FreeMind / Freeplane 打开")
                            .color(muted)
                            .small(),
                    );
                });
            self.show_help &= open;
        }

        if self.show_about {
            let mut open = true;
            egui::Window::new("关于")
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.heading("freemind-rs");
                    ui.label("用 Rust + egui 编写的 FreeMind 兼容思维导图编辑器。");
                    ui.label(
                        "支持 .mm 读写、Markdown/OPML 双向导入导出、大纲视图、缩略图、样式编辑、搜索与深浅色主题。",
                    );
                    ui.label("渲染字体来自系统字体，导图数据完全保存在本地。");
                    ui.label(
                        egui::RichText::new(format!(
                            "界面字体：{}",
                            self.font_loaded.as_deref().unwrap_or("egui 默认字体")
                        ))
                        .color(muted)
                        .small(),
                    );
                });
            self.show_about &= open;
        }

        if self.show_close_dialog {
            let mut open = true;
            egui::Window::new("退出确认")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("文档有未保存的修改，退出前要保存吗？");
                    ui.horizontal(|ui| {
                        if ui.button("保存并退出").clicked() && self.save_document(ctx) {
                            self.allow_close = true;
                            self.show_close_dialog = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button("不保存退出").clicked() {
                            self.allow_close = true;
                            self.show_close_dialog = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button("取消").clicked() {
                            self.show_close_dialog = false;
                        }
                    });
                });
            if !open {
                self.show_close_dialog = false;
            }
        }

        if self.note_editor.is_some() {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            let id = match self.note_editor.as_ref() {
                Some(e) => e.id,
                None => return,
            };
            let mut buf = self
                .note_editor
                .as_ref()
                .map(|e| e.buf.clone())
                .unwrap_or_default();
            let mut link = self
                .note_editor
                .as_ref()
                .map(|e| e.link.clone())
                .unwrap_or_default();
            egui::Window::new("节点备注与链接")
                .open(&mut open)
                .default_size([460.0, 320.0])
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new("备注会保存为 FreeMind 的 richcontent NOTE")
                            .color(muted)
                            .small(),
                    );
                    ui.add(
                        egui::TextEdit::multiline(&mut buf)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("链接：");
                        ui.add(
                            egui::TextEdit::singleline(&mut link)
                                .hint_text("https://…")
                                .desired_width(f32::INFINITY),
                        );
                    });
                    ui.horizontal(|ui| {
                        if ui.button("保存").clicked() {
                            save = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if !open || cancel {
                self.note_editor = None;
            } else if save {
                self.push_undo();
                if let Some(n) = self.map.find_mut(id) {
                    n.note = if buf.trim().is_empty() {
                        None
                    } else {
                        Some(buf)
                    };
                    let l = link.trim().to_string();
                    n.link = if l.is_empty() { None } else { Some(l) };
                }
                self.touch();
                self.note_editor = None;
                self.set_status(ctx, "备注/链接已更新");
            } else if let Some(e) = self.note_editor.as_mut() {
                e.buf = buf;
                e.link = link;
            }
        }

        // 富文本编辑对话框：标记编辑 + 工具栏 + 实时预览
        if self.rich_editor.is_some() {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            let id = match self.rich_editor.as_ref() {
                Some(e) => e.id,
                None => return,
            };
            let mut html = self
                .rich_editor
                .as_ref()
                .map(|e| e.html.clone())
                .unwrap_or_default();
            let mut status = self
                .rich_editor
                .as_ref()
                .map(|e| e.status.clone())
                .unwrap_or_default();
            let base_dir = self
                .file_path
                .as_ref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf());
            let dark = self.prefs.theme.is_dark();
            let mut pending_wrap: Option<(String, String)> = None;
            let mut pending_plain = false;
            let mut pending_image = false;
            let mut text_edit_id: Option<egui::Id> = None;

            egui::Window::new("编辑富文本")
                .open(&mut open)
                .default_size([640.0, 620.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(
                            "支持 HTML 子集：<b> <i> <u> <s>、<font color=\"#…\">、<a href>、<br/>、<ul><li>、<img src=\"…\"/>。先选中文字再点下方按钮也可套用格式。",
                        )
                        .color(muted)
                        .small(),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("粗体").clicked() {
                            pending_wrap = Some(("<b>".into(), "</b>".into()));
                        }
                        if ui.button("斜体").clicked() {
                            pending_wrap = Some(("<i>".into(), "</i>".into()));
                        }
                        if ui.button("下划线").clicked() {
                            pending_wrap = Some(("<u>".into(), "</u>".into()));
                        }
                        if ui.button("删除线").clicked() {
                            pending_wrap = Some(("<s>".into(), "</s>".into()));
                        }
                        for (name, hex, rgb) in [
                            ("红", "#e53935", (0xe5u8, 0x39u8, 0x35u8)),
                            ("蓝", "#2563eb", (0x25, 0x63, 0xeb)),
                            ("绿", "#16a34a", (0x16, 0xa3, 0x4a)),
                            ("橙", "#ea580c", (0xea, 0x58, 0x0c)),
                            ("紫", "#7c3aed", (0x7c, 0x3a, 0xed)),
                        ] {
                            let btn = egui::Button::new(
                                egui::RichText::new(name)
                                    .color(Color32::from_rgb(rgb.0, rgb.1, rgb.2)),
                            );
                            if ui.add(btn).clicked() {
                                pending_wrap = Some((
                                    format!("<font color=\"{hex}\">"),
                                    "</font>".to_string(),
                                ));
                            }
                        }
                        if ui.button("插入图片…").clicked() {
                            pending_image = true;
                        }
                        if ui.button("转为纯文本").clicked() {
                            pending_plain = true;
                        }
                    });
                    ui.separator();
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut html)
                            .font(egui::TextStyle::Monospace)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY),
                    );
                    text_edit_id = Some(resp.id);

                    // 工具栏动作：在文本框之后应用，此时可取得光标/选区
                    if let Some((open_tag, close_tag)) = pending_wrap.take() {
                        let range = egui::text_edit::TextEditState::load(ctx, resp.id)
                            .and_then(|s| s.cursor.char_range());
                        let (start, end) = char_range_bounds(&html, range);
                        let (new_html, ns, ne) =
                            crate::rich::insert_markup(&html, start, end, &open_tag, &close_tag);
                        html = new_html;
                        set_text_cursor(ctx, resp.id, ns, ne);
                        resp.request_focus();
                        status = "已套用格式".to_string();
                    }
                    if pending_plain {
                        pending_plain = false;
                        let plain = crate::rich::html_to_plain(&html);
                        html = crate::rich::markup_from_plain(&plain);
                        let end = html.chars().count();
                        set_text_cursor(ctx, resp.id, end, end);
                        resp.request_focus();
                        status = "已转为纯文本（保存后生效）".to_string();
                    }

                    // 实时预览：与画布共用同一套解析与绘制
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("预览").small().color(muted));
                    let doc = crate::rich::parse_html(&html);
                    let preview_w = (ui.available_width() - 16.0).max(120.0);
                    let content_h = crate::rich::measure_doc(
                        ctx,
                        &doc,
                        14.0,
                        Some(preview_w),
                        base_dir.as_deref(),
                        1.0,
                    )
                    .y;
                    let preview_h = (content_h + 16.0).max(48.0);
                    let (bg, text_color) = if dark {
                        (
                            Color32::from_rgb(0x1f, 0x24, 0x30),
                            Color32::from_rgb(0xdd, 0xe3, 0xec),
                        )
                    } else {
                        (Color32::WHITE, Color32::from_rgb(0x1f, 0x29, 0x37))
                    };
                    egui::ScrollArea::vertical()
                        .id_salt("rich_editor_preview")
                        .max_height(220.0)
                        .show(ui, |ui| {
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), preview_h),
                                Sense::hover(),
                            );
                            let p = ui.painter_at(rect);
                            p.rect_filled(rect, 4.0, bg);
                            p.rect_stroke(
                                rect,
                                4.0,
                                Stroke::new(1.0, ui.visuals().weak_text_color()),
                                StrokeKind::Inside,
                            );
                            let inner = rect.shrink(8.0);
                            crate::rich::paint_doc(
                                ctx,
                                &p,
                                &doc,
                                inner.min,
                                14.0,
                                Some(inner.width()),
                                text_color,
                                base_dir.as_deref(),
                                1.0,
                            );
                        });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("保存").clicked() {
                            save = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                        if !status.is_empty() {
                            ui.label(egui::RichText::new(&status).color(muted).small());
                        }
                    });
                });

            // 插入图片：放在窗口外处理文件对话框与地图目录复制
            if pending_image {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp", "bmp"])
                    .pick_file()
                {
                    match self.rich_image_src(&path) {
                        Ok(src) => {
                            let markup = crate::rich::image_markup(&src);
                            let range = text_edit_id
                                .and_then(|tid| egui::text_edit::TextEditState::load(ctx, tid))
                                .and_then(|s| s.cursor.char_range());
                            let (start, end) = char_range_bounds(&html, range);
                            let (new_html, ns, ne) =
                                crate::rich::replace_selection(&html, start, end, &markup);
                            html = new_html;
                            if let Some(tid) = text_edit_id {
                                set_text_cursor(ctx, tid, ns, ne);
                            }
                            status = format!("已插入图片 {src}");
                        }
                        Err(e) => status = format!("插入图片失败：{e}"),
                    }
                }
            }

            if !open || cancel {
                self.rich_editor = None;
            } else if save {
                self.apply_rich_edit(id, &html, ctx);
            } else if let Some(e) = self.rich_editor.as_mut() {
                e.html = html;
                e.status = status;
            }
        }
    }
}

/// 取富文本编辑框的字符选区范围；没有光标信息时落在文本末尾。
fn char_range_bounds(html: &str, range: Option<egui::text::CCursorRange>) -> (usize, usize) {
    match range {
        Some(r) => {
            let a = r.primary.index;
            let b = r.secondary.index;
            (a.min(b), a.max(b))
        }
        None => {
            let n = html.chars().count();
            (n, n)
        }
    }
}

/// 把富文本编辑框的字符选区设置为 `[start, end)`。
fn set_text_cursor(ctx: &Context, id: egui::Id, start: usize, end: usize) {
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(start),
            egui::text::CCursor::new(end),
        )));
    state.store(ctx, id);
}

/// 递归绘制左侧大纲树。
fn draw_outline_tree(
    ui: &mut Ui,
    node: &Node,
    depth: usize,
    selected: Option<NodeId>,
    muted: Color32,
    jump_target: &mut Option<NodeId>,
    toggle_fold: &mut Option<NodeId>,
) {
    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * 14.0);
        if !node.children.is_empty() {
            let arrow = if node.folded { "▸" } else { "▾" };
            if ui.small_button(arrow).clicked() {
                *toggle_fold = Some(node.id);
            }
        } else {
            ui.label(egui::RichText::new("·").color(muted));
        }
        let label = if node.text.trim().is_empty() {
            "（空节点）".to_string()
        } else {
            node.text.lines().next().unwrap_or("").to_string()
        };
        let is_sel = selected == Some(node.id);
        if ui.selectable_label(is_sel, label).clicked() {
            *jump_target = Some(node.id);
        }
    });
    if !node.folded {
        for c in &node.children {
            draw_outline_tree(ui, c, depth + 1, selected, muted, jump_target, toggle_fold);
        }
    }
}

/// 图标选择网格：按分组绘制全部内置图标，返回被点击的图标代码。
pub(crate) fn icon_palette_ui(ui: &mut Ui, selected: &[String], cell: f32) -> Option<&'static str> {
    let mut clicked = None;
    for group in icons::IconGroup::ALL {
        let defs: Vec<&icons::IconDef> =
            icons::CATALOG.iter().filter(|d| d.group == group).collect();
        if defs.is_empty() {
            continue;
        }
        ui.label(
            egui::RichText::new(group.label())
                .small()
                .color(ui.visuals().weak_text_color()),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(3.0);
            for def in defs {
                let active = selected.iter().any(|s| s == def.code);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
                let bg = if active {
                    theme::with_alpha(theme::SELECTION, 45)
                } else if resp.hovered() {
                    ui.visuals().widgets.hovered.bg_fill
                } else {
                    Color32::TRANSPARENT
                };
                ui.painter().rect_filled(rect.shrink(1.0), 4.0, bg);
                if active {
                    ui.painter().rect_stroke(
                        rect.shrink(1.0),
                        4.0,
                        Stroke::new(1.2, theme::SELECTION),
                        StrokeKind::Inside,
                    );
                }
                icons::paint(ui.painter(), rect.center(), cell * 0.72, def.code);
                if resp
                    .on_hover_text(format!("{}（{}）", def.label, def.code))
                    .clicked()
                {
                    clicked = Some(def.code);
                }
            }
        });
        ui.add_space(2.0);
    }
    clicked
}

/// 一行常用图标快捷按钮（右键菜单/工具栏用）。
pub(crate) fn icon_row_ui(
    ui: &mut Ui,
    codes: &[&'static str],
    selected: &[String],
    cell: f32,
) -> Option<&'static str> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(3.0);
        for code in codes {
            let active = selected.iter().any(|s| s == *code);
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
            let bg = if active {
                theme::with_alpha(theme::SELECTION, 45)
            } else if resp.hovered() {
                ui.visuals().widgets.hovered.bg_fill
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect.shrink(1.0), 4.0, bg);
            if active {
                ui.painter().rect_stroke(
                    rect.shrink(1.0),
                    4.0,
                    Stroke::new(1.2, theme::SELECTION),
                    StrokeKind::Inside,
                );
            }
            icons::paint(ui.painter(), rect.center(), cell * 0.72, code);
            if resp
                .on_hover_text(format!("{}（{}）", icons::label_of(code), code))
                .clicked()
            {
                clicked = Some(*code);
            }
        }
    });
    clicked
}
