//! 搜索、节点定位与条件过滤。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 搜索与节点定位
    // -----------------------------------------------------------------------

    pub(crate) fn open_search(&mut self) {
        self.open_search_bar(false);
    }

    /// `Ctrl+H`：打开搜索栏并展开替换行（T06）。
    pub(crate) fn open_replace(&mut self) {
        self.open_search_bar(true);
    }

    pub(in crate::app) fn open_search_bar(&mut self, replace_open: bool) {
        let was_open = self.search.open;
        // T22：重新打开搜索前先恢复上一次搜索的临时展开状态，保证各退出/重开路径一致。
        self.restore_search_folds();
        if !was_open {
            // 从关闭状态新开：分支根跟随当前主选，而不是沿用上次搜索的旧分支。
            self.search.branch_root = None;
        }
        self.search.open = true;
        self.search.replace_open = replace_open;
        self.search.focus_input = true;
        self.search.confirm_lossy = false;
        self.refresh_search(false);
    }

    /// 关闭搜索栏并恢复搜索临时展开的折叠状态（T22）。
    ///
    /// `Esc`、搜索栏 ×、顶栏“搜索”按钮等退出路径统一调用此方法，
    /// 避免搜索的临时展开残留到用户文档状态。
    pub(crate) fn close_search(&mut self) {
        self.restore_search_folds();
        self.search.open = false;
        self.search.replace_open = false;
        self.search.confirm_lossy = false;
        self.search.error = None;
        self.search.branch_root = None;
        self.search.last_primary = self.selected;
    }

    /// 解析本次查找的分支根（T22）：仅“当前分支”范围有效，无效主选返回 `None`（回退整图）。
    ///
    /// 搜索内部跳转改变主选时保留本次搜索的分支根，避免命中列表随上下跳转漂移；
    /// 用户改变主选时（`sync_search_selection` 会清空旧分支根）则跟随新主选。
    pub(in crate::app) fn resolve_search_branch_root(&self) -> Option<NodeId> {
        if self.search.range != SearchRange::Branch {
            return None;
        }
        if self.search.open && self.selected == self.search.last_primary {
            if let Some(root) = self
                .search
                .branch_root
                .filter(|id| self.map.find(*id).is_some())
            {
                return Some(root);
            }
        }
        self.selected.filter(|id| self.map.find(*id).is_some())
    }

    /// 主选变化后同步搜索（T22）：搜索开启且为“当前分支”范围时立即重新查找。
    pub(crate) fn sync_search_selection(&mut self) {
        if self.selected == self.search.last_primary {
            return;
        }
        self.search.last_primary = self.selected;
        // 主选变化意味着新的当前分支；清空旧分支根，下一次解析跟随新主选。
        self.search.branch_root = None;
        if self.search.open && self.search.range == SearchRange::Branch {
            self.refresh_search(false);
        }
    }

    /// 显示/隐藏匹配结果列表（T22）；关闭结果列表时恢复搜索临时展开的折叠状态。
    pub(crate) fn set_search_results_visible(&mut self, visible: bool) {
        if self.search.show_results == visible {
            return;
        }
        self.search.show_results = visible;
        if visible {
            if !self.search.matches.is_empty() {
                self.search.scroll_to_current = true;
            }
        } else {
            self.restore_search_folds();
        }
    }

    pub(crate) fn refresh_search(&mut self, jump: bool) {
        let query = self.search.query.trim().to_string();
        let branch_root = self.resolve_search_branch_root();
        let key = SearchKey {
            query: query.clone(),
            scope: self.search.scope,
            range: self.search.range,
            case_sensitive: self.search.case_sensitive,
            regex: self.search.regex,
            pinyin: self.search.pinyin,
            traditional: self.search.traditional,
            natural_sort: self.search.natural_sort,
            branch_root,
        };
        let criteria_changed = self.search.applied.as_ref() != Some(&key);
        if criteria_changed {
            // 查询、选项或分支变化：恢复上次搜索的临时展开，并从第一个命中重新开始。
            self.restore_search_folds();
            self.search.current = 0;
            self.search.applied = Some(key);
        }
        let options = SearchOptions {
            scope: self.search.scope,
            case_sensitive: self.search.case_sensitive,
            regex: self.search.regex,
            pinyin: self.search.pinyin,
            traditional: self.search.traditional,
            natural_sort: self.search.natural_sort,
        };
        match self.map.search_advanced(&query, options, branch_root) {
            Ok(result) => {
                self.search.error = None;
                self.search.matches = result.matches;
                self.search.occurrences = result.occurrences;
                self.search.note_only = result.note_only;
                self.search.labels = result.labels;
                self.search.branch_root = branch_root;
                if self.search.matches.is_empty() {
                    // 没有命中时不再保留临时展开，避免节点“莫名”保持展开。
                    self.search.current = 0;
                    self.restore_search_folds();
                    self.search.last_primary = self.selected;
                    return;
                }
                if self.search.current >= self.search.matches.len() {
                    self.search.current = 0;
                }
                if jump {
                    let id = self.search.matches[self.search.current];
                    self.search.scroll_to_current = true;
                    self.search_jump_to(id);
                } else {
                    self.search.last_primary = self.selected;
                }
            }
            Err(message) => {
                // 非法正则：清空旧命中/标签/计数并给出提示，不 panic、不修改文档。
                self.search.error = Some(message);
                self.search.matches.clear();
                self.search.labels.clear();
                self.search.note_only.clear();
                self.search.occurrences = 0;
                self.search.current = 0;
                self.search.branch_root = branch_root;
                self.restore_search_folds();
                self.search.last_primary = self.selected;
            }
        }
    }

    /// 恢复搜索临时展开的折叠状态（T22）。
    ///
    /// 只恢复仍由搜索展开的节点；用户手动折叠/展开过的节点已从备份移除，
    /// 不会被这里的恢复逻辑覆盖。
    pub(crate) fn restore_search_folds(&mut self) {
        if self.search.fold_backup.is_empty() {
            return;
        }
        let backup = std::mem::take(&mut self.search.fold_backup);
        let mut changed = false;
        for (id, was_folded) in backup {
            if let Some(node) = self.map.find_mut(id) {
                if was_folded && !node.folded {
                    node.folded = true;
                    changed = true;
                }
            }
        }
        if changed {
            self.map_rev += 1;
        }
    }

    /// 临时展开搜索跳转节点的折叠祖先并记录原始状态（T22）。
    pub(in crate::app) fn expand_ancestors_for_search(&mut self, id: NodeId) -> bool {
        if self.map.find(id).is_none() {
            return false;
        }
        let ancestors = self.map.ancestor_ids(id);
        let mut changed = false;
        for ancestor in ancestors {
            let folded = self
                .map
                .find(ancestor)
                .map(|node| node.folded)
                .unwrap_or(false);
            if folded {
                if !self
                    .search
                    .fold_backup
                    .iter()
                    .any(|(backup_id, _)| *backup_id == ancestor)
                {
                    self.search.fold_backup.push((ancestor, true));
                }
                if let Some(node) = self.map.find_mut(ancestor) {
                    node.folded = false;
                }
                changed = true;
            }
        }
        changed
    }

    /// 搜索跳转：临时展开折叠祖先、选中并居中；不改变本次搜索的分支根（T22）。
    ///
    /// 与普通 `jump_to_node` 不同，这里不永久展开祖先，关闭/切换搜索条件时可恢复；
    /// 同时不经过 `select_only`，避免把“当前分支”范围切换到命中节点自身。
    pub(crate) fn search_jump_to(&mut self, id: NodeId) {
        if self.map.find(id).is_none() {
            return;
        }
        if self.expand_ancestors_for_search(id) {
            self.map_rev += 1;
        }
        self.selected = Some(id);
        self.multi_selected = vec![id];
        self.selection_anchor = Some(id);
        self.search.last_primary = Some(id);
        self.center_node_pending = Some(id);
    }

    /// 用户手动折叠/展开节点后，不再把该节点当作搜索临时展开来恢复（T22）。
    pub(in crate::app) fn forget_search_fold(&mut self, id: NodeId) {
        self.search
            .fold_backup
            .retain(|(backup_id, _)| *backup_id != id);
    }

    /// 高级查找选项（正则/区分大小写/当前分支）启用时禁用替换（T22）。
    ///
    /// 替换规则始终是“不区分大小写的字面量、整图范围”；高级模式下若继续允许替换，
    /// 会出现按钮可用但替换内容与当前命中不一致的误导，因此直接禁用并在界面提示。
    pub(crate) fn replace_advanced_disabled(&self) -> bool {
        self.search.regex || self.search.case_sensitive || self.search.range == SearchRange::Branch
    }

    // -----------------------------------------------------------------------
    // 条件过滤（T23）
    // -----------------------------------------------------------------------

    /// 应用条件过滤：计算匹配项，并仅显示匹配项及其祖先（T23）。
    ///
    /// 只改变视图临时隐藏标记与选区；不修改文档、不更新时间、不产生撤销。
    /// 返回匹配节点数。应用后选区只保留匹配节点中的显式选择，避免批处理误作用于祖先。
    pub(crate) fn apply_filter(&mut self, ctx: &Context) -> usize {
        if self.filter.conditions.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先添加至少一个过滤条件"));
            return 0;
        }
        let now = Self::current_utc_millis();
        // V-01：选区条件在应用过滤时记录当时的选区快照，之后重算保持稳定。
        self.filter.selection = self.selected_ids();
        let matches = self.map.filter_matches_with_options(
            &self.filter.conditions,
            self.filter.logic,
            self.filter.negate,
            now,
            &self.filter.selection,
        );
        let count = matches.len();
        let visible = self.map.apply_filter_visibility_with_options(
            &matches,
            self.filter.show_descendants,
            self.filter.unfold_ancestors,
        );
        self.filter.matches = matches;
        self.filter.active = true;
        self.map_rev += 1;
        self.fit_pending = true;
        self.retain_selection_in_filter_matches();
        self.sync_search_selection();
        // T46/T47：过滤结果变化后同步校正投影/专注/仅路径目标与选区。
        self.reconcile_view_filters_with_filter();
        let total = self.map.total_nodes();
        self.set_status(
            ctx,
            crate::ui_fmt!("已应用过滤：{count} 个匹配节点，显示匹配项及祖先共 {visible}/{total}"),
        );
        count
    }

    /// 清除条件过滤并恢复完整视图（T23）；不修改文档、不产生撤销。
    pub(crate) fn clear_filter(&mut self, ctx: &Context) {
        let had_active = self.filter.active;
        let had_hidden = self.map.clear_filter_visibility();
        self.filter.active = false;
        self.filter.matches.clear();
        self.filter.selection.clear();
        if had_active || had_hidden {
            self.map_rev += 1;
            self.fit_pending = true;
            self.set_status(ctx, crate::i18n::trc("已清除过滤，恢复完整视图"));
        } else {
            self.set_status(ctx, crate::i18n::trc("当前没有生效的过滤"));
        }
        self.sync_search_selection();
        self.reconcile_view_filters_with_filter();
    }

    /// 选中当前过滤的全部匹配节点（不含仅作为祖先显示的节点；T23）。
    ///
    /// 批处理仍只作用于 `selected_ids()`；不会因为过滤而自动批量修改所有结果。
    pub(crate) fn select_all_filter_matches(&mut self, ctx: &Context) {
        if !self.filter.active {
            self.set_status(ctx, crate::i18n::trc("请先应用过滤"));
            return;
        }
        let ids: Vec<NodeId> = self
            .filter
            .matches
            .iter()
            .copied()
            .filter(|id| self.map.find(*id).is_some())
            .collect();
        let Some(&first) = ids.first() else {
            self.set_status(ctx, crate::i18n::trc("当前过滤没有匹配节点"));
            return;
        };
        let count = ids.len();
        self.selected = Some(first);
        self.selection_anchor = Some(first);
        self.multi_selected = ids;
        self.sync_search_selection();
        self.ensure_selection_in_view();
        self.refresh_view_projection();
        self.set_status(
            ctx,
            crate::ui_fmt!("已选中 {count} 个过滤匹配节点（不含仅作为祖先显示的节点）"),
        );
    }

    /// 保存当前过滤条件为命名预设（T23）；同名预设覆盖。
    pub(crate) fn save_filter_preset(&mut self, name: &str, ctx: &Context) -> bool {
        let name = name.trim();
        if name.is_empty() {
            self.set_status(ctx, crate::i18n::trc("预设名称不能为空"));
            return false;
        }
        if self.filter.conditions.is_empty() {
            self.set_status(ctx, crate::i18n::trc("没有可保存的过滤条件"));
            return false;
        }
        let mut preset = FilterPreset::new(name, self.filter.logic, self.filter.conditions.clone());
        preset.negate = self.filter.negate;
        preset.show_descendants = self.filter.show_descendants;
        preset.unfold_ancestors = self.filter.unfold_ancestors;
        let replaced = self.prefs.upsert_filter_preset(preset);
        self.prefs.save();
        self.set_status(
            ctx,
            if replaced {
                crate::ui_fmt!("已更新过滤预设「{name}」")
            } else {
                crate::ui_fmt!("已保存过滤预设「{name}」")
            },
        );
        true
    }

    /// 加载命名过滤预设并立即应用（T23）；预设不存在或无条件的版本不做修改。
    pub(crate) fn load_filter_preset(&mut self, name: &str, ctx: &Context) -> bool {
        let Some(preset) = self
            .prefs
            .filter_presets
            .iter()
            .find(|p| p.name == name)
            .cloned()
        else {
            self.set_status(ctx, crate::ui_fmt!("未找到过滤预设「{name}」"));
            return false;
        };
        if preset.conditions.is_empty() {
            self.set_status(ctx, crate::i18n::trc("该预设没有过滤条件"));
            return false;
        }
        self.filter.logic = preset.logic;
        self.filter.conditions = preset.conditions;
        self.filter.preset_name = preset.name.clone();
        self.filter.negate = preset.negate;
        self.filter.show_descendants = preset.show_descendants;
        self.filter.unfold_ancestors = preset.unfold_ancestors;
        let count = self.apply_filter(ctx);
        self.set_status(
            ctx,
            crate::ui_fmt!("已加载过滤预设「{name}」：{count} 个匹配节点"),
        );
        true
    }

    /// 删除命名过滤预设（T23）。
    pub(crate) fn delete_filter_preset(&mut self, name: &str, ctx: &Context) -> bool {
        let before = self.prefs.filter_presets.len();
        self.prefs.filter_presets.retain(|p| p.name != name);
        if self.prefs.filter_presets.len() == before {
            self.set_status(ctx, crate::ui_fmt!("未找到过滤预设「{name}」"));
            return false;
        }
        self.prefs.save();
        self.set_status(ctx, crate::ui_fmt!("已删除过滤预设「{name}」"));
        true
    }

    /// 加载 FreeMind 1.0.1 `.mmfilter` 文件到当前过滤条件并立即应用（V-01）。
    ///
    /// 文件按 UTF-8 读取，非法时回退 GB18030（FreeMind 的 FileWriter 使用平台默认编码）。
    /// 解析失败不修改当前过滤/文档；成功时选区/颜色/时间无法由 FreeMind 条件表达，
    /// 因此不会出现；多个顶层条件按 OR 载入（见 [`crate::filter::parse_mmfilter`]）。
    pub(crate) fn load_filter_mmfilter_file(&mut self, path: &Path, ctx: &Context) -> bool {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("加载 .mmfilter 失败：读取文件失败：{e}"),
                );
                return false;
            }
        };
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(e) => encoding_rs::GB18030.decode(&e.into_bytes()).0.into_owned(),
        };
        let (logic, conditions, negate) = match crate::filter::parse_mmfilter(&text) {
            Ok(parsed) => parsed,
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!(
                        "加载 .mmfilter 失败：{e}",
                        e = crate::i18n::tt(&e.to_string())
                    ),
                );
                return false;
            }
        };
        self.filter.logic = logic;
        self.filter.conditions = conditions;
        self.filter.negate = negate;
        self.filter.show_descendants = false;
        self.filter.unfold_ancestors = false;
        self.filter.preset_name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let count = self.apply_filter(ctx);
        let terms = self.filter.conditions.len();
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已加载 .mmfilter：{count} 个匹配节点，{terms} 项条件",
                count = count,
                terms = terms
            ),
        );
        true
    }

    /// 把当前过滤条件导出为 FreeMind `.mmfilter` 文件（V-01）；失败不写文件。
    pub(crate) fn save_filter_mmfilter_file(&mut self, path: &Path, ctx: &Context) -> bool {
        if self.filter.conditions.is_empty() {
            self.set_status(ctx, crate::i18n::trc("没有可导出的过滤条件"));
            return false;
        }
        let text = match crate::filter::to_mmfilter(
            &self.filter.conditions,
            self.filter.logic,
            self.filter.negate,
        ) {
            Ok(text) => text,
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!(
                        "导出 .mmfilter 失败：{e}",
                        e = crate::i18n::tt(&e.to_string())
                    ),
                );
                return false;
            }
        };
        match write_file_atomic(path, text.as_bytes()) {
            Ok(()) => {
                self.set_status(ctx, crate::ui_fmt!("已导出 .mmfilter：{}", path.display()));
                true
            }
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("导出 .mmfilter 失败：写入文件失败：{e}"),
                );
                false
            }
        }
    }

    /// UI：选择 `.mmfilter` 文件并加载（V-01）。
    pub(crate) fn load_filter_mmfilter_dialog(&mut self, ctx: &Context) {
        if let Some(path) = crate::platform::pick_file(
            crate::i18n::trc("FreeMind 过滤条件 (.mmfilter)"),
            &["mmfilter"],
        ) {
            self.load_filter_mmfilter_file(&path, ctx);
        }
    }

    /// UI：选择保存位置并导出当前过滤条件为 `.mmfilter`（V-01）。
    pub(crate) fn save_filter_mmfilter_dialog(&mut self, ctx: &Context) {
        let Some(path) = crate::platform::save_file(
            crate::i18n::trc("FreeMind 过滤条件 (.mmfilter)"),
            &["mmfilter"],
            "filter.mmfilter",
            None,
        ) else {
            return;
        };
        let path = if path.extension().is_none() {
            path.with_extension("mmfilter")
        } else {
            path
        };
        self.save_filter_mmfilter_file(&path, ctx);
    }

    /// 过滤生效时仅保留匹配节点中的选区；主选不在匹配中则改选其它匹配或清空。
    pub(in crate::app) fn retain_selection_in_filter_matches(&mut self) {
        let matched: HashSet<NodeId> = self.filter.matches.iter().copied().collect();
        self.multi_selected
            .retain(|id| matched.contains(id) && self.map.find(*id).is_some());
        if let Some(selected) = self.selected {
            if !matched.contains(&selected) {
                self.selected = self.multi_selected.first().copied();
            }
        }
        if self.selected.is_none() {
            self.selected = self.multi_selected.first().copied();
        }
        if let Some(selected) = self.selected {
            if !self.multi_selected.contains(&selected) {
                self.multi_selected.insert(0, selected);
            }
        }
        if self
            .selection_anchor
            .map(|id| !self.multi_selected.contains(&id))
            .unwrap_or(false)
        {
            self.selection_anchor = self.selected;
        }
    }

    /// 过滤视图刷新后移除被隐藏节点上的选区（T23）。
    pub(in crate::app) fn prune_hidden_selection(&mut self) {
        let visible: Vec<NodeId> = self
            .multi_selected
            .iter()
            .copied()
            .filter(|id| {
                self.map
                    .find(*id)
                    .map(|node| !node.filter_hidden)
                    .unwrap_or(false)
            })
            .collect();
        self.multi_selected = visible;
        if let Some(selected) = self.selected {
            if self
                .map
                .find(selected)
                .map(|node| node.filter_hidden)
                .unwrap_or(true)
            {
                self.selected = self.multi_selected.first().copied();
            }
        }
        if self.selected.is_none() {
            self.selected = self.multi_selected.first().copied();
        }
        if let Some(selected) = self.selected {
            if !self.multi_selected.contains(&selected) {
                self.multi_selected.insert(0, selected);
            }
        }
        if self
            .selection_anchor
            .map(|id| !self.multi_selected.contains(&id))
            .unwrap_or(false)
        {
            self.selection_anchor = self.selected;
        }
    }

    /// 重新计算过滤匹配与视图隐藏标记（仅视图状态，T23）。
    pub(in crate::app) fn reapply_filter_visibility(&mut self) {
        if self.filter.active && !self.filter.conditions.is_empty() {
            let now = Self::current_utc_millis();
            let matches = self.map.filter_matches_with_options(
                &self.filter.conditions,
                self.filter.logic,
                self.filter.negate,
                now,
                &self.filter.selection,
            );
            self.map.apply_filter_visibility_with_options(
                &matches,
                self.filter.show_descendants,
                self.filter.unfold_ancestors,
            );
            self.filter.matches = matches;
        } else {
            let _ = self.map.clear_filter_visibility();
            if self.filter.active {
                self.filter.active = false;
            }
            self.filter.matches.clear();
        }
    }

    /// 切换/新建文档时清理视图过滤状态（预设仍保留在偏好中；T23）。
    pub(in crate::app) fn reset_filter_state_for_document(&mut self) {
        let had_hidden = self.map.clear_filter_visibility();
        if had_hidden {
            // T23/T69：即使调用方未替换地图，清除隐藏标记也会改变可见集合与布局几何；
            // 推进地图版本使布局/增量布局、大纲行缓存与缩略图缓存一并失效。
            self.map_rev += 1;
        }
        self.filter.open = false;
        self.filter.active = false;
        self.filter.logic = FilterLogic::And;
        self.filter.conditions.clear();
        self.filter.matches.clear();
        self.filter.preset_name.clear();
        self.filter.negate = false;
        self.filter.show_descendants = false;
        self.filter.unfold_ancestors = false;
        self.filter.selection.clear();
    }

    /// 生成“全部替换”计划：只包含实际发生变化的字段，并统计会丢失格式的
    /// 富文本标题/备注（T02/T06）。在写入前完成全部计算，保证失败不部分执行。
    pub(in crate::app) fn plan_replace_all(
        &self,
        query: &str,
        replacement: &str,
        scope: SearchScope,
    ) -> ReplaceAllPlan {
        let mut plan = ReplaceAllPlan::default();
        self.map.for_each(|node| {
            let mut field = ReplaceFieldPlan::default();
            if matches!(scope, SearchScope::Title | SearchScope::Both) {
                let old = node_title_plain(node);
                let (new, count) = replace_ci_literal(&old, query, replacement, None);
                if count > 0 && new != old {
                    field.title = Some(new);
                    field.occurrences += count;
                    field.title_lossy = node
                        .rich_html
                        .as_deref()
                        .map(crate::rich::html_body_has_formatting)
                        .unwrap_or(false);
                }
            }
            if matches!(scope, SearchScope::Note | SearchScope::Both) {
                if let Some(old) = node.note.as_deref() {
                    let (new, count) = replace_ci_literal(old, query, replacement, None);
                    if count > 0 && new != old {
                        field.note = Some(new);
                        field.occurrences += count;
                        field.note_lossy = node
                            .note_html
                            .as_deref()
                            .map(crate::rich::html_body_has_formatting)
                            .unwrap_or(false);
                    }
                }
            }
            if field.occurrences == 0 {
                return;
            }
            if field.title_lossy {
                plan.lossy_titles += 1;
            }
            if field.note_lossy {
                plan.lossy_notes += 1;
            }
            plan.occurrences += field.occurrences;
            plan.changes.push((node.id, field));
        });
        plan
    }

    /// 单个替换：仅替换当前命中节点中按范围的第一处（T06）。
    /// 若该字段含富文本格式且未确认，则不修改任何内容并请求确认（T02）。
    /// 存在活动节点编辑或有待确认对话框时拒绝替换，避免覆盖未提交的编辑。
    pub(crate) fn replace_current(&mut self, ctx: &Context, allow_lossy: bool) {
        if !self.ensure_writable(ctx, crate::i18n::trc("替换文本")) {
            return;
        }
        if self.replace_advanced_disabled() {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                crate::i18n::trc("高级查找（正则/区分大小写/当前分支）启用时不能替换；请切回“整图 + 不区分大小写 + 字面量”后重试"),
            );
            return;
        }
        if self.replace_blocked() {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                crate::i18n::trc("请先完成当前编辑或关闭对话框，再执行替换"),
            );
            return;
        }
        let query = self.search.query.trim().to_string();
        if query.is_empty() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, crate::i18n::trc("查找内容为空，未替换任何内容"));
            return;
        }
        if self.search.matches.is_empty() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, crate::i18n::trc("没有可替换的匹配"));
            return;
        }
        let current = self.search.current.min(self.search.matches.len() - 1);
        let id = self.search.matches[current];
        let Some((title, note, title_lossy, note_lossy)) = self.map.find(id).map(|node| {
            (
                node_title_plain(node),
                node.note.clone(),
                node.rich_html
                    .as_deref()
                    .map(crate::rich::html_body_has_formatting)
                    .unwrap_or(false),
                node.note_html
                    .as_deref()
                    .map(crate::rich::html_body_has_formatting)
                    .unwrap_or(false),
            )
        }) else {
            self.refresh_search(false);
            self.search.confirm_lossy = false;
            self.set_status(ctx, crate::i18n::trc("当前匹配已不存在，请重试"));
            return;
        };
        let replacement = self.search.replace.clone();
        // 同一节点同时命中标题与备注时，按“标题优先”只替换第一处（T06）。
        let title_matches = matches!(self.search.scope, SearchScope::Title | SearchScope::Both)
            && !ci_match_ranges(&title, &query).is_empty();
        let note_matches = matches!(self.search.scope, SearchScope::Note | SearchScope::Both)
            && note
                .as_deref()
                .map(|n| !ci_match_ranges(n, &query).is_empty())
                .unwrap_or(false);
        enum TargetField {
            Title,
            Note,
        }
        let (field, new_text, lossy) = if title_matches {
            let (new, count) = replace_ci_literal(&title, &query, &replacement, Some(1));
            if new == title || count == 0 {
                self.search.confirm_lossy = false;
                self.set_status(ctx, crate::i18n::trc("替换文本与原文相同，未修改"));
                return;
            }
            (TargetField::Title, new, title_lossy)
        } else if note_matches {
            let old = note.unwrap_or_default();
            let (new, count) = replace_ci_literal(&old, &query, &replacement, Some(1));
            if new == old || count == 0 {
                self.search.confirm_lossy = false;
                self.set_status(ctx, crate::i18n::trc("替换文本与原文相同，未修改"));
                return;
            }
            (TargetField::Note, new, note_lossy)
        } else {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                crate::i18n::trc("当前匹配不在所选范围或已改变，请重试"),
            );
            return;
        };
        if lossy && !allow_lossy {
            self.search.confirm_lossy = true;
            self.set_status(
                ctx,
                crate::i18n::trc(crate::i18n::trc(
                    "当前命中含富文本格式，继续替换将只保留纯文本；再次点击替换按钮确认",
                )),
            );
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            match field {
                TargetField::Title => apply_title_replacement(node, new_text),
                TargetField::Note => apply_note_replacement(node, new_text),
            }
        }
        self.touch();
        self.search.confirm_lossy = false;
        self.refresh_search(self.search.open);
        let remaining = self.search.occurrences;
        self.set_status(
            ctx,
            if remaining > 0 {
                crate::ui_fmt!("已替换 1 处，剩余 {remaining} 处")
            } else {
                crate::i18n::trc("已替换 1 处，已无匹配").to_string()
            },
        );
    }

    /// 全部替换：替换当前范围内所有节点、所有字段的全部出现，一次撤销（T06）。
    /// 需要降级富文本标题/备注格式时先确认；未确认时不写入任何内容（T02）。
    pub(crate) fn replace_all(&mut self, ctx: &Context, allow_lossy: bool) {
        if !self.ensure_writable(ctx, crate::i18n::trc("全部替换")) {
            return;
        }
        if self.replace_advanced_disabled() {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                crate::i18n::trc("高级查找（正则/区分大小写/当前分支）启用时不能替换；请切回“整图 + 不区分大小写 + 字面量”后重试"),
            );
            return;
        }
        if self.replace_blocked() {
            self.search.confirm_lossy = false;
            self.set_status(
                ctx,
                crate::i18n::trc("请先完成当前编辑或关闭对话框，再执行替换"),
            );
            return;
        }
        let query = self.search.query.trim().to_string();
        if query.is_empty() {
            self.search.confirm_lossy = false;
            self.set_status(ctx, crate::i18n::trc("查找内容为空，未替换任何内容"));
            return;
        }
        let replacement = self.search.replace.clone();
        let plan = self.plan_replace_all(&query, &replacement, self.search.scope);
        if plan.occurrences == 0 {
            self.search.confirm_lossy = false;
            self.set_status(ctx, crate::i18n::trc("没有需要替换的命中，未修改"));
            return;
        }
        if !allow_lossy && (plan.lossy_titles > 0 || plan.lossy_notes > 0) {
            self.search.confirm_lossy = true;
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "有 {} 个富文本标题、{} 个带格式备注将在替换时只保留纯文本；再次点击「全部替换」确认",
                    plan.lossy_titles, plan.lossy_notes
                ),
            );
            return;
        }
        let nodes = plan.changes.len();
        let occurrences = plan.occurrences;
        self.push_undo();
        for (id, change) in plan.changes {
            if let Some(node) = self.map.find_mut(id) {
                if let Some(title) = change.title {
                    apply_title_replacement(node, title);
                }
                if let Some(note) = change.note {
                    apply_note_replacement(node, note);
                }
            }
        }
        self.touch();
        self.search.confirm_lossy = false;
        self.refresh_search(self.search.open);
        self.set_status(
            ctx,
            crate::ui_fmt!("已替换 {occurrences} 处（{nodes} 个节点）"),
        );
    }

    /// 批量替换是否应被当前活动编辑/对话框暂时阻止（T06）。
    pub(crate) fn replace_blocked(&self) -> bool {
        self.editing.is_some()
            || self.note_editor.is_some()
            || self.rich_editor.is_some()
            || self.note_panel.has_dirty_for(&self.map)
            || self.pending_save.is_some()
            || self.draft_recovery.is_some()
            || self.pending_conflict.is_some()
            || self.pending_keep_delete.is_some()
            || self.pending_merge.is_some()
            || self.history_view.is_some()
            || self.link_editor.is_some()
            || self.arrow_editor.is_some()
            || self.pending_link_open.is_some()
            || self.link_notice.is_some()
            || self.show_close_dialog
    }

    pub(crate) fn search_step(&mut self, forward: bool) {
        if self.search.matches.is_empty() {
            return;
        }
        let len = self.search.matches.len();
        self.search.current = if forward {
            (self.search.current + 1) % len
        } else {
            (self.search.current + len - 1) % len
        };
        let id = self.search.matches[self.search.current];
        self.search_jump_to(id);
        self.search.scroll_to_current = true;
    }

    /// 跳转到指定节点：自动展开其折叠祖先、选中并在下一帧居中显示。
    pub(crate) fn jump_to_node(&mut self, id: NodeId) {
        if self.map.find(id).is_none() {
            return;
        }
        if self.map.expand_ancestors(id) {
            self.map_rev += 1;
        }
        self.select_only(id);
        self.center_node_pending = Some(id);
    }
}
