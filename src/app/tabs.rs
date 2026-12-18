//! 多文档标签页与会话（T24/T25）。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 多文档标签页与会话（T24/T25）
    // -----------------------------------------------------------------------

    /// 把活动标签页的扁平状态整体移入 `tabs.entries[active].doc`（移动，不克隆地图）。
    pub(in crate::app) fn stow_active_doc(&mut self) {
        let doc = self.take_active_doc();
        self.tabs.entries[self.tabs.active].doc = doc;
    }

    /// 从扁平字段取出当前文档状态，并把扁平字段重置为空白占位值。
    pub(in crate::app) fn take_active_doc(&mut self) -> Document {
        Document {
            map: std::mem::take(&mut self.map),
            layout: std::mem::take(&mut self.layout),
            layout_cache: std::mem::take(&mut self.layout_cache),
            layout_rev: std::mem::replace(&mut self.layout_rev, 0),
            map_rev: std::mem::replace(&mut self.map_rev, 1),
            layout_editing: self.layout_editing.take(),
            layout_font_epoch: std::mem::replace(&mut self.layout_font_epoch, 0),
            minimap_cache: self.minimap_cache.take(),
            outline_cache: self.outline_cache.take(),
            view: std::mem::replace(
                &mut self.view,
                View {
                    pan: Vec2::ZERO,
                    zoom: 1.0,
                },
            ),
            selected: self.selected.take(),
            multi_selected: std::mem::take(&mut self.multi_selected),
            selection_anchor: self.selection_anchor.take(),
            editing: self.editing.take(),
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            file_path: self.file_path.take(),
            dirty: std::mem::replace(&mut self.dirty, false),
            note_editor: self.note_editor.take(),
            rich_editor: self.rich_editor.take(),
            image_viewer: self.image_viewer.take(),
            show_resources: std::mem::replace(&mut self.show_resources, false),
            pending_cleanup: self.pending_cleanup.take(),
            note_panel: std::mem::take(&mut self.note_panel),
            pending_save: self.pending_save.take(),
            disk_state: self.disk_state.take(),
            doc_lock: self.doc_lock.take(),
            other_instance: std::mem::replace(&mut self.other_instance, false),
            pending_conflict: self.pending_conflict.take(),
            pending_keep_delete: self.pending_keep_delete.take(),
            pending_merge: self.pending_merge.take(),
            history_view: self.history_view.take(),
            search: std::mem::take(&mut self.search),
            attr_editor: std::mem::take(&mut self.attr_editor),
            time_baseline: std::mem::take(&mut self.time_baseline),
            filter: std::mem::take(&mut self.filter),
            color_inputs: std::mem::take(&mut self.color_inputs),
            link_editor: self.link_editor.take(),
            pending_link_open: self.pending_link_open.take(),
            link_notice: self.link_notice.take(),
            arrow_editor: self.arrow_editor.take(),
            clone_notice: self.clone_notice.take(),
            fit_pending: std::mem::replace(&mut self.fit_pending, false),
            ensure_visible_pending: self.ensure_visible_pending.take(),
            center_node_pending: self.center_node_pending.take(),
            cached_total_nodes: std::mem::replace(&mut self.cached_total_nodes, 1),
            cached_visible_nodes: std::mem::replace(&mut self.cached_visible_nodes, 1),
            last_autosave_time: std::mem::replace(&mut self.last_autosave_time, 0.0),
            last_autosave_rev: std::mem::replace(&mut self.last_autosave_rev, 1),
            last_history_time: std::mem::replace(&mut self.last_history_time, 0.0),
            last_history_rev: std::mem::replace(&mut self.last_history_rev, 1),
        }
    }

    /// 把给定文档状态写入扁平字段（覆盖当前占位值）。
    pub(in crate::app) fn put_active_doc(&mut self, doc: Document) {
        // T55：切换/载入其他文档时关闭导出设置窗口，避免对话框继续引用旧文档的范围与选区。
        self.export_dialog = None;
        // T59/T60：切换标签页时同样关闭打印预览窗口（打印任务在后台独立继续）。
        self.print_dialog = None;
        let Document {
            map,
            layout,
            layout_cache,
            layout_rev,
            map_rev,
            layout_editing,
            layout_font_epoch,
            minimap_cache,
            outline_cache,
            view,
            selected,
            multi_selected,
            selection_anchor,
            editing,
            undo,
            redo,
            file_path,
            dirty,
            note_editor,
            rich_editor,
            image_viewer,
            show_resources,
            pending_cleanup,
            note_panel,
            pending_save,
            disk_state,
            doc_lock,
            other_instance,
            pending_conflict,
            pending_keep_delete,
            pending_merge,
            history_view,
            search,
            attr_editor,
            time_baseline,
            filter,
            color_inputs,
            link_editor,
            pending_link_open,
            link_notice,
            arrow_editor,
            clone_notice,
            fit_pending,
            ensure_visible_pending,
            center_node_pending,
            cached_total_nodes,
            cached_visible_nodes,
            last_autosave_time,
            last_autosave_rev,
            last_history_time,
            last_history_rev,
        } = doc;
        self.map = map;
        self.layout = layout;
        self.layout_cache = layout_cache;
        self.layout_rev = layout_rev;
        self.map_rev = map_rev;
        self.layout_editing = layout_editing;
        self.layout_font_epoch = layout_font_epoch;
        self.minimap_cache = minimap_cache;
        self.outline_cache = outline_cache;
        self.view = view;
        self.selected = selected;
        self.multi_selected = multi_selected;
        self.selection_anchor = selection_anchor;
        self.editing = editing;
        self.undo = undo;
        self.redo = redo;
        self.file_path = file_path;
        self.dirty = dirty;
        self.note_editor = note_editor;
        self.rich_editor = rich_editor;
        self.image_viewer = image_viewer;
        self.show_resources = show_resources;
        self.pending_cleanup = pending_cleanup;
        self.note_panel = note_panel;
        self.pending_save = pending_save;
        self.disk_state = disk_state;
        self.doc_lock = doc_lock;
        self.other_instance = other_instance;
        self.pending_conflict = pending_conflict;
        self.pending_keep_delete = pending_keep_delete;
        self.pending_merge = pending_merge;
        self.history_view = history_view;
        self.search = search;
        self.attr_editor = attr_editor;
        self.time_baseline = time_baseline;
        self.filter = filter;
        self.color_inputs = color_inputs;
        self.link_editor = link_editor;
        self.pending_link_open = pending_link_open;
        self.link_notice = link_notice;
        self.arrow_editor = arrow_editor;
        self.clone_notice = clone_notice;
        self.fit_pending = fit_pending;
        self.ensure_visible_pending = ensure_visible_pending;
        self.center_node_pending = center_node_pending;
        self.cached_total_nodes = cached_total_nodes;
        self.cached_visible_nodes = cached_visible_nodes;
        self.last_autosave_time = last_autosave_time;
        self.last_autosave_rev = last_autosave_rev;
        self.last_history_time = last_history_time;
        self.last_history_rev = last_history_rev;
    }

    /// 从 `tabs.entries[active].doc` 载入活动标签页（调用前须已正确 stow 或切换 active）。
    pub(in crate::app) fn load_active_doc(&mut self) {
        let doc = std::mem::take(&mut self.tabs.entries[self.tabs.active].doc);
        self.put_active_doc(doc);
    }

    /// 清除只属于当前交互的瞬态（拖动、框选、连线起点），避免切换标签页后串到另一张图。
    pub(in crate::app) fn clear_interaction_transient(&mut self) {
        self.drag = None;
        self.clear_drag_source_tracking();
        self.marquee = None;
        self.drop_target = None;
        self.linking_from = None;
        // T33：格式刷不跨标签页/文档复用，切换标签即清除已复制的样式。
        self.style_brush = None;
        self.touch_gesture_suppress = false;
        self.view_anim = None;
        self.hover_quick_add_node = None;
        self.clear_view_modes_transient();
        // 链接/箭头编辑窗口、待确认外部打开、链接/克隆提示已按文档存入 Document
        // （T38/T39/T42 + T26）：切焦点/换入换出时随文档保存恢复，不在此清除。
    }

    /// 标签页对应的磁盘路径（活动标签页读取扁平字段，其余读取快照）。
    pub(crate) fn tab_path(&self, idx: usize) -> Option<&Path> {
        if idx >= self.tabs.entries.len() {
            return None;
        }
        if idx == self.tabs.active {
            self.file_path.as_deref()
        } else {
            self.tabs.entries[idx].doc.file_path.as_deref()
        }
    }

    /// 标签页是否有未保存修改（活动标签页读取扁平字段）。
    pub(crate) fn tab_dirty(&self, idx: usize) -> bool {
        if idx >= self.tabs.entries.len() {
            return false;
        }
        if idx == self.tabs.active {
            self.dirty
        } else {
            self.tabs.entries[idx].doc.dirty
        }
    }

    /// 标签页显示名：文件名，未命名时显示“未命名”。
    pub(crate) fn tab_display_name(&self, idx: usize) -> String {
        self.tab_path(idx)
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| crate::i18n::trc("未命名").to_string())
    }

    /// 标签页悬浮提示：完整路径与未保存状态。
    pub(crate) fn tab_tooltip(&self, idx: usize) -> String {
        match self.tab_path(idx) {
            Some(p) => crate::ui_fmt!(
                "{}{}",
                p.display(),
                if self.tab_dirty(idx) {
                    crate::i18n::trc("（有未保存修改）")
                } else {
                    ""
                }
            ),
            None => crate::i18n::trc("未命名文档（尚未保存到文件）").to_string(),
        }
    }

    /// 当前标签页是否是尚未使用的空白未命名文档（新建/打开时可直接复用该标签页）。
    pub(in crate::app) fn current_tab_is_pristine_blank(&self) -> bool {
        self.file_path.is_none()
            && !self.dirty
            && self.undo.is_empty()
            && self.redo.is_empty()
            && self.editing.is_none()
            && self.pending_save.is_none()
            && self.pending_conflict.is_none()
    }

    /// 查找已打开指定路径的标签页（同路径再次打开时切换到已有标签页）。
    pub(in crate::app) fn find_tab_by_path(&self, path: &Path) -> Option<usize> {
        (0..self.tabs.entries.len()).find(|&i| {
            self.tab_path(i)
                .map(|p| paths_same(p, path))
                .unwrap_or(false)
        })
    }
}
