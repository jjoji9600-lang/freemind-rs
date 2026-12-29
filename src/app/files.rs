//! 文件与持久化相关逻辑：文件操作、历史版本、定时草稿与后台异步任务。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 文件操作、导入、导出与定时草稿备份
    // -----------------------------------------------------------------------

    /// 备份/草稿目录：优先使用测试或自定义覆盖，默认系统临时目录下的 freemind-rs-backup。
    pub(in crate::app) fn backup_dir(&self) -> PathBuf {
        self.backup_root
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("freemind-rs-backup"))
    }

    /// 当前文档的草稿来源标记：未命名文档与已命名文件分开记录（T13）。
    pub(in crate::app) fn current_draft_source(&self) -> DraftSource {
        match &self.file_path {
            Some(p) => DraftSource::Named(p.clone()),
            None => DraftSource::Unnamed,
        }
    }

    /// T62：按当前偏好刷新布局样式（节点字号、折行宽度与布局模式），触发重排。
    pub(crate) fn refresh_style_from_prefs(&mut self) {
        let style = self.prefs.layout_style();
        self.style.mode = style.mode;
        self.style.root_font = style.root_font;
        self.style.level1_font = style.level1_font;
        self.style.node_font = style.node_font;
        self.style.max_text_w = style.max_text_w;
        self.style.map_theme = style.map_theme;
        self.style.custom_map_theme = style.custom_map_theme;
        self.layout_rev = self.layout_rev.wrapping_sub(1);
    }

    /// 新建/打开前自动备份当前未保存内容（避免误操作丢数据），返回备份路径。
    pub(crate) fn backup_current(&mut self, _ctx: &Context) -> Option<PathBuf> {
        if !self.dirty {
            return None;
        }
        // T22：备份草稿同样不得写入搜索的临时展开。
        let snapshot = self.map_snapshot_without_search_folds();
        let xml = mm::to_xml(&snapshot).ok()?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = self.backup_dir();
        std::fs::create_dir_all(&dir).ok()?;
        // 纳秒时间戳 + 冲突序号，保证短时间多次备份（如已命名/未命名文档连续切换）互不覆盖。
        let mut path = dir.join(format!("backup-{ts}.mm"));
        let mut seq = 1;
        while path.exists() {
            path = dir.join(format!("backup-{ts}-{seq}.mm"));
            seq += 1;
        }
        write_file_atomic(&path, xml.as_bytes()).ok()?;
        let source = self.current_draft_source();
        write_backup_meta(&path, &source);
        Some(path)
    }

    /// 定时静默刷新草稿备份（每 120 秒且有未保存改动时写一次，不打扰用户）。
    pub(in crate::app) fn tick_autosave(&mut self, ctx: &Context) {
        if !self.dirty || self.map_rev == self.last_autosave_rev {
            return;
        }
        let now = ctx.input(|i| i.time);
        // T62：草稿静默备份间隔可配置（默认 120 秒）。
        let interval = self.prefs.autosave_interval_secs.max(1) as f64;
        if now - self.last_autosave_time < interval {
            return;
        }
        self.last_autosave_time = now;
        self.last_autosave_rev = self.map_rev;
        // T22：自动草稿不应记录搜索的临时展开。
        let snapshot = self.map_snapshot_without_search_folds();
        if let Ok(xml) = mm::to_xml(&snapshot) {
            let dir = self.backup_dir();
            let path = dir.join("autosave.mm");
            if std::fs::create_dir_all(&dir).is_ok()
                && write_file_atomic(&path, xml.as_bytes()).is_ok()
            {
                write_backup_meta(&path, &self.current_draft_source());
            }
        }
    }

    /// 扫描备份目录，生成带来源、时间与预览的草稿列表（T13）。
    pub(crate) fn scan_drafts(&self) -> Vec<DraftEntry> {
        let dir = self.backup_dir();
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut entries = Vec::new();
        for item in rd.flatten() {
            let path = item.path();
            let is_mm = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_ascii_lowercase().ends_with(".mm"))
                .unwrap_or(false);
            if !is_mm {
                continue;
            }
            let modified = item
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            let source = read_backup_source(&path);
            let (hash, preview, nodes, valid) = match std::fs::read(&path) {
                Ok(bytes) => {
                    let hash = content_hash(&bytes);
                    match mm::parse(&bytes) {
                        Ok(map) => (hash, draft_preview(&map), map.total_nodes(), true),
                        Err(e) => (hash, crate::ui_fmt!("无法解析：{e}"), 0, false),
                    }
                }
                Err(e) => (
                    // 读取失败用路径哈希标识，仍可被“忽略”记住。
                    content_hash(path.to_string_lossy().as_bytes()),
                    crate::ui_fmt!("无法读取：{e}"),
                    0,
                    false,
                ),
            };
            entries.push(DraftEntry {
                path,
                source,
                modified,
                modified_label: format_system_time_utc(modified),
                preview,
                nodes,
                valid,
                hash,
            });
        }
        entries.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.path.cmp(&b.path))
        });
        entries
    }

    /// 记住这些草稿为已忽略（“忽略/稍后处理”后不再跨启动提醒；不删除备份文件）。
    pub(in crate::app) fn remember_ignored_drafts(&mut self, entries: &[DraftEntry]) {
        let mut changed = false;
        for entry in entries {
            if entry.hash != 0 && !self.prefs.ignored_drafts.contains(&entry.hash) {
                self.prefs.ignored_drafts.push(entry.hash);
                changed = true;
            }
        }
        if self.prefs.ignored_drafts.len() > 128 {
            let drop_n = self.prefs.ignored_drafts.len() - 128;
            self.prefs.ignored_drafts.drain(0..drop_n);
        }
        if changed && (!cfg!(test) || self.prefs.config_path_override.is_some()) {
            self.prefs.save();
        }
    }

    /// 清理某来源对应的自动草稿/备份文件（保存成功后调用；不触碰历史版本子目录）。
    pub(in crate::app) fn prune_drafts_for_source(&self, source: &DraftSource) {
        let dir = self.backup_dir();
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return;
        };
        for item in rd.flatten() {
            let path = item.path();
            if !path.is_file() {
                continue;
            }
            let is_mm = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("mm"))
                .unwrap_or(false);
            if !is_mm {
                continue;
            }
            if &read_backup_source(&path) == source {
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::remove_file(backup_meta_path(&path));
            }
        }
    }

    /// 正常退出时清空草稿备份：只有异常退出才会在下次启动提醒恢复草稿。
    pub(crate) fn clear_all_drafts(&self) {
        let dir = self.backup_dir();
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return;
        };
        for item in rd.flatten() {
            let path = item.path();
            if !path.is_file() {
                continue;
            }
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if name.ends_with(".mm") || name.ends_with(".meta") {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    // -----------------------------------------------------------------------
    // 历史版本（T14）：全 ID 快照、按 ID 对比、只清理本应用生成的过期版本、恢复单分支
    // -----------------------------------------------------------------------

    /// 列出属于指定来源、且带本应用 `kind=history` 元数据的快照（新→旧）。
    pub(in crate::app) fn history_entries_for_source(
        &self,
        source: &Path,
    ) -> Vec<(PathBuf, SystemTime)> {
        history_entries_for_source_at(self.backup_root.as_deref(), source)
    }

    /// 列出当前来源的历史版本；损坏文件仍列出但标记 `valid=false`（T14）。
    pub(crate) fn list_history_versions(&self, source: &Path) -> Vec<HistoryVersion> {
        self.history_entries_for_source(source)
            .into_iter()
            .map(|(path, modified)| {
                let (nodes, valid) = match std::fs::read(&path) {
                    Ok(bytes) => match mm::parse(&bytes) {
                        Ok(map) => (map.total_nodes(), true),
                        Err(_) => (0, false),
                    },
                    Err(_) => (0, false),
                };
                HistoryVersion {
                    path,
                    modified_label: format_system_time_utc(modified),
                    nodes,
                    valid,
                }
            })
            .collect()
    }

    /// 清理当前来源超出保留上限的本应用历史快照；不碰无 `kind=history` 元数据的文件。
    pub(in crate::app) fn prune_history_for_source(&self, source: &Path, limit: usize) -> usize {
        prune_history_for_source_at(self.backup_root.as_deref(), source, limit)
    }

    /// 用户修改保留上限后立即按当前来源清理一次（T14）。
    pub(crate) fn prune_current_history(&mut self) {
        if let Some(source) = self.file_path.clone() {
            let _ = self.prune_history_for_source(&source, self.prefs.history_limit);
        }
    }

    /// 为当前已命名文件写一个全 ID 历史快照；与最新版本内容相同则跳过（T14）。
    pub(crate) fn capture_history_version(&mut self) -> Option<PathBuf> {
        let source = self.file_path.clone()?;
        // T22：历史快照不记录搜索的临时展开。
        let snapshot = self.map_snapshot_without_search_folds();
        let backup_root = self.backup_root.clone();
        let path = capture_history_snapshot(
            &snapshot,
            &source,
            backup_root.as_deref(),
            self.prefs.history_limit,
        )?;
        self.last_history_rev = self.map_rev;
        Some(path)
    }

    /// 定时历史快照：有未保存修改且达到配置间隔时写一版（T14）。
    pub(in crate::app) fn tick_history(&mut self, ctx: &Context) {
        if !self.dirty || self.map_rev == self.last_history_rev || self.file_path.is_none() {
            return;
        }
        let now = ctx.input(|i| i.time);
        let interval = self.prefs.history_interval_secs.max(1) as f64;
        if now - self.last_history_time < interval {
            return;
        }
        self.last_history_time = now;
        self.last_history_rev = self.map_rev;
        let _ = self.capture_history_version();
    }

    /// 打开历史版本窗口（T14）；未命名文档也允许进入以查看配置说明。
    pub(crate) fn open_history_view(&mut self, _ctx: &Context) {
        let message = if self.file_path.is_none() {
            crate::i18n::trc("当前文档尚未保存到文件：历史快照仅对已命名文件启用，可先保存。")
                .to_string()
        } else {
            String::new()
        };
        self.reload_history_view(None, message);
    }

    /// 重新列出当前文件的历史版本，并计算选中版本相对当前文档的 ID 对比（T14）。
    pub(crate) fn reload_history_view(&mut self, keep_version: Option<&Path>, mut message: String) {
        let source = self.file_path.clone();
        let versions = source
            .as_ref()
            .map(|source| self.list_history_versions(source))
            .unwrap_or_default();
        let selected = keep_version
            .and_then(|path| versions.iter().position(|v| v.path == path))
            .unwrap_or(0)
            .min(versions.len().saturating_sub(1));
        let selected_version = versions.get(selected).cloned();
        let (diff_for, changes) = match selected_version {
            Some(version) if version.valid => match self.diff_history_version(&version.path) {
                Ok(changes) => (Some(version.path), changes),
                Err(e) => {
                    if message.is_empty() {
                        message = e;
                    }
                    (Some(version.path), Vec::new())
                }
            },
            Some(version) => {
                if message.is_empty() {
                    message = crate::i18n::trc("该历史版本无法解析，未计算对比").to_string();
                }
                (Some(version.path), Vec::new())
            }
            None => (None, Vec::new()),
        };
        self.history_view = Some(HistoryView {
            source,
            versions,
            selected,
            changes,
            diff_for,
            selected_change: None,
            message,
            diff_map_rev: self.map_rev,
        });
    }

    /// 选择某个历史版本并重算对比（T14）。
    pub(crate) fn select_history_version(&mut self, index: usize) {
        let Some(version) = self
            .history_view
            .as_ref()
            .and_then(|view| view.versions.get(index))
            .cloned()
        else {
            return;
        };
        let result = if version.valid {
            self.diff_history_version(&version.path)
        } else {
            Err(crate::i18n::trc("该历史版本无法解析，未计算对比").to_string())
        };
        if let Some(view) = self.history_view.as_mut() {
            view.selected = index;
            view.selected_change = None;
            view.diff_for = Some(version.path);
            match result {
                Ok(changes) => {
                    view.changes = changes;
                    view.message.clear();
                }
                Err(e) => {
                    view.changes = Vec::new();
                    view.message = e;
                }
            }
            view.diff_map_rev = self.map_rev;
        }
    }

    /// 当前文档变化后刷新历史窗口中的对比（保持选中版本，T14）。
    pub(crate) fn refresh_history_diff_if_stale(&mut self) {
        let Some(view) = self.history_view.as_ref() else {
            return;
        };
        if view.diff_map_rev == self.map_rev {
            return;
        }
        let Some(path) = view.diff_for.clone() else {
            if let Some(view) = self.history_view.as_mut() {
                view.diff_map_rev = self.map_rev;
            }
            return;
        };
        let result = self.diff_history_version(&path);
        if let Some(view) = self.history_view.as_mut() {
            match result {
                Ok(changes) => {
                    view.changes = changes;
                    view.message.clear();
                }
                Err(e) => {
                    view.changes = Vec::new();
                    view.message = e;
                }
            }
            view.selected_change = None;
            view.diff_map_rev = self.map_rev;
        }
    }

    /// 按稳定 ID 对比历史版本与当前文档（T14）。
    pub(crate) fn diff_history_version(
        &self,
        version_path: &Path,
    ) -> Result<Vec<HistoryChange>, String> {
        let bytes =
            std::fs::read(version_path).map_err(|e| crate::ui_fmt!("读取历史版本失败：{e}"))?;
        let old_map = mm::parse(&bytes).map_err(|e| crate::ui_fmt!("解析历史版本失败：{e}"))?;
        let old_ids = mm::all_ids(&old_map);
        let new_ids = mm::all_ids(&self.map);
        let old_nodes = collect_history_nodes(&old_map, &old_ids);
        let new_nodes = collect_history_nodes(&self.map, &new_ids);
        let old_root_id = old_ids.get(&old_map.root.id).cloned().unwrap_or_default();
        let new_root_id = new_ids.get(&self.map.root.id).cloned().unwrap_or_default();
        Ok(diff_history_changes(
            &old_nodes,
            &new_nodes,
            &old_root_id,
            &new_root_id,
        ))
    }

    /// 从历史版本恢复单分支（含子树、旧位置与相对顺序；T14）。
    ///
    /// 只恢复该节点及其子树；根节点不支持。恢复前校验稳定 ID 冲突；恢复后重映射
    /// 新旧子树的箭头引用，并推入一条撤销记录。
    pub(crate) fn restore_history_branch(
        &mut self,
        version_path: &Path,
        id: &str,
        ctx: &Context,
    ) -> Result<(), String> {
        if !self.ensure_writable(ctx, crate::i18n::trc("恢复历史分支")) {
            return Err(crate::i18n::trc("只读模式：已禁止恢复历史分支").to_string());
        }
        let bytes =
            std::fs::read(version_path).map_err(|e| crate::ui_fmt!("读取历史版本失败：{e}"))?;
        let old_map = mm::parse(&bytes).map_err(|e| crate::ui_fmt!("解析历史版本失败：{e}"))?;
        let old_ids = mm::all_ids(&old_map);
        let old_runtime = old_ids
            .iter()
            .find_map(|(runtime, file_id)| (file_id == id).then_some(*runtime))
            .ok_or_else(|| crate::i18n::trc("历史版本中没有该节点").to_string())?;
        if old_runtime == old_map.root.id {
            return Err(crate::i18n::trc("根节点（整图）不支持按分支恢复").to_string());
        }
        let old_node = old_map
            .find(old_runtime)
            .ok_or_else(|| crate::i18n::trc("历史版本节点不存在").to_string())?;
        let old_parent_runtime = old_map
            .parent_of(old_runtime)
            .ok_or_else(|| crate::i18n::trc("根节点不支持按分支恢复").to_string())?;
        let old_parent_id = old_ids
            .get(&old_parent_runtime)
            .cloned()
            .ok_or_else(|| crate::i18n::trc("历史版本旧父节点没有稳定 ID").to_string())?;
        let old_index = old_map
            .index_of(old_parent_runtime, old_runtime)
            .unwrap_or(0);
        let old_subtree_ids: Vec<String> = collect_subtree_ids(old_node)
            .into_iter()
            .filter_map(|runtime| old_ids.get(&runtime).cloned())
            .collect();

        let current_ids = mm::all_ids(&self.map);
        let current_runtime_by_id = reverse_node_ids(&current_ids);
        let target_current = current_runtime_by_id.get(id).copied();
        if let Some(target) = target_current {
            if target == self.map.root.id {
                return Err(crate::i18n::trc("根节点（整图）不支持按分支恢复").to_string());
            }
        }
        let mut removed_set: HashSet<NodeId> = HashSet::new();
        if let Some(target) = target_current {
            if let Some(node) = self.map.find(target) {
                removed_set.extend(collect_subtree_ids(node));
            }
        }
        let current_outside_ids: Vec<String> = current_ids
            .iter()
            .filter(|(runtime, _)| !removed_set.contains(runtime))
            .map(|(_, file_id)| file_id.clone())
            .collect();
        let collisions: Vec<String> = old_subtree_ids
            .iter()
            .filter(|file_id| current_outside_ids.contains(file_id))
            .cloned()
            .collect();
        if !collisions.is_empty() {
            let shown = collisions
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join("、");
            return Err(crate::ui_fmt!(
                "恢复冲突：ID {} 在当前文档的其他分支中仍被使用，已取消恢复",
                shown
            ));
        }
        let Some(old_parent_current) = current_runtime_by_id.get(&old_parent_id).copied() else {
            return Err(
                crate::i18n::trc("旧父节点在当前文档中不存在，无法只恢复该分支").to_string(),
            );
        };
        if removed_set.contains(&old_parent_current) {
            return Err(crate::i18n::trc("旧父节点位于将被替换的子树内，无法安全恢复").to_string());
        }

        // 预校验通过后再分配运行期 ID 并修改地图
        let mut old_to_new: HashMap<NodeId, NodeId> = HashMap::new();
        let restored = clone_history_subtree(&mut self.map, old_node, &mut old_to_new);
        let new_root = restored.id;
        self.push_undo();
        if let Some(target) = target_current {
            if let Some(parent) = self.map.parent_of(target) {
                if let Some(parent_node) = self.map.find_mut(parent) {
                    if let Some(pos) = parent_node.children.iter().position(|c| c.id == target) {
                        parent_node.children.remove(pos);
                    }
                }
            }
        }
        let inserted = match self.map.find_mut(old_parent_current) {
            Some(parent) => {
                let idx = old_index.min(parent.children.len());
                parent.children.insert(idx, restored);
                parent.folded = false;
                true
            }
            None => false,
        };
        if !inserted {
            // 预校验已保证旧父节点存在；仍保留回滚兜底
            if let Some(previous) = self.undo.pop() {
                self.map = previous;
            }
            return Err(crate::i18n::trc("旧父节点在当前文档中不存在，已取消恢复").to_string());
        }

        let post_ids = mm::all_ids(&self.map);
        let post_runtime_by_id = reverse_node_ids(&post_ids);
        if let Some(node) = self.map.find_mut(new_root) {
            remap_restored_arrowlinks(node, &old_to_new, &old_ids, &post_runtime_by_id);
        }
        if !removed_set.is_empty() {
            remap_outside_arrowlinks(
                &mut self.map.root,
                new_root,
                &removed_set,
                &current_ids,
                &post_runtime_by_id,
            );
        }
        self.map.resolve_arrowlinks();
        self.map.expand_ancestors(new_root);
        self.touch();
        self.select_only(new_root);
        self.ensure_visible_pending = Some(new_root);
        self.set_status(
            ctx,
            crate::ui_fmt!("已恢复历史分支：{}（可撤销）", old_node.text),
        );
        Ok(())
    }

    /// 启动时扫描一次备份目录；有未忽略草稿时显示非模态提醒（不直接弹恢复窗口，T13）。
    pub(crate) fn check_startup_drafts(&mut self) {
        if self.drafts_scanned {
            return;
        }
        self.drafts_scanned = true;
        let entries: Vec<DraftEntry> = self
            .scan_drafts()
            .into_iter()
            .filter(|e| !self.prefs.ignored_drafts.contains(&e.hash))
            .collect();
        self.draft_recovery = None;
        self.draft_notice = if entries.is_empty() {
            None
        } else {
            Some(DraftNotice { entries })
        };
    }

    /// 手动重新扫描备份目录并打开草稿恢复窗口；没有可恢复草稿时返回 false（T13）。
    pub(crate) fn reopen_draft_recovery(&mut self) -> bool {
        let entries = self.scan_drafts();
        self.draft_notice = None;
        if entries.is_empty() {
            self.draft_recovery = None;
            return false;
        }
        // 默认选中第一个可恢复条目；若全部损坏则选第一个，由用户决定稍后处理。
        let selected = entries.iter().position(|e| e.valid).unwrap_or(0);
        self.draft_recovery = Some(DraftRecovery {
            entries,
            selected,
            message: String::new(),
        });
        true
    }

    /// 点击启动草稿提醒中的“查看”：把提醒中的条目直接打开为恢复窗口。
    pub(crate) fn open_draft_notice(&mut self) -> bool {
        let Some(notice) = self.draft_notice.take() else {
            return false;
        };
        let entries = notice.entries;
        if entries.is_empty() {
            return false;
        }
        let selected = entries.iter().position(|e| e.valid).unwrap_or(0);
        self.draft_recovery = Some(DraftRecovery {
            entries,
            selected,
            message: String::new(),
        });
        true
    }

    /// 忽略当前启动草稿提醒：记住内容哈希，后续启动不再提醒；不删除备份文件。
    pub(crate) fn ignore_draft_notice(&mut self) {
        let Some(notice) = self.draft_notice.take() else {
            return;
        };
        self.remember_ignored_drafts(&notice.entries);
    }

    /// 稍后处理/关闭草稿恢复窗口：记住本批草稿为已忽略（下次启动不再重复提醒），但不删除备份文件（T13）。
    pub(crate) fn dismiss_draft_recovery(&mut self) {
        if let Some(rec) = self.draft_recovery.take() {
            self.remember_ignored_drafts(&rec.entries);
        }
    }

    /// 恢复失败：在窗口和状态栏提示，保留草稿窗口与备份文件。
    pub(in crate::app) fn draft_fail(&mut self, ctx: &Context, msg: String) {
        if let Some(r) = self.draft_recovery.as_mut() {
            r.message = msg.clone();
        }
        self.set_status(ctx, msg);
    }

    /// 将草稿按“副本”恢复到当前文档（T13）。
    ///
    /// - 不写入或覆盖任何原文件；恢复后的文档没有文件路径且标记为未保存，需用户另存；
    /// - 不删除备份文件；
    /// - 当前文档有未保存修改时先另存一份备份，备份失败则取消恢复；
    /// - 备份损坏或消失时拒绝恢复并保留原文档。
    pub(crate) fn restore_draft(&mut self, index: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("恢复草稿")) {
            return false;
        }
        // T52：恢复草稿会替换当前文档，先丢弃待确认的导入对话框，避免确认后落到新文档。
        self.clear_import_dialogs(ctx);
        let Some(entry) = self
            .draft_recovery
            .as_ref()
            .and_then(|r| r.entries.get(index))
            .cloned()
        else {
            return false;
        };
        let bytes = match std::fs::read(&entry.path) {
            Ok(b) => b,
            Err(e) => {
                self.draft_fail(ctx, crate::ui_fmt!("无法读取草稿：{e}；备份文件保留"));
                return false;
            }
        };
        let map = match mm::parse(&bytes) {
            Ok(m) => m,
            Err(e) => {
                self.draft_fail(ctx, crate::ui_fmt!("草稿无法解析：{e}；备份文件保留"));
                return false;
            }
        };
        // 先保住当前未保存工作；备份失败则不用草稿覆盖当前文档。
        let safety_backup = if self.dirty {
            match self.backup_current(ctx) {
                Some(p) => Some(p),
                None => {
                    self.draft_fail(
                        ctx,
                        crate::i18n::trc(crate::i18n::trc(
                            "当前文档有未保存修改且无法备份，已取消恢复；请先保存当前文档",
                        ))
                        .to_string(),
                    );
                    return false;
                }
            }
        } else {
            None
        };
        self.reset_transient_state();
        self.map = map;
        self.map_rev += 1;
        self.time_baseline = self.map.clone();
        self.undo.clear();
        self.redo.clear();
        self.select_only(self.map.root.id);
        self.file_path = None;
        self.dirty = true;
        self.fit_pending = true;
        self.draft_recovery = None;
        self.drafts_scanned = true;
        let mut msg = crate::ui_fmt!(
            "已按副本恢复草稿（{}）；原文件与备份均未改动，请另存为新文件",
            entry.source_label()
        );
        if let Some(p) = safety_backup {
            msg.push_str(&crate::ui_fmt!(
                "；恢复前的未保存修改已备份到 {}",
                p.display()
            ));
        }
        self.set_status(ctx, msg);
        true
    }

    pub(crate) fn action_new(&mut self, ctx: &Context) {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        self.clear_import_dialogs(ctx);
        // T25：当前就是空白未命名标签页时直接复用（保持“新建即清空”的单文档体验）；
        // 否则新开一个标签页，原文档保留在原标签页中，不会被覆盖。
        if self.current_tab_is_pristine_blank() {
            self.reset_transient_state();
            self.map = MindMap::blank();
            self.time_baseline = self.map.clone();
            self.undo.clear();
            self.redo.clear();
            self.select_only(self.map.root.id);
            self.file_path = None;
            self.dirty = false;
            self.map_rev += 1;
            self.fit_pending = true;
            self.fit_animate = false;
            self.set_status(ctx, crate::i18n::trc("已新建思维导图"));
        } else {
            if self.editing.is_some() {
                self.commit_edit(ctx);
            }
            self.append_fresh_tab(false);
            self.set_status(ctx, crate::i18n::trc("已新建思维导图（新标签页）"));
        }
        self.tabs.session_dirty = true;
    }

    /// 打开内置入门引导导图（带快速上手提示节点；保留原有文档在其它标签页）。
    pub(crate) fn action_open_welcome(&mut self, ctx: &Context) {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        self.clear_import_dialogs(ctx);
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        if !self.current_tab_is_pristine_blank() {
            self.append_fresh_tab(false);
        }
        self.reset_transient_state();
        self.map = MindMap::new();
        self.time_baseline = self.map.clone();
        self.undo.clear();
        self.redo.clear();
        self.select_only(self.map.root.id);
        self.file_path = None;
        self.dirty = false;
        self.map_rev = self.map_rev.wrapping_add(1);
        self.fit_pending = true;
        self.fit_animate = false;
        self.cached_title.clear();
        self.set_status(ctx, crate::i18n::trc("已打开入门引导导图"));
        self.tabs.session_dirty = true;
    }

    /// 从内置内容模板新建文档副本（T34：会议 / 项目 / 学习 / SWOT）。
    ///
    /// 模板本身是只读定义，每次构建全新导图；用户编辑的是副本，不会改动模板。
    /// 复用空白未命名标签页或新开标签页，保留其它标签页及其未保存修改；新文档未保存
    /// （无路径、脏标记为 true），不会写入任何模板文件。
    pub(crate) fn action_new_from_template(&mut self, kind: TemplateKind, ctx: &Context) {
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        self.clear_import_dialogs(ctx);
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        if !self.current_tab_is_pristine_blank() {
            self.append_fresh_tab(false);
        }
        self.reset_transient_state();
        self.map = templates::build(kind);
        self.time_baseline = self.map.clone();
        self.undo.clear();
        self.redo.clear();
        self.select_only(self.map.root.id);
        self.file_path = None;
        // 模板内容尚未保存到文件，标记为未保存，关闭时会提示保存以免内容丢失。
        self.dirty = true;
        self.map_rev = self.map_rev.wrapping_add(1);
        self.fit_pending = true;
        self.cached_title.clear();
        self.set_status(
            ctx,
            crate::ui_fmt!("已从模板新建：{}（副本未保存，可另存为 .mm）", kind.label()),
        );
        self.tabs.session_dirty = true;
    }

    // -----------------------------------------------------------------------
    // T70：后台异步任务（打开 / 保存 / 导出）、取消与文档代际校验
    // -----------------------------------------------------------------------

    /// 当前活动标签页的稳定 uid（T25 文档身份）。
    pub(in crate::app) fn current_tab_uid(&self) -> u64 {
        self.tabs.entries[self.tabs.active].uid
    }

    /// 按稳定 uid 查找标签页索引；标签页关闭后返回 None。
    pub(in crate::app) fn tab_index_by_uid(&self, uid: u64) -> Option<usize> {
        self.tabs.entries.iter().position(|entry| entry.uid == uid)
    }

    /// 处理所有已完成的后台任务（每帧在 `update` 开头调用一次）。
    ///
    /// 每个结果都会核对“标签页仍存在 + 内容版本未变 + 任务未被取消”，
    /// 过期或不匹配的结果只丢弃，绝不写入其它文档或已关闭的文档。
    pub(crate) fn poll_async_tasks(&mut self, ctx: &Context) {
        // T73：先同步线程本地界面语言（与界面渲染一致），后台任务的回传提示按当前语言翻译。
        let _ = self.ui_lang();
        let finished = self.async_tasks.take_finished();
        for job in finished {
            let FinishedJob {
                kind,
                tab_uid,
                map_rev,
                output,
                ..
            } = job;
            match output {
                JobOutput::Open(result) => {
                    self.finish_async_open(tab_uid, &kind, map_rev, result, ctx)
                }
                JobOutput::Save(result) => {
                    self.finish_async_save(tab_uid, &kind, map_rev, result, ctx)
                }
                JobOutput::Export(result) => self.finish_async_export(tab_uid, &kind, result, ctx),
                JobOutput::Print(result) => self.finish_async_print(tab_uid, &kind, result, ctx),
            }
        }
    }

    /// T70/T73：把后台任务返回的中文提示/错误按当前界面语言翻译（未登记模板时回退中文原文）。
    pub(in crate::app) fn async_message(&self, msg: &str) -> String {
        crate::i18n::translate(self.ui_lang(), msg)
    }

    /// 处理异步打开结果：只写回发起任务的标签页；标签页关闭或内容已变化时丢弃。
    pub(in crate::app) fn finish_async_open(
        &mut self,
        tab_uid: u64,
        kind: &JobKind,
        map_rev: u64,
        result: Result<OpenedPayload, String>,
        ctx: &Context,
    ) {
        let JobKind::Open {
            path,
            created_tab,
            prev_tab_uid,
        } = kind.clone()
        else {
            return;
        };
        let Some(idx) = self.tab_index_by_uid(tab_uid) else {
            // 标签页已关闭：结果直接丢弃，不写状态栏，避免干扰当前文档。
            return;
        };
        let current_rev = if idx == self.tabs.active {
            self.map_rev
        } else {
            self.tabs.entries[idx].doc.map_rev
        };
        if current_rev != map_rev {
            // 打开期间该标签页被编辑或被替换：保留用户内容，丢弃旧打开结果。
            if idx == self.tabs.active {
                self.set_status(
                    ctx,
                    crate::ui_fmt!(
                        "打开 {} 的结果已过期（标签页内容已变化），已丢弃，未覆盖当前文档",
                        path.display()
                    ),
                );
            }
            return;
        }
        match result {
            Ok(payload) => {
                let is_active = idx == self.tabs.active;
                let other_instance;
                if is_active {
                    // 活动标签页：与同步 load_file 成功路径保持完全一致。
                    self.reset_transient_state();
                    self.map = *payload.map;
                    self.map_rev += 1;
                    self.time_baseline = self.map.clone();
                    self.undo.clear();
                    self.redo.clear();
                    self.select_only(self.map.root.id);
                    self.file_path = Some(path.clone());
                    self.dirty = false;
                    self.fit_pending = true;
                    // T12：记录磁盘内容基线并获取跨实例编辑锁
                    self.remember_disk_state_hash(&path, payload.hash);
                    other_instance = self.other_instance;
                } else {
                    // 非活动标签页：只改写发起打开的那个标签页条目（用户可能已切到别的标签页）。
                    // 用全新文档状态替换空白标签页，避免旧搜索/过滤/编辑器瞬态残留。
                    let mut doc = Document::fresh();
                    doc.map = *payload.map;
                    doc.map_rev = doc.map_rev.wrapping_add(1);
                    doc.cached_total_nodes = doc.map.total_nodes();
                    doc.cached_visible_nodes = doc.map.visible_nodes();
                    doc.time_baseline = doc.map.clone();
                    doc.undo.clear();
                    doc.redo.clear();
                    let root = doc.map.root.id;
                    doc.selected = Some(root);
                    doc.multi_selected = vec![root];
                    doc.selection_anchor = Some(root);
                    doc.file_path = Some(path.clone());
                    doc.dirty = false;
                    doc.fit_pending = true;
                    doc.disk_state = Some(DiskState {
                        path: path.clone(),
                        hash: payload.hash,
                    });
                    acquire_lock_at(
                        &mut doc.doc_lock,
                        &mut doc.other_instance,
                        self.backup_root.as_deref(),
                        &path,
                    );
                    other_instance = doc.other_instance;
                    self.tabs.entries[idx].doc = doc;
                }
                self.prefs.record_recent(&path);
                self.tabs.session_dirty = true;
                let msg = if other_instance {
                    crate::ui_fmt!(
                        "已打开 {}（另一实例正在编辑；保存时将提示冲突）",
                        path.display()
                    )
                } else {
                    crate::ui_fmt!("已打开 {}", path.display())
                };
                let msg = if is_active {
                    self.with_clone_compat_warning(msg)
                } else {
                    msg
                };
                self.set_status(ctx, msg);
            }
            Err(e) => {
                if created_tab && idx == self.tabs.active && self.current_tab_is_pristine_blank() {
                    // 本次新建的空白标签页加载失败且仍未被使用：关闭它并回到原标签页。
                    let fallback = prev_tab_uid
                        .and_then(|uid| self.tab_index_by_uid(uid))
                        .unwrap_or_else(|| idx.saturating_sub(1));
                    self.drop_fresh_active_tab(fallback);
                }
                let msg = self.async_message(&e);
                self.set_status(ctx, msg.clone());
                self.toast(ctx, ToastKind::Error, msg);
            }
        }
    }

    /// 处理异步保存结果：只更新发起保存的标签页；文档被替换或关闭时丢弃。
    pub(in crate::app) fn finish_async_save(
        &mut self,
        tab_uid: u64,
        kind: &JobKind,
        map_rev: u64,
        result: Result<SavedPayload, String>,
        ctx: &Context,
    ) {
        let JobKind::Save { path } = kind.clone() else {
            return;
        };
        let Some(idx) = self.tab_index_by_uid(tab_uid) else {
            // 标签页已关闭：不更新任何文档状态（文件可能已按快照写出，但绝不写回关闭的文档）。
            return;
        };
        let is_active = idx == self.tabs.active;
        // 文档在保存期间被另存/打开替换到别的路径时，本次结果属于旧路径，不能覆盖新文档的磁盘基线。
        let current_path = if is_active {
            self.file_path.clone()
        } else {
            self.tabs.entries[idx].doc.file_path.clone()
        };
        let same_path = current_path
            .as_deref()
            .map(|p| paths_same(p, &path))
            .unwrap_or(false);
        match result {
            Ok(saved) => {
                if !same_path {
                    return;
                }
                if is_active {
                    self.remember_disk_state_hash(&path, saved.hash);
                    if self.map_rev == map_rev {
                        self.dirty = false;
                        self.map.clear_save_risks();
                        // T41：保存时迁移资源/改写相对路径不代表用户编辑，同步时间基线。
                        self.time_baseline = self.map.clone();
                        self.last_history_rev = self.map_rev;
                        let msg = crate::ui_fmt!("已保存 {}", path.display());
                        self.set_status(ctx, msg.clone());
                        self.toast(ctx, ToastKind::Success, msg);
                        self.prune_drafts_for_source(&DraftSource::Named(path.clone()));
                    } else {
                        let msg = crate::ui_fmt!(
                            "已写入 {}，但保存期间文档又有修改，仍为未保存状态；请再次保存",
                            path.display()
                        );
                        self.set_status(ctx, msg.clone());
                        self.toast(ctx, ToastKind::Info, msg);
                    }
                } else {
                    let backup_root = self.backup_root.clone();
                    let doc = &mut self.tabs.entries[idx].doc;
                    doc.disk_state = Some(DiskState {
                        path: path.clone(),
                        hash: saved.hash,
                    });
                    acquire_lock_at(
                        &mut doc.doc_lock,
                        &mut doc.other_instance,
                        backup_root.as_deref(),
                        &path,
                    );
                    if doc.map_rev == map_rev {
                        doc.dirty = false;
                        doc.map.clear_save_risks();
                        doc.time_baseline = doc.map.clone();
                        doc.last_history_rev = doc.map_rev;
                    }
                }
            }
            Err(e) => {
                if is_active && same_path {
                    let msg = self.async_message(&e);
                    self.set_status(ctx, msg.clone());
                    self.toast(ctx, ToastKind::Error, msg);
                }
            }
        }
    }

    /// 处理异步导出结果：导出文件是独立输出，不修改任何文档；
    /// 标签页关闭或已不是活动标签页时不写状态栏，避免旧任务消息落到新文档上。
    pub(in crate::app) fn finish_async_export(
        &mut self,
        tab_uid: u64,
        kind: &JobKind,
        result: Result<(), String>,
        ctx: &Context,
    ) {
        let success_msg = match kind {
            JobKind::Export { path } => crate::ui_fmt!("已导出 {}", path.display()),
            JobKind::ExportBranch { path } => {
                crate::ui_fmt!("已另存分支：{}（当前文档未改动）", path.display())
            }
            _ => return,
        };
        let Some(idx) = self.tab_index_by_uid(tab_uid) else {
            return;
        };
        if idx != self.tabs.active {
            return;
        }
        match result {
            Ok(()) => {
                self.set_status(ctx, success_msg.clone());
                self.toast(ctx, ToastKind::Success, success_msg);
            }
            Err(e) => {
                let msg = self.async_message(&e);
                self.set_status(ctx, msg.clone());
                self.toast(ctx, ToastKind::Error, msg);
            }
        }
    }

    /// 处理异步打印结果（T60）：成功时按目标（文件/设备）与页数提示，失败时显示原因。
    ///
    /// 打印只产生独立输出，不修改任何文档；标签页关闭或已不是活动标签页时不写状态栏。
    pub(in crate::app) fn finish_async_print(
        &mut self,
        tab_uid: u64,
        kind: &JobKind,
        result: Result<crate::print::PrintJobOutcome, String>,
        ctx: &Context,
    ) {
        if !kind.is_print() {
            return;
        }
        let Some(idx) = self.tab_index_by_uid(tab_uid) else {
            return;
        };
        if idx != self.tabs.active {
            return;
        }
        match result {
            Ok(outcome) => {
                let msg = if let Some(path) = outcome.path {
                    crate::ui_fmt!("打印文件已写出：{}（{} 页）", path.display(), outcome.pages)
                } else {
                    crate::ui_fmt!(
                        "已发送到打印机：{}（{} 页）",
                        outcome.device.unwrap_or_default(),
                        outcome.pages
                    )
                };
                self.set_status(ctx, msg.clone());
                self.toast(ctx, ToastKind::Success, msg);
            }
            Err(e) => {
                let msg = self.async_message(&e);
                self.set_status(ctx, msg.clone());
                self.toast(ctx, ToastKind::Error, msg);
            }
        }
    }

    /// T70：后台异步打开 `.mm` 文件（UI 入口使用）。
    ///
    /// 只把“读取 + 解析”放到工作线程；标签页复用/新建与失败回退仍遵循 T25 规则：
    /// - 空白未命名标签页就地打开，否则追加新标签页并把原文档留在原标签页；
    /// - 任务完成时若目标标签页已关闭、或内容版本已变化（用户编辑/重新打开），结果丢弃；
    /// - 用户切到别的标签页时，结果仍写回**发起打开的标签页**，绝不写入当前活动的新文档。
    /// - OPML/Markdown 打开依赖导入语义（T52/T54 不受影响），仍走同步 `open_path_with_backup`。
    pub(crate) fn open_path_async(&mut self, path: &Path, ctx: &Context) {
        self.clear_import_dialogs(ctx);
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        // T12/T25：同路径已在标签页中打开时切换过去，不重复加载。
        if let Some(idx) = self.find_tab_by_path(path) {
            if idx != self.tabs.active {
                self.switch_tab(idx, ctx);
            }
            self.set_status(
                ctx,
                crate::ui_fmt!("{} 已打开，沿用当前文档", path.display()),
            );
            return;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if matches!(ext.as_str(), "opml" | "md" | "markdown") {
            // 大纲导入有独立语义（T52/T54），保持同步路径不变。
            self.open_path_with_backup(path, ctx);
            return;
        }
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        let backup = self.backup_current(ctx);
        let reuse = self.current_tab_is_pristine_blank();
        let prev_uid = if reuse {
            None
        } else {
            Some(self.current_tab_uid())
        };
        if !reuse {
            self.append_fresh_tab(false);
        }
        let uid = self.current_tab_uid();
        let map_rev = self.map_rev;
        // 同一标签页重新发起打开：取消旧的打开任务（旧结果不再处理）。
        self.async_tasks
            .cancel_kind_for_tab(uid, |kind| kind.is_open());
        let repaint_ctx = ctx.clone();
        let worker_path = path.to_path_buf();
        self.async_tasks.spawn(
            JobKind::Open {
                path: path.to_path_buf(),
                created_tab: !reuse,
                prev_tab_uid: prev_uid,
            },
            uid,
            map_rev,
            move || repaint_ctx.request_repaint(),
            move |cancel| {
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Open(Err("打开任务已取消".to_string()));
                }
                match std::fs::read(&worker_path) {
                    Ok(bytes) => {
                        // 解析在后台线程进行；解析前再检查一次取消标记。
                        if cancel.load(Ordering::SeqCst) {
                            return JobOutput::Open(Err("打开任务已取消".to_string()));
                        }
                        match mm::parse(&bytes) {
                            Ok(map) => {
                                // 文件内容指纹在后台计算，UI 线程不再重复哈希大文件。
                                JobOutput::Open(Ok(OpenedPayload {
                                    map: Box::new(map),
                                    hash: content_hash(&bytes),
                                }))
                            }
                            Err(e) => {
                                JobOutput::Open(Err(format!("不是有效的 FreeMind 文件：{e}")))
                            }
                        }
                    }
                    Err(e) => JobOutput::Open(Err(format!("读取文件失败：{e}"))),
                }
            },
        );
        let mut msg = crate::ui_fmt!("正在打开 {} …", path.display());
        if let Some(p) = backup {
            msg.push_str(&crate::ui_fmt!("（旧内容备份到 {}）", p.display()));
        }
        self.set_status(ctx, msg);
    }

    /// T70：异步保存是否可用——只对“已命名且保存到当前路径、无需资源迁移”的文档启用。
    ///
    /// 暂存图片（T29/T31）、备注草稿/编辑器中的待迁移图片仍走同步 `write_file`，
    /// 保留其资源迁移与失败回滚语义；保存风险/冲突确认也仍由同步流程处理。
    pub(in crate::app) fn async_save_eligible(&self, path: &Path) -> bool {
        let Some(current) = self.file_path.as_deref() else {
            return false;
        };
        if !paths_same(current, path) {
            return false;
        }
        if self.pending_save.is_some() || self.pending_conflict.is_some() {
            return false;
        }
        !self.has_pending_save_resources()
    }

    /// 当前文档是否包含需要同步保存流程处理/报告的资源：
    /// 暂存图片（含富文本编辑器、备注面板草稿、图片查看器），以及暂存或缺失/非法的自定义图标（T37）。
    pub(in crate::app) fn has_pending_save_resources(&self) -> bool {
        if crate::media::collect_image_srcs(&self.map)
            .iter()
            .any(|src| crate::media::is_pending_image(src))
        {
            return true;
        }
        let html_has_pending = |html: &str| {
            crate::media::html_image_srcs(html)
                .iter()
                .any(|src| crate::media::is_pending_image(src))
        };
        if self
            .rich_editor
            .as_ref()
            .map(|e| html_has_pending(&e.html))
            .unwrap_or(false)
        {
            return true;
        }
        if self
            .image_viewer
            .as_ref()
            .map(|v| crate::media::is_pending_image(&v.src))
            .unwrap_or(false)
        {
            return true;
        }
        if self
            .note_panel
            .drafts
            .values()
            .any(|draft| html_has_pending(&draft.html))
        {
            return true;
        }
        // T37：暂存自定义图标、缺失/非法自定义图标需要同步 `write_file` 里的
        // `prepare_save_resources`（写入 icons/、改名并回报缺失），异步保存跳过资源迁移，
        // 因此这些情况回退同步保存；正常 user: 图标原地保存是 no-op，仍可走异步。
        let base = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let mut icons_need_sync = false;
        self.map.for_each(|node| {
            for code in &node.icons {
                if crate::icons::is_pending_icon(code) {
                    icons_need_sync = true;
                } else if crate::icons::is_custom_icon(code) {
                    match crate::icons::custom_icon_name(code) {
                        Some(name) if base.join("icons").join(name).is_file() => {}
                        _ => icons_need_sync = true,
                    }
                }
            }
        });
        icons_need_sync
    }

    /// T70：UI 入口的保存。满足条件时把序列化与写盘交给后台线程，否则回退同步保存。
    ///
    /// 与同步 `save_document` 相同的前置检查（只读、待确认保存/冲突、外部修改、保存风险）
    /// 仍在 UI 线程完成；同一标签页已有保存任务时拒绝重复启动，避免旧结果覆盖新基线。
    pub(crate) fn save_document_async(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable_for_save(ctx, "保存文档") {
            return false;
        }
        if self.pending_save.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存风险提示"));
            return false;
        }
        if self.pending_conflict.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存冲突提示"));
            return false;
        }
        let Some(path) = self.file_path.clone() else {
            return self.save_as(ctx);
        };
        if self.check_external_conflict(&path, ctx) {
            return false;
        }
        if self.risky_save_guard(&path, false, ctx) {
            return false;
        }
        let uid = self.current_tab_uid();
        if self.async_tasks.has_pending_save(uid) {
            self.set_status(ctx, crate::i18n::trc("正在保存当前文档，请稍候"));
            return false;
        }
        if !self.async_save_eligible(&path) {
            return self.write_file(&path, ctx);
        }
        self.start_async_save(path, ctx);
        true
    }

    /// 启动异步保存：在 UI 线程取地图快照（还原搜索临时展开），后台线程序列化、原子写盘并记录历史快照。
    pub(in crate::app) fn start_async_save(&mut self, path: PathBuf, ctx: &Context) {
        let uid = self.current_tab_uid();
        let map_rev = self.map_rev;
        // T22：与 write_file 一致，快照还原搜索临时展开的折叠、剔除过滤临时隐藏。
        let snapshot = self.map_snapshot_without_search_folds();
        let backup_root = self.backup_root.clone();
        let history_limit = self.prefs.history_limit;
        let repaint_ctx = ctx.clone();
        let worker_path = path.clone();
        let worker_source = path.clone();
        self.async_tasks.spawn(
            JobKind::Save { path: path.clone() },
            uid,
            map_rev,
            move || repaint_ctx.request_repaint(),
            move |cancel| {
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Save(Err("保存已取消，原文件未改动".to_string()));
                }
                let xml = match mm::to_xml(&snapshot) {
                    Ok(xml) => xml,
                    Err(e) => return JobOutput::Save(Err(format!("序列化失败：{e}"))),
                };
                // 写盘前最后一次检查取消：已取消的任务不产生输出文件。
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Save(Err("保存已取消，原文件未改动".to_string()));
                }
                match write_file_atomic(&worker_path, xml.as_bytes()) {
                    Ok(()) => {
                        // T14：保存成功后记录一版历史快照（与同步保存相同，内容未变时跳过）；
                        // 在后台线程完成，避免大图全 ID 序列化阻塞界面。
                        let _ = capture_history_snapshot(
                            &snapshot,
                            &worker_source,
                            backup_root.as_deref(),
                            history_limit,
                        );
                        JobOutput::Save(Ok(SavedPayload {
                            hash: content_hash(xml.as_bytes()),
                        }))
                    }
                    Err(e) => {
                        JobOutput::Save(Err(format!("写入失败：{e}（原文件未改动，可重试）")))
                    }
                }
            },
        );
        self.set_status(ctx, crate::ui_fmt!("正在保存 {} …", path.display()));
    }

    pub(crate) fn action_open(&mut self, ctx: &Context) {
        self.clear_import_dialogs(ctx);
        if let Some(path) = crate::platform::pick_file(
            crate::i18n::trc("思维导图与大纲"),
            &["mm", "mindmap", "opml", "md", "markdown"],
        ) {
            // T70：UI 打开走后台线程读取+解析（OPML/Markdown 在大纲分支内部回退同步）。
            self.open_path_async(&path, ctx);
        }
    }

    /// 打开外部文件（自动识别 `.mm` / `.opml` / `.md`），覆盖前自动备份。
    pub(crate) fn open_path_with_backup(&mut self, path: &Path, ctx: &Context) {
        self.clear_import_dialogs(ctx);
        if self.tabs.pending_close.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理标签页关闭确认"));
            return;
        }
        // T12/T25：文件已在某个标签页中打开时切换到该标签页并沿用当前文档，
        // 避免重复加载/误覆盖未保存修改。
        if let Some(idx) = self.find_tab_by_path(path) {
            if idx != self.tabs.active {
                self.switch_tab(idx, ctx);
            }
            self.set_status(
                ctx,
                crate::ui_fmt!("{} 已打开，沿用当前文档", path.display()),
            );
            return;
        }
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        let backup = self.backup_current(ctx);
        // T25：当前是空白未命名标签页时直接在其中打开（保持既有单文档体验）；
        // 否则新开标签页，未保存修改留在原标签页中不会被覆盖。
        let reuse = self.current_tab_is_pristine_blank();
        let prev = self.tabs.active;
        if !reuse {
            self.append_fresh_tab(false);
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let ok = match ext.as_str() {
            "opml" => self.load_opml_file(path, ctx),
            "md" | "markdown" => self.load_markdown_file(path, ctx),
            _ => self.load_file(path, ctx),
        };
        if ok {
            let mut msg = crate::ui_fmt!("已打开 {}", path.display());
            if let Some(p) = backup {
                msg.push_str(&crate::ui_fmt!("（旧内容备份到 {}）", p.display()));
            }
            if self.other_instance {
                msg.push_str("；另一实例正在编辑，保存时将提示冲突");
            }
            let msg = self.with_clone_compat_warning(msg);
            self.set_status(ctx, msg);
            self.tabs.session_dirty = true;
        } else if !reuse {
            // 加载失败：移除刚开的空白标签页并回到原标签页，原文档与磁盘文件不变。
            self.drop_fresh_active_tab(prev);
        }
    }

    pub(crate) fn load_file(&mut self, path: &Path, ctx: &Context) -> bool {
        match std::fs::read(path) {
            Ok(bytes) => match mm::parse(&bytes) {
                Ok(map) => {
                    self.reset_transient_state();
                    self.map = map;
                    self.map_rev += 1;
                    self.time_baseline = self.map.clone();
                    self.undo.clear();
                    self.redo.clear();
                    self.select_only(self.map.root.id);
                    self.file_path = Some(path.to_path_buf());
                    self.dirty = false;
                    self.fit_pending = true;
                    // T12：记录磁盘内容基线并获取跨实例编辑锁
                    self.remember_disk_state(path, &bytes);
                    self.prefs.record_recent(path);
                    if self.other_instance {
                        let msg = crate::ui_fmt!(
                            "已打开 {}（另一实例正在编辑；保存时将提示冲突）",
                            path.display()
                        );
                        let msg = self.with_clone_compat_warning(msg);
                        self.set_status(ctx, msg);
                    } else {
                        let msg = self
                            .with_clone_compat_warning(crate::ui_fmt!("已打开 {}", path.display()));
                        self.set_status(ctx, msg);
                    }
                    true
                }
                Err(e) => {
                    self.set_status(ctx, crate::ui_fmt!("不是有效的 FreeMind 文件：{e}"));
                    false
                }
            },
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}"));
                false
            }
        }
    }

    pub(crate) fn action_import(&mut self, ctx: &Context, kind: ImportKind) {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入文件")) {
            return;
        }
        // 同一时刻只保留一个导入对话框；选择新的导入时先丢弃旧的待确认状态。
        self.clear_import_dialogs(ctx);
        match kind {
            ImportKind::Txt | ImportKind::Html => {
                self.action_import_text(ctx, kind);
                return;
            }
            ImportKind::Directory => {
                self.action_import_directory(ctx);
                return;
            }
            ImportKind::Xmind => {
                self.action_import_xmind(ctx);
                return;
            }
            _ => {}
        }
        let (title, exts): (&str, &[&str]) = match kind {
            ImportKind::Markdown => (
                crate::i18n::trc("Markdown 大纲"),
                &["md", "markdown", "txt"],
            ),
            ImportKind::Opml => (crate::i18n::trc("OPML 大纲"), &["opml", "xml"]),
            ImportKind::Json => (crate::i18n::trc("JSON 数据"), &["json"]),
            ImportKind::Csv => (crate::i18n::trc("CSV 表格数据"), &["csv"]),
            ImportKind::Txt | ImportKind::Html | ImportKind::Directory | ImportKind::Xmind => {
                unreachable!()
            }
        };
        let Some(path) = crate::platform::pick_file(title, exts) else {
            return;
        };
        let backup = self.backup_current(ctx);
        let ok = match kind {
            ImportKind::Markdown => self.load_markdown_file(&path, ctx),
            ImportKind::Opml => self.load_opml_file(&path, ctx),
            ImportKind::Json => self.load_structured_file(&path, ctx, true),
            ImportKind::Csv => self.load_structured_file(&path, ctx, false),
            ImportKind::Txt | ImportKind::Html | ImportKind::Directory | ImportKind::Xmind => {
                unreachable!()
            }
        };
        if ok {
            if let Some(p) = backup {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("已导入 {}（旧内容备份到 {}）", path.display(), p.display()),
                );
            }
        }
    }

    pub(in crate::app) fn load_opml_file(&mut self, path: &Path, ctx: &Context) -> bool {
        match std::fs::read(path) {
            Ok(bytes) => match import::from_opml(&bytes) {
                Ok(map) => {
                    self.apply_imported_map(map);
                    self.set_status(
                        ctx,
                        crate::ui_fmt!("已导入 OPML：{}（请另存为 .mm）", path.display()),
                    );
                    true
                }
                Err(e) => {
                    self.set_status(ctx, crate::ui_fmt!("导入 OPML 失败：{e}"));
                    false
                }
            },
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}"));
                false
            }
        }
    }

    pub(in crate::app) fn load_markdown_file(&mut self, path: &Path, ctx: &Context) -> bool {
        match std::fs::read(path) {
            Ok(bytes) => {
                let text = match std::str::from_utf8(
                    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes),
                ) {
                    Ok(s) => s.to_string(),
                    Err(_) => encoding_rs::GB18030.decode(&bytes).0.into_owned(),
                };
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(crate::i18n::trc("导入的大纲"));
                let map = import::from_markdown(&text, stem);
                self.apply_imported_map(map);
                self.set_status(
                    ctx,
                    crate::ui_fmt!("已导入 Markdown：{}（请另存为 .mm）", path.display()),
                );
                true
            }
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}"));
                false
            }
        }
    }

    /// 读取 JSON/CSV 结构化数据并导入（格式由 `is_json` 选择）；解析失败时保留后端行号错误。
    pub(in crate::app) fn load_structured_file(
        &mut self,
        path: &Path,
        ctx: &Context,
        is_json: bool,
    ) -> bool {
        let label = if is_json { "JSON" } else { "CSV" };
        match std::fs::read(path) {
            Ok(bytes) => {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(crate::i18n::trc("导入的大纲"));
                let parsed = if is_json {
                    import::from_json_bytes(&bytes, stem)
                } else {
                    import::from_csv_bytes(&bytes, stem)
                };
                match parsed {
                    Ok(map) => {
                        self.apply_imported_map(map);
                        self.set_status(
                            ctx,
                            crate::ui_fmt!("已导入 {label}：{}（请另存为 .mm）", path.display()),
                        );
                        true
                    }
                    Err(e) => {
                        self.set_status(ctx, crate::ui_fmt!("导入 {label} 失败：{e}"));
                        false
                    }
                }
            }
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}"));
                false
            }
        }
    }
}
