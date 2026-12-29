//! 其余独立窗口的调度（帮助/关于/退出确认/备注/导入导出等，见 show_windows）。

use super::*;

impl FreemindApp {
    pub(crate) fn show_windows(&mut self, ctx: &Context) {
        self.link_windows(ctx);
        self.attribute_manager_window(ctx);
        // FreeMind 风格图标小窗（常驻，可直接点选图标增删）。
        self.icon_picker_window(ctx);
        self.export_dialog_window(ctx);
        // T59/T60：打印预览与系统打印窗口（预览缓存按文档/设置签名刷新）。
        self.print_dialog_window(ctx);
        // T62：首选项窗口（草稿编辑，应用后才写回）。
        self.preferences_window(ctx);
        // N-01：命名样式模式管理窗口（自由位置窗口；关闭不自动保存草稿）。
        let patterns_path = self.pattern_store_path();
        crate::patterns::patterns_window(&patterns_path, ctx);
        let muted = self.prefs.theme.text_muted();
        let lang = self.ui_lang();

        if self.show_help {
            let mut open = true;
            egui::Window::new(tr(lang, "快捷键与操作"))
                .open(&mut open)
                .resizable(true)
                .default_size([680.0, 640.0])
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let bindings = self.prefs.bindings();
                        let is_mac = commands::is_macos();
                        let conflicts = commands::conflicts(&bindings);
                        ui.strong(tr_fmt(
                            lang,
                            "命令与快捷键（方案：{}）",
                            &[tr(lang, commands::SCHEME_NAME)],
                        ));
                        ui.label(tr(lang, "菜单、快捷键、帮助与命令面板共用同一命令表；快捷键可在 视图 → 首选项 → 快捷键 中修改或重置。"));
                        ui.label(tr(lang, "上下文：“全局”命令在输入框聚焦时仍可用（查找/替换、首选项、命令面板、帮助）；“画布”命令只在没有输入框聚焦、没有编辑/弹窗时触发。"));
                        if is_mac {
                            ui.label(tr(lang, "macOS：主修饰键显示为 Cmd（物理 Ctrl 也可作为主修饰键），Alt 显示为 Option。"));
                        }
                        if !conflicts.is_empty() {
                            ui.colored_label(
                                egui::Color32::from_rgb(0xC0, 0x39, 0x2B),
                                tr_fmt(
                                    lang,
                                    "检测到 {} 处快捷键冲突：冲突组合不会执行任何命令，请到 首选项 → 快捷键 重置或修改。",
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
                                    "  • {}：{}",
                                    &[&conflict.shortcut.display_text(is_mac), &names],
                                ));
                            }
                        }
                        ui.add_space(4.0);
                        egui::Grid::new("help_command_grid")
                            .num_columns(4)
                            .striped(true)
                            .spacing([12.0, 3.0])
                            .show(ui, |ui| {
                                ui.strong(tr(lang, "命令"));
                                ui.strong(tr(lang, "快捷键"));
                                ui.strong(tr(lang, "上下文"));
                                ui.strong(tr(lang, "分类"));
                                ui.end_row();
                                for spec in commands::commands() {
                                    let keys =
                                        commands::shortcut_label(&bindings, spec.id, is_mac);
                                    ui.label(spec.id.label_lang(lang));
                                    if keys.is_empty() {
                                        ui.label(
                                            egui::RichText::new(tr(lang, "未绑定"))
                                                .color(muted)
                                                .small(),
                                        );
                                    } else {
                                        ui.label(keys);
                                    }
                                    ui.label(spec.context.label_lang(lang));
                                    ui.label(spec.category.label_lang(lang));
                                    ui.end_row();
                                }
                            });
                        ui.separator();
                        ui.strong(tr(lang, "操作说明"));
                        ui.label(tr_fmt(
                            lang,
                            "首选项（{}）：配置节点与界面字号、折行与宽度、备份间隔与历史版本、视图与主题；坏配置逐项回退默认并提示。命令面板（{}）：搜索并执行命令，禁用项显示不可用原因；快捷键冲突时提示并禁止执行冲突组合，可一键重置为 {}。",
                            &[
                                &self.primary_key_text(CommandId::OpenPreferences),
                                &self.primary_key_text(CommandId::OpenPalette),
                                tr(lang, commands::SCHEME_NAME),
                            ],
                        ));
                        ui.label(tr(lang, "切换主题、字号、布局或其它界面设置只影响显示，不改写文档内容（节点文字、备注、属性等）。"));
                    ui.strong(tr(lang, "节点编辑"));
                    ui.label(tr(lang, "双击 / F2：编辑文字（自动全选原文字；Shift+Enter 换行，Enter 确认；编辑中 Tab 确认并添加子节点）；富文本节点会打开富文本编辑器"));
                    ui.label(tr(lang, "菜单「编辑 → 编辑富文本…」：局部字体、颜色、粗斜体、下划线、删除线、链接、列表与图片；双击普通节点重命名"));
                    ui.label(tr(lang, "「备注」按钮：底部可收起的常驻富文本备注面板，实时显示表格；复杂表格只读；取消/收起恢复已保存备注弹窗入口不变"));
                    ui.label(tr(lang, "富文本图片：菜单里插入本地图片，地图已保存时复制到 map 同级的 images/ 目录，SVG 导出会内嵌"));
                    ui.label(tr(lang, "Tab / Insert：添加子节点；Enter：添加下方兄弟；Shift+Enter：上方插入兄弟"));
                    ui.label(tr(lang, "编辑中按 Tab / Shift+Tab：确认当前文字并继续新建子节点 / 上方兄弟（不会把制表符写进节点）"));
                    ui.label(tr(lang, "直接键入：编辑选中节点（追加到原文字后；空白根节点“中心主题”直接整体替换）；F5：插入当前 UTC 时间"));
                    ui.label(tr(lang, "拆分：编辑中 Ctrl+Shift+K 按光标拆分；组合字符/emoji 不截断，原节点保留子树、备注与 ID"));
                    ui.label(tr(lang, "合并：编辑/右键菜单；单选并下一个同级，多选连续同级；备注冲突先预览，箭头与 LINK 改指保留节点"));
                    ui.label(tr(lang, "合并限制：富文本节点、多个不同 LINK、冲突扩展属性或非相邻选择会拒绝；视觉样式以第一个节点为准"));
                    ui.label(tr(lang, "Delete：删除节点；空格：折叠 / 展开"));
                    ui.label(tr(lang, "Shift+Delete：删除节点但保留孩子（提升直接孩子；引用受影响时确认，根不可用）"));
                    ui.label(tr(lang, "多选：Ctrl+点击增减，Shift+点击选同父连续兄弟；画布与大纲同步高亮"));
                    ui.label(tr(lang, "批量操作：Delete 批量删除选中（只删最上层，根不删）；编辑菜单/右键可批量改色"));
                    ui.label(tr(lang, "框选：空白处按住 Shift 拖动；普通空白拖动与中键仍平移。Ctrl/Cmd+框选追加到原选区"));
                    ui.label(tr(lang, "范围选择：编辑菜单「选择」含全选 (Ctrl+A)、选同级（全部兄弟）、直接孩子（仅下一层）、整分支（含自身与后代）"));
                    ui.label(tr(lang, "多选移动/复制：拖动任一已选节点整组移动，按住 Ctrl 整组复制；去重祖先并按文档顺序；循环/非法落点整组拒绝"));
                    ui.label(tr(lang, "多选剪贴：Ctrl+C / X / V 批量处理顶层节点（根节点不参与批量操作）；每次操作一次撤销；Ctrl+Shift+C 仍只复制主选纯文字"));
                    ui.label(tr(lang, "共同父节点：编辑/右键菜单「插入共同父节点」按第一个目标的位置归组全部顶层选中节点"));
                    ui.label(tr(lang, "Alt+↑ / Alt+↓：上移 / 下移同级节点顺序"));
                    ui.label(tr(lang, "排序：编辑/右键菜单按文字、自然数或日期稳定排序同级或子节点；缺日期排末尾"));
                    ui.label(tr(lang, "Alt+← / Alt+→：升一级 / 降一级；插入父节点/共同父节点在编辑菜单或右键菜单"));
                    ui.label(tr(lang, "Ctrl+C / X / V：复制 / 剪切 / 粘贴子树；多选时批量处理顶层节点（忽略根、祖先去重、文档顺序；兼容外部多行大纲）"));
                    ui.label(tr(lang, "Ctrl+Shift+C：复制节点纯文字；Ctrl+D：快速复制分支"));
                    ui.label(tr(lang, "拖动节点：三区插入（节点上方/下方为兄弟，中部为子节点，根左/右换侧）；按住 Ctrl 拖动复制；多选时整组移动/复制；拖到画布边缘自动平移；悬停节点约 0.3 秒后浮现快捷 + 按钮"));
                    ui.label(tr(lang, "右键节点：弹出样式、图标、云框、箭头链接等快捷菜单"));
                    ui.label(tr(lang, "空白处右键：新建节点、粘贴、适应窗口、全部展开/折叠、大纲/缩略图/主题；双击空白处快速新建节点"));
                    ui.label(tr(lang, "顶部「图标」小窗或右侧样式面板：点击图标给节点添加/移除（可叠加多个；小窗可连续点选；Alt+I 开关）"));
                    ui.label(tr(lang, "Ctrl+E：编辑选中节点的备注与链接；Ctrl+Enter：安全打开链接"));
                    ui.label(tr(lang, "链接导航：Ctrl+Enter 打开首选链接；支持图内 #ID、跨图 相对路径.mm#ID、相对文件/目录与 url；外部资源打开前先确认"));
                    ui.label(tr(lang, "链接管理：编辑菜单「链接与导航」或右侧面板「管理链接…」可添加/删除/设为主链接（多链接）并选择目标节点；Ctrl+Shift+←/→ 链接后退/前进"));
                    ui.label(tr(lang, "箭头编辑：右侧面板箭头「改」或编辑菜单「编辑箭头链接…」；可编辑方向（起/终点箭头）、颜色、形状与控制点（倾斜），折叠后展开自动恢复显示，无法解析的目标保留 DESTINATION 并交保存风险提示"));
                    ui.label(tr(lang, "克隆节点：Ctrl+Shift+D 创建与普通复制分开的同步副本，双向同步子树；解除后独立，禁止嵌套/循环；无法兼容时只保留各成员原数据并解除关系"));
                    ui.label(tr(lang, "边界：多链接的额外链接保存在 freemind-rs 扩展中，FreeMind 1.0 只读取主 LINK；完整克隆保存时写入 FreeMind 克隆 hook（重开可继续同步）；children-only/嵌套克隆保留原 hook 并提示保护"));
                    ui.separator();
                    ui.strong(tr(lang, "导航与视图"));
                    ui.label(tr(lang, "方向键：按方位跳转（自动滚动跟随）；Ctrl+F：查找节点；Ctrl+H：查找与替换"));
                    ui.label(tr(lang, "查找替换：范围可选标题/备注/两者；显示“当前/节点数 · 命中处数”；替换当前每次只换一处，全部替换一步撤销"));
                    ui.label(tr(lang, "高级查找：范围可选整图/当前分支（含折叠隐藏后代）；可区分大小写或按正则匹配，非法表达式会在搜索栏提示"));
                    ui.label(tr(lang, "结果列表可滚动并点击跳转；关闭搜索或清空条件会恢复搜索前的折叠状态；正则/区分大小写/当前分支启用时替换不可用"));
                    ui.label(tr(lang, "富文本标题或带格式备注的替换会先提示，再次点击确认才转为纯文本；空查询不修改文档"));
                    ui.label(tr(lang, "滚轮：平滑缩放（灵敏度可在 首选项 调整）；拖动空白处 / 中键拖动 / 缩略图拖动：平移"));
                    ui.label(tr(lang, "空白处右键：新建节点、粘贴、适应窗口、全部展开/折叠、大纲/缩略图/主题；双击空白处快速新建节点"));
                    ui.label(tr(lang, "缩略图默认收起为右下角小胶囊：悬停临时展开、移开收回；点击固定展开，拖动左上角可移动位置，− 收起并记住偏好"));
                    ui.label(tr(lang, "选中节点后底部出现快捷操作条（子节点/兄弟/样式/图标/备注/链接/删除）；保存、导出、打印结果在底部以 toast 提示"));
                    ui.label(tr(lang, "触屏：双指捏合缩放、双指拖动平移；状态栏 + / - / 适应可直接点按"));
                    ui.label(tr(lang, "Ctrl+Shift+F：适应窗口；Ctrl+0 / Ctrl+= / Ctrl+-：100% / 放大 / 缩小"));
                    ui.label(tr(lang, "层级折叠（视图 → 层级折叠）：展开至 1–4 层、递归展开当前分支、折叠其他分支、仅显示当前路径、恢复原状态；隐藏节点仍在文档中"));
                    ui.label(tr(lang, "专注与只读（视图 → 专注与只读 / 顶栏「专注」）：临时根专注、面包屑、上级/全图、Esc 退出；Home 回到根节点；F11 全屏；只读模式禁止修改/撤销/保存，仍可导航、搜索、复制"));
                    ui.label(tr(lang, "独占大纲编辑（顶栏「大纲编辑」）：双击/F2 行内改名，Enter 新增，Tab 降级，Shift+Tab 升级，多行粘贴，拖动行排序，批量备注；与画布共用选择/折叠/撤销栈，退出后画布 Tab 继续添加子节点"));
                    ui.separator();
                    ui.strong(tr(lang, "文件"));
                    ui.label(tr(lang, "Ctrl+N / O / S：新建 / 打开 / 保存；Ctrl+Shift+S：另存为"));
                    ui.label(tr(lang, "标签页：Ctrl+Tab / Ctrl+Shift+Tab 循环切换；Ctrl+W 关闭当前标签页；Ctrl+Shift+T 恢复关闭的标签页"));
                    ui.label(tr(lang, "标签页栏：点击切换，拖动排序，× 关闭，中键关闭，双击空白处新建标签页，右键固定/取消固定；固定标签页排在最前且不会随 Ctrl+W 关闭"));
                    ui.label(tr(lang, "多标签：每个标签页独立保存文件路径、未保存标记、撤销/重做、选区、搜索、缩放与平移；退出或关闭标签页前会逐个确认未保存修改，可取消"));
                    ui.label(tr(lang, "会话还原：退出时保存标签页顺序、固定状态、活动标签页与各页缩放/平移，下次启动自动还原（文件缺失或损坏会跳过并提示）"));
                    ui.label(tr(lang, "窗口几何：退出时记住窗口位置、尺寸与最大化状态，下次启动自动恢复"));
                    ui.label(tr(lang, "草稿恢复：保存成功或正常退出会清理草稿；异常退出后下次启动在右上角非模态提醒，点击“查看”才打开恢复窗口，“忽略”后不再重复提醒"));
                    ui.label(tr(lang, "文件 → 收藏夹：收藏/取消收藏当前文件，或打开已收藏文件；文件 → 最近打开：最近使用的文件"));
                    ui.label(tr(lang, "Ctrl+Z / Ctrl+Y：撤销 / 重做；拖入 .mm / .opml / .md 直接打开"));
                    ui.label(tr(lang, "文件 → 恢复草稿…：列出备份草稿；按副本恢复，不覆盖原文件"));
                    ui.label(tr(lang, "文件 → 历史版本…：按 ID 对比历史快照，可恢复单分支；可配置间隔与保留上限"));
                    ui.label(tr(lang, "外部修改或另一实例编辑时：保存前提示冲突，可选重新加载/另存为/取消"));
                    ui.label(tr(lang, "文件 → 导入：Markdown / OPML / JSON / CSV / TXT 缩进 / 结构化 HTML / 目录树（预览）/ XMind（多画布+报告）；导出：SVG / OPML / Markdown / 离线 HTML"));
                    ui.label(tr(lang, "分屏（视图 → 左右分屏）：左右窗格各显示一个标签页文档；点击窗格或按 F6 切换焦点，焦点窗格决定菜单/快捷键/搜索/撤销/保存/关闭作用对象"));
                    ui.label(tr(lang, "分屏与标签页：标签栏切换焦点窗格的文档；点击已显示在另一窗格的标签页会聚焦那一窗格；“◧”标记另一窗格文档；标签页右键可“在另一窗格显示/关闭分屏”"));
                    ui.label(tr(lang, "跨图拖放：把节点拖到另一窗格默认复制整棵子树（源图不变、目标一次撤销）；新节点分配独立 ID，清除文件内 ID 与箭头链接；图片/自定义图标复制到目标图 images//icons/ 且不覆盖同名文件，失败不改源图也不留半套修改"));
                    ui.label(tr(lang, "分屏会话：退出时一并保存分屏状态（另一窗格文档与焦点所在侧），下次启动还原；分屏与标签页的独立焦点状态互不串写"));
                    ui.separator();
                    ui.label(
                        egui::RichText::new(tr(lang, "导出的 .mm 文件可直接用 FreeMind / Freeplane 打开"))
                            .color(muted)
                            .small(),
                    );
                    });
                });
            self.show_help &= open;
        }

        if self.show_about {
            let mut open = true;
            egui::Window::new(crate::i18n::trc("关于"))
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.heading("freemind-rs");
                    ui.label(crate::i18n::trc("用 Rust + egui 编写的 FreeMind 兼容思维导图编辑器。"));
                    ui.label(
                        crate::i18n::trc("支持 .mm 读写、Markdown/OPML 双向导入导出、JSON/CSV/TXT/HTML/目录树/XMind 导入、离线 HTML 导出、大纲视图、缩略图、样式编辑、搜索与深浅色主题。"),
                    );
                    ui.label(crate::i18n::trc("渲染字体来自系统字体，导图数据完全保存在本地。"));
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "界面字体：{}",
                            self.font_loaded.as_deref().unwrap_or(crate::i18n::trc("egui 默认字体"))
                        ))
                        .color(muted)
                        .small(),
                    );
                });
            self.show_about &= open;
        }

        // T13：启动草稿恢复窗口。恢复按副本打开，不删除备份、不覆盖原文件。
        if self.draft_recovery.is_some() {
            let mut open = true;
            let mut restore = false;
            let mut dismiss = false;
            let (entries, mut selected, mut message) = match self.draft_recovery.as_ref() {
                Some(r) => (r.entries.clone(), r.selected, r.message.clone()),
                None => return,
            };
            egui::Window::new(crate::i18n::trc("草稿恢复"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([660.0, 440.0])
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        crate::i18n::trc("检测到以下草稿。可按副本恢复为新的未保存文档，不会覆盖原文件，也不会删除备份。"),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| {
                            for (i, entry) in entries.iter().enumerate() {
                                let mut label = format!(
                                    "{}  ·  {}  ·  {}\n",
                                    entry.file_label(),
                                    entry.modified_label,
                                    entry.source.short_label()
                                );
                                if entry.valid {
                                    label.push_str(&crate::ui_fmt!(
                                        "{} 个节点 · 预览：{}",
                                        entry.nodes, entry.preview
                                    ));
                                } else {
                                    label.push_str(&crate::ui_fmt!("无法恢复：{}", entry.preview));
                                }
                                if ui.selectable_label(selected == i, label).clicked()
                                    && selected != i
                                {
                                    selected = i;
                                    message.clear();
                                }
                            }
                        });
                    if let Some(entry) = entries.get(selected) {
                        ui.separator();
                        ui.label(crate::ui_fmt!("备份文件：{}", entry.path.display()));
                        ui.label(entry.source_label());
                        if entry.valid {
                            ui.label(crate::ui_fmt!(
                                "修改时间：{} · 共 {} 个节点",
                                entry.modified_label, entry.nodes
                            ));
                            ui.label(crate::ui_fmt!("预览：{}", entry.preview));
                        } else {
                            ui.colored_label(
                                Color32::from_rgb(0xb4, 0x1c, 0x1c),
                                crate::ui_fmt!("无法恢复：{}", entry.preview),
                            );
                        }
                    }
                    if !message.is_empty() {
                        ui.colored_label(Color32::from_rgb(0xb4, 0x1c, 0x1c), &message);
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let can_restore =
                            entries.get(selected).map(|e| e.valid).unwrap_or(false);
                        if ui
                            .add_enabled(can_restore, egui::Button::new(crate::i18n::trc("按副本恢复")))
                            .clicked()
                        {
                            restore = true;
                        }
                        if ui.button(crate::i18n::trc("稍后处理")).clicked() {
                            dismiss = true;
                        }
                    });
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("“稍后处理”不会删除任何备份；恢复后请另存为新文件。"))
                            .color(muted)
                            .small(),
                    );
                });
            if !open || dismiss {
                self.dismiss_draft_recovery();
                self.set_status(ctx, crate::i18n::trc("已暂不处理草稿，备份文件保留"));
            } else if restore {
                self.restore_draft(selected, ctx);
            } else if let Some(r) = self.draft_recovery.as_mut() {
                r.selected = selected;
                r.message = message;
            }
        }

        if self.show_close_dialog {
            let mut open = true;
            let dirty_names = self.dirty_tab_names();
            egui::Window::new(crate::i18n::trc("退出确认"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    if dirty_names.len() > 1 {
                        ui.label(crate::ui_fmt!(
                            "有 {} 个标签页存在未保存的修改，退出前要全部保存吗？",
                            dirty_names.len()
                        ));
                        ui.label(
                            egui::RichText::new(dirty_names.join("、"))
                                .color(muted)
                                .small(),
                        );
                    } else {
                        ui.label(crate::i18n::trc("文档有未保存的修改，退出前要保存吗？"));
                    }
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("保存并退出")).clicked()
                            && self.close_after_save(ctx)
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button(crate::i18n::trc("不保存退出")).clicked() {
                            self.discard_and_close();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            self.cancel_close_dialog(ctx);
                        }
                    });
                });
            if !open {
                self.cancel_close_dialog(ctx);
            }
        }

        // T25：关闭标签页前的保存确认（固定标签页不会进入此确认，先取消固定）。
        if self.tabs.pending_close.is_some() {
            if let Some(idx) = self.pending_close_tab_index() {
                let name = self.tab_display_name(idx);
                let mut open = true;
                egui::Window::new(crate::i18n::trc("关闭标签页"))
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ctx, |ui| {
                        ui.label(crate::ui_fmt!(
                            "标签页“{name}”有未保存的修改，关闭前要保存吗？"
                        ));
                        ui.horizontal(|ui| {
                            if ui.button(crate::i18n::trc("保存并关闭")).clicked() {
                                self.confirm_close_tab_save(ctx);
                            }
                            if ui.button(crate::i18n::trc("不保存并关闭")).clicked() {
                                self.confirm_close_tab_discard(ctx);
                            }
                            if ui.button(tr(lang, "取消")).clicked() {
                                self.cancel_close_tab(ctx);
                            }
                        });
                    });
                if !open {
                    self.cancel_close_tab(ctx);
                }
            } else {
                // 目标标签页已不存在：关闭确认窗口。
                self.tabs.pending_close = None;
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
            let confirm_lossy = self
                .note_editor
                .as_ref()
                .map(|e| e.confirm_lossy)
                .unwrap_or(false);
            egui::Window::new(crate::i18n::trc("节点备注与链接"))
                .open(&mut open)
                .default_size([460.0, 320.0])
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::i18n::trc("备注会保存为 FreeMind 的 richcontent NOTE"))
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
                        ui.label(crate::i18n::trc("链接："));
                        ui.add(
                            egui::TextEdit::singleline(&mut link)
                                .hint_text("https://…")
                                .desired_width(f32::INFINITY),
                        );
                    });
                    if confirm_lossy {
                        ui.colored_label(
                            Color32::from_rgb(0xd9, 0x77, 0x06),
                            crate::i18n::trc("此备注含富文本 / 列表 / 链接 / 图片等格式，继续保存将只保留纯文本，格式会丢失。再次点击保存以确认。"),
                        );
                    }
                    ui.horizontal(|ui| {
                        let save_label = if confirm_lossy {
                            crate::i18n::trc("确认丢失格式并保存")
                        } else {
                            crate::i18n::trc("保存")
                        };
                        if ui.button(save_label).clicked() {
                            save = true;
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                    });
                });
            if !open || cancel {
                self.note_editor = None;
            } else if save {
                // T02：修改备注会丢失富文本格式时先提示一次，用户再次点击保存才真正降级
                let confirmed = self
                    .note_editor
                    .as_ref()
                    .map(|e| e.confirm_lossy)
                    .unwrap_or(false);
                if self.note_edit_loses_formatting(id, &buf) && !confirmed {
                    if let Some(e) = self.note_editor.as_mut() {
                        e.confirm_lossy = true;
                        e.buf = buf;
                        e.link = link;
                    }
                } else {
                    let _ = self.apply_note_edit(id, &buf, &link, true, ctx);
                }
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
            let mut link_url = self
                .rich_editor
                .as_ref()
                .map(|e| e.link_url.clone())
                .unwrap_or_default();
            let mut pending_action: Option<RichToolbarAction> = None;
            let mut pending_image = false;
            let mut pending_view_image: Option<String> = None;
            let mut text_edit_id: Option<egui::Id> = None;
            // T29：拖入编辑器窗口的图片文件先排队，在文本框存在后按光标位置插入。
            let mut queued_images: Vec<std::path::PathBuf> = self
                .rich_editor
                .as_mut()
                .map(|e| std::mem::take(&mut e.pending_images))
                .unwrap_or_default();

            egui::Window::new(crate::i18n::trc("编辑富文本"))
                .open(&mut open)
                .default_size([640.0, 620.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("支持 HTML 子集：<b> <i> <u> <s>、<font color face>、<a href>、<br/>、<ul>/<ol>/<li>、<table>、<img src=\"…\"/>。先选中文字再点下方按钮也可套用格式。"),
                        )
                        .color(muted)
                        .small(),
                    );
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("图片：点“插入图片…”选择本地文件，或把图片拖入本窗口/主窗口；Ctrl+V 可粘贴截图（剪贴板有文字时仍粘贴文字）。未保存文档的图片先暂存，保存时写入 images/ 相对路径。"),
                        )
                        .color(muted)
                        .small(),
                    );
                    // T27：共用工具栏（局部字体/颜色/粗斜体/下划线/删除线/链接/列表/图片/纯文本）
                    if let Some(action) = rich_toolbar(ui, &mut link_url, true, true) {
                        if matches!(action, RichToolbarAction::Image) {
                            pending_image = true;
                        } else {
                            pending_action = Some(action);
                        }
                    }
                    ui.separator();
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut html)
                            .font(egui::TextStyle::Monospace)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY),
                    );
                    text_edit_id = Some(resp.id);

                    // 工具栏动作：在文本框之后应用，此时可取得光标/选区
                    if let Some(action) = pending_action.take() {
                        status = apply_rich_toolbar_action(ctx, &mut html, resp.id, action);
                        resp.request_focus();
                    }

                    // 实时预览：与画布共用同一套解析与绘制
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(crate::i18n::trc("预览")).small().color(muted));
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
                                14.0,
                                Some(inner.width()),
                                text_color,
                                base_dir.as_deref(),
                                1.0,
                            );
                            // T30：点击预览中的图片打开放大查看窗口。
                            if preview_resp.clicked() {
                                if let Some(pos) = preview_resp.interact_pointer_pos() {
                                    let images = crate::rich::layout_images(
                                        ctx,
                                        &doc,
                                        inner.min,
                                        14.0,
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
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("保存")).clicked() {
                            save = true;
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                        if !status.is_empty() {
                            ui.label(
                                egui::RichText::new(crate::i18n::tt(&status))
                                    .color(muted)
                                    .small(),
                            );
                        }
                    });
                });

            if let Some(src) = pending_view_image {
                self.open_image_viewer(&src, Some(id));
            }
            // T29：编辑期间 Ctrl+V 粘贴截图/图片文件：外部文字粘贴事件优先，有文字时不当作图片。
            self.paste_detector.sync_frame(ctx);
            let has_non_empty_paste = ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Paste(s) if !s.trim().is_empty()))
            });
            let wants_image_paste = !has_non_empty_paste
                && (self.paste_detector.take_empty_paste_shortcut()
                    || ctx.input(|i| i.modifiers.command && i.key_pressed(Key::V)));
            // 插入图片：放在窗口外处理文件对话框、暂存与地图目录复制
            if pending_image {
                if let Some(path) =
                    crate::platform::pick_file(crate::i18n::trc("图片"), crate::media::IMAGE_EXTS)
                {
                    queued_images.push(path);
                }
            }
            let mut markups: Vec<(String, String)> = Vec::new();
            if wants_image_paste {
                for item in crate::media::clipboard_images() {
                    match self.stage_clipboard_image_item(item) {
                        Ok((src, dims, is_file)) => {
                            let markup = crate::rich::image_markup_sized(
                                &src,
                                dims.map(|d| d.0),
                                dims.map(|d| d.1),
                            );
                            let msg = if is_file {
                                crate::ui_fmt!("已粘贴图片 {src}")
                            } else {
                                crate::ui_fmt!("已粘贴截图 {src}")
                            };
                            markups.push((markup, msg));
                        }
                        Err(e) => status = crate::ui_fmt!("粘贴图片失败：{e}"),
                    }
                }
            }
            for path in queued_images {
                match self.rich_image_src(&path) {
                    Ok(src) => {
                        let dims = image::image_dimensions(&path).ok();
                        let markup = crate::rich::image_markup_sized(
                            &src,
                            dims.map(|d| d.0),
                            dims.map(|d| d.1),
                        );
                        markups.push((markup, crate::ui_fmt!("已插入图片 {src}")));
                    }
                    Err(e) => status = crate::ui_fmt!("插入图片失败：{e}"),
                }
            }
            for (markup, msg) in markups {
                let range = text_edit_id
                    .and_then(|tid| egui::text_edit::TextEditState::load(ctx, tid))
                    .and_then(|s| s.cursor.char_range());
                let (start, end) = char_range_bounds(&html, range);
                let (new_html, ns, ne) = crate::rich::replace_selection(&html, start, end, &markup);
                html = new_html;
                if let Some(tid) = text_edit_id {
                    set_text_cursor(ctx, tid, ns, ne);
                }
                status = msg;
            }

            if !open || cancel {
                self.rich_editor = None;
            } else if save {
                self.apply_rich_edit(id, &html, ctx);
            } else if let Some(e) = self.rich_editor.as_mut() {
                e.html = html;
                e.status = status;
                e.link_url = link_url;
            }
        }

        // T04：有损保存风险确认。默认不覆盖；Esc 等同取消。
        if self.pending_save.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.cancel_pending_save(ctx);
            } else {
                let mut open = true;
                let mut do_cancel = false;
                let mut do_overwrite = false;
                let mut do_copy = false;
                let (path, from_save_as, risks) = match self.pending_save.as_ref() {
                    Some(p) => (p.path.clone(), p.from_save_as, p.risks.clone()),
                    None => return,
                };
                let total: usize = risks.iter().map(|r| r.count).sum();
                egui::Window::new(crate::i18n::trc("保存风险提示"))
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "写入 {} 时，有 {} 类内容无法完整保留（共 {} 处）：",
                                path.display(),
                                risks.len(),
                                total
                            ))
                            .strong(),
                        );
                        for r in &risks {
                            ui.label(crate::ui_fmt!("• {}：{} 处", r.what, r.count));
                        }
                        ui.separator();
                        ui.label(crate::i18n::trc(crate::i18n::trc(
                            "在确认前不会修改原文件；取消后文件字节和未保存状态保持不变。",
                        )));
                        if from_save_as {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                                    "这是另存为操作；“仍然保存”将写入刚选择的新路径。",
                                )))
                                .color(muted)
                                .small(),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                                    "推荐“另存为副本…”以保留原文件；原文件将保持不变。",
                                )))
                                .color(muted)
                                .small(),
                            );
                        }
                        ui.horizontal(|ui| {
                            if ui.button(tr(lang, "取消")).clicked() {
                                do_cancel = true;
                            }
                            if !from_save_as && ui.button(crate::i18n::trc("另存为副本…")).clicked()
                            {
                                do_copy = true;
                            }
                            if ui.button(crate::i18n::trc("仍然保存")).clicked() {
                                do_overwrite = true;
                            }
                        });
                    });
                if !open || do_cancel {
                    self.cancel_pending_save(ctx);
                } else if do_overwrite {
                    self.confirm_pending_save(ctx);
                } else if do_copy {
                    let parent = path.parent().map(|p| p.to_path_buf());
                    let suggested = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(|s| crate::ui_fmt!("{s}-副本.mm"))
                        .unwrap_or_else(|| crate::i18n::trc("副本.mm").to_string());
                    if let Some(new_path) = crate::platform::save_file(
                        crate::i18n::trc("FreeMind 思维导图"),
                        &["mm"],
                        &suggested,
                        parent.as_deref(),
                    ) {
                        let new_path = if new_path.extension().is_none() {
                            new_path.with_extension("mm")
                        } else {
                            new_path
                        };
                        self.confirm_pending_save_as(&new_path, ctx);
                    }
                }
            }
        }

        // T12：外部修改 / 删除 / 第二实例编辑冲突。默认不覆盖；仅提供重新加载、另存为、取消。
        if self.pending_conflict.is_some() {
            let mut open = true;
            let mut do_cancel = false;
            let mut do_reload = false;
            let mut do_save_as = false;
            let conflict = match self.pending_conflict.as_ref() {
                Some(c) => c.clone(),
                None => return,
            };
            egui::Window::new(crate::i18n::trc("保存冲突"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "保存 {} 前检测到磁盘文件已变化，尚未写入。",
                            conflict.path.display()
                        ))
                        .strong(),
                    );
                    if conflict.other_instance {
                        ui.label(crate::i18n::trc("• 文件正在另一个 freemind-rs 实例中编辑。"));
                    }
                    if conflict.deleted {
                        ui.label(crate::i18n::trc("• 文件已被外部删除或移走；不会自动重建原文件。"));
                    } else if conflict.changed {
                        ui.label(crate::i18n::trc("• 文件内容已被外部修改。"));
                    }
                    ui.separator();
                    ui.label(crate::i18n::trc("请选择重新加载、另存为或取消；确认前不会覆盖原文件。"));
                    ui.horizontal(|ui| {
                        if ui.button(tr(lang, "取消")).clicked() {
                            do_cancel = true;
                        }
                        if ui.button(crate::i18n::trc("另存为…")).clicked() {
                            do_save_as = true;
                        }
                        if ui
                            .add_enabled(!conflict.deleted, egui::Button::new(crate::i18n::trc("重新加载")))
                            .clicked()
                        {
                            do_reload = true;
                        }
                    });
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("重新加载前会先备份当前未保存修改；另存为会写入新文件，原文件保持不变。"),
                        )
                        .color(muted)
                        .small(),
                    );
                });
            if !open || do_cancel {
                self.cancel_conflict(ctx);
            } else if do_reload {
                self.reload_conflicted_file(ctx);
            } else if do_save_as {
                self.conflict_save_as(ctx);
            }
        }

        // T18：删除但保留孩子时，仅有受影响的引用才先确认。
        if self.pending_keep_delete.is_some() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let pending = match self.pending_keep_delete.as_ref() {
                Some(pending) => pending.clone(),
                None => return,
            };
            egui::Window::new(crate::i18n::trc("删除但保留孩子"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!("节点“{}”存在受影响的引用：", pending.text))
                            .strong(),
                    );
                    if pending.incoming_arrows > 0 {
                        ui.label(crate::ui_fmt!(
                            "• 其它节点指向该节点的箭头链接 {} 条：继续删除会移除这些链接。",
                            pending.incoming_arrows
                        ));
                    }
                    if pending.outgoing_arrows > 0 {
                        ui.label(crate::ui_fmt!(
                            "• 该节点自身的箭头链接 {} 条：将随节点一起移除。",
                            pending.outgoing_arrows
                        ));
                    }
                    if pending.link_refs > 0 {
                        ui.label(crate::ui_fmt!(
                            "• 其它节点的本地链接（LINK=\"#ID\"）指向该节点 {} 处：删除后可能失效，不会自动改写。",
                            pending.link_refs
                        ));
                    }
                    ui.separator();
                    ui.label(crate::i18n::trc("继续会把直接孩子按原顺序提升到该节点的位置；一次撤销可恢复原树与箭头链接。"));
                    ui.horizontal(|ui| {
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                        if ui.button(crate::i18n::trc("删除并保留孩子")).clicked() {
                            confirm = true;
                        }
                    });
                });
            if confirm {
                self.confirm_keep_delete(ctx);
            } else if cancel || !open {
                self.cancel_keep_delete(ctx);
            }
        }

        // T17：多个节点都有备注时，合并前先展示文字/备注预览并确认。
        if self.pending_merge.is_some() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let pending = match self.pending_merge.as_ref() {
                Some(pending) => pending.clone(),
                None => return,
            };
            egui::Window::new(crate::i18n::trc("合并相邻同级节点"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "将把 {} 个相邻同级节点合并到第一个节点。",
                            pending.run.len()
                        ))
                        .strong(),
                    );
                    ui.label(crate::i18n::trc("合并后的文字："));
                    let mut text_preview = pending.text.clone();
                    ui.add(
                        egui::TextEdit::multiline(&mut text_preview)
                            .desired_rows(3)
                            .desired_width(520.0)
                            .interactive(false),
                    );
                    ui.label(crate::ui_fmt!(
                        "备注冲突：{} 个节点都带备注，合并后备注将按顺序拼接为纯文本。",
                        pending.note_sources
                    ));
                    if pending.note_formatting_lost {
                        ui.label(crate::i18n::trc("原备注中的富文本格式在合并后备注中将不保留（转为纯文本）。"));
                    }
                    if let Some(note) = pending.note.as_deref() {
                        ui.label(crate::i18n::trc("合并后的备注："));
                        let mut note_preview = note.to_string();
                        ui.add(
                            egui::TextEdit::multiline(&mut note_preview)
                                .desired_rows(3)
                                .desired_width(520.0)
                                .interactive(false),
                        );
                    }
                    if pending.children_added
                        + pending.arrows_added
                        + pending.attributes_added
                        + pending.extra_attributes_added
                        + pending.extra_xml_added
                        > 0
                    {
                        ui.label(crate::ui_fmt!(
                            "将按原顺序追加子节点 {} 个、箭头 {} 条、属性 {} 项、扩展属性 {} 项、未知元素 {} 个。",
                            pending.children_added,
                            pending.arrows_added,
                            pending.attributes_added,
                            pending.extra_attributes_added,
                            pending.extra_xml_added
                        ));
                    }
                    ui.label(crate::i18n::trc("指向被合并节点的箭头与 LINK=\"#ID\" 会改指向保留节点，避免悬空；图标会合并去重。"));
                    ui.label(crate::i18n::trc("视觉样式以第一个节点为准，其它被合并节点的颜色/字体/云框/连线样式不会复制。"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                        if ui.button(crate::i18n::trc("合并")).clicked() {
                            confirm = true;
                        }
                    });
                });
            if confirm {
                self.confirm_merge(ctx);
            } else if cancel || !open {
                self.cancel_merge(ctx);
            }
        }

        // T14：历史版本窗口。只显示本应用生成且来源匹配的快照；恢复单分支可撤销。
        if self.history_view.is_some() {
            let mut open = true;
            let mut select_version: Option<usize> = None;
            let mut select_change: Option<usize> = None;
            let mut restore_requested = false;
            let mut manual_capture = false;
            let mut settings_changed = false;
            let view = match self.history_view.as_ref() {
                Some(view) => view.clone(),
                None => return,
            };
            let mut interval = self.prefs.history_interval_secs;
            let mut limit = self.prefs.history_limit;
            egui::Window::new(crate::i18n::trc("历史版本"))
                .open(&mut open)
                .default_size([820.0, 600.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    let source_label = view
                        .source
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| crate::i18n::trc("未命名文档").to_string());
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "来源：{source_label}  ·  自动快照间隔 {} 秒  ·  每个来源保留最近 {} 版",
                            self.prefs.history_interval_secs, self.prefs.history_limit
                        ))
                        .color(muted)
                        .small(),
                    );
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("按稳定 ID 对比当前文档与该历史版本；无显式 ID 的节点跨会话身份不稳定。恢复仅处理所选分支（含子树与旧位置），可撤销且不会自动保存到磁盘。"),
                        )
                        .color(muted)
                        .small(),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label(crate::i18n::trc("自动快照间隔（秒）"));
                        if ui
                            .add(egui::DragValue::new(&mut interval).range(1..=86_400).speed(1.0))
                            .changed()
                        {
                            settings_changed = true;
                        }
                        ui.label(crate::i18n::trc("保留版本数"));
                        let mut limit_u64 = limit as u64;
                        if ui
                            .add(egui::DragValue::new(&mut limit_u64).range(1..=200).speed(1.0))
                            .changed()
                        {
                            limit = limit_u64 as usize;
                            settings_changed = true;
                        }
                        if ui
                            .add_enabled(
                                view.source.is_some(),
                                egui::Button::new(crate::i18n::trc("立即记录版本")),
                            )
                            .on_hover_text(crate::i18n::trc("为当前已命名文件写一版全 ID 快照；内容未变时跳过"))
                            .clicked()
                        {
                            manual_capture = true;
                        }
                    });
                    if !view.message.is_empty() {
                        ui.colored_label(theme::SELECTION, &view.message);
                    }
                    ui.separator();
                    ui.label(egui::RichText::new(crate::i18n::trc("历史版本（新 → 旧）")).strong());
                    if view.versions.is_empty() {
                        ui.label(crate::i18n::trc("暂无历史版本：保存文档或点击“立即记录版本”后生成。"));
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("history_versions")
                            .max_height(150.0)
                            .show(ui, |ui| {
                                for (i, version) in view.versions.iter().enumerate() {
                                    let label = if version.valid {
                                        crate::ui_fmt!(
                                            "#{} · {} · {} 个节点",
                                            i + 1,
                                            version.modified_label,
                                            version.nodes
                                        )
                                    } else {
                                        crate::ui_fmt!("#{} · {} · 无法解析", i + 1, version.modified_label)
                                    };
                                    if ui.selectable_label(view.selected == i, label).clicked()
                                        && view.selected != i
                                    {
                                        select_version = Some(i);
                                    }
                                }
                            });
                    }
                    ui.separator();
                    if let Some(version) = view.versions.get(view.selected) {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "当前文档相对该版本的变化（按 ID；{}）",
                                version
                                    .path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default()
                            ))
                            .strong(),
                        );
                        if view.changes.is_empty() {
                            if version.valid {
                                ui.label(crate::i18n::trc("当前文档与该历史版本内容相同。"));
                            } else {
                                ui.label(crate::i18n::trc("该历史版本无法解析，未计算对比。"));
                            }
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("history_changes")
                                .max_height(240.0)
                                .show(ui, |ui| {
                                    for (i, change) in view.changes.iter().enumerate() {
                                        let label = format!(
                                            "[{}] {} · {}",
                                            change.kind.label(),
                                            change.text,
                                            change.detail
                                        );
                                        if ui
                                            .selectable_label(
                                                view.selected_change == Some(i),
                                                label,
                                            )
                                            .on_hover_text(crate::ui_fmt!("稳定 ID：{}", change.id))
                                            .clicked()
                                        {
                                            select_change = Some(i);
                                        }
                                    }
                                });
                        }
                        let can_restore = view
                            .selected_change
                            .and_then(|i| view.changes.get(i))
                            .map(|change| change.restorable)
                            .unwrap_or(false);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(can_restore, egui::Button::new(crate::i18n::trc("恢复所选分支（可撤销）")))
                                .on_hover_text(
                                    crate::i18n::trc("仅恢复该节点及其子树到旧版本的内容与位置；根节点、新增节点及 ID 冲突时会拒绝"),
                                )
                                .clicked()
                            {
                                restore_requested = true;
                            }
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("恢复不会写入磁盘，可用 Ctrl+Z 撤销"))
                                    .color(muted)
                                    .small(),
                            );
                        });
                    } else if view.source.is_none() {
                        ui.label(crate::i18n::trc("保存为已命名文件后才会生成历史版本。"));
                    }
                });

            if settings_changed {
                self.prefs.history_interval_secs = interval.clamp(1, 86_400);
                self.prefs.history_limit = limit.clamp(1, 200);
                self.prefs.save();
                self.prune_current_history();
                let keep = self.history_view.as_ref().and_then(|v| v.diff_for.clone());
                let message = self
                    .history_view
                    .as_ref()
                    .map(|v| v.message.clone())
                    .unwrap_or_default();
                self.reload_history_view(keep.as_deref(), message);
            }
            if let Some(i) = select_version {
                self.select_history_version(i);
            }
            if let Some(i) = select_change {
                if let Some(view) = self.history_view.as_mut() {
                    view.selected_change = Some(i);
                }
            }
            if manual_capture {
                let keep = self.history_view.as_ref().and_then(|v| v.diff_for.clone());
                let message = if self.capture_history_version().is_some() {
                    crate::i18n::trc("已记录新的历史版本").to_string()
                } else {
                    crate::i18n::trc("未新增版本：内容与最新版本相同，或无法写入历史目录")
                        .to_string()
                };
                self.reload_history_view(keep.as_deref(), message);
            }
            if restore_requested {
                let target = self.history_view.as_ref().and_then(|view| {
                    let version = view.versions.get(view.selected)?;
                    let change = view.changes.get(view.selected_change?)?;
                    Some((version.path.clone(), change.id.clone(), change.text.clone()))
                });
                if let Some((path, id, text)) = target {
                    match self.restore_history_branch(&path, &id, ctx) {
                        Ok(()) => {
                            let message =
                                crate::ui_fmt!("已恢复分支“{text}”（可撤销；尚未保存到磁盘）");
                            self.reload_history_view(Some(&path), message);
                        }
                        Err(e) => {
                            if let Some(view) = self.history_view.as_mut() {
                                view.message = e;
                            }
                        }
                    }
                }
            }
            if !open {
                self.history_view = None;
            }
        }

        // T52：目录树导入预览（只读预览；确认前不修改当前导图）
        if let Some(mut dialog) = self.dir_import_dialog(ctx) {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let mut refresh = false;
            let original_options = dialog.options.clone();
            let mut options = dialog.options.clone();
            egui::Window::new(crate::i18n::trc("导入目录树（预览）"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([600.0, 460.0])
                .show(ctx, |ui| {
                    ui.label(crate::ui_fmt!("目录：{}", dialog.path.display()));
                    ui.label(
                        egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                            "只读扫描；源目录不会被修改，确认前当前导图保持不变。",
                        )))
                        .color(muted)
                        .small(),
                    );
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::trc("最大深度："));
                        let mut depth = options.max_depth as u32;
                        ui.add(egui::Slider::new(&mut depth, 0..=16));
                        ui.label(crate::i18n::trc("层（0 = 只保留根目录）"));
                        options.max_depth = depth as usize;
                        ui.checkbox(&mut options.include_files, crate::i18n::trc("包含文件"));
                    });
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("刷新预览")).clicked() {
                            refresh = true;
                        }
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "目录 {} 个（含根）· 文件 {} 个 · 节点 {} 个",
                                dialog.plan.total_directories(),
                                dialog.plan.total_files(),
                                dialog.plan.total_nodes()
                            ))
                            .small(),
                        );
                    });
                    if let Some(err) = &dialog.error {
                        ui.colored_label(Color32::from_rgb(200, 70, 60), err);
                    }
                    for msg in dialog.plan.truncated() {
                        ui.colored_label(
                            Color32::from_rgb(190, 130, 30),
                            crate::ui_fmt!("截断：{msg}"),
                        );
                    }
                    if !dialog.plan.skipped().is_empty() {
                        let skipped = dialog.plan.skipped();
                        ui.label(crate::ui_fmt!(
                            "跳过 {} 项（符号链接/循环目录/不可读等）：",
                            skipped.len()
                        ));
                        egui::ScrollArea::vertical()
                            .id_salt("dir_import_skipped")
                            .max_height(70.0)
                            .show(ui, |ui| {
                                for msg in skipped.iter().take(50) {
                                    ui.label(egui::RichText::new(format!("· {msg}")).small());
                                }
                                if skipped.len() > 50 {
                                    ui.label(
                                        egui::RichText::new(crate::ui_fmt!(
                                            "…还有 {} 项",
                                            skipped.len() - 50
                                        ))
                                        .small(),
                                    );
                                }
                            });
                    }
                    ui.separator();
                    ui.label(
                        egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                            "预览（目录在前、文件在后，按名称排序）",
                        )))
                        .strong(),
                    );
                    let preview_limit = 500usize;
                    let lines = dialog.plan.preview_lines(preview_limit);
                    egui::ScrollArea::vertical()
                        .id_salt("dir_import_preview")
                        .max_height(240.0)
                        .show(ui, |ui| {
                            for line in &lines {
                                ui.monospace(line);
                            }
                        });
                    if dialog.plan.total_nodes() > lines.len() {
                        ui.label(
                            egui::RichText::new(crate::ui_fmt!(
                                "预览仅显示前 {} 行，共 {} 个节点；导入时会导入已扫描的全部节点。",
                                lines.len(),
                                dialog.plan.total_nodes()
                            ))
                            .small(),
                        );
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("导入并替换当前导图")).clicked() {
                            confirm = true;
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                    });
                });
            dialog.options = options;
            let options_changed = dialog.options != original_options;
            if !open || cancel {
                self.cancel_dir_import(ctx);
            } else if refresh || options_changed {
                self.set_dir_import_dialog(ctx, Some(dialog));
                self.refresh_dir_import(ctx);
            } else if confirm {
                self.set_dir_import_dialog(ctx, Some(dialog));
                self.confirm_dir_import(ctx);
            } else {
                self.set_dir_import_dialog(ctx, Some(dialog));
            }
        }

        // T52：文本编码识别失败（可取消；取消或解析失败都不修改当前导图）
        if let Some(pending) = self.pending_text_decode(ctx) {
            let label = match pending.kind {
                TextImportKind::Txt => "TXT",
                TextImportKind::Html => "HTML",
            };
            let mut open = true;
            let mut cancel = false;
            let mut force: Option<crate::import::TextEncoding> = None;
            egui::Window::new(crate::i18n::trc("无法识别文本编码"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(crate::ui_fmt!("{label} 文件：{}", pending.path.display()));
                    ui.label(
                        crate::i18n::trc("既不是有效的 UTF-8，也不是有效的 GB18030/GBK。已停止导入，当前导图未修改。"),
                    );
                    ui.label(
                        egui::RichText::new(&pending.reason)
                            .color(muted)
                            .small(),
                    );
                    ui.separator();
                    ui.label(crate::i18n::trc("强制导入会把无法识别的字节替换为 U+FFFD，可能损坏内容。"));
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("取消（不改动当前导图）")).clicked() {
                            cancel = true;
                        }
                        if ui.button(crate::i18n::trc("按 GB18030 有损导入")).clicked() {
                            force = Some(crate::import::TextEncoding::Gb18030);
                        }
                        if ui.button(crate::i18n::trc("按 UTF-8 有损导入")).clicked() {
                            force = Some(crate::import::TextEncoding::Utf8);
                        }
                    });
                });
            if !open || cancel {
                self.cancel_pending_text_decode(ctx);
            } else if let Some(encoding) = force {
                self.force_pending_text_decode(encoding, ctx);
            }
        }

        // T54：XMind 多画布选择（预览/报告确认前不修改当前导图）
        if let Some(mut dialog) = self.xmind_dialog(ctx) {
            if dialog.preview.is_none() {
                let mut open = true;
                let mut selected = dialog.selected;
                let mut start_preview = false;
                let mut cancel = false;
                egui::Window::new(crate::i18n::trc("导入 XMind（选择画布）"))
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(440.0)
                    .show(ctx, |ui| {
                        ui.label(crate::ui_fmt!("文件：{}", dialog.path.display()));
                        if let Some(first) = dialog.sheets.first() {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!("格式：{}", first.format.label()))
                                    .color(muted)
                                    .small(),
                            );
                        }
                        ui.label(crate::i18n::trc("选择要导入的画布（主题数只统计可导入的 attached 主题）："));
                        egui::ScrollArea::vertical()
                            .id_salt("xmind_sheet_list")
                            .max_height(220.0)
                            .show(ui, |ui| {
                                for sheet in &dialog.sheets {
                                    let label = crate::ui_fmt!(
                                        "画布 {}：{}（{} 个主题）",
                                        sheet.index + 1,
                                        sheet.title,
                                        sheet.topic_count
                                    );
                                    if ui
                                        .selectable_label(selected == sheet.index, label)
                                        .clicked()
                                    {
                                        selected = sheet.index;
                                    }
                                }
                            });
                        if let Some(err) = &dialog.error {
                            ui.colored_label(Color32::from_rgb(200, 70, 60), err);
                        }
                        ui.separator();
                        ui.label(
                            egui::RichText::new(
                                crate::i18n::trc("原文件只读；下一步会先显示只读预览与未支持内容报告，确认后才替换当前导图。"),
                            )
                            .color(muted)
                            .small(),
                        );
                        ui.horizontal(|ui| {
                            if ui.button(crate::i18n::trc("预览并确认导入")).clicked() {
                                start_preview = true;
                            }
                            if ui.button(tr(lang, "取消")).clicked() {
                                cancel = true;
                            }
                        });
                    });
                dialog.selected = selected;
                if !open || cancel {
                    self.cancel_xmind_import(ctx);
                } else if start_preview {
                    self.set_xmind_dialog(ctx, Some(dialog));
                    self.preview_xmind_sheet(ctx);
                } else {
                    self.set_xmind_dialog(ctx, Some(dialog));
                }
            } else {
                let mut open = true;
                let mut confirm = false;
                let mut back = false;
                let mut cancel = false;
                if let Some(preview) = &dialog.preview {
                    let report = &preview.report;
                    egui::Window::new(crate::i18n::trc("XMind 导入预览与报告"))
                        .open(&mut open)
                        .collapsible(false)
                        .resizable(true)
                        .default_size([580.0, 440.0])
                        .show(ctx, |ui| {
                            ui.label(crate::ui_fmt!("文件：{}", dialog.path.display()));
                            ui.label(crate::ui_fmt!(
                                "画布 {}：{}（共 {} 个画布）",
                                dialog.selected + 1,
                                report.sheet_title,
                                report.sheet_count
                            ));
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "格式：{}；可导入主题 {} 个（含根主题）",
                                    report.format.label(),
                                    report.node_count
                                ))
                                .color(muted)
                                .small(),
                            );
                            ui.separator();
                            ui.label(
                                egui::RichText::new(crate::i18n::trc("未支持内容报告（以下内容不会映射到导图）")).strong(),
                            );
                            if report.unsupported.is_empty() {
                                ui.label(crate::i18n::tt(&report.unsupported_summary()));
                            } else {
                                let english = self.ui_lang() == crate::i18n::UiLocale::En;
                                egui::ScrollArea::vertical()
                                    .id_salt("xmind_unsupported")
                                    .max_height(160.0)
                                    .show(ui, |ui| {
                                        for (label, count) in &report.unsupported {
                                            let label = crate::i18n::tt(label);
                                            let sep = if english { ": " } else { "：" };
                                            ui.label(format!("· {label}{sep}{count}"));
                                        }
                                    });
                            }
                            for warning in &report.warnings {
                                ui.label(
                                    egui::RichText::new(crate::ui_fmt!("提示：{warning}"))
                                        .color(muted)
                                        .small(),
                                );
                            }
                            ui.separator();
                            ui.label(
                                egui::RichText::new(
                                    crate::i18n::trc("原文件只读；确认前当前导图保持不变。主题样式、浮动主题、概要、标注、标签、标记、图片等不会导入。"),
                                )
                                .color(muted)
                                .small(),
                            );
                            if let Some(err) = &dialog.error {
                                ui.colored_label(Color32::from_rgb(200, 70, 60), err);
                            }
                            ui.horizontal(|ui| {
                                if ui.button(crate::i18n::trc("确认导入并替换当前导图")).clicked() {
                                    confirm = true;
                                }
                                if ui.button(crate::i18n::trc("返回选择画布")).clicked() {
                                    back = true;
                                }
                                if ui.button(tr(lang, "取消")).clicked() {
                                    cancel = true;
                                }
                            });
                        });
                }
                if !open || cancel {
                    self.cancel_xmind_import(ctx);
                } else if confirm {
                    self.set_xmind_dialog(ctx, Some(dialog));
                    self.confirm_xmind_import(ctx);
                } else if back {
                    dialog.preview = None;
                    dialog.error = None;
                    self.set_xmind_dialog(ctx, Some(dialog));
                } else {
                    self.set_xmind_dialog(ctx, Some(dialog));
                }
            }
        }
        // T30：图片放大查看窗口（等比显示、放大/缩小、1:1、适应窗口、缺图占位与重新定位）
        if self.image_viewer.is_some() {
            let mut open = true;
            let mut relocate: Option<String> = None;
            let mut close_viewer = false;
            let Some(viewer) = self.image_viewer.clone() else {
                return;
            };
            let base_dir = self.map_base_dir();
            let preview = crate::rich::preview_texture(ctx, &viewer.src, base_dir.as_deref(), 2048);
            let mut zoom = viewer.zoom;
            let mut fit = viewer.fit;
            egui::Window::new(crate::i18n::trc("图片查看"))
                .open(&mut open)
                .default_size([720.0, 560.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!("图片：{}", viewer.src))
                            .small()
                            .color(muted),
                    );
                    if let Some(nid) = viewer.node {
                        if let Some(node) = self.map.find(nid) {
                            ui.label(
                                egui::RichText::new(crate::ui_fmt!(
                                    "来源节点：{}",
                                    if node.text.trim().is_empty() {
                                        crate::i18n::trc("（空节点）")
                                    } else {
                                        node.text.as_str()
                                    }
                                ))
                                .small()
                                .color(muted),
                            );
                        }
                    }
                    if let Some(prev) = &preview {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(crate::i18n::trc("缩小")).clicked() {
                                zoom = (zoom / 1.25).clamp(0.05, 16.0);
                                fit = false;
                            }
                            if ui.button(crate::i18n::trc("放大")).clicked() {
                                zoom = (zoom * 1.25).clamp(0.05, 16.0);
                                fit = false;
                            }
                            if ui.button(crate::i18n::trc("适应窗口")).clicked() {
                                fit = true;
                            }
                            if ui.button("1:1").clicked() {
                                fit = false;
                                zoom = 1.0;
                            }
                            let state = if fit {
                                crate::i18n::trc("适应窗口").to_string()
                            } else {
                                format!("{:.0}%", zoom * 100.0)
                            };
                            ui.label(crate::ui_fmt!(
                                "原始 {}×{} 像素 · {}",
                                prev.width,
                                prev.height,
                                state
                            ));
                        });
                        let avail = ui.available_size().max(Vec2::new(120.0, 120.0));
                        let fit_scale = ((avail.x - 16.0) / prev.width.max(1) as f32)
                            .min((avail.y - 16.0) / prev.height.max(1) as f32)
                            .clamp(0.05, 4.0);
                        let scale = if fit { fit_scale } else { zoom };
                        let size = Vec2::new(
                            (prev.width as f32 * scale).max(1.0),
                            (prev.height as f32 * scale).max(1.0),
                        );
                        egui::ScrollArea::both()
                            .id_salt("image_viewer_scroll")
                            .show(ui, |ui| {
                                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                                ui.painter().image(
                                    prev.handle.id(),
                                    rect,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    Color32::WHITE,
                                );
                            });
                    } else {
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new(crate::i18n::trc(crate::i18n::trc(
                                "图片缺失或无法加载（已显示缺图占位）",
                            )))
                            .strong(),
                        );
                        if let Some(base) = &base_dir {
                            if let Some(path) =
                                crate::media::resolve_local_src(&viewer.src, Some(base))
                            {
                                ui.label(crate::ui_fmt!("解析路径：{}", path.display()));
                            }
                        }
                        ui.label(crate::ui_fmt!("引用：{}", viewer.src));
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .button(crate::i18n::trc("重新定位…"))
                            .on_hover_text(crate::i18n::trc(crate::i18n::trc(
                                "选择新文件替换该引用；新文件复制进 images/，不移动外部原件",
                            )))
                            .clicked()
                        {
                            relocate = Some(viewer.src.clone());
                        }
                        if ui.button(crate::i18n::trc("关闭")).clicked() {
                            close_viewer = true;
                        }
                    });
                });
            if let Some(old) = relocate {
                self.relocate_image_dialog(&old, ctx);
            }
            if let Some(v) = self.image_viewer.as_mut() {
                v.zoom = zoom;
                v.fit = fit;
            }
            if !open || close_viewer {
                self.image_viewer = None;
            }
        }

        // T31：附件列表窗口
        if self.show_resources {
            let mut open = true;
            let base_dir = self.map_base_dir();
            let entries = crate::media::collect_resources(&self.map, base_dir.as_deref());
            let mut view_src: Option<(String, Option<NodeId>)> = None;
            let mut relocate_src: Option<String> = None;
            let mut goto_node: Option<NodeId> = None;
            let mut request_cleanup = false;
            let mut request_pack = false;
            let mut request_unpack = false;
            egui::Window::new(crate::i18n::trc("图片与附件"))
                .open(&mut open)
                .default_size([760.0, 520.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(crate::ui_fmt!(
                            "共 {} 项图片引用（按地址去重）。相对路径基于地图目录解析；远程图片不联网加载。",
                            entries.len()
                        ))
                        .color(muted)
                        .small(),
                    );
                    if entries.is_empty() {
                        ui.label(crate::i18n::trc("当前地图没有图片引用。"));
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("resource_list")
                        .max_height(360.0)
                        .show(ui, |ui| {
                            for entry in &entries {
                                ui.group(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("[{}]", entry.kind.label()))
                                                .strong(),
                                        );
                                        ui.label(&entry.src);
                                        if let Some(size) = entry.size {
                                            ui.label(crate::ui_fmt!("· {size} 字节"));
                                        }
                                        ui.label(crate::ui_fmt!(
                                            "· {} 处引用 / {} 个节点",
                                            entry.references,
                                            entry.node_ids.len()
                                        ));
                                    });
                                    if let Some(path) = &entry.resolved {
                                        ui.label(
                                            egui::RichText::new(crate::ui_fmt!(
                                                "解析路径：{}",
                                                path.display()
                                            ))
                                            .small()
                                            .color(muted),
                                        );
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        if ui
                                            .add_enabled(
                                                entry.kind.previewable(),
                                                egui::Button::new(crate::i18n::trc("放大查看")),
                                            )
                                            .on_hover_text(crate::i18n::trc("打开图片查看窗口，等比缩放并可重新定位"))
                                            .clicked()
                                        {
                                            view_src = Some((
                                                entry.src.clone(),
                                                entry.node_ids.first().copied(),
                                            ));
                                        }
                                        if ui
                                            .add_enabled(
                                                entry.kind
                                                    != crate::media::ResourceKind::DataUri,
                                                egui::Button::new(crate::i18n::trc("重新定位…")),
                                            )
                                            .on_hover_text(
                                                crate::i18n::trc("把该引用改到另一个本地图片（复制进 images/，不改外部原件）"),
                                            )
                                            .clicked()
                                        {
                                            relocate_src = Some(entry.src.clone());
                                        }
                                        if let Some(nid) = entry.node_ids.first().copied() {
                                            if ui.button(crate::i18n::trc("定位节点")).clicked() {
                                                goto_node = Some(nid);
                                            }
                                        }
                                    });
                                });
                            }
                        });
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(crate::i18n::trc("清理未引用资源…"))
                            .on_hover_text(crate::i18n::trc("先预览 images/ 下未被引用的文件，确认后移入备份目录"))
                            .clicked()
                        {
                            request_cleanup = true;
                        }
                        if ui
                            .button(crate::i18n::trc("打包为 ZIP…"))
                            .on_hover_text(crate::i18n::trc("把当前地图与引用图片（相对路径）打包成 ZIP"))
                            .clicked()
                        {
                            request_pack = true;
                        }
                        if ui
                            .button(crate::i18n::trc("解包 ZIP…"))
                            .on_hover_text(crate::i18n::trc("解压到新目录并打开其中的 .mm 地图"))
                            .clicked()
                        {
                            request_unpack = true;
                        }
                    });
                });
            if let Some((src, node)) = view_src {
                self.open_image_viewer(&src, node);
            }
            if let Some(old) = relocate_src {
                self.relocate_image_dialog(&old, ctx);
            }
            if let Some(nid) = goto_node {
                if self.map.find(nid).is_some() {
                    self.select_only(nid);
                    self.center_node_pending = Some(nid);
                    self.ensure_visible_pending = Some(nid);
                }
            }
            if request_cleanup {
                self.preview_unused_resources(ctx);
            }
            if request_pack {
                self.pack_current_zip(ctx);
            }
            if request_unpack {
                self.unpack_zip_dialog(ctx);
            }
            if !open {
                self.show_resources = false;
            }
        }

        // T31：清理未引用资源的确认前预览窗口
        if let Some(preview) = self.pending_cleanup.clone() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let total: u64 = preview.files.iter().map(|f| f.size).sum();
            egui::Window::new(crate::i18n::trc("清理未引用资源预览"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(crate::ui_fmt!("地图目录：{}", preview.base_dir.display()));
                    ui.label(crate::ui_fmt!(
                        "以下 {} 个文件位于 images/ 且未被任何节点/备注引用（共 {} 字节）：",
                        preview.files.len(),
                        total
                    ));
                    egui::ScrollArea::vertical()
                        .id_salt("cleanup_files")
                        .max_height(200.0)
                        .show(ui, |ui| {
                            for f in &preview.files {
                                ui.label(crate::ui_fmt!("• {}（{} 字节）", f.name, f.size));
                            }
                        });
                    ui.separator();
                    ui.label(
                        egui::RichText::new(
                            crate::i18n::trc("确认后仅把这些文件移入应用备份目录（cleaned-images/），不会永久删除，也不会触碰地图目录之外的外部原件或仍被引用的图片。"),
                        )
                        .small()
                        .color(muted),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::trc("移到备份并清理")).clicked() {
                            confirm = true;
                        }
                        if ui.button(tr(lang, "取消")).clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                self.confirm_cleanup_unused(ctx);
            } else if cancel || !open {
                self.pending_cleanup = None;
            }
        }
        // T62：命令面板置于最上层，避免被其它窗口遮挡。
        self.command_palette_window(ctx);
    }
}
