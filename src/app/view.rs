//! 视图相关逻辑：只读、专注、折叠/大纲状态、独占大纲编辑与视图操作/自动跟随。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 只读、专注、层级折叠与大纲状态（T46–T49）
    // -----------------------------------------------------------------------

    /// 只读模式是否阻止本次写操作；阻止时更新状态栏并返回 `false`。
    pub(crate) fn ensure_writable(&mut self, ctx: &Context, what: &str) -> bool {
        self.ensure_writable_impl(ctx, what, false)
    }

    /// 保存/另存为/确认保存专用：只读仍拒绝，但不被不支持克隆组的编辑保护拦截
    ///（保存不修改克隆结构，并通过保存风险提示让用户确认保留原 hook）。
    pub(in crate::app) fn ensure_writable_for_save(&mut self, ctx: &Context, what: &str) -> bool {
        self.ensure_writable_impl(ctx, what, true)
    }

    pub(in crate::app) fn ensure_writable_impl(
        &mut self,
        ctx: &Context,
        what: &str,
        allow_unsupported_clone: bool,
    ) -> bool {
        if self.prefs.read_only {
            self.set_status(
                ctx,
                crate::ui_fmt!("只读模式：已禁止{what}（可在「视图 → 只读模式」关闭）"),
            );
            return false;
        }
        if !allow_unsupported_clone && self.selection_touches_unsupported_clone() {
            self.set_status(
                ctx,
                crate::i18n::trc(
                    "当前选区位于或包含受保护的 FreeMind 克隆组（children-only/嵌套/无效），已禁止修改以免破坏克隆关系；可查看、复制、导出或保存时确认风险",
                ),
            );
            return false;
        }
        true
    }

    /// 当前选区是否触及不支持的 FreeMind 克隆保护范围（成员/后代/祖先）。
    pub(in crate::app) fn selection_touches_unsupported_clone(&self) -> bool {
        if !self.map.has_unsupported_clone_hooks() {
            return false;
        }
        self.selected_ids()
            .iter()
            .any(|id| self.map.unsupported_clone_affects(*id))
    }

    /// 切换只读模式（T47）：持久化到偏好；开启时取消进行中的编辑与拖拽，原树不变。
    pub(crate) fn toggle_read_only(&mut self, ctx: &Context) {
        self.prefs.read_only = !self.prefs.read_only;
        self.prefs.save();
        if self.prefs.read_only {
            if self.editing.is_some() {
                self.cancel_edit(ctx);
            }
            // 关闭与当前文档绑定的待确认导入/保存/合并弹窗，避免只读期间确认造成写入。
            self.clear_import_dialogs(ctx);
            // T32/T47：只读时不保留未提交的外观颜色输入草稿（外观写入由只读守卫统一阻止）。
            self.color_inputs = StyleColorInputs::default();
            self.note_editor = None;
            self.rich_editor = None;
            // T38/T39/T47：进入只读时关闭链接/箭头编辑窗口，只保留查看与导航。
            self.link_editor = None;
            self.arrow_editor = None;
            self.pending_link_open = None;
            // T28/T47：只读期间禁止常驻备注面板编辑/保存，进入只读时一并丢弃未保存草稿。
            self.note_panel.drafts.clear();
            self.note_panel.status.clear();
            self.note_panel.link_url.clear();
            self.pending_save = None;
            self.pending_merge = None;
            self.pending_keep_delete = None;
            // 清理预览会移动文件；进入只读时关闭待确认预览，查看器与附件列表保留可只读查看。
            self.pending_cleanup = None;
            self.drag = None;
            self.clear_drag_source_tracking();
            self.drop_target = None;
            self.linking_from = None;
            // T33/T47：进入只读清理已复制的格式刷瞬态（只读期间套用/清除均被阻止）。
            self.style_brush = None;
            // T26/T47：分屏另一窗格（以及后台标签页）文档里的待确认写入弹窗同样
            // 按全局只读清理，避免切回焦点后确认造成写入；查看器/附件列表保留只读查看。
            for entry in self.tabs.entries.iter_mut() {
                let doc = &mut entry.doc;
                doc.note_editor = None;
                doc.rich_editor = None;
                doc.pending_save = None;
                doc.pending_merge = None;
                doc.pending_keep_delete = None;
                doc.pending_cleanup = None;
                // T28/T26：另一窗格/后台文档的备注草稿同样按全局只读清理。
                doc.note_panel.drafts.clear();
                doc.note_panel.status.clear();
                doc.note_panel.link_url.clear();
                doc.color_inputs = StyleColorInputs::default();
                // T38/T39/T26：另一窗格/后台文档的链接/箭头编辑窗口与待确认外部打开
                // 同样按全局只读关闭，避免切回后写入或误开外部资源。
                doc.link_editor = None;
                doc.arrow_editor = None;
                doc.pending_link_open = None;
            }
            self.set_status(
                ctx,
                crate::i18n::trc("已开启只读模式：禁止修改、撤销重做与保存"),
            );
        } else {
            self.set_status(ctx, crate::i18n::trc("已关闭只读模式：可以继续编辑"));
        }
    }

    /// 切换全屏（T47）；状态用于菜单勾选与测试核对。
    pub(crate) fn toggle_fullscreen(&mut self, ctx: &Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        self.set_status(
            ctx,
            if self.fullscreen {
                crate::i18n::trc("已进入全屏（F11 退出）")
            } else {
                crate::i18n::trc("已退出全屏")
            },
        );
    }

    /// 校验专注/路径过滤目标是否仍存在；节点被删或撤销掉时自动还原视图。
    pub(in crate::app) fn validate_view_state(&mut self) {
        let mut changed = false;
        if let Some(id) = self.focus_root {
            if self.map.find(id).is_none() {
                self.focus_root = None;
                self.path_only = None;
                if let Some(backup) = self.focus_view_backup.take() {
                    self.view = backup.view;
                }
                changed = true;
            }
        }
        if let Some(id) = self.path_only {
            if self.map.find(id).is_none() {
                self.path_only = None;
                changed = true;
            }
        }
        if changed {
            self.view_projection = None;
            self.view_projection_key = None;
            self.layout_rev = self.layout_rev.wrapping_sub(1);
        }
    }

    /// 按需重建专注/仅路径视图投影（只读副本，编辑仍写原树）。
    pub(crate) fn refresh_view_projection(&mut self) {
        self.validate_view_state();
        let key = (self.focus_root, self.path_only, self.map_rev);
        if self.view_projection_key == Some(key) {
            return;
        }
        let projection = if let Some(target) = self.path_only {
            self.map.project_path_only(target)
        } else if let Some(id) = self.focus_root {
            self.map.project_focus(id)
        } else {
            None
        };
        self.view_projection = projection;
        self.view_projection_key = Some(key);
    }

    /// 当前画布/侧栏应展示的地图：专注或仅路径时返回投影，否则为原树。
    pub(crate) fn display_map(&self) -> &MindMap {
        self.view_projection.as_ref().unwrap_or(&self.map)
    }

    /// 当前视图的根节点：专注模式为临时根，其余（含仅路径过滤）为真实根（T47）。
    pub(crate) fn view_root_id(&self) -> NodeId {
        self.focus_root
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(self.map.root.id)
    }

    /// 使投影与布局失效（专注/路径过滤变化时调用）。
    pub(in crate::app) fn invalidate_view_projection(&mut self) {
        self.view_projection = None;
        self.view_projection_key = None;
        self.layout_rev = self.layout_rev.wrapping_sub(1);
    }

    /// 专注模式面包屑：从真实根到临时根（T47）。
    pub(crate) fn focus_breadcrumb(&self) -> Vec<(NodeId, String)> {
        let Some(root) = self.focus_root else {
            return Vec::new();
        };
        self.map
            .path_to(root)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|id| self.map.find(id).map(|n| (id, n.text.clone())))
            .collect()
    }

    /// 以当前选中节点作为临时根进入专注（T47）：不改原树与折叠状态，退出时恢复原视图。
    pub(crate) fn enter_focus(&mut self, ctx: &Context) {
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点再专注"));
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        }
        if id == self.map.root.id {
            self.set_status(
                ctx,
                crate::i18n::trc("根节点即全图视图；请选择非根节点专注"),
            );
            return;
        }
        if self.focus_root == Some(id) {
            return;
        }
        if self.focus_root.is_none() {
            self.focus_view_backup = Some(FocusBackupView { view: self.view });
        }
        self.focus_root = Some(id);
        self.path_only = None;
        self.select_only(id);
        self.invalidate_view_projection();
        self.fit_pending = true;
        self.set_status(
            ctx,
            crate::i18n::trc("已专注当前节点（临时根）；Esc /「全图」退出"),
        );
    }

    /// 在专注模式中切换临时根到同一路径上的节点；`id` 为根时退出专注。
    pub(crate) fn focus_jump(&mut self, id: NodeId, ctx: &Context) {
        let Some(current) = self.focus_root else {
            return;
        };
        if id == self.map.root.id {
            self.exit_focus(ctx);
            return;
        }
        if self.map.find(id).is_none() {
            return;
        }
        self.focus_root = Some(id);
        self.path_only = None;
        self.select_only(id);
        self.invalidate_view_projection();
        self.fit_pending = true;
        self.set_status(
            ctx,
            if current == id {
                crate::i18n::trc("已刷新专注视图").to_string()
            } else {
                crate::ui_fmt!("专注临时根：{}", self.node_display_label(id))
            },
        );
    }

    /// 专注模式“上级”：临时根切换到父节点；父节点是真实根时退出专注回到全图。
    pub(crate) fn focus_to_parent(&mut self, ctx: &Context) {
        let Some(current) = self.focus_root else {
            self.set_status(ctx, crate::i18n::trc("当前未处于专注模式"));
            return;
        };
        match self.map.parent_of(current) {
            Some(parent) if parent != self.map.root.id => self.focus_jump(parent, ctx),
            _ => self.exit_focus(ctx),
        }
    }

    /// 退出专注，恢复进入前的平移与缩放；原树从未被专注本身修改。
    pub(crate) fn exit_focus(&mut self, ctx: &Context) {
        if self.focus_root.take().is_none() {
            self.set_status(ctx, crate::i18n::trc("当前未处于专注模式"));
            return;
        }
        if let Some(backup) = self.focus_view_backup.take() {
            self.view = backup.view;
        }
        self.path_only = None;
        self.invalidate_view_projection();
        self.fit_pending = false;
        self.set_status(ctx, crate::i18n::trc("已退出专注，恢复全图视图"));
    }

    /// Home：回到真实根节点并退出专注/路径过滤，适应窗口显示全图（T47）。
    pub(crate) fn go_home(&mut self, ctx: &Context) {
        let root = self.map.root.id;
        let had_focus = self.focus_root.take().is_some();
        self.focus_view_backup = None;
        self.path_only = None;
        self.invalidate_view_projection();
        self.select_only(root);
        self.fit_pending = true;
        self.set_status(
            ctx,
            if had_focus {
                crate::i18n::trc("已回到根节点并退出专注（Home）")
            } else {
                crate::i18n::trc("已回到根节点（Home）")
            },
        );
    }

    /// 节点单行展示标签（截断过长文字，空标题用占位符）。
    pub(crate) fn node_display_label(&self, id: NodeId) -> String {
        let text = self
            .map
            .find(id)
            .map(|n| n.text.lines().next().unwrap_or("").trim().to_string())
            .unwrap_or_default();
        if text.is_empty() {
            crate::i18n::trc("（空节点）").to_string()
        } else if text.chars().count() > 18 {
            let mut s: String = text.chars().take(18).collect();
            s.push('…');
            s
        } else {
            text
        }
    }

    /// 记录层级折叠命令前的折叠/过滤/视图快照（只保留第一次，供“恢复原状态”）。
    pub(in crate::app) fn remember_fold_state(
        &mut self,
        folds: Vec<(NodeId, bool)>,
        path_only: Option<NodeId>,
    ) {
        if self.fold_restore.is_none() {
            self.fold_restore = Some(FoldBackup {
                folds,
                path_only,
                view: self.view,
                focus_root: self.focus_root,
                focus_view: self.focus_view_backup.as_ref().map(|b| b.view),
            });
        }
    }

    /// T46 “展开至 N 层”：深度 < N 展开，深度 >= N 且有子节点的折叠；根始终展开。
    pub(crate) fn fold_to_level_cmd(&mut self, levels: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改折叠层级")) {
            return;
        }
        let levels = levels.clamp(1, 32);
        let folds_before = self.map.collect_fold_states();
        let path_before = self.path_only;
        let mut candidate = self.map.clone();
        let changed = candidate.fold_to_level(levels);
        if changed == 0 {
            self.set_status(ctx, crate::ui_fmt!("已处于展开至 {levels} 层的状态"));
            return;
        }
        self.remember_fold_state(folds_before, path_before);
        self.push_undo();
        self.map = candidate;
        self.path_only = None;
        self.invalidate_view_projection();
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已展开至 {levels} 层"));
    }

    /// T46 “递归展开当前”：展开主选节点及其全部后代。
    pub(crate) fn expand_current_recursive(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("展开当前分支")) {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let folds_before = self.map.collect_fold_states();
        let path_before = self.path_only;
        let mut candidate = self.map.clone();
        let changed = candidate.expand_subtree(id);
        if changed == 0 {
            self.set_status(ctx, crate::i18n::trc("当前分支已全部展开"));
            return;
        }
        self.remember_fold_state(folds_before, path_before);
        self.push_undo();
        self.map = candidate;
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已递归展开当前分支（{changed} 处）"));
    }

    /// T46 “折叠其他”：保留根到当前节点的路径与当前子树展开，其余分支折叠。
    pub(crate) fn fold_others_cmd(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("折叠其他分支")) {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(path) = self.map.path_to(id) else {
            return;
        };
        let folds_before = self.map.collect_fold_states();
        let path_before = self.path_only;
        let mut candidate = self.map.clone();
        let changed = candidate.fold_others_except(&path, id);
        if changed == 0 {
            self.set_status(ctx, crate::i18n::trc("其他分支已折叠"));
            return;
        }
        self.remember_fold_state(folds_before, path_before);
        self.push_undo();
        self.map = candidate;
        self.path_only = None;
        self.invalidate_view_projection();
        self.touch();
        self.set_status(
            ctx,
            crate::i18n::trc("已折叠其他分支（保留当前分支与路径）"),
        );
    }

    /// T46 “仅显示路径”：只显示根到主选节点的路径，隐藏节点仍在原树中。
    /// 这是视图过滤，不修改折叠状态/脏标记，也不产生撤销记录。
    pub(crate) fn show_only_path_cmd(&mut self, ctx: &Context) {
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let folds_before = self.map.collect_fold_states();
        let path_before = self.path_only;
        self.remember_fold_state(folds_before, path_before);
        // 专注与仅路径互斥：退出专注但保留折叠快照，以便恢复原状态。
        if self.focus_root.take().is_some() {
            self.focus_view_backup = None;
        }
        self.path_only = Some(id);
        self.invalidate_view_projection();
        self.fit_pending = true;
        self.set_status(
            ctx,
            crate::i18n::trc("仅显示当前路径（隐藏节点仍保留在文档中）；「恢复原状态」可还原"),
        );
    }

    /// T46 “恢复原状态”：还原最近层级折叠命令前的折叠状态、路径过滤与视图。
    pub(crate) fn restore_fold_state_cmd(&mut self, ctx: &Context) {
        let Some(backup) = self.fold_restore.take() else {
            if self.path_only.take().is_some() {
                self.invalidate_view_projection();
                self.fit_pending = false;
                self.set_status(ctx, crate::i18n::trc("已恢复原视图状态"));
            } else {
                self.set_status(ctx, crate::i18n::trc("没有可恢复的折叠状态"));
            }
            return;
        };
        let mut candidate = self.map.clone();
        let changed = candidate.apply_fold_states(&backup.folds);
        if changed > 0 && !self.ensure_writable(ctx, crate::i18n::trc("恢复折叠状态")) {
            self.fold_restore = Some(backup);
            return;
        }
        if changed > 0 {
            self.push_undo();
            self.map = candidate;
            self.touch();
        }
        self.path_only = backup.path_only;
        self.view = backup.view;
        self.focus_root = backup.focus_root;
        self.focus_view_backup = backup.focus_view.map(|view| FocusBackupView { view });
        self.invalidate_view_projection();
        self.fit_pending = false;
        self.set_status(
            ctx,
            if changed > 0 {
                crate::i18n::trc("已恢复折叠前状态")
            } else {
                crate::i18n::trc("已恢复原视图状态")
            },
        );
    }

    // -----------------------------------------------------------------------
    // 独占大纲编辑与批量操作（T48/T49）
    // -----------------------------------------------------------------------

    /// 大纲当前可见行（文档顺序）：遵循与画布相同的折叠状态，折叠节点的后代不列出。
    /// T23：条件过滤隐藏的节点（`filter_hidden`）同样跳过，保持与画布/侧栏大纲同步。
    /// （运行期大纲编辑列表使用虚拟化行缓存；本函数保留为测试对照与外部调用语义说明。）
    #[allow(dead_code)]
    pub(crate) fn outline_visible_ids(&self) -> Vec<(NodeId, usize)> {
        fn rec(n: &Node, depth: usize, out: &mut Vec<(NodeId, usize)>) {
            if n.filter_hidden {
                return;
            }
            out.push((n.id, depth));
            if !n.is_folded_for_view() {
                for c in &n.children {
                    rec(c, depth + 1, out);
                }
            }
        }
        let mut out = Vec::new();
        rec(&self.map.root, 0, &mut out);
        out
    }

    /// 释放 egui 键盘焦点并停止文本输入，保证退出大纲后画布快捷键恢复响应（T48）。
    pub(crate) fn release_keyboard_focus(ctx: &Context) {
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
            m.stop_text_input();
        });
    }

    /// 进入/退出独占大纲编辑模式（T48）。
    ///
    /// 进入前提交画布内联编辑；退出时提交大纲内联编辑并释放键盘焦点，
    /// 使画布恢复 Tab 添加子节点等既有快捷键。
    pub(crate) fn set_outline_mode(&mut self, enabled: bool, ctx: &Context) {
        if enabled == self.outline_mode {
            return;
        }
        // T26/T48：大纲编辑是独占中央区模式，与分屏互斥；进入大纲编辑前先收起分屏，
        // 并保留当前焦点文档作为单窗格显示（另一窗格文档仍留在标签页中）。
        if enabled && self.split_enabled() {
            self.collapse_split_keeping_focus();
        }
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        if !enabled {
            Self::release_keyboard_focus(ctx);
            self.outline_pending_focus = None;
            self.outline_batch_note_open = false;
        }
        self.outline_mode = enabled;
        self.set_status(
            ctx,
            if enabled {
                crate::i18n::trc("独占大纲编辑：双击/F2 行内改名，Enter 新增，Tab 降级，Shift+Tab 升级，Ctrl+多选")
            } else {
                crate::i18n::trc("已返回画布：Tab 仍可添加子节点")
            },
        );
    }

    /// 大纲行内改名入口（T48）：选中目标节点并进入编辑，下一帧聚焦输入框。
    pub(crate) fn outline_begin_edit(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点文字")) {
            return;
        }
        if self.map.find(id).is_none() {
            return;
        }
        if self.editing.as_ref().map(|e| e.id) != Some(id) {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            if self.map.find(id).is_none() {
                return;
            }
            self.select_only(id);
            let prev_dirty = self.dirty;
            self.start_edit(id, false, prev_dirty);
        }
        self.outline_pending_focus = Some(id);
    }

    /// 大纲中按 Enter：先提交当前行内编辑，再新增兄弟节点并开始编辑（T48）。
    ///
    /// 若当前是空的新建节点，提交会回滚该空节点，此时不再额外新增，避免误建节点。
    pub(crate) fn outline_enter_new(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("新增节点")) {
            return;
        }
        if let Some(editing_id) = self.editing.as_ref().map(|e| e.id) {
            self.commit_edit(ctx);
            if self.map.find(editing_id).is_none() {
                self.outline_pending_focus = None;
                return;
            }
            self.select_only(editing_id);
        }
        self.add_sibling_node(ctx);
        if let Some(id) = self.editing.as_ref().map(|e| e.id) {
            self.outline_pending_focus = Some(id);
        }
    }

    /// 大纲中 Tab/Shift+Tab：降一级/升一级并保持该节点处于编辑状态（T48）。
    pub(crate) fn outline_indent(&mut self, demote: bool, ctx: &Context) {
        if !self.ensure_writable(
            ctx,
            if demote {
                crate::i18n::trc("降级节点")
            } else {
                crate::i18n::trc("升级节点")
            },
        ) {
            return;
        }
        let Some(target) = self
            .editing
            .as_ref()
            .map(|e| e.id)
            .or(self.selected)
            .filter(|id| self.map.find(*id).is_some())
        else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.editing.is_some() {
            self.commit_edit(ctx);
            if self.map.find(target).is_none() {
                self.outline_pending_focus = None;
                return;
            }
            self.select_only(target);
        }
        if demote {
            self.demote_selected(ctx);
        } else {
            self.promote_selected(ctx);
        }
        if self.map.find(target).is_some() {
            let prev_dirty = self.dirty;
            self.start_edit(target, false, prev_dirty);
            self.outline_pending_focus = Some(target);
        }
    }

    /// 大纲多行粘贴（T49）：解析外部缩进大纲并插入到主选节点下，一次撤销。
    pub(crate) fn outline_paste_multiline(&mut self, text: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("粘贴大纲")) {
            return;
        }
        if text.trim().is_empty() {
            self.set_status(ctx, crate::i18n::trc("剪贴板为空"));
            return;
        }
        self.paste_into_selected(ctx, Some(text));
    }

    /// 大纲拖动排序（T49）：把一组节点移动到目标节点之前/之后，一次撤销。
    ///
    /// - 自动过滤根节点/专注临时根与“祖先已选中的后代”，按文档顺序插入；
    /// - 禁止拖入自身、自身后代或作为目标父节点形成循环；
    /// - 目标父节点自动展开；同父且顺序未变化时不写文档、不产生撤销。
    pub(crate) fn move_nodes_relative(
        &mut self,
        ids: &[NodeId],
        target: NodeId,
        after: bool,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("拖动排序")) {
            return false;
        }
        let Some(target_parent) = self.map.parent_of(target) else {
            self.set_status(ctx, crate::i18n::trc("不能拖动到根节点位置"));
            return false;
        };
        let mut moving: Vec<NodeId> = Vec::new();
        for id in ids {
            if self.map.find(*id).is_none()
                || self.map.is_root(*id)
                || self.focus_root == Some(*id)
                || moving.contains(id)
            {
                continue;
            }
            moving.push(*id);
        }
        let moving_set: HashSet<NodeId> = moving.iter().copied().collect();
        moving.retain(|id| {
            let mut cur = self.map.parent_of(*id);
            while let Some(p) = cur {
                if moving_set.contains(&p) {
                    return false;
                }
                cur = self.map.parent_of(p);
            }
            true
        });
        if moving.is_empty() {
            self.set_status(ctx, crate::i18n::trc("没有可移动的节点"));
            return false;
        }
        if moving.contains(&target) {
            self.set_status(ctx, crate::i18n::trc("不能把节点拖动到自身位置"));
            return false;
        }
        if moving
            .iter()
            .any(|id| target_parent == *id || self.map.is_descendant_of(target_parent, *id))
        {
            self.set_status(ctx, crate::i18n::trc("不能把节点移动到自己的子节点内"));
            return false;
        }
        // 按文档顺序排列移动组，保持原有相对顺序。
        let mut order: HashMap<NodeId, usize> = HashMap::new();
        let mut counter = 0usize;
        self.map.for_each(|n| {
            order.insert(n.id, counter);
            counter += 1;
        });
        moving.sort_by_key(|id| order.get(id).copied().unwrap_or(usize::MAX));

        let all_same_parent = moving
            .iter()
            .all(|id| self.map.parent_of(*id) == Some(target_parent));
        let before_children: Vec<NodeId> = if all_same_parent {
            self.map
                .find(target_parent)
                .map(|p| p.children.iter().map(|c| c.id).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let parent_folded_before = self
            .map
            .find(target_parent)
            .map(|p| p.folded)
            .unwrap_or(false);
        let before_dirty = self.dirty;

        self.push_undo();
        let Some(detached) = self.detach_nodes_for_move(&moving) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = before_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("拖动排序失败；未修改文档"));
            return false;
        };
        let inserted = match self.map.find_mut(target_parent) {
            Some(parent) => match parent.children.iter().position(|c| c.id == target) {
                Some(target_idx) => {
                    let insert_at = if after { target_idx + 1 } else { target_idx };
                    parent.children.splice(insert_at..insert_at, detached);
                    parent.folded = false;
                    true
                }
                None => false,
            },
            None => false,
        };
        if !inserted {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = before_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("拖动排序失败；未修改文档"));
            return false;
        }
        if target_parent != self.map.root.id {
            for id in &moving {
                if let Some(node) = self.map.find_mut(*id) {
                    node.position = None;
                }
            }
        }
        if all_same_parent {
            let after_children: Vec<NodeId> = self
                .map
                .find(target_parent)
                .map(|p| p.children.iter().map(|c| c.id).collect())
                .unwrap_or_default();
            if before_children == after_children {
                if let Some(prev) = self.undo.pop() {
                    self.map = prev;
                    self.dirty = before_dirty;
                }
                if let Some(node) = self.map.find_mut(target_parent) {
                    node.folded = parent_folded_before;
                }
                self.set_status(ctx, crate::i18n::trc("顺序未变化"));
                return false;
            }
        }
        let primary = self
            .selected
            .filter(|id| moving.contains(id))
            .unwrap_or(moving[0]);
        self.touch();
        self.select_group(&moving, primary);
        self.ensure_visible_pending = Some(primary);
        let status = if moving.len() == 1 {
            crate::i18n::trc("已拖动排序节点").to_string()
        } else {
            crate::ui_fmt!("已拖动排序 {} 个节点", moving.len())
        };
        self.set_status(ctx, status);
        true
    }

    /// 批量设置备注（T49）：一次撤销覆盖全部目标节点；已有富文本备注保留外框并重建纯文本正文。
    pub(crate) fn apply_batch_note(&mut self, ids: &[NodeId], text: &str, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("批量编辑备注")) {
            return false;
        }
        let mut targets: Vec<NodeId> = Vec::new();
        for id in ids {
            if self.map.find(*id).is_some() && !targets.contains(id) {
                targets.push(*id);
            }
        }
        if targets.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先选择要设置备注的节点"));
            return false;
        }
        let new_note = text.trim_end();
        let new_note_empty = new_note.trim().is_empty();
        let mut changes: Vec<(NodeId, Option<String>, Option<String>)> = Vec::new();
        for id in &targets {
            let Some(node) = self.map.find(*id) else {
                continue;
            };
            let old_note = node.note.clone().unwrap_or_default();
            let same = if new_note_empty {
                node.note.is_none() || old_note.is_empty()
            } else {
                old_note == new_note
            };
            if same {
                continue;
            }
            if new_note_empty {
                changes.push((*id, None, None));
            } else {
                let html = node.note_html.as_deref().map(|raw| {
                    crate::rich::rebuild_html(Some(raw), &crate::rich::plain_to_note_body(new_note))
                });
                changes.push((*id, Some(new_note.to_string()), html));
            }
        }
        if changes.is_empty() {
            self.set_status(ctx, crate::i18n::trc("所选节点的备注未变化"));
            return false;
        }
        let count = changes.len();
        self.push_undo();
        for (id, note, html) in changes {
            if let Some(node) = self.map.find_mut(id) {
                node.note = note;
                node.note_html = html;
            }
            // T28/T49：批量备注已写入该节点，作废常驻备注面板里的旧草稿，避免旧内容覆盖。
            self.note_panel.drafts.remove(&id);
        }
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已为 {count} 个节点设置备注"));
        true
    }

    /// 把批量备注应用到当前选区（T49）。
    pub(crate) fn apply_batch_note_selected(&mut self, ctx: &Context) -> bool {
        let ids = self.selected_ids();
        let text = self.outline_batch_note.clone();
        self.apply_batch_note(&ids, &text, ctx)
    }

    /// 取得当前完整选区：主选区在最前，去重并过滤已不存在的节点（T08）。
    pub(crate) fn selected_ids(&self) -> Vec<NodeId> {
        let mut ids = Vec::new();
        if let Some(sel) = self.selected {
            if self.map.find(sel).is_some() {
                ids.push(sel);
            }
        }
        for &id in &self.multi_selected {
            if Some(id) != self.selected && !ids.contains(&id) && self.map.find(id).is_some() {
                ids.push(id);
            }
        }
        ids
    }

    /// E-01：解析样式/图标动作的目标节点。
    ///
    /// 当 `id` 属于当前明确多选（2 个及以上）时，动作作用于全部选中节点（主选在前）；
    /// 否则只作用于 `id`（右键未选中节点时不误改现有选区）。不改写主选/选区顺序。
    pub(in crate::app) fn action_target_ids(&self, id: NodeId) -> Vec<NodeId> {
        let selected = self.selected_ids();
        if selected.len() > 1 && selected.contains(&id) {
            selected
        } else {
            vec![id]
        }
    }

    /// 节点是否在选区内（T08）。
    pub(crate) fn is_multi_selected(&self, id: NodeId) -> bool {
        self.selected == Some(id) || self.multi_selected.contains(&id)
    }

    /// 单选（普通点击、导航、新节点等；T08）。
    pub(crate) fn select_only(&mut self, id: NodeId) {
        self.selected = Some(id);
        self.multi_selected = vec![id];
        self.selection_anchor = Some(id);
        self.sync_search_selection();
        self.ensure_selection_in_view();
    }

    /// 清空选区（点击画布空白；T08）。
    pub(crate) fn clear_selection(&mut self) {
        self.selected = None;
        self.multi_selected.clear();
        self.selection_anchor = None;
        self.sync_search_selection();
    }

    /// 更新主选区但保留已有多选（用于编辑主节点等单节点操作；T08）。
    pub(crate) fn set_primary_selection(&mut self, id: NodeId) {
        if self.multi_selected.contains(&id) {
            self.selected = Some(id);
            self.sync_search_selection();
            self.ensure_selection_in_view();
        } else {
            self.select_only(id);
        }
    }

    /// Ctrl 点选：已选则移除，未选则加入（T08）。
    pub(crate) fn toggle_select_node(&mut self, id: NodeId) {
        if self.map.find(id).is_none() {
            return;
        }
        // 容错：主选区未在集合中时先补入，避免直接赋值 selected 造成状态不一致
        if let Some(sel) = self.selected {
            if !self.multi_selected.contains(&sel) && self.map.find(sel).is_some() {
                self.multi_selected.insert(0, sel);
            }
        }
        if self.multi_selected.contains(&id) {
            self.multi_selected.retain(|x| *x != id);
            if self.selected == Some(id) {
                self.selected = self.multi_selected.last().copied();
            }
            if self.selection_anchor == Some(id) {
                self.selection_anchor = self.selected;
            }
            if self.multi_selected.is_empty() {
                self.selected = None;
                self.selection_anchor = None;
            }
        } else {
            self.multi_selected.push(id);
            self.selected = Some(id);
            self.selection_anchor = Some(id);
        }
        self.sync_search_selection();
    }

    /// Shift 点选：选择锚点与当前节点之间的同父连续兄弟（T08）。
    pub(crate) fn select_range_to(&mut self, id: NodeId) {
        if self.map.find(id).is_none() {
            return;
        }
        let Some(parent) = self.map.parent_of(id) else {
            self.select_only(id);
            return;
        };
        let anchor = match self.selection_anchor {
            Some(a) => a,
            None => match self.selected {
                Some(sel) => {
                    self.selection_anchor = Some(sel);
                    sel
                }
                None => {
                    self.select_only(id);
                    return;
                }
            },
        };
        if anchor == id || self.map.parent_of(anchor) != Some(parent) {
            self.select_only(id);
            return;
        }
        let Some(siblings) = self
            .map
            .find(parent)
            .map(|p| p.children.iter().map(|c| c.id).collect::<Vec<_>>())
        else {
            self.select_only(id);
            return;
        };
        let (Some(ai), Some(ci)) = (
            siblings.iter().position(|x| *x == anchor),
            siblings.iter().position(|x| *x == id),
        ) else {
            self.select_only(id);
            return;
        };
        let (lo, hi) = if ai <= ci { (ai, ci) } else { (ci, ai) };
        self.multi_selected = siblings[lo..=hi].to_vec();
        self.selected = Some(id);
        // 锚点保持不变，允许再次 Shift 从同一锚点扩展/收缩范围
        self.sync_search_selection();
    }

    /// 取主选节点为根的子树 ID（含自身，按文档顺序）；T20。
    pub(in crate::app) fn subtree_ids(&self, id: NodeId) -> Vec<NodeId> {
        fn walk(node: &Node, out: &mut Vec<NodeId>) {
            out.push(node.id);
            for child in &node.children {
                walk(child, out);
            }
        }
        let mut ids = Vec::new();
        if let Some(node) = self.map.find(id) {
            walk(node, &mut ids);
        }
        ids
    }

    /// 全选整图（含根；T20）。保留当前主选（仍存在时），否则主选落到第一个节点。
    pub(crate) fn select_all_nodes(&mut self, ctx: &Context) {
        let mut ids = Vec::new();
        self.map.for_each(|node| ids.push(node.id));
        let Some(&first) = ids.first() else {
            return;
        };
        let primary = self
            .selected
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(first);
        self.selected = Some(primary);
        self.multi_selected = ids;
        self.selection_anchor = Some(primary);
        self.sync_search_selection();
        self.set_status(
            ctx,
            crate::ui_fmt!("已选择全部 {} 个节点（含根）", self.multi_selected.len()),
        );
    }

    /// 选择主选节点的全部同级兄弟（同一父节点、按文档顺序；T20）。
    pub(crate) fn select_siblings(&mut self, ctx: &Context) {
        let Some(primary) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(parent) = self.map.parent_of(primary) else {
            self.set_status(ctx, crate::i18n::trc("根节点没有同级节点"));
            return;
        };
        let Some(siblings) = self
            .map
            .find(parent)
            .map(|p| p.children.iter().map(|child| child.id).collect::<Vec<_>>())
        else {
            return;
        };
        if siblings.is_empty() {
            self.set_status(ctx, crate::i18n::trc("没有同级节点"));
            return;
        }
        self.selected = Some(primary);
        self.multi_selected = siblings;
        self.selection_anchor = Some(primary);
        self.set_status(
            ctx,
            crate::ui_fmt!("已选择 {} 个同级节点", self.multi_selected.len()),
        );
    }

    /// 只选择主选节点的直接孩子（不含孙级；T20）。主选落到第一个孩子。
    pub(crate) fn select_direct_children(&mut self, ctx: &Context) {
        let Some(primary) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(children) = self
            .map
            .find(primary)
            .map(|p| p.children.iter().map(|child| child.id).collect::<Vec<_>>())
        else {
            return;
        };
        let Some(&first) = children.first() else {
            self.set_status(ctx, crate::i18n::trc("当前节点没有直接孩子"));
            return;
        };
        self.selected = Some(first);
        self.multi_selected = children;
        self.selection_anchor = Some(first);
        self.sync_search_selection();
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已选择 {} 个直接孩子（仅下一层）",
                self.multi_selected.len()
            ),
        );
    }

    /// 选择主选节点的整条分支（当前节点及全部后代；T20）。
    pub(crate) fn select_branch(&mut self, ctx: &Context) {
        let Some(primary) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let ids = self.subtree_ids(primary);
        self.selected = Some(primary);
        self.selection_anchor = Some(primary);
        let count = ids.len();
        self.multi_selected = ids;
        self.set_status(
            ctx,
            crate::ui_fmt!("已选择整分支 {count} 个节点（含自身及全部后代）"),
        );
    }

    /// 按文档顺序取得与屏幕框选矩形相交的可见节点（T20）。
    pub(crate) fn nodes_in_screen_rect(&self, canvas: Rect, screen: Rect) -> Vec<NodeId> {
        let mut ids = Vec::new();
        self.map.for_each(|node| {
            if let Some(nb) = self.layout.boxes.get(&node.id) {
                if self.view.rect_to_screen(canvas, nb.rect).intersects(screen) {
                    ids.push(node.id);
                }
            }
        });
        ids
    }

    /// 应用框选结果：默认替换选区；按住 Ctrl/Cmd 时追加（T20）。
    pub(crate) fn select_marquee(&mut self, ids: &[NodeId], additive: bool, ctx: &Context) {
        if ids.is_empty() {
            if additive {
                self.set_status(ctx, crate::i18n::trc("框选未命中节点；已保留原选区"));
            } else {
                self.clear_selection();
                self.set_status(ctx, crate::i18n::trc("框选未命中节点"));
            }
            return;
        }
        if additive {
            let mut merged = self.selected_ids();
            for &id in ids {
                if self.map.find(id).is_some() && !merged.contains(&id) {
                    merged.push(id);
                }
            }
            let primary = self
                .selected
                .filter(|id| merged.contains(id))
                .or_else(|| merged.first().copied());
            self.selected = primary;
            self.multi_selected = merged;
            self.selection_anchor = primary;
            self.sync_search_selection();
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "框选追加 {} 个，共 {} 个节点",
                    ids.len(),
                    self.selected_ids().len()
                ),
            );
        } else {
            let valid: Vec<NodeId> = ids
                .iter()
                .copied()
                .filter(|id| self.map.find(*id).is_some())
                .collect();
            let Some(&primary) = valid.first() else {
                self.clear_selection();
                return;
            };
            self.selected = Some(primary);
            self.multi_selected = valid;
            self.selection_anchor = Some(primary);
            self.sync_search_selection();
            self.set_status(
                ctx,
                crate::ui_fmt!("框选了 {} 个节点", self.multi_selected.len()),
            );
        }
    }

    /// 结束空白画布框选（松开鼠标或失去按压时调用），结算选区并清除矩形（T20）。
    pub(crate) fn finish_marquee(&mut self, ctx: &Context, canvas: Rect) {
        let Some(marquee) = self.marquee.take() else {
            return;
        };
        let screen = Rect::from_two_pos(marquee.start, marquee.current);
        let ids = self.nodes_in_screen_rect(canvas, screen);
        let additive = ctx.input(|i| i.modifiers.command);
        self.select_marquee(&ids, additive, ctx);
    }

    /// 从一个选区中取出批量操作顶层目标：忽略根、去掉“祖先也在选区”的后代，
    /// 并按文档顺序返回；T21。用于批量移动/剪切/复制及共用父节点。
    pub(in crate::app) fn top_level_ids(&self, selected: &[NodeId]) -> Vec<NodeId> {
        let root = self.map.root.id;
        let focus_root = self.focus_root;
        if selected.is_empty() {
            return Vec::new();
        }
        if selected.len() == 1 {
            let id = selected[0];
            return if id != root && Some(id) != focus_root && self.map.find(id).is_some() {
                vec![id]
            } else {
                Vec::new()
            };
        }
        let candidates: Vec<NodeId> = selected
            .iter()
            .copied()
            .filter(|id| *id != root && Some(*id) != focus_root && self.map.find(*id).is_some())
            .collect();
        let top: Vec<NodeId> = candidates
            .iter()
            .copied()
            .filter(|id| {
                let mut cur = self.map.parent_of(*id);
                while let Some(parent) = cur {
                    if parent != root && candidates.contains(&parent) {
                        return false;
                    }
                    cur = self.map.parent_of(parent);
                }
                true
            })
            .collect();
        let mut out = Vec::new();
        self.map.for_each(|node| {
            if top.contains(&node.id) && !out.contains(&node.id) {
                out.push(node.id);
            }
        });
        out
    }

    /// 当前选区对应的批量顶层目标（不含根、按文档顺序；T21）。
    pub(crate) fn batch_top_level_selected(&self) -> Vec<NodeId> {
        self.top_level_ids(&self.selected_ids())
    }

    /// 复制操作的源节点：单选根节点保留原有“复制整树”行为；其余情况按批量
    /// 目标处理（不含根、去重祖先、按文档顺序；T21）。
    pub(in crate::app) fn copy_source_ids(&self) -> Vec<NodeId> {
        let selected = self.selected_ids();
        if selected.len() == 1 && selected.first() == Some(&self.map.root.id) {
            return vec![self.map.root.id];
        }
        if selected.len() == 1
            && self.focus_root == selected.first().copied()
            && self.map.find(selected[0]).is_some()
        {
            // 专注临时根与真实根一样可单独复制其自身（视图根）子树。
            return vec![selected[0]];
        }
        self.top_level_ids(&selected)
    }

    /// 拖拽组：若按下的节点是多选成员且不是根，则移动/复制全部顶层选中节点；
    /// 否则只处理该节点（T21）。
    pub(crate) fn drag_group_for(&self, drag_id: NodeId) -> Vec<NodeId> {
        if self.map.is_root(drag_id) || self.focus_root == Some(drag_id) {
            return vec![drag_id];
        }
        let selected = self.selected_ids();
        if selected.len() > 1 && selected.contains(&drag_id) {
            let group = self.top_level_ids(&selected);
            if !group.is_empty() {
                return group;
            }
        }
        vec![drag_id]
    }

    /// 设为多选并指定主选；用于批量移动/复制后的选区恢复（T21）。
    pub(in crate::app) fn select_group(&mut self, ids: &[NodeId], primary: NodeId) {
        let valid: Vec<NodeId> = ids
            .iter()
            .copied()
            .filter(|id| self.map.find(*id).is_some())
            .collect();
        if valid.is_empty() {
            self.clear_selection();
            return;
        }
        let primary = if valid.contains(&primary) {
            primary
        } else {
            valid[0]
        };
        self.selected = Some(primary);
        self.multi_selected = valid;
        self.selection_anchor = Some(primary);
        self.sync_search_selection();
        self.ensure_selection_in_view();
    }

    /// 多个顶层子树的缩进文字，换行连接；用于系统剪贴板文本（T21）。
    pub(in crate::app) fn forest_to_text(&self, ids: &[NodeId]) -> String {
        ids.iter()
            .filter_map(|id| self.map.subtree_to_indented_text(*id))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// 从文档中摘除一组互不为祖先的节点，保留节点数据、ID 与引用；返回
    /// 文档顺序的节点列表（T21 批量移动/共同父节点使用）。调用方须先验证节点
    /// 与其父节点存在。
    pub(in crate::app) fn detach_nodes_for_move(&mut self, ids: &[NodeId]) -> Option<Vec<Node>> {
        let mut removed = Vec::with_capacity(ids.len());
        // 逆文档顺序摘除，避免同一父节点中后续下标移动影响前面节点。
        for id in ids.iter().rev() {
            let parent = self.map.parent_of(*id)?;
            let idx = self.map.index_of(parent, *id)?;
            let p = self.map.find_mut(parent)?;
            removed.push(p.children.remove(idx));
        }
        removed.reverse();
        Some(removed)
    }

    /// 撤销/重做后修复选区：过滤失效节点、去重、主选区必须属于集合（T08）。
    pub(crate) fn fix_selection(&mut self) {
        let mut present: Vec<NodeId> = Vec::new();
        self.map.for_each(|n| present.push(n.id));
        self.multi_selected.retain(|id| present.contains(id));
        let mut seen: Vec<NodeId> = Vec::new();
        self.multi_selected.retain(|id| {
            if seen.contains(id) {
                false
            } else {
                seen.push(*id);
                true
            }
        });
        if let Some(id) = self.selected {
            if self.map.find(id).is_none() {
                self.selected = None;
            }
        }
        if self.selected.is_none() {
            self.selected = self.multi_selected.first().copied();
        }
        if let Some(id) = self.selected {
            if !self.multi_selected.contains(&id) {
                self.multi_selected.insert(0, id);
            }
        } else {
            let root = self.map.root.id;
            self.selected = Some(root);
            self.multi_selected = vec![root];
        }
        if self
            .selection_anchor
            .map(|id| !self.multi_selected.contains(&id) || self.map.find(id).is_none())
            .unwrap_or(false)
        {
            self.selection_anchor = self.selected;
        }
        if self.selection_anchor.is_none() {
            self.selection_anchor = self.selected;
        }
        self.sync_search_selection();
        self.ensure_selection_in_view();
        self.refresh_view_projection();
    }

    /// 若当前选区被专注/仅路径视图过滤隐藏（例如搜索跳转、大纲选择或插入新节点），自动退出
    /// 对应视图过滤，保证选中节点在全图中可见；不修改原树与折叠状态（T46/T47）。
    pub(in crate::app) fn ensure_selection_in_view(&mut self) {
        let selected = self.selected_ids();
        if selected.is_empty() {
            return;
        }
        if let Some(target) = self.path_only {
            let visible = self
                .map
                .path_to(target)
                .map(|path| selected.iter().all(|id| path.contains(id)))
                .unwrap_or(false);
            if !visible {
                self.path_only = None;
                self.invalidate_view_projection();
            }
        }
        if let Some(focus) = self.focus_root {
            let visible = selected
                .iter()
                .all(|id| *id == focus || self.map.is_descendant_of(*id, focus));
            if !visible {
                self.focus_root = None;
                if let Some(backup) = self.focus_view_backup.take() {
                    self.view = backup.view;
                }
                self.invalidate_view_projection();
            }
        }
    }

    /// T23 过滤隐藏与 T46/T47 投影协同校正：
    /// - 当前编辑节点被过滤隐藏时放弃未提交的内联编辑（新建节点按原撤销回滚）；
    /// - 专注临时根/仅路径目标被过滤隐藏时退出对应视图过滤并还原视图；
    /// - 过滤隐藏/匹配刷新后重算投影缓存，避免把隐藏节点与投影混用。
    pub(in crate::app) fn reconcile_view_filters_with_filter(&mut self) {
        let editing_hidden = self
            .editing
            .as_ref()
            .map(|e| self.map.find(e.id).map(|n| n.filter_hidden).unwrap_or(true))
            .unwrap_or(false);
        if editing_hidden {
            if let Some(ed) = self.editing.take() {
                if ed.is_new {
                    self.rollback_new_edit(ed);
                    // 回滚后重新应用当前过滤隐藏标记与选区约束。
                    self.reapply_filter_visibility();
                    if self.filter.active {
                        self.prune_hidden_selection();
                    }
                }
            }
            self.outline_pending_focus = None;
        }
        let mut filter_exited = false;
        if let Some(focus) = self.focus_root {
            let hidden = self
                .map
                .find(focus)
                .map(|n| n.filter_hidden)
                .unwrap_or(true);
            if hidden {
                self.focus_root = None;
                if let Some(backup) = self.focus_view_backup.take() {
                    self.view = backup.view;
                }
                filter_exited = true;
            }
        }
        if let Some(target) = self.path_only {
            let hidden = self
                .map
                .find(target)
                .map(|n| n.filter_hidden)
                .unwrap_or(true);
            if hidden {
                self.path_only = None;
                filter_exited = true;
            }
        }
        if filter_exited {
            self.invalidate_view_projection();
        }
        self.ensure_selection_in_view();
        self.refresh_view_projection();
    }

    /// 清理专注/仅路径/折叠恢复/大纲焦点等视图模式瞬态（切换或重载文档时）。
    pub(in crate::app) fn clear_view_modes_transient(&mut self) {
        // T48：大纲编辑与批量备注面板是当前文档的临时界面状态，切换/关闭/新建/打开/导入
        // 替换文档时一并退出，绝不能把上一张图的大纲/批量缓冲带到新文档。
        self.outline_mode = false;
        self.focus_root = None;
        self.focus_view_backup = None;
        self.path_only = None;
        self.fold_restore = None;
        self.view_projection = None;
        self.view_projection_key = None;
        self.outline_pending_focus = None;
        self.outline_batch_note_open = false;
        self.outline_batch_note.clear();
        // 视图过滤被清除后布局需按原树重算（即使切换标签页后旧布局来自投影）。
        self.layout_rev = self.layout_rev.wrapping_sub(1);
    }

    /// 让出并返回当前扁平字段中的 T46–T48 视图模式状态（分屏临时渲染另一窗格用）。
    pub(in crate::app) fn take_view_modes_snapshot(&mut self) -> ViewModeSnapshot {
        ViewModeSnapshot {
            focus_root: self.focus_root.take(),
            focus_view_backup: self.focus_view_backup.take(),
            path_only: self.path_only.take(),
            fold_restore: self.fold_restore.take(),
            view_projection: self.view_projection.take(),
            view_projection_key: self.view_projection_key.take(),
            outline_mode: std::mem::replace(&mut self.outline_mode, false),
            outline_pending_focus: self.outline_pending_focus.take(),
            outline_batch_note_open: std::mem::replace(&mut self.outline_batch_note_open, false),
            outline_batch_note: std::mem::take(&mut self.outline_batch_note),
            style_brush: self.style_brush.take(),
        }
    }

    /// 恢复先前让出的视图模式状态（分屏临时渲染另一窗格结束、换回焦点文档后调用）。
    pub(in crate::app) fn restore_view_modes_snapshot(&mut self, snap: ViewModeSnapshot) {
        self.focus_root = snap.focus_root;
        self.focus_view_backup = snap.focus_view_backup;
        self.path_only = snap.path_only;
        self.fold_restore = snap.fold_restore;
        self.view_projection = snap.view_projection;
        self.view_projection_key = snap.view_projection_key;
        self.outline_mode = snap.outline_mode;
        self.outline_pending_focus = snap.outline_pending_focus;
        self.outline_batch_note_open = snap.outline_batch_note_open;
        self.outline_batch_note = snap.outline_batch_note;
        self.style_brush = snap.style_brush;
    }

    /// 退出并清理独占大纲编辑瞬态（开启分屏前调用）：提交/释放键盘焦点，
    /// 清掉待聚焦行与批量备注缓冲，避免进入分屏后仍抢键盘或把旧大纲瞬态带到双窗格。
    pub(in crate::app) fn clear_outline_ui_state(&mut self, ctx: &Context) {
        if self.outline_mode {
            self.set_outline_mode(false, ctx);
        }
        self.outline_pending_focus = None;
        self.outline_batch_note_open = false;
        self.outline_batch_note.clear();
        Self::release_keyboard_focus(ctx);
    }

    pub(crate) fn reset_transient_state(&mut self) {
        // T22：切换/新建文档前关闭搜索并恢复临时展开，避免旧分支状态套用到新文档。
        self.close_search();
        // T55：当前文档被加载/新建/替换时关闭导出设置窗口，避免对话框引用旧文档。
        self.export_dialog = None;
        // T59/T60：当前文档被替换时同时关闭打印预览窗口，避免预览缩略图引用旧文档。
        self.print_dialog = None;
        // T23：视图过滤属于当前文档；切换/新建文档时关闭并清空条件（已保存预设仍保留）。
        self.reset_filter_state_for_document();
        // T40：属性编辑器行内编辑草稿属于旧文档，替换内容时清空。
        self.attr_editor = AttributeEditor::default();
        // T32/T26：样式面板颜色输入缓冲与外观编辑草稿属于旧文档，替换内容时清空。
        self.color_inputs = StyleColorInputs::default();
        self.editing = None;
        self.note_editor = None;
        self.rich_editor = None;
        // T28：切换/新建文档时不保留旧文档的备注草稿
        self.note_panel.drafts.clear();
        self.note_panel.status.clear();
        self.note_panel.last_selected = None;
        self.note_panel.link_url.clear();
        self.pending_save = None;
        self.pending_conflict = None;
        self.pending_keep_delete = None;
        self.pending_merge = None;
        self.marquee = None;
        self.history_view = None;
        self.last_history_time = 0.0;
        self.last_history_rev = 0;
        self.doc_lock = None;
        self.disk_state = None;
        self.other_instance = false;
        self.drag = None;
        self.clear_drag_source_tracking();
        self.drop_target = None;
        self.linking_from = None;
        self.tabs.pending_pane_focus = None;
        self.image_viewer = None;
        self.show_resources = false;
        self.pending_cleanup = None;
        // T33：格式刷快照属于当前文档交互，替换文档时清除，避免把旧图样式套到新图。
        self.style_brush = None;
        // T38/T39/T42：链接/箭头编辑窗口、待确认外部打开与链接/克隆提示属于被替换文档。
        self.link_editor = None;
        self.arrow_editor = None;
        self.pending_link_open = None;
        self.link_notice = None;
        self.clone_notice = None;
        self.clear_view_modes_transient();
    }

    pub(crate) fn set_theme(&mut self, ctx: &Context, mode: ThemeMode) {
        if self.prefs.theme != mode {
            self.prefs.theme = mode;
            apply_visuals(ctx, mode);
            self.prefs.save();
            self.set_status(
                ctx,
                if mode.is_dark() {
                    crate::i18n::trc("已切换到深色主题")
                } else {
                    crate::i18n::trc("已切换到浅色主题")
                },
            );
        }
    }

    /// 切换导图主题（T34）：只改变画布/导出配色，不改文档、不产生撤销、不更新时间戳。
    ///
    /// 与界面深浅（`prefs.theme`）完全独立；切换界面主题不会调用本方法。
    pub(crate) fn set_map_theme(&mut self, ctx: &Context, map_theme: MapTheme) {
        if self.style.map_theme == map_theme && self.prefs.map_theme == map_theme {
            return;
        }
        self.style.map_theme = map_theme;
        self.prefs.map_theme = map_theme;
        self.style.custom_map_theme = self.prefs.custom_map_theme.clone();
        self.persist_theme_prefs();
        self.set_status(ctx, crate::ui_fmt!("已切换导图主题：{}", map_theme.label()));
        ctx.request_repaint();
    }

    /// 更新自定义导图主题颜色（T34）；自动选中“自定义”主题。
    ///
    /// 仅影响画布/导出配色，不修改文档数据；非法/未变化时不写偏好。
    pub(crate) fn set_custom_map_colors(
        &mut self,
        ctx: &Context,
        background: egui::Color32,
        root_fill: egui::Color32,
        accent: egui::Color32,
    ) {
        let next = CustomMapTheme {
            background: theme::to_hex(background),
            root_fill: theme::to_hex(root_fill),
            accent: theme::to_hex(accent),
        };
        let next_theme = MapTheme::Custom;
        if self.prefs.custom_map_theme == next
            && self.style.custom_map_theme == next
            && self.style.map_theme == next_theme
            && self.prefs.map_theme == next_theme
        {
            return;
        }
        self.style.map_theme = next_theme;
        self.prefs.map_theme = next_theme;
        self.style.custom_map_theme = next.clone();
        self.prefs.custom_map_theme = next;
        self.persist_theme_prefs();
        self.set_status(ctx, crate::i18n::trc("已更新自定义导图主题颜色"));
        ctx.request_repaint();
    }

    /// 持久化主题偏好；单元测试下不写真实用户配置目录（避免测试污染本机偏好）。
    pub(in crate::app) fn persist_theme_prefs(&self) {
        if !cfg!(test) {
            self.prefs.save();
        }
    }

    pub(crate) fn set_layout_mode(&mut self, ctx: &Context, mode: LayoutMode) {
        if self.style.mode != mode {
            self.style.mode = mode;
            self.prefs.layout_mode = mode;
            self.layout_rev = self.layout_rev.wrapping_sub(1);
            self.fit_pending = true;
            self.prefs.save();
            self.set_status(
                ctx,
                match mode {
                    LayoutMode::MindMap => crate::i18n::trc("已切换到双向思维导图布局"),
                    LayoutMode::LogicRight => crate::i18n::trc("已切换到向右逻辑图布局"),
                },
            );
        }
    }

    pub(crate) fn toggle_auto_wrap(&mut self, ctx: &Context) {
        self.prefs.auto_wrap = !self.prefs.auto_wrap;
        // T62：折行宽度来自偏好（默认 280），不再写死。
        self.style.max_text_w = if self.prefs.auto_wrap {
            Some(self.prefs.wrap_width)
        } else {
            None
        };
        self.layout_rev = self.layout_rev.wrapping_sub(1);
        self.prefs.save();
        self.set_status(
            ctx,
            if self.prefs.auto_wrap {
                crate::i18n::trc("已开启长文本自动折行")
            } else {
                crate::i18n::trc("已关闭长文本自动折行")
            },
        );
    }

    // -----------------------------------------------------------------------
    // 视图操作与自动跟随
    // -----------------------------------------------------------------------

    /// 计算使整棵导图自适应当前画布的目标视图（小图上限收敛在 105%，避免被过度吹大）。
    pub(crate) fn compute_fit_view(&self, canvas: Rect) -> View {
        let b = self.layout.bounds;
        if !b.is_finite() || b.width() < 1.0 || b.height() < 1.0 {
            return View {
                pan: Vec2::ZERO,
                zoom: 1.0,
            };
        }
        let zx = (canvas.width() - 84.0).max(80.0) / b.width();
        let zy = (canvas.height() - 84.0).max(80.0) / b.height();
        let zoom = zx.min(zy).clamp(0.2, 1.05);
        View {
            zoom,
            pan: -(b.center().to_vec2() * zoom),
        }
    }

    pub(crate) fn fit_view(&mut self, canvas: Rect) {
        self.view_anim = None;
        self.view = self.compute_fit_view(canvas);
    }

    /// 触发用户主动的“适应窗口”（画布帧内以平滑过渡动画执行）。
    pub(crate) fn request_fit_view(&mut self) {
        self.fit_pending = true;
        self.fit_animate = true;
    }

    /// 取消进行中的视口平滑动画（手动滚轮、拖拽、捏合或切换标签页时调用）。
    pub(crate) fn cancel_view_anim(&mut self) {
        self.view_anim = None;
    }

    /// 启动平滑视口过渡动画（PNG 导出、无头截图或测试环境下直接一步到位，保证确定性）。
    pub(crate) fn animate_view_to(&mut self, target: View, ctx: &Context) {
        let instant =
            cfg!(test) || self.png_need_frame || std::env::var_os("EFRAME_SCREENSHOT_TO").is_some();
        let same_pan = (self.view.pan - target.pan).length_sq() < 0.25;
        let same_zoom = (self.view.zoom - target.zoom).abs() < 1e-4;
        if instant || (same_pan && same_zoom) {
            self.view = target;
            self.view_anim = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        self.view_anim = Some(ViewAnim {
            from_pan: self.view.pan,
            from_zoom: self.view.zoom,
            to_pan: target.pan,
            to_zoom: target.zoom,
            start_time: now,
            duration: 0.16,
        });
        ctx.request_repaint();
    }

    /// 推进视口平滑过渡动画（使用 cubic ease-out，结束后自动清除）。
    pub(crate) fn step_view_anim(&mut self, ctx: &Context) {
        let Some(anim) = self.view_anim else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let t = (((now - anim.start_time) as f32) / anim.duration.max(0.01)).clamp(0.0, 1.0);
        if t >= 1.0 {
            self.view.pan = anim.to_pan;
            self.view.zoom = anim.to_zoom;
            self.view_anim = None;
        } else {
            // cubic ease-out：起手灵敏、落位柔和
            let ease = 1.0 - (1.0 - t).powi(3);
            self.view.pan = anim.from_pan + (anim.to_pan - anim.from_pan) * ease;
            self.view.zoom = anim.from_zoom + (anim.to_zoom - anim.from_zoom) * ease;
            ctx.request_repaint();
        }
    }

    /// 围绕指定画布屏幕点缩放：该点下方的世界坐标在缩放前后保持不动（双指捏合触点中心）。
    pub(crate) fn zoom_about(&mut self, pointer: Pos2, canvas: Rect, factor: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        self.view_anim = None;
        let new_zoom = (self.view.zoom * factor).clamp(0.15, 4.0);
        if (new_zoom - self.view.zoom).abs() < 1e-4 {
            return;
        }
        let world = self.view.to_world(canvas, pointer);
        self.view.zoom = new_zoom;
        self.view.pan = pointer - canvas.center() - world.to_vec2() * new_zoom;
    }

    /// 滚轮平滑缩放：基于当前动画目标倍率连续累乘，围绕指针位置平滑过渡（不再一格一跳）。
    pub(crate) fn wheel_zoom_at(
        &mut self,
        pointer: Pos2,
        canvas: Rect,
        scroll: f32,
        ctx: &Context,
    ) {
        if !scroll.is_finite() || scroll.abs() < 0.05 {
            return;
        }
        let sensitivity = if self.prefs.wheel_zoom_sensitivity.is_finite() {
            self.prefs.wheel_zoom_sensitivity.clamp(0.0003, 0.0035)
        } else {
            0.0010
        };
        let factor = (scroll * sensitivity).exp();
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        // 连续滚动时从“动画目标视图”叠加，避免新事件覆盖掉上一次尚未到达的缩放。
        let base = self
            .view_anim
            .map(|a| View {
                pan: a.to_pan,
                zoom: a.to_zoom,
            })
            .unwrap_or(self.view);
        let new_zoom = (base.zoom * factor).clamp(0.15, 4.0);
        if (new_zoom - base.zoom).abs() < 1e-4 {
            return;
        }
        let world = base.to_world(canvas, pointer);
        let target = View {
            zoom: new_zoom,
            pan: pointer - canvas.center() - world.to_vec2() * new_zoom,
        };
        self.animate_view_to(target, ctx);
    }

    pub(crate) fn zoom_by(&mut self, canvas: Rect, factor: f32) {
        self.view_anim = None;
        let center = canvas.center();
        let world = self.view.to_world(canvas, center);
        let z = (self.view.zoom * factor).clamp(0.15, 4.0);
        self.view.zoom = z;
        self.view.pan = -world.to_vec2() * z;
    }

    /// 围绕画布中心平滑缩放至指定倍率（按钮/菜单/快捷键使用，连点时基于目标倍率叠加）。
    pub(crate) fn set_zoom_animated(&mut self, canvas: Rect, target_zoom: f32, ctx: &Context) {
        let base_view = self
            .view_anim
            .map(|a| View {
                pan: a.to_pan,
                zoom: a.to_zoom,
            })
            .unwrap_or(self.view);
        let center = canvas.center();
        let world = base_view.to_world(canvas, center);
        let z = target_zoom.clamp(0.15, 4.0);
        let target = View {
            zoom: z,
            pan: -world.to_vec2() * z,
        };
        self.animate_view_to(target, ctx);
    }

    /// 围绕画布中心按比例平滑缩放（按钮/快捷键 `+`/`-` 使用）。
    pub(crate) fn zoom_by_animated(&mut self, canvas: Rect, factor: f32, ctx: &Context) {
        let base_zoom = self.view_anim.map(|a| a.to_zoom).unwrap_or(self.view.zoom);
        self.set_zoom_animated(canvas, base_zoom * factor, ctx);
    }

    /// 计算将目标节点居中后的目标视图。
    pub(crate) fn compute_center_on_node(&self, id: NodeId) -> Option<View> {
        let nb = self.layout.boxes.get(&id)?;
        Some(View {
            zoom: self.view.zoom,
            pan: -(nb.rect.center().to_vec2() * self.view.zoom),
        })
    }

    /// 计算使目标节点落入画布安全区域的目标视图；已在安全区内时返回 None。
    pub(crate) fn compute_ensure_node_visible(&self, id: NodeId, canvas: Rect) -> Option<View> {
        if !canvas.is_finite() || canvas.width() < 80.0 || canvas.height() < 80.0 {
            return None;
        }
        let nb = self.layout.boxes.get(&id)?;
        let scr = self.view.rect_to_screen(canvas, nb.rect);
        let safe = canvas.shrink(48.0);
        if safe.width() <= 0.0 || safe.height() <= 0.0 {
            return None;
        }
        let mut dx = 0.0f32;
        let mut dy = 0.0f32;
        if scr.left() < safe.left() {
            dx = safe.left() - scr.left();
        } else if scr.right() > safe.right() {
            dx = safe.right() - scr.right();
        }
        if scr.top() < safe.top() {
            dy = safe.top() - scr.top();
        } else if scr.bottom() > safe.bottom() {
            dy = safe.bottom() - scr.bottom();
        }
        if dx != 0.0 || dy != 0.0 {
            Some(View {
                zoom: self.view.zoom,
                pan: self.view.pan + Vec2::new(dx, dy),
            })
        } else {
            None
        }
    }

    pub(crate) fn navigate(&mut self, dir: NavDir) {
        let Some(sel) = self.selected else {
            self.select_only(self.map.root.id);
            return;
        };
        let Some(cur) = self.layout.boxes.get(&sel) else {
            return;
        };
        let cur_c = cur.rect.center();
        let mut best: Option<(f32, NodeId)> = None;
        for (id, nb) in &self.layout.boxes {
            if *id == sel {
                continue;
            }
            let d = nb.rect.center() - cur_c;
            let (primary, secondary) = match dir {
                NavDir::Right => (d.x, d.y.abs()),
                NavDir::Left => (-d.x, d.y.abs()),
                NavDir::Down => (d.y, d.x.abs()),
                NavDir::Up => (-d.y, d.x.abs()),
            };
            if primary <= 2.0 {
                continue;
            }
            let score = primary + secondary * 2.0;
            if best.map(|(s, _)| score < s).unwrap_or(true) {
                best = Some((score, *id));
            }
        }
        if let Some((_, id)) = best {
            self.select_only(id);
            self.ensure_visible_pending = Some(id);
        }
    }
}
