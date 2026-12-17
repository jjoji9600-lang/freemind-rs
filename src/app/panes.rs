//! 分屏窗格（T26）。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 分屏窗格（T26）：两窗格各自显示不同标签页文档，焦点窗格文档在扁平字段
    // -----------------------------------------------------------------------

    /// 清空拖拽源元数据（源文档 uid 与启动时的专注/仅路径视图约束）。
    pub(in crate::app) fn clear_drag_source_tracking(&mut self) {
        self.tabs.drag_source_uid = None;
        self.tabs.drag_source_focus_root = None;
        self.tabs.drag_source_path_only = None;
    }

    /// 收起分屏但保留当前焦点文档作为单窗格焦点（大纲编辑等独占模式进入前使用）。
    pub(in crate::app) fn collapse_split_keeping_focus(&mut self) {
        if self.tabs.split.take().is_none() {
            return;
        }
        self.tabs.pending_pane_focus = None;
        self.clear_interaction_transient();
        self.cached_title.clear();
        self.tabs.session_dirty = true;
    }

    /// 非焦点窗格对应的标签页索引；未分屏或 uid 失效时返回 None。
    pub(crate) fn split_other_idx(&self) -> Option<usize> {
        let split = self.tabs.split.as_ref()?;
        self.tabs
            .entries
            .iter()
            .position(|t| t.uid == split.other_uid)
            .filter(|&i| i != self.tabs.active)
    }

    /// 是否处于左右分屏状态。
    pub(crate) fn split_enabled(&self) -> bool {
        self.split_other_idx().is_some()
    }

    /// 当前焦点窗格（未分屏时视为左侧单窗格）。
    pub(crate) fn focused_pane(&self) -> PaneSide {
        if self.split_enabled()
            && self
                .tabs
                .split
                .as_ref()
                .map(|s| s.focus_right)
                .unwrap_or(false)
        {
            PaneSide::Right
        } else {
            PaneSide::Left
        }
    }

    /// 当前扁平字段所代表的文档 uid（分屏渲染另一窗格时被临时交换为该窗格文档）。
    pub(crate) fn current_doc_uid(&self) -> u64 {
        self.tabs.entries[self.tabs.active].uid
    }

    /// 当前扁平字段文档所在的物理窗格 id（未分屏恒为左侧；临时换入另一窗格渲染时，
    /// swap 会同时翻转 active 与 focus_right，故仍与 focused_pane() 的物理侧一致）。
    pub(in crate::app) fn current_pane_key(&self) -> &'static str {
        if self.split_enabled() && self.focused_pane() == PaneSide::Right {
            "pane-right"
        } else {
            "pane-left"
        }
    }

    /// 请求在帧末把焦点切换到指定窗格（由非焦点窗格内的指针按下触发）。
    pub(crate) fn request_pane_focus(&mut self, side: PaneSide) {
        // 注意：非焦点窗格渲染期间焦点被临时交换到该窗格，因此这里不能与 `focused_pane()`
        // 比较（那时看起来“已经是焦点”）；只在分屏仍有效时登记，帧末由
        // `apply_pending_pane_focus` 与实际焦点比较后决定是否切换。
        if self.split_enabled() {
            self.tabs.pending_pane_focus = Some(side);
        }
    }

    /// 交换焦点窗格（底层）：把焦点文档与另一窗格文档在扁平字段/条目间对调，两侧显示的文档原地不动。
    ///
    /// - `mark_session`：false 表示仅用于同一帧内临时渲染另一窗格（不改会话状态）；
    /// - `clear_transient`：true 表示显式切换焦点，清理未完成的拖动/框选/连线起点。
    pub(in crate::app) fn swap_focus_raw(&mut self, mark_session: bool, clear_transient: bool) {
        let Some(other_idx) = self.split_other_idx() else {
            return;
        };
        let old_active = self.tabs.active;
        // 先把焦点文档的实时状态写入其条目，再让另一窗格条目成为活动条目并载入扁平字段。
        self.stow_active_doc();
        let old_uid = self.tabs.entries[old_active].uid;
        self.tabs.active = other_idx;
        if let Some(split) = self.tabs.split.as_mut() {
            split.other_uid = old_uid;
            split.focus_right = !split.focus_right;
        }
        self.load_active_doc();
        // 显式切换焦点文档时按既有标签切换契约清理 T46–T48 视图模式瞬态；
        // 临时渲染另一窗格（mark_session=false）由调用方快照/让出，不在此清。
        if mark_session {
            self.clear_view_modes_transient();
            // T33：格式刷属于当前文档的临时交互状态，显式切换焦点/文档时清除，
            // 绝不能把原文档复制的样式套用到另一窗格/另一文档。
            self.style_brush = None;
        }
        if clear_transient {
            self.clear_interaction_transient();
        }
        if mark_session {
            self.tabs.session_dirty = true;
        }
    }

    /// 显式切换焦点窗格（菜单 / F6）：提交当前行内编辑后交换焦点，两侧文档保持原位。
    pub(crate) fn focus_pane(&mut self, side: PaneSide, ctx: &Context) {
        if !self.split_enabled() || side == self.focused_pane() {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        // 切换前提交焦点文档的行内编辑，避免编辑缓冲留在失焦文档里。
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        // 导入/解码确认对话框绑定焦点文档：切换焦点前关闭，避免确认后替换到另一份文档。
        self.clear_import_dialogs(ctx);
        self.tabs.pending_pane_focus = None;
        self.swap_focus_raw(true, true);
        self.cached_title.clear();
        let label = self.tab_display_name(self.tabs.active);
        self.set_status(
            ctx,
            crate::ui_fmt!("焦点已切换到{}窗格：{label}", self.focused_pane().label()),
        );
        ctx.request_repaint();
    }

    /// 在左右窗格间切换焦点（F6 / 菜单）；未分屏时无操作。
    pub(crate) fn toggle_focus_pane(&mut self, ctx: &Context) {
        if !self.split_enabled() {
            return;
        }
        self.focus_pane(self.focused_pane().opposite(), ctx);
    }

    /// 应用帧内来自非焦点窗格的焦点请求（两侧窗格都渲染完成后调用）。
    pub(in crate::app) fn apply_pending_pane_focus(&mut self, ctx: &Context) {
        let Some(side) = self.tabs.pending_pane_focus.take() else {
            return;
        };
        if self.tabs.pending_close.is_some() || self.show_close_dialog {
            return;
        }
        if !self.split_enabled() || side == self.focused_pane() {
            return;
        }
        // 旧焦点文档若在编辑先提交；新焦点文档里刚开始的拖动/框选/编辑保留。
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        self.clear_import_dialogs(ctx);
        // 连线起点属于旧焦点文档，避免跨窗格误连。
        self.linking_from = None;
        self.swap_focus_raw(true, false);
        self.cached_title.clear();
        if self.drag.is_none() && self.marquee.is_none() {
            let label = self.tab_display_name(self.tabs.active);
            self.set_status(
                ctx,
                crate::ui_fmt!("焦点已切换到{}窗格：{label}", self.focused_pane().label()),
            );
        }
        ctx.request_repaint();
    }

    /// 把指定标签页设为焦点文档（关闭流程/保存全部使用）：若它在另一窗格则交换焦点而不是重复打开。
    pub(in crate::app) fn focus_tab_index(&mut self, idx: usize, ctx: &Context) {
        if idx >= self.tabs.entries.len() || idx == self.tabs.active {
            return;
        }
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        if self.split_other_idx() == Some(idx) {
            self.swap_focus_raw(true, false);
            self.cached_title.clear();
        } else {
            self.activate_tab_index(idx);
        }
    }

    /// 左右窗格当前显示的文档标题（左侧，右侧）；未分屏返回 None。
    pub(crate) fn split_pane_titles(&self) -> Option<(String, String)> {
        let other = self.split_other_idx()?;
        let focus_right = self.tabs.split.as_ref()?.focus_right;
        let focused_name = self.tab_display_name(self.tabs.active);
        let other_name = self.tab_display_name(other);
        Some(if focus_right {
            (other_name, focused_name)
        } else {
            (focused_name, other_name)
        })
    }

    /// 开启/关闭左右分屏（T26，视图菜单与按钮入口）。
    pub(crate) fn set_split_enabled(&mut self, enabled: bool, ctx: &Context) {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        if enabled {
            if self.split_enabled() {
                return;
            }
            // T48/T26：大纲编辑（独占中央区）与分屏互斥，开启分屏前先退出大纲编辑并清理大纲瞬态。
            self.clear_outline_ui_state(ctx);
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.clear_import_dialogs(ctx);
            // 另一窗格优先显示下一个标签页；只有当前一个标签页时新开一个空白未命名标签页放在另一窗格。
            let other_uid = if self.tabs.entries.len() >= 2 {
                let cur = self.tabs.active;
                let next = (cur + 1) % self.tabs.entries.len();
                self.tabs.entries[next].uid
            } else {
                let uid = self.tabs.alloc_uid();
                self.tabs.entries.push(TabEntry {
                    uid,
                    pinned: false,
                    doc: Document::fresh(),
                });
                uid
            };
            self.tabs.split = Some(SplitView {
                other_uid,
                focus_right: false,
            });
            self.tabs.pending_pane_focus = None;
            self.clear_interaction_transient();
            self.tabs.session_dirty = true;
            let (left, right) = self.split_pane_titles().unwrap_or_default();
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "已开启左右分屏：左侧 {left}，右侧 {right}（点击窗格或按 F6 切换焦点）"
                ),
            );
        } else {
            let Some(split) = self.tabs.split.take() else {
                return;
            };
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.clear_import_dialogs(ctx);
            self.tabs.pending_pane_focus = None;
            if split.focus_right {
                // 焦点在右侧时左侧显示另一窗格文档：先把焦点换回左侧，再收起分屏，
                // 保证左侧文档留在单窗格。swap_focus_raw 依赖 split 在场，故先放回再交换。
                self.tabs.split = Some(split);
                self.swap_focus_raw(true, false);
                self.tabs.split = None;
            }
            self.clear_interaction_transient();
            self.cached_title.clear();
            self.tabs.session_dirty = true;
            let label = self.tab_display_name(self.tabs.active);
            self.set_status(ctx, crate::ui_fmt!("已关闭分屏，单窗格显示：{label}"));
        }
    }

    /// 把指定标签页放到另一窗格显示（标签页右键菜单）：不改变焦点文档、不移动文档内容。
    pub(crate) fn set_split_other_tab(&mut self, idx: usize, ctx: &Context) {
        if idx >= self.tabs.entries.len() || idx == self.tabs.active {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        if self.split_other_idx() == Some(idx) {
            return;
        }
        self.clear_import_dialogs(ctx);
        let uid = self.tabs.entries[idx].uid;
        let name = self.tab_display_name(idx);
        match self.tabs.split.as_mut() {
            Some(split) => split.other_uid = uid,
            None => {
                // T48/T26：从单窗格进入分屏时退出独占大纲编辑瞬态。
                self.clear_outline_ui_state(ctx);
                self.tabs.split = Some(SplitView {
                    other_uid: uid,
                    focus_right: false,
                });
            }
        }
        self.tabs.pending_pane_focus = None;
        self.tabs.session_dirty = true;
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已在{}窗格显示：{name}",
                self.focused_pane().opposite().label()
            ),
        );
    }

    /// 底层标签页切换：不提交编辑、不改状态栏、不标会话脏（供会话恢复复用）。
    pub(in crate::app) fn activate_tab_index(&mut self, idx: usize) {
        if idx >= self.tabs.entries.len() {
            return;
        }
        self.stow_active_doc();
        self.tabs.active = idx;
        self.load_active_doc();
        self.clear_interaction_transient();
        self.cached_title.clear();
    }

    /// 切换到指定标签页：各文档的路径、脏标记、撤销栈、选区、搜索与视图保持独立（T24）。
    pub(crate) fn switch_tab(&mut self, idx: usize, ctx: &Context) {
        if idx >= self.tabs.entries.len() || idx == self.tabs.active {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        // 导入对话框绑定当前文档：切换标签前关闭，避免确认后替换到另一份文档。
        self.clear_import_dialogs(ctx);
        // 切换前提交正在进行的行内编辑，避免编辑缓冲丢失或写错文档。
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        // T26：该标签页正显示在另一窗格时，切换焦点到那一窗格（两侧文档原地不动，不重复打开）。
        if self.split_other_idx() == Some(idx) {
            self.swap_focus_raw(true, true);
            self.cached_title.clear();
            let label = self.tab_display_name(idx);
            self.set_status(
                ctx,
                crate::ui_fmt!("焦点已切换到{}窗格：{label}", self.focused_pane().label()),
            );
            ctx.request_repaint();
            return;
        }
        self.activate_tab_index(idx);
        let label = self.tab_display_name(idx);
        self.set_status(ctx, crate::ui_fmt!("已切换到标签页：{label}"));
        self.tabs.session_dirty = true;
        ctx.request_repaint();
    }

    /// 在当前标签页后追加一个空白标签页并切换过去，返回新标签页索引。
    pub(in crate::app) fn append_fresh_tab(&mut self, pinned: bool) -> usize {
        self.stow_active_doc();
        self.clear_interaction_transient();
        let uid = self.tabs.alloc_uid();
        self.tabs.entries.push(TabEntry {
            uid,
            pinned,
            doc: Document::fresh(),
        });
        self.tabs.active = self.tabs.entries.len() - 1;
        self.load_active_doc();
        self.clear_interaction_transient();
        self.cached_title.clear();
        self.tabs.session_dirty = true;
        self.tabs.active
    }

    /// 放弃刚追加的空白活动标签页并切回 `fallback`（仅用于打开失败后的回退）。
    pub(in crate::app) fn drop_fresh_active_tab(&mut self, fallback: usize) {
        if self.tabs.entries.len() <= 1 {
            return;
        }
        let idx = self.tabs.active;
        // T70：丢弃空白标签页时同时取消它名下的后台任务，旧结果不再处理。
        let removed_uid = self.tabs.entries[idx].uid;
        self.async_tasks.cancel_for_tab(removed_uid);
        self.tabs.entries.remove(idx);
        self.tabs.active = fallback.min(self.tabs.entries.len() - 1);
        self.load_active_doc();
        self.clear_interaction_transient();
        self.cached_title.clear();
    }

    /// 请求关闭指定标签页（T25）：固定标签页拒绝关闭；脏标签页先弹出保存确认。
    pub(crate) fn close_tab_request(&mut self, idx: usize, ctx: &Context) {
        if idx >= self.tabs.entries.len() {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        if self.tabs.entries[idx].pinned {
            self.set_status(ctx, crate::i18n::trc("标签页已固定，请先取消固定再关闭"));
            return;
        }
        // 关闭标签前丢弃未确认的导入对话框，避免之后落到已切换的活动文档上。
        self.clear_import_dialogs(ctx);
        if idx != self.tabs.active {
            if self.tab_dirty(idx) {
                // 切到有未保存修改的标签页再确认，使保存/备份作用在该文档上。
                if self.editing.is_some() {
                    self.commit_edit(ctx);
                }
                self.focus_tab_index(idx, ctx);
                self.tabs.session_dirty = true;
            } else {
                self.close_tab_now(idx);
                self.set_status(ctx, crate::i18n::trc("已关闭标签页"));
                return;
            }
        }
        if self.dirty {
            let uid = self.tabs.entries[self.tabs.active].uid;
            self.tabs.pending_close = Some(uid);
            ctx.request_repaint();
        } else {
            self.close_tab_now(self.tabs.active);
            self.set_status(ctx, crate::i18n::trc("已关闭标签页"));
        }
    }

    /// 关闭当前活动标签页（Ctrl+W / 菜单入口）。
    pub(crate) fn close_active_tab(&mut self, ctx: &Context) {
        let idx = self.tabs.active;
        self.close_tab_request(idx, ctx);
    }

    /// 等待确认关闭的标签页索引；uid 失效或不再是活动标签页时返回 None。
    pub(crate) fn pending_close_tab_index(&self) -> Option<usize> {
        let uid = self.tabs.pending_close?;
        self.tabs.entries.iter().position(|t| t.uid == uid)
    }

    /// 关闭确认窗口“保存并关闭”：保存成功才关闭；保存失败/取消时保留窗口与脏状态。
    pub(crate) fn confirm_close_tab_save(&mut self, ctx: &Context) -> bool {
        let Some(idx) = self.pending_close_tab_index() else {
            self.tabs.pending_close = None;
            return false;
        };
        self.clear_import_dialogs(ctx);
        if idx != self.tabs.active {
            self.tabs.pending_close = None;
            return false;
        }
        if !self.save_document(ctx) {
            return false;
        }
        self.tabs.pending_close = None;
        self.close_tab_now(idx);
        self.set_status(ctx, crate::i18n::trc("已保存并关闭标签页"));
        true
    }

    /// 关闭确认窗口“不保存并关闭”：先尽力备份未保存内容，再关闭；关闭后可 Ctrl+Shift+T 恢复。
    pub(crate) fn confirm_close_tab_discard(&mut self, ctx: &Context) {
        let Some(idx) = self.pending_close_tab_index() else {
            self.tabs.pending_close = None;
            return;
        };
        if idx != self.tabs.active {
            self.tabs.pending_close = None;
            return;
        }
        self.clear_import_dialogs(ctx);
        let backup = self.backup_current(ctx);
        self.tabs.pending_close = None;
        self.close_tab_now(idx);
        let msg = match backup {
            Some(p) => crate::ui_fmt!("已关闭标签页，未保存内容已备份到 {}", p.display()),
            None => crate::i18n::trc("已关闭标签页（未保存修改已丢弃）").to_string(),
        };
        self.set_status(ctx, msg);
    }

    /// 关闭确认窗口“取消”：标签页、内容与脏状态保持不变。
    pub(crate) fn cancel_close_tab(&mut self, ctx: &Context) {
        if self.tabs.pending_close.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消关闭标签页，未保存修改仍在"));
        }
    }

    /// 立即移除标签页（不弹确认）：保存恢复快照、释放编辑锁，并在必要时切换活动标签页。
    ///
    /// T26：分屏时保持两个窗格互不相同——关闭焦点窗格标签页会在剩余标签页中为焦点窗格
    /// 另选一个（跳过另一窗格）；若只剩另一窗格的标签页则收起分屏并聚焦它。
    /// 关闭另一窗格的标签页会为另一窗格另选一个标签页；没有候选时收起分屏。
    pub(in crate::app) fn close_tab_now(&mut self, idx: usize) {
        if idx >= self.tabs.entries.len() {
            return;
        }
        // T70：关闭标签页时取消它名下的全部后台任务（打开/保存/导出），
        // 旧任务结果不会再处理，也不会写入已关闭的文档或当前活动文档。
        let closing_uid = self.tabs.entries[idx].uid;
        self.async_tasks.cancel_for_tab(closing_uid);
        // T55：关闭标签页（含关闭非活动标签页）时收起导出设置窗口，避免停留在已变化的标签页集合上。
        self.export_dialog = None;
        // T59/T60：关闭标签页时收起打印窗口；该标签页名下的打印任务已在上方取消。
        self.print_dialog = None;
        let was_active = idx == self.tabs.active;
        let removed_uid = self.tabs.entries[idx].uid;
        let other_uid = self.tabs.split.as_ref().map(|s| s.other_uid);
        if was_active {
            // 先把活动标签页的实时状态写入条目，再移除，确保恢复快照是最新内容。
            self.stow_active_doc();
        }
        let mut entry = self.tabs.entries.remove(idx);
        // 关闭即释放该文档的跨实例编辑锁，避免占用其它实例的编辑机会。
        entry.doc.doc_lock = None;
        entry.doc.other_instance = false;
        self.tabs.closed.push(ClosedTab { doc: entry.doc });
        if self.tabs.closed.len() > 10 {
            self.tabs.closed.remove(0);
        }
        if self.tabs.entries.is_empty() {
            let uid = self.tabs.alloc_uid();
            self.tabs.entries.push(TabEntry {
                uid,
                pinned: false,
                doc: Document::fresh(),
            });
        }
        self.tabs.pending_pane_focus = None;
        if was_active {
            // 为焦点窗格另选一个标签页（跳过另一窗格）；只剩另一窗格的标签页时收起分屏。
            let other_idx =
                other_uid.and_then(|u| self.tabs.entries.iter().position(|t| t.uid == u));
            let n = self.tabs.entries.len();
            let start = idx.min(n - 1);
            let candidate = (start..n)
                .chain((0..start).rev())
                .find(|&i| Some(i) != other_idx);
            match candidate {
                Some(target) => self.tabs.active = target,
                None => {
                    self.tabs.split = None;
                    self.tabs.active = other_idx.unwrap_or(0);
                }
            }
            self.load_active_doc();
            self.clear_interaction_transient();
            self.cached_title.clear();
        } else {
            if idx < self.tabs.active {
                self.tabs.active -= 1;
            }
            // 关闭的是另一窗格标签页：为它另选一个标签页，无候选时收起分屏。
            if other_uid == Some(removed_uid) {
                let active = self.tabs.active;
                let n = self.tabs.entries.len();
                let chosen = (0..n)
                    .map(|step| (idx + step) % n)
                    .find(|&i| i != active)
                    .map(|i| self.tabs.entries[i].uid);
                match chosen {
                    Some(uid) => {
                        if let Some(split) = self.tabs.split.as_mut() {
                            split.other_uid = uid;
                        }
                    }
                    None => self.tabs.split = None,
                }
            }
        }
        self.tabs.session_dirty = true;
    }

    /// 恢复最近关闭的标签页（Ctrl+Shift+T / 菜单入口，T25）。
    pub(crate) fn reopen_closed_tab(&mut self, ctx: &Context) -> bool {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return false;
        }
        // 恢复标签页会改变活动文档：先丢弃未确认的导入对话框。
        self.clear_import_dialogs(ctx);
        let Some(closed) = self.tabs.closed.pop() else {
            self.set_status(ctx, crate::i18n::trc("没有可恢复的已关闭标签页"));
            return false;
        };
        let label = closed
            .doc
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| crate::i18n::trc("未命名").to_string());
        // 干净的已保存文档优先从磁盘重新读取最新内容；失败则回退为内存快照。
        if !closed.doc.dirty {
            if let Some(path) = closed.doc.file_path.clone() {
                if let Some(existing) = self.find_tab_by_path(&path) {
                    self.switch_tab(existing, ctx);
                    self.set_status(ctx, crate::ui_fmt!("{label} 已在标签页中打开"));
                    return true;
                }
                if path.is_file() {
                    if self.editing.is_some() {
                        self.commit_edit(ctx);
                    }
                    let view = closed.doc.view;
                    let prev = self.tabs.active;
                    self.append_fresh_tab(false);
                    if self.load_file(&path, ctx) {
                        self.view = view;
                        self.fit_pending = false;
                        self.tabs.session_dirty = true;
                        self.set_status(ctx, crate::ui_fmt!("已恢复关闭的标签页：{label}"));
                        return true;
                    }
                    self.drop_fresh_active_tab(prev);
                }
            }
        }
        // 未保存或未命名文档：直接恢复内存快照（内容、撤销栈、选区与视图均保留）。
        self.stow_active_doc();
        self.clear_interaction_transient();
        let uid = self.tabs.alloc_uid();
        self.tabs.entries.push(TabEntry {
            uid,
            pinned: false,
            doc: closed.doc,
        });
        self.tabs.active = self.tabs.entries.len() - 1;
        self.load_active_doc();
        self.clear_interaction_transient();
        self.cached_title.clear();
        self.tabs.session_dirty = true;
        self.set_status(ctx, crate::ui_fmt!("已恢复关闭的标签页：{label}"));
        true
    }

    /// 设置标签页固定状态（T25）：固定标签页排到最前、禁止 Ctrl+W 关闭，只能在固定组内排序。
    pub(crate) fn set_tab_pinned(&mut self, idx: usize, pinned: bool, ctx: &Context) {
        if idx >= self.tabs.entries.len() {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        if self.tabs.entries[idx].pinned == pinned {
            return;
        }
        let name = self.tab_display_name(idx);
        let active_uid = self.tabs.entries[self.tabs.active].uid;
        let was_active = idx == self.tabs.active;
        if was_active {
            // 先把活动标签页实时状态写入条目，避免移动时带走过期快照。
            self.stow_active_doc();
        }
        let mut entry = self.tabs.entries.remove(idx);
        entry.pinned = pinned;
        // 固定组始终在前：固定的插到固定组末尾，取消固定的插到普通组开头。
        let pinned_count = self.tabs.entries.iter().filter(|t| t.pinned).count();
        self.tabs.entries.insert(pinned_count, entry);
        self.tabs.active = self
            .tabs
            .entries
            .iter()
            .position(|t| t.uid == active_uid)
            .unwrap_or(0);
        if was_active {
            // stow 后扁平字段已是占位值：从移动后的条目重新载入活动文档。
            self.load_active_doc();
            self.clear_interaction_transient();
            self.cached_title.clear();
        }
        self.tabs.session_dirty = true;
        self.set_status(
            ctx,
            if pinned {
                crate::ui_fmt!("已固定标签页：{name}")
            } else {
                crate::ui_fmt!("已取消固定标签页：{name}")
            },
        );
    }

    /// 固定/取消固定当前标签页（菜单与右键入口）。
    pub(crate) fn toggle_pin_active_tab(&mut self, ctx: &Context) {
        let idx = self.tabs.active;
        let pinned = self
            .tabs
            .entries
            .get(idx)
            .map(|t| t.pinned)
            .unwrap_or(false);
        self.set_tab_pinned(idx, !pinned, ctx);
    }

    /// 拖动排序标签页（T25）：`after` 为 true 时插入到 `to` 之后。
    ///
    /// 固定标签页只能在固定组内移动，普通标签页不能插到固定组之前，保证固定组始终在前。
    pub(crate) fn move_tab(&mut self, from: usize, to: usize, after: bool, ctx: &Context) {
        let n = self.tabs.entries.len();
        if from >= n || to >= n || from == to {
            return;
        }
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        let pinned = self.tabs.entries[from].pinned;
        let pinned_count = self.tabs.entries.iter().filter(|t| t.pinned).count();
        // 先把“插到 to 之前/之后”换算成移除 from 后的插入位置。
        let mut dest = if after { to + 1 } else { to };
        if from < dest {
            dest -= 1;
        }
        let (lo, hi) = if pinned {
            (0, pinned_count.saturating_sub(1))
        } else {
            (pinned_count, n - 1)
        };
        let dest = dest.clamp(lo, hi);
        if dest == from {
            return;
        }
        let active_uid = self.tabs.entries[self.tabs.active].uid;
        let entry = self.tabs.entries.remove(from);
        self.tabs.entries.insert(dest, entry);
        self.tabs.active = self
            .tabs
            .entries
            .iter()
            .position(|t| t.uid == active_uid)
            .unwrap_or(0);
        self.tabs.session_dirty = true;
        self.set_status(ctx, crate::i18n::trc("已调整标签页顺序"));
    }

    /// Ctrl+Tab / Ctrl+Shift+Tab 循环切换标签页。
    pub(crate) fn cycle_tab(&mut self, forward: bool, ctx: &Context) {
        let n = self.tabs.entries.len();
        if n <= 1 || self.tabs.pending_close.is_some() {
            return;
        }
        let next = if forward {
            (self.tabs.active + 1) % n
        } else {
            (self.tabs.active + n - 1) % n
        };
        self.switch_tab(next, ctx);
    }

    /// 有未保存修改的标签页名称列表（退出确认窗口展示）。
    pub(crate) fn dirty_tab_names(&self) -> Vec<String> {
        (0..self.tabs.entries.len())
            .filter(|&i| self.tab_dirty(i))
            .map(|i| self.tab_display_name(i))
            .collect()
    }

    /// 收藏/取消收藏当前已命名文件并给出状态提示（T25）。
    pub(crate) fn toggle_favorite_current(&mut self, ctx: &Context) {
        let Some(path) = self.file_path.clone() else {
            self.set_status(
                ctx,
                crate::i18n::trc("当前文档尚未保存到文件，保存后才能收藏"),
            );
            return;
        };
        let now_favorite = self.prefs.toggle_favorite(&path);
        self.prefs.save();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        self.set_status(
            ctx,
            if now_favorite {
                crate::ui_fmt!("已收藏 {name}")
            } else {
                crate::ui_fmt!("已取消收藏 {name}")
            },
        );
    }

    /// 退出确认“不保存退出”：保存会话后允许关闭窗口（不写任何文档文件）。
    pub(crate) fn discard_and_close(&mut self) {
        self.tabs.pending_close = None;
        self.save_session();
        self.allow_close = true;
        self.show_close_dialog = false;
    }

    /// 会话文件路径（优先测试覆盖，其次用户配置目录）。
    pub(in crate::app) fn session_path(&self) -> Option<PathBuf> {
        self.tabs
            .session_path_override
            .clone()
            .or_else(AppPrefs::session_path)
    }

    /// 会话签名：标签页顺序、固定状态、路径、活动标签页与各页视图。用于判断是否需要落盘。
    pub(in crate::app) fn session_signature(&self) -> String {
        let mut sig = format!("active={};", self.tabs.active);
        // T26：分屏状态（另一窗格文档 uid 与焦点所在侧）也纳入会话签名。
        if let Some(other_idx) = self.split_other_idx() {
            let focus_right = self
                .tabs
                .split
                .as_ref()
                .map(|s| s.focus_right)
                .unwrap_or(false);
            sig.push_str(&format!(
                "split={}|{};",
                self.tabs.entries[other_idx].uid,
                u8::from(focus_right)
            ));
        }
        for (i, t) in self.tabs.entries.iter().enumerate() {
            let (path, view) = if i == self.tabs.active {
                (&self.file_path, self.view)
            } else {
                (&t.doc.file_path, t.doc.view)
            };
            sig.push_str(&format!(
                "{}|{}|{}|{:.4}|{:.3}|{:.3};",
                t.uid,
                u8::from(t.pinned),
                path.as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                view.zoom,
                view.pan.x,
                view.pan.y
            ));
        }
        sig
    }

    /// 保存会话（标签页顺序、固定状态、活动标签页与各页缩放/平移；T25）。
    pub(crate) fn save_session(&mut self) {
        // 截图/无头验证运行不改写用户真实会话文件（测试可用 session_path_override 显式指定）。
        if self.tabs.session_path_override.is_none()
            && std::env::var_os("EFRAME_SCREENSHOT_TO").is_some()
        {
            return;
        }
        let Some(path) = self.session_path() else {
            return;
        };
        let mut items = Vec::new();
        for (i, t) in self.tabs.entries.iter().enumerate() {
            let (file_path, view) = if i == self.tabs.active {
                (&self.file_path, self.view)
            } else {
                (&t.doc.file_path, t.doc.view)
            };
            items.push(serde_json::json!({
                "path": file_path.as_ref().map(|p| p.display().to_string()),
                "pinned": t.pinned,
                "zoom": view.zoom,
                "pan": [view.pan.x, view.pan.y],
            }));
        }
        let doc = serde_json::json!({
            "version": 1,
            "active": self.tabs.active,
            "tabs": items,
            // T26：分屏状态（另一窗格在标签页顺序中的下标与焦点所在侧）；旧会话无此字段。
            "split": self.split_other_idx().map(|other_idx| serde_json::json!({
                "other": other_idx,
                "focus_right": self.tabs.split.as_ref().map(|s| s.focus_right).unwrap_or(false),
            })),
        });
        let Ok(text) = serde_json::to_string_pretty(&doc) else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if write_file_atomic(&path, text.as_bytes()).is_ok() {
            self.tabs.session_dirty = false;
            self.tabs.last_session_sig = self.session_signature();
        }
    }

    /// 视图/标签页布局变化且指针空闲时把会话落盘（拖动过程中延后，避免逐帧写文件）。
    pub(in crate::app) fn maybe_save_session(&mut self, ctx: &Context) {
        let sig = self.session_signature();
        if sig == self.tabs.last_session_sig {
            self.tabs.session_dirty = false;
            return;
        }
        if ctx.input(|i| i.pointer.any_down() || i.pointer.any_pressed()) {
            return;
        }
        self.save_session();
    }

    /// 从会话文件还原上次的标签页顺序、固定状态与各页视图（T25）。
    ///
    /// 缺失或损坏的文件跳过并在状态栏提示，不会把坏文件静默还原成空白图；
    /// 未命名标签页按原位置还原为空白未命名标签页（未保存内容依赖草稿恢复）。
    pub(crate) fn restore_session(&mut self, ctx: &Context) -> bool {
        self.clear_import_dialogs(ctx);
        let Some(path) = self.session_path() else {
            return false;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return false;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return false;
        };
        let Some(items) = value.get("tabs").and_then(|v| v.as_array()) else {
            return false;
        };
        if items.is_empty() {
            return false;
        }
        struct SavedTab {
            path: Option<PathBuf>,
            pinned: bool,
            view: View,
        }
        let mut saved: Vec<SavedTab> = Vec::new();
        // 每个有效条目在原始会话 tabs 数组中的下标（缺失/损坏被跳过后用于映射分屏另一窗格）
        let mut saved_orig: Vec<usize> = Vec::new();
        let mut skipped = 0usize;
        for (orig_idx, item) in items.iter().enumerate() {
            let path = item
                .get("path")
                .and_then(|p| p.as_str())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            if let Some(p) = &path {
                // 预校验：读取并解析成功才还原；损坏或缺失的文件不生成空标签页。
                match std::fs::read(p).map(|bytes| mm::parse(&bytes)) {
                    Ok(Ok(_)) => {}
                    _ => {
                        skipped += 1;
                        continue;
                    }
                }
            }
            let zoom = item
                .get("zoom")
                .and_then(|z| z.as_f64())
                .filter(|z| z.is_finite() && *z > 0.0)
                .map(|z| z as f32)
                .unwrap_or(1.0)
                .clamp(0.15, 4.0);
            let pan = item
                .get("pan")
                .and_then(|p| p.as_array())
                .filter(|a| a.len() == 2)
                .map(|a| {
                    Vec2::new(
                        a[0].as_f64().unwrap_or(0.0) as f32,
                        a[1].as_f64().unwrap_or(0.0) as f32,
                    )
                })
                .unwrap_or(Vec2::ZERO);
            saved.push(SavedTab {
                path,
                pinned: item
                    .get("pinned")
                    .and_then(|p| p.as_bool())
                    .unwrap_or(false),
                view: View { pan, zoom },
            });
            saved_orig.push(orig_idx);
        }
        if saved.is_empty() {
            return false;
        }
        let saved_active = value.get("active").and_then(|a| a.as_u64()).unwrap_or(0) as usize;
        let saved_active = saved_active.min(saved.len() - 1);
        // 固定组在前（稳定排序），并同步追踪活动标签页的新位置。
        let mut order: Vec<usize> = (0..saved.len()).collect();
        order.sort_by_key(|&i| !saved[i].pinned);
        let active_idx = order.iter().position(|&i| i == saved_active).unwrap_or(0);
        let ordered: Vec<SavedTab> = order
            .iter()
            .map(|&i| SavedTab {
                path: saved[i].path.clone(),
                pinned: saved[i].pinned,
                view: saved[i].view,
            })
            .collect();
        // T26：还原分屏状态（映射到重建后的标签页下标；另一窗格不能与焦点窗格相同）。
        let saved_split = value.get("split").and_then(|s| {
            if s.is_null() {
                return None;
            }
            let other = s.get("other").and_then(|o| o.as_u64())? as usize;
            let focus_right = s
                .get("focus_right")
                .and_then(|f| f.as_bool())
                .unwrap_or(false);
            Some((other, focus_right))
        });
        let split_info = saved_split.and_then(|(saved_other, focus_right)| {
            let saved_idx = saved_orig.iter().position(|&orig| orig == saved_other)?;
            let ordered_idx = order.iter().position(|&orig| orig == saved_idx)?;
            Some((ordered_idx, focus_right))
        });

        // 重建标签页容器：当前空白文档被替换为第 0 个恢复标签页。
        self.tabs.entries.clear();
        self.tabs.closed.clear();
        self.tabs.pending_close = None;
        self.tabs.split = None;
        self.tabs.pending_pane_focus = None;
        self.tabs.drag_source_uid = None;
        self.tabs.drag_source_focus_root = None;
        self.tabs.drag_source_path_only = None;
        let uid = self.tabs.alloc_uid();
        let first_pinned = ordered[0].pinned;
        self.tabs.entries.push(TabEntry {
            uid,
            pinned: first_pinned,
            doc: Document::fresh(),
        });
        self.tabs.active = 0;
        self.put_active_doc(Document::fresh());
        self.clear_interaction_transient();
        self.cached_title.clear();
        for (i, s) in ordered.iter().enumerate() {
            if i > 0 {
                self.stow_active_doc();
                let uid = self.tabs.alloc_uid();
                self.tabs.entries.push(TabEntry {
                    uid,
                    pinned: s.pinned,
                    doc: Document::fresh(),
                });
                self.tabs.active = i;
                self.load_active_doc();
                self.clear_interaction_transient();
            }
            if let Some(p) = &s.path {
                let _ = self.load_file(p, ctx);
            }
            self.view = s.view;
            self.fit_pending = false;
        }
        // 最后一个载入的标签页先入栈，再切回会话保存时的活动标签页。
        self.stow_active_doc();
        self.tabs.active = active_idx.min(self.tabs.entries.len() - 1);
        self.load_active_doc();
        self.clear_interaction_transient();
        self.cached_title.clear();
        // T26：恢复分屏（另一窗格文档此时已在其条目中；索引有效且不同才启用）。
        self.tabs.split = match split_info {
            Some((other_idx, focus_right))
                if other_idx < self.tabs.entries.len() && other_idx != self.tabs.active =>
            {
                Some(SplitView {
                    other_uid: self.tabs.entries[other_idx].uid,
                    focus_right,
                })
            }
            _ => None,
        };
        self.tabs.session_dirty = false;
        self.tabs.last_session_sig = self.session_signature();
        let count = self.tabs.entries.len();
        let msg = if skipped > 0 {
            crate::ui_fmt!("已还原上次的 {count} 个标签页（{skipped} 个文件缺失或损坏已跳过）")
        } else {
            crate::ui_fmt!("已还原上次的 {count} 个标签页")
        };
        self.set_status(ctx, msg);
        true
    }
}
