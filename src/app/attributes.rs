//! 自定义属性：属性编辑、属性注册表与属性管理器。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 自定义属性编辑（T40）
    // -----------------------------------------------------------------------

    /// 设置单个节点的属性键值（T40）。
    ///
    /// 键去除首尾空白且不能为空；值保持原样；实际发生变化才产生一次撤销。
    /// 重名策略由 `policy` 决定：覆盖（保留首处位置并合并重复项）或追加（允许重名）。
    pub(crate) fn set_node_attribute(
        &mut self,
        id: NodeId,
        key: &str,
        value: &str,
        policy: AttributeDuplicatePolicy,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未修改属性"));
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_set(&mut preview, key, value, policy) {
            self.set_status(ctx, crate::i18n::trc("属性未变化，未修改"));
            return;
        }
        if let Some(msg) = self.attribute_assignment_error(key, value) {
            self.set_status(ctx, crate::i18n::trc(msg));
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已设置属性「{key}」"));
    }

    /// 按行编辑属性（T40）：仅修改该行的键值，不合并其它同名项；失败不产生撤销。
    pub(crate) fn edit_node_attribute(
        &mut self,
        id: NodeId,
        index: usize,
        key: &str,
        value: &str,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑节点属性")) {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未修改属性"));
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_update_at(&mut preview, index, key, value) {
            self.set_status(ctx, crate::i18n::trc("属性未变化或行已不存在，未修改"));
            return;
        }
        if let Some(msg) = self.attribute_assignment_error(key, value) {
            self.set_status(ctx, crate::i18n::trc(msg));
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.attr_editor.edit_index = None;
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已更新属性「{key}」"));
    }

    /// 调整节点属性行的顺序（`delta < 0` 上移，`delta > 0` 下移；T40）。
    pub(crate) fn move_node_attribute(
        &mut self,
        id: NodeId,
        index: usize,
        delta: isize,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("调整属性顺序")) {
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未修改属性"));
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_move(&mut preview, index, delta) {
            self.set_status(ctx, crate::i18n::trc("无法移动该属性行"));
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已调整属性顺序"));
    }

    /// 删除节点的一行属性（T40；“删”按钮与属性行下标对应）。
    pub(crate) fn remove_node_attribute(&mut self, id: NodeId, index: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除节点属性")) {
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未修改属性"));
            return;
        };
        let mut preview = node.attributes.clone();
        if !apply_attribute_remove_at(&mut preview, index) {
            self.set_status(ctx, crate::i18n::trc("属性行已不存在，未修改"));
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.attr_editor.edit_index = None;
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已删除属性"));
    }

    /// 删除节点的某个属性键的全部同名行（T40；返回删除数量，不改动其它键）。
    pub(crate) fn remove_node_attributes_by_key(&mut self, id: NodeId, key: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除同名节点属性")) {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未修改属性"));
            return;
        };
        let mut preview = node.attributes.clone();
        if apply_attribute_remove_key(&mut preview, key) == 0 {
            self.set_status(ctx, crate::i18n::trc("没有同名属性可删除，未修改"));
            return;
        }
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.attributes = preview;
        }
        self.attr_editor.edit_index = None;
        self.touch();
        self.set_status(ctx, crate::ui_fmt!("已删除全部同名属性「{key}」"));
    }

    /// 批量赋值：把属性键值应用到当前选区的全部节点，一次撤销（T40/T09）。
    ///
    /// 只处理明确选中的节点；按重名策略执行，未发生变化的节点不重复写入。
    pub(crate) fn assign_attribute_to_selected(
        &mut self,
        key: &str,
        value: &str,
        policy: AttributeDuplicatePolicy,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("批量赋值属性")) {
            return;
        }
        let key = key.trim();
        if key.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        let ids = self.selected_ids();
        if ids.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先选择要赋值的节点"));
            return;
        }
        if let Some(msg) = self.attribute_assignment_error(key, value) {
            self.set_status(ctx, crate::i18n::trc(msg));
            return;
        }
        // 先在副本上计算每个节点的新属性列表，避免部分写入或“无变化也产生撤销”。
        let mut plans: Vec<(NodeId, Vec<(String, String)>)> = Vec::new();
        let mut unchanged = 0usize;
        for id in &ids {
            let Some(node) = self.map.find(*id) else {
                continue;
            };
            let mut preview = node.attributes.clone();
            if apply_attribute_set(&mut preview, key, value, policy) {
                plans.push((*id, preview));
            } else {
                unchanged += 1;
            }
        }
        if plans.is_empty() {
            self.set_status(ctx, crate::i18n::trc("所选节点的属性均未变化，未修改"));
            return;
        }
        let changed = plans.len();
        self.push_undo();
        for (id, attributes) in plans {
            if let Some(node) = self.map.find_mut(id) {
                node.attributes = attributes;
            }
        }
        self.touch();
        let extra = if unchanged > 0 {
            crate::ui_fmt!("（{unchanged} 个节点未变化）")
        } else {
            String::new()
        };
        self.set_status(
            ctx,
            crate::ui_fmt!("已为 {changed} 个节点赋值属性「{key}」{extra}"),
        );
    }

    // -----------------------------------------------------------------------
    // 属性注册表与属性管理器（N-04）
    // -----------------------------------------------------------------------

    /// 校验属性键值是否满足注册表限制；不满足时返回中文错误说明（未修改任何内容）。
    pub(in crate::app) fn attribute_assignment_error(
        &self,
        key: &str,
        value: &str,
    ) -> Option<&'static str> {
        let registry = &self.map.attribute_registry;
        if registry.restricted && !self.attribute_name_known(key) {
            return Some("属性名受注册表限制，未登记的名称不可使用");
        }
        if let Some(allowed) = registry.allowed_values(key) {
            if !allowed.iter().any(|v| v == value) {
                return Some("属性值不在允许值列表中，未修改");
            }
        }
        None
    }

    /// 属性名是否已登记或已出现在节点属性中（FreeMind 会在内存注册节点上的属性名）。
    pub(in crate::app) fn attribute_name_known(&self, name: &str) -> bool {
        if self.map.attribute_registry.entry(name).is_some() {
            return true;
        }
        let mut found = false;
        self.map.for_each(|n| {
            if n.attributes.iter().any(|(k, _)| k == name) {
                found = true;
            }
        });
        found
    }

    /// 收集当前地图已知的属性名（注册表条目 + 节点属性名），去重排序供管理器显示。
    pub(crate) fn attribute_registry_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .map
            .attribute_registry
            .entries
            .iter()
            .map(|e| e.name.clone())
            .collect();
        self.map.for_each(|n| {
            for (k, _) in &n.attributes {
                if !names.contains(k) {
                    names.push(k.clone());
                }
            }
        });
        names.sort();
        names.dedup();
        names
    }

    /// 收集节点上某个属性名已使用的全部取值（去重排序；用于切换受限时初始化允许值）。
    pub(in crate::app) fn attribute_values_in_nodes(&self, name: &str) -> Vec<String> {
        let mut values: Vec<String> = Vec::new();
        self.map.for_each(|n| {
            for (k, v) in &n.attributes {
                if k == name && !values.contains(v) {
                    values.push(v.clone());
                }
            }
        });
        values.sort();
        values
    }

    /// 打开属性管理器窗口（N-04）。
    pub(crate) fn open_attribute_manager(&mut self) {
        self.attr_editor.manager.open = true;
    }

    /// 设置节点属性表显示模式：`extended`（全部）/ `selected`（仅可见）/ `hide`。
    pub(crate) fn set_attribute_view_mode(&mut self, mode: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let mode = match mode {
            crate::model::AttributeRegistry::SHOW_ALL => crate::model::AttributeRegistry::SHOW_ALL,
            crate::model::AttributeRegistry::SHOW_SELECTED => {
                crate::model::AttributeRegistry::SHOW_SELECTED
            }
            crate::model::AttributeRegistry::SHOW_HIDE => {
                crate::model::AttributeRegistry::SHOW_HIDE
            }
            _ => return,
        };
        if self.map.attribute_registry.show_attributes == mode {
            self.set_status(ctx, crate::i18n::trc("属性表显示模式未变化"));
            return;
        }
        self.push_undo();
        self.map.attribute_registry.show_attributes = mode.to_string();
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已切换属性表显示模式"));
    }

    /// 设置属性表字号（6–24；写入 `<attribute_registry FONT_SIZE>`）。
    pub(crate) fn set_attribute_registry_font_size(&mut self, size: i32, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        if !(6..=24).contains(&size) {
            self.set_status(ctx, crate::i18n::trc("属性字号须在 6–24 之间，未修改"));
            return;
        }
        if self.map.attribute_registry.font_size == size {
            return;
        }
        self.push_undo();
        self.map.attribute_registry.font_size = size;
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已更新属性字号"));
    }

    /// 设置全局“限制属性名集合”（对应 `<attribute_registry RESTRICTED="true">`）。
    pub(crate) fn set_attribute_registry_restricted(&mut self, restricted: bool, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        if self.map.attribute_registry.restricted == restricted {
            return;
        }
        self.push_undo();
        self.map.attribute_registry.restricted = restricted;
        self.touch();
        self.set_status(
            ctx,
            if restricted {
                crate::i18n::trc("已开启属性名限制")
            } else {
                crate::i18n::trc("已关闭属性名限制")
            },
        );
    }

    /// 添加一个属性名条目（默认可见，便于在“仅可见属性”模式下使用；已有同名条目则拒绝）。
    pub(crate) fn add_attribute_registry_entry(&mut self, name: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let name = name.trim();
        if name.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        if self.map.attribute_registry.entry(name).is_some() {
            self.set_status(ctx, crate::i18n::trc("该属性名已存在"));
            return;
        }
        let values = self.attribute_values_in_nodes(name);
        self.push_undo();
        let entry = self.map.attribute_registry.ensure_entry(name);
        entry.visible = true;
        entry.values = values;
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已添加属性名"));
    }

    /// 设置某个属性名在“仅可见属性”模式下是否显示（不存在则创建条目）。
    pub(crate) fn set_attribute_entry_visible(&mut self, name: &str, visible: bool, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if self
            .map
            .attribute_registry
            .entry(name)
            .map(|e| e.visible == visible)
            .unwrap_or(false)
        {
            return;
        }
        let values = if self.map.attribute_registry.entry(name).is_none() {
            self.attribute_values_in_nodes(name)
        } else {
            Vec::new()
        };
        self.push_undo();
        let entry = self.map.attribute_registry.ensure_entry(name);
        entry.visible = visible;
        if !values.is_empty() && entry.values.is_empty() {
            entry.values = values;
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已更新属性可见性"));
    }

    /// 设置某个属性名是否限制取值集合（开启时若条目为空则用节点上已有值初始化允许值）。
    pub(crate) fn set_attribute_entry_restricted(
        &mut self,
        name: &str,
        restricted: bool,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if self
            .map
            .attribute_registry
            .entry(name)
            .map(|e| e.restricted == restricted)
            .unwrap_or(false)
        {
            return;
        }
        // FreeMind 在内存中始终把节点已有属性值登记到注册表；开启取值限制时合并节点
        // 上的已有值，避免把旧文件已使用的值误判为“不允许”。
        let values = if restricted {
            self.attribute_values_in_nodes(name)
        } else {
            Vec::new()
        };
        self.push_undo();
        let entry = self.map.attribute_registry.ensure_entry(name);
        entry.restricted = restricted;
        if restricted {
            for value in values {
                if !entry.values.contains(&value) {
                    entry.values.push(value);
                }
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if restricted {
                crate::i18n::trc("已开启允许值限制")
            } else {
                crate::i18n::trc("已关闭允许值限制")
            },
        );
    }

    /// 为某个属性名添加允许值（值去首尾空白，空值与重复值拒绝）。
    ///
    /// 与 FreeMind 一样，允许值只在属性名“限制取值”时写回文件；因此向未受限的属性名
    /// 添加允许值时会同时开启“限制值”，并合并节点上已有值，避免已有属性值被误伤。
    pub(crate) fn add_attribute_registry_value(&mut self, name: &str, value: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let name = name.trim();
        let value = value.trim();
        if name.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        if value.is_empty() {
            self.set_status(ctx, crate::i18n::trc("允许值不能为空"));
            return;
        }
        if self
            .map
            .attribute_registry
            .entry(name)
            .map(|e| e.values.iter().any(|v| v == value))
            .unwrap_or(false)
        {
            self.set_status(ctx, crate::i18n::trc("允许值已存在"));
            return;
        }
        let merge_node_values = self
            .map
            .attribute_registry
            .entry(name)
            .map(|e| !e.restricted)
            .unwrap_or(true);
        let node_values = if merge_node_values {
            self.attribute_values_in_nodes(name)
        } else {
            Vec::new()
        };
        self.push_undo();
        let entry = self.map.attribute_registry.ensure_entry(name);
        entry.restricted = true;
        for old in node_values {
            if !entry.values.contains(&old) {
                entry.values.push(old);
            }
        }
        if !entry.values.contains(&value.to_string()) {
            entry.values.push(value.to_string());
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已添加允许值"));
    }

    /// 从某个属性名的允许值列表中移除一个值（不改动节点上已写入的属性值）。
    pub(crate) fn remove_attribute_registry_value(
        &mut self,
        name: &str,
        value: &str,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let exists = self
            .map
            .attribute_registry
            .entry(name)
            .map(|e| e.values.iter().any(|v| v == value))
            .unwrap_or(false);
        if !exists {
            self.set_status(ctx, crate::i18n::trc("允许值不存在"));
            return;
        }
        self.push_undo();
        if let Some(entry) = self.map.attribute_registry.entry_mut(name) {
            entry.values.retain(|v| v != value);
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已移除允许值"));
    }

    /// 重命名属性名：同步重命名注册表条目与所有节点上的同名属性（一次撤销）。
    pub(crate) fn rename_attribute_registry_entry(&mut self, old: &str, new: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let old = old.trim();
        let new = new.trim();
        if new.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        if old == new {
            self.set_status(ctx, crate::i18n::trc("属性名未变化"));
            return;
        }
        let has_entry = self.map.attribute_registry.entry(old).is_some();
        let mut node_count = 0usize;
        let mut new_name_exists = false;
        self.map.for_each(|n| {
            for (k, _) in &n.attributes {
                if k == old {
                    node_count += 1;
                }
                if k == new {
                    new_name_exists = true;
                }
            }
        });
        if !has_entry && node_count == 0 {
            self.set_status(ctx, crate::i18n::trc("属性名不存在"));
            return;
        }
        if self.map.attribute_registry.entry(new).is_some() || new_name_exists {
            self.set_status(ctx, crate::i18n::trc("新属性名已存在，未重命名"));
            return;
        }
        self.push_undo();
        if let Some(pos) = self
            .map
            .attribute_registry
            .entries
            .iter()
            .position(|e| e.name == old)
        {
            self.map.attribute_registry.entries[pos].name = new.to_string();
        }
        fn rename_in(node: &mut Node, old: &str, new: &str) {
            for (k, _) in &mut node.attributes {
                if k == old {
                    *k = new.to_string();
                }
            }
            for c in &mut node.children {
                rename_in(c, old, new);
            }
        }
        rename_in(&mut self.map.root, old, new);
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已重命名属性名及其节点属性"));
    }

    /// 删除属性名：移除注册表条目并删除所有节点上的同名属性（匹配 FreeMind 删除属性名行为）。
    pub(crate) fn remove_attribute_registry_entry(&mut self, name: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点属性")) {
            return;
        }
        let name = name.trim();
        if name.is_empty() {
            self.set_status(ctx, crate::i18n::trc("属性名不能为空，未修改"));
            return;
        }
        let has_entry = self.map.attribute_registry.entry(name).is_some();
        let mut node_count = 0usize;
        self.map.for_each(|n| {
            node_count += n.attributes.iter().filter(|(k, _)| k == name).count();
        });
        if !has_entry && node_count == 0 {
            self.set_status(ctx, crate::i18n::trc("属性名不存在"));
            return;
        }
        self.push_undo();
        self.map
            .attribute_registry
            .entries
            .retain(|e| e.name != name);
        fn remove_in(node: &mut Node, name: &str) {
            node.attributes.retain(|(k, _)| k != name);
            for c in &mut node.children {
                remove_in(c, name);
            }
        }
        remove_in(&mut self.map.root, name);
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已删除属性名及其节点属性"));
    }

    pub(crate) fn do_undo(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("撤销")) {
            return;
        }
        if let Some(prev) = self.undo.pop() {
            // T22：当前地图若含搜索临时展开，进入重做栈前先还原为搜索前折叠状态。
            let mut current = std::mem::replace(&mut self.map, prev);
            self.restore_search_folds_in_map(&mut current);
            let _ = current.clear_filter_visibility();
            // T70：重做栈同样保存增量快照（`current` 已还原搜索折叠并清除过滤隐藏）。
            self.redo.push_from(&current, &[]);
            // 搜索仍开启时保持当前搜索命中的临时展开显示。
            self.reapply_search_folds();
            // T41：撤销恢复旧快照时不得改写时间戳，只同步基线。
            self.touch_without_time_sync();
            self.editing = None;
            self.fix_selection();
            self.set_status(ctx, crate::i18n::trc("已撤销"));
        }
    }

    pub(crate) fn do_redo(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("重做")) {
            return;
        }
        if let Some(next) = self.redo.pop() {
            let mut current = std::mem::replace(&mut self.map, next);
            self.restore_search_folds_in_map(&mut current);
            let _ = current.clear_filter_visibility();
            // T70：撤销栈同样保存增量快照（`current` 已还原搜索折叠并清除过滤隐藏）。
            self.undo.push_from(&current, &[]);
            self.reapply_search_folds();
            self.touch_without_time_sync();
            self.editing = None;
            self.fix_selection();
            self.set_status(ctx, crate::i18n::trc("已重做"));
        }
    }

    pub(crate) fn open_note_editor(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑备注与链接")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let node = self.map.find(id);
        let note = node.and_then(|n| n.note.clone()).unwrap_or_default();
        let link = node.and_then(|n| n.link.clone()).unwrap_or_default();
        self.rich_editor = None;
        self.note_editor = Some(NoteEditor {
            id,
            buf: note,
            link,
            confirm_lossy: false,
        });
    }

    /// 判断本次备注文本改动是否会丢失备注里的富文本/列表/链接等格式（T02）。
    pub(crate) fn note_edit_loses_formatting(&self, id: NodeId, new_note: &str) -> bool {
        let Some(n) = self.map.find(id) else {
            return false;
        };
        if n.note.as_deref().unwrap_or("") == new_note {
            return false;
        }
        n.note_html
            .as_deref()
            .map(crate::rich::html_body_has_formatting)
            .unwrap_or(false)
    }

    /// 应用备注与链接编辑。
    ///
    /// 当备注文本改动会丢失富文本格式且 `allow_lossy` 为 false 时，不做任何修改并返回 false；
    /// 由界面先提示用户确认。标题富文本 `rich_html` 不会在这里被触碰（T02）。
    pub(crate) fn apply_note_edit(
        &mut self,
        id: NodeId,
        buf: &str,
        link: &str,
        allow_lossy: bool,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("保存备注与链接")) {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.note_editor = None;
            return true;
        };
        let old_note = node.note.clone().unwrap_or_default();
        let old_html = node.note_html.clone();
        let changed = buf != old_note;
        let lossy = changed
            && old_html
                .as_deref()
                .map(crate::rich::html_body_has_formatting)
                .unwrap_or(false);
        if lossy && !allow_lossy {
            return false;
        }
        // 备注已通过弹窗保存：作废常驻面板里同一节点的旧草稿，避免之后被旧内容覆盖。
        self.note_panel.drafts.remove(&id);
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            if changed {
                if buf.trim().is_empty() {
                    n.note = None;
                    n.note_html = None;
                } else {
                    n.note = Some(buf.to_string());
                    // 保留原 <head>/外框；正文按纯文本重建（用户已确认时会丢失正文格式）
                    n.note_html = old_html.as_deref().map(|raw| {
                        crate::rich::rebuild_html(Some(raw), &crate::rich::plain_to_note_body(buf))
                    });
                }
            }
            let l = link.trim().to_string();
            n.link = if l.is_empty() { None } else { Some(l) };
        }
        self.touch();
        self.note_editor = None;
        self.set_status(ctx, crate::i18n::trc("备注/链接已更新"));
        true
    }

    /// 重命名 / F2：富文本节点打开富文本对话框，普通节点走内联编辑。
    pub(crate) fn edit_node(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑节点")) {
            return;
        }
        let is_rich = self
            .map
            .find(id)
            .map(|n| n.rich_html.is_some())
            .unwrap_or(false);
        if is_rich {
            self.open_rich_editor(id, ctx);
        } else {
            let prev_dirty = self.dirty;
            self.start_edit(id, false, prev_dirty);
            // F2 / 双击重命名已有节点：首帧全选原文字，直接打字即可整体替换。
            if let Some(editing) = self.editing.as_mut() {
                editing.select_all_on_open = true;
            }
        }
    }

    /// 打开富文本编辑对话框。
    pub(crate) fn open_rich_editor(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑富文本")) {
            return;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点不存在"));
            return;
        };
        if self.rich_editor.as_ref().map(|e| e.id) == Some(id) {
            return;
        }
        // 普通节点预填转义后的纯文本；富文本节点只取 <body> 内部标记
        let html = match node.rich_html.as_deref() {
            Some(h) => crate::rich::body_inner(h),
            None => crate::rich::markup_from_plain(&node.text),
        };
        if self.editing.is_some() {
            self.commit_edit(ctx);
        }
        self.set_primary_selection(id);
        self.note_editor = None;
        self.rich_editor = Some(RichEditor {
            id,
            html,
            status: String::new(),
            pending_images: Vec::new(),
            link_url: String::new(),
        });
    }

    /// 应用富文本编辑器内容：有样式/列表/图片则写 `<richcontent TYPE="NODE">`，否则降级纯文本。
    pub(crate) fn apply_rich_edit(&mut self, id: NodeId, markup: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("保存富文本")) {
            return;
        }
        if self.map.find(id).is_none() {
            self.rich_editor = None;
            return;
        }
        let original = self.map.find(id).and_then(|n| n.rich_html.clone());
        let inner = crate::rich::body_inner(markup);
        let full = crate::rich::rebuild_html(original.as_deref(), &inner);
        let doc = crate::rich::parse_html(&full);
        let plain = crate::rich::html_to_plain(&full);
        // T27：有受支持格式，或正文含表格/未知片段时都保留 richcontent，
        // 不能因为解析器不认识就静默降级成纯文本。
        let has_fmt = crate::rich::has_formatting(&doc)
            || crate::rich::html_body_has_formatting(&full)
            || crate::rich::has_unknown_markup(&full);
        // 记录历史前先保留旧内容
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.text = plain;
            n.rich_html = if has_fmt { Some(full) } else { None };
        }
        self.touch();
        self.rich_editor = None;
        self.set_status(ctx, crate::i18n::trc("已保存富文本"));
    }

    /// 常驻备注面板：节点已保存备注的 `<body>` 内部标记（T28）。
    ///
    /// 有 `note_html` 时直接编辑其正文，保留 `<head>`/`<body>` 外框；
    /// 只有纯文本备注时以转义后的文本作为初始标记。
    pub(crate) fn note_panel_source(&self, id: NodeId) -> Option<String> {
        let node = self.map.find(id)?;
        Some(match node.note_html.as_deref() {
            Some(html) => crate::rich::body_inner(html),
            None => crate::rich::markup_from_plain(node.note.as_deref().unwrap_or("")),
        })
    }

    /// 常驻备注面板：当前节点的编辑缓冲（有草稿用草稿，否则为已保存内容）。
    pub(crate) fn note_panel_markup(&self, id: NodeId) -> Option<String> {
        if let Some(draft) = self.note_panel.drafts.get(&id) {
            return Some(draft.html.clone());
        }
        self.note_panel_source(id)
    }

    /// 常驻备注面板：节点是否因复杂表格或全局只读模式而只读（T28/T47）。
    pub(crate) fn note_panel_read_only(&self, id: NodeId) -> bool {
        if self.prefs.read_only {
            return true;
        }
        let markup = self.note_panel_markup(id).unwrap_or_default();
        crate::rich::html_has_complex_table(&markup)
            || self
                .map
                .find(id)
                .and_then(|n| n.note_html.as_deref())
                .map(crate::rich::html_has_complex_table)
                .unwrap_or(false)
    }

    /// 更新常驻备注面板草稿（按节点 ID 绑定，切换选区时不会串写，T28）。
    ///
    /// 草稿恢复为与已保存内容一致时移除草稿；含复杂表格的备注拒绝写入。
    pub(crate) fn set_note_panel_draft(&mut self, id: NodeId, markup: &str) -> bool {
        // T47：只读模式禁止编辑富文本备注（含插入链接/列表/图片等标记编辑）。
        if self.prefs.read_only {
            return false;
        }
        if self.map.find(id).is_none() {
            return false;
        }
        let saved_complex = self
            .map
            .find(id)
            .and_then(|n| n.note_html.as_deref())
            .map(crate::rich::html_has_complex_table)
            .unwrap_or(false);
        if saved_complex || crate::rich::html_has_complex_table(markup) {
            return false;
        }
        let source = self.note_panel_source(id).unwrap_or_default();
        if source == markup {
            self.note_panel.drafts.remove(&id);
        } else {
            self.note_panel.drafts.insert(
                id,
                NotePanelDraft {
                    html: markup.to_string(),
                    dirty: true,
                },
            );
        }
        true
    }

    /// 取消常驻备注面板中指定节点的未保存修改（恢复为节点已保存备注，T28）。
    pub(crate) fn cancel_note_panel_edit(&mut self, id: NodeId, ctx: &Context) {
        self.note_panel.drafts.remove(&id);
        self.note_panel.status = crate::i18n::trc("已取消未保存的备注修改").to_string();
        self.set_status(ctx, crate::i18n::trc("已取消未保存的备注修改"));
    }

    /// 应用常驻备注面板的富文本编辑（T28）。
    ///
    /// - 仅更新 `note`/`note_html`，不触碰标题 `rich_html` 与 `link`（T02）；
    /// - 保留原备注 `<head>`/`<body>` 外框与未知片段；
    /// - 含复杂表格（合并单元格、嵌套表格等）时只读，直接拒绝且不产生撤销；
    /// - 内容未变化时只清草稿不产生撤销；一次保存只产生一次撤销。
    pub(crate) fn apply_note_panel_edit(
        &mut self,
        id: NodeId,
        markup: &str,
        ctx: &Context,
    ) -> bool {
        // T47：只读模式禁止保存备注写入。
        if !self.ensure_writable(ctx, crate::i18n::trc("保存富文本备注")) {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.note_panel.drafts.remove(&id);
            return false;
        };
        let saved_complex = node
            .note_html
            .as_deref()
            .map(crate::rich::html_has_complex_table)
            .unwrap_or(false);
        if saved_complex || crate::rich::html_has_complex_table(markup) {
            self.note_panel.status = crate::i18n::trc("备注含复杂表格，仅支持只读显示").to_string();
            self.set_status(ctx, crate::i18n::trc("备注含复杂表格，仅支持只读显示"));
            return false;
        }
        let original = node.note_html.clone();
        let inner = crate::rich::body_inner(markup);
        let source = self.note_panel_source(id).unwrap_or_default();
        // 与已保存备注内容相同：不重写（也不产生撤销），只清草稿。
        if inner.trim() == source.trim() {
            self.note_panel.drafts.remove(&id);
            self.note_panel.status = crate::i18n::trc("备注未修改").to_string();
            return true;
        }
        let (new_note, new_html) = if inner.trim().is_empty() {
            (None, None)
        } else {
            let full = crate::rich::rebuild_html(original.as_deref(), &inner);
            // T28：用与 mm 读取备注相同的段落规则重算纯文本，写回时原文与显示一致。
            let plain = crate::mm::note_plain_from_raw(&full);
            let note = if plain.trim().is_empty() {
                None
            } else {
                Some(plain)
            };
            (note, Some(full))
        };
        if node.note == new_note && node.note_html == new_html {
            self.note_panel.drafts.remove(&id);
            self.note_panel.status = crate::i18n::trc("备注未修改").to_string();
            return true;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.note = new_note;
            n.note_html = new_html;
        }
        self.note_panel.drafts.remove(&id);
        self.note_panel.status = crate::i18n::trc("备注已更新（富文本）").to_string();
        self.touch();
        self.set_status(ctx, crate::i18n::trc("备注已更新（富文本）"));
        true
    }

    /// 收起常驻备注面板：丢弃未保存草稿，节点保持已保存内容（T28）。
    pub(crate) fn close_notes_panel(&mut self, ctx: &Context) {
        self.prefs.show_notes_panel = false;
        self.prefs.save();
        // T26/T28：常驻备注面板是全局展开状态；分屏/多标签下收起时丢弃所有文档的
        // 未保存备注草稿（含另一窗格与后台标签页），避免之后重新展开时旧草稿复活。
        for panel in std::iter::once(&mut self.note_panel)
            .chain(self.tabs.entries.iter_mut().map(|e| &mut e.doc.note_panel))
        {
            panel.drafts.clear();
            panel.status.clear();
            panel.link_url.clear();
        }
        self.set_status(
            ctx,
            crate::i18n::trc("已收起备注面板；未保存的备注修改已丢弃"),
        );
    }

    /// 显示/隐藏常驻备注面板（T28）；隐藏时丢弃未保存草稿，重新打开恢复已保存内容。
    pub(crate) fn set_notes_panel_visible(&mut self, visible: bool, ctx: &Context) {
        if self.prefs.show_notes_panel == visible {
            return;
        }
        self.prefs.show_notes_panel = visible;
        self.prefs.save();
        if visible {
            self.note_panel.status.clear();
        } else {
            // T26/T28：隐藏备注面板同样丢弃所有文档（含另一窗格/后台标签页）的草稿。
            for panel in std::iter::once(&mut self.note_panel)
                .chain(self.tabs.entries.iter_mut().map(|e| &mut e.doc.note_panel))
            {
                panel.drafts.clear();
                panel.status.clear();
                panel.link_url.clear();
            }
            self.set_status(
                ctx,
                crate::i18n::trc("已收起备注面板；未保存的备注修改已丢弃"),
            );
        }
    }

    /// 把富文本节点转为纯文本（保留文字回退）。
    pub(crate) fn convert_rich_to_plain(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("转换富文本节点")) {
            return;
        }
        let Some(node) = self.map.find(id) else {
            return;
        };
        let Some(html) = node.rich_html.clone() else {
            return;
        };
        let plain = if node.text.trim().is_empty() {
            crate::rich::html_to_plain(&html)
        } else {
            node.text.clone()
        };
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.rich_html = None;
            n.text = plain;
        }
        if self.rich_editor.as_ref().map(|e| e.id) == Some(id) {
            self.rich_editor = None;
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已转为纯文本"));
    }

    /// 当前地图目录（未命名文档返回 `None`）。
    pub(crate) fn map_base_dir(&self) -> Option<PathBuf> {
        let map_path = self.file_path.as_ref()?;
        let parent = map_path.parent()?.to_path_buf();
        Some(if parent.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            parent
        })
    }

    /// 把图片字节登记到当前文档的图片资源（T29）：
    /// - 地图已保存：写入 `<地图目录>/images/`（自动避开同名文件）并返回 `images/…` 相对路径；
    /// - 未命名地图：暂存在内存中（返回 `pending-image://…`），保存时生成相对路径。
    pub(crate) fn stage_image_bytes(&self, name: &str, bytes: Vec<u8>) -> Result<String, String> {
        if self.prefs.read_only {
            return Err(crate::i18n::trc("只读模式：已禁止插入图片或写入图片资源").to_string());
        }
        if let Some(base) = self.map_base_dir() {
            let images_dir = base.join("images");
            std::fs::create_dir_all(&images_dir)
                .map_err(|e| crate::ui_fmt!("无法创建图片目录 {}：{e}", images_dir.display()))?;
            let file_name = crate::media::unique_image_name(&images_dir, name);
            let dest = images_dir.join(&file_name);
            std::fs::write(&dest, &bytes)
                .map_err(|e| crate::ui_fmt!("写入图片到 {} 失败：{e}", dest.display()))?;
            Ok(format!("images/{file_name}"))
        } else {
            Ok(crate::media::register_pending_image(name, bytes))
        }
    }

    /// 为富文本编辑器准备图片引用：
    /// - 地图已保存：把图片复制到 `<地图目录>/images/` 并返回相对路径；
    /// - 地图未保存：暂存图片字节，返回 `pending-image://…`（保存时写入 images/ 并改写）。
    pub(crate) fn rich_image_src(&self, path: &Path) -> Result<String, String> {
        if self.prefs.read_only {
            return Err(crate::i18n::trc("只读模式：已禁止插入图片或写入图片资源").to_string());
        }
        let original = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image.png");
        if let Some(base) = self.map_base_dir() {
            let images_dir = base.join("images");
            std::fs::create_dir_all(&images_dir)
                .map_err(|e| crate::ui_fmt!("无法创建图片目录 {}：{e}", images_dir.display()))?;
            let file_name = crate::media::unique_image_name(&images_dir, original);
            let dest = images_dir.join(&file_name);
            std::fs::copy(path, &dest)
                .map_err(|e| crate::ui_fmt!("复制图片到 {} 失败：{e}", dest.display()))?;
            return Ok(format!("images/{file_name}"));
        }
        let bytes = std::fs::read(path)
            .map_err(|e| crate::ui_fmt!("读取图片 {} 失败：{e}", path.display()))?;
        Ok(crate::media::register_pending_image(original, bytes))
    }

    /// 把图片标记追加到指定节点的富文本末尾（保留原有文本与 `<head>`/外框），一次撤销。
    pub(crate) fn insert_image_markup_into_node(
        &mut self,
        id: NodeId,
        markup: &str,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("插入图片")) {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("目标节点不存在"));
            return false;
        };
        let original = node.rich_html.clone();
        let inner = match original.as_deref() {
            Some(html) => crate::rich::body_inner(html),
            None => crate::rich::markup_from_plain(&node.text),
        };
        let new_inner = format!("{inner}{markup}");
        let full = crate::rich::rebuild_html(original.as_deref(), &new_inner);
        let plain = crate::rich::html_to_plain(&full);
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.rich_html = Some(full);
            n.text = plain;
        }
        self.touch();
        true
    }

    /// 把本地图片文件插入到当前选中节点的富文本中（T29 本地选择/拖入入口）。
    pub(crate) fn insert_image_file_into_selected(&mut self, path: &Path, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("插入图片")) {
            return false;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点再插入图片"));
            return false;
        };
        let src = match self.rich_image_src(path) {
            Ok(src) => src,
            Err(e) => {
                self.set_status(ctx, e);
                return false;
            }
        };
        let dims = image::image_dimensions(path).ok();
        let markup = crate::rich::image_markup_sized(&src, dims.map(|d| d.0), dims.map(|d| d.1));
        if self.insert_image_markup_into_node(id, &markup, ctx) {
            self.set_status(ctx, crate::ui_fmt!("已插入图片 {src}"));
            true
        } else {
            false
        }
    }

    /// 把图片字节（如剪贴板截图）插入到当前选中节点的富文本中（T29 粘贴截图入口）。
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn insert_image_bytes_into_selected(
        &mut self,
        name: &str,
        bytes: Vec<u8>,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("粘贴图片")) {
            return false;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点再粘贴图片"));
            return false;
        };
        let dims = crate::rich::image_dimensions(&bytes);
        let src = match self.stage_image_bytes(name, bytes) {
            Ok(src) => src,
            Err(e) => {
                self.set_status(ctx, e);
                return false;
            }
        };
        let markup = crate::rich::image_markup_sized(&src, dims.map(|d| d.0), dims.map(|d| d.1));
        if self.insert_image_markup_into_node(id, &markup, ctx) {
            self.set_status(ctx, crate::ui_fmt!("已粘贴截图 {src}"));
            true
        } else {
            false
        }
    }

    /// 把单条剪贴板图片条目（截图 PNG 字节或本地图片文件）暂存为资源引用。
    ///
    /// 返回 `(src, dims, is_file)`：
    /// - `src` 为 `images/…` 或 `pending-image://…`；
    /// - `dims` 为图片像素尺寸（读取失败为 `None`）；
    /// - `is_file` 表示来源是否为本地图片文件（用于区分状态栏提示文案）。
    pub(crate) fn stage_clipboard_image_item(
        &self,
        item: crate::media::ClipboardImageItem,
    ) -> Result<StagedClipboardImage, String> {
        match item {
            crate::media::ClipboardImageItem::FilePath(path) => {
                let src = self.rich_image_src(&path)?;
                let dims = image::image_dimensions(&path).ok();
                Ok((src, dims, true))
            }
            crate::media::ClipboardImageItem::ImageBytes { name, bytes } => {
                let dims = crate::rich::image_dimensions(&bytes);
                let src = self.stage_image_bytes(&name, bytes)?;
                Ok((src, dims, false))
            }
        }
    }

    /// 把一组剪贴板图片条目追加到当前选中节点的富文本中（一次撤销）。
    pub(crate) fn insert_clipboard_images_into_selected(
        &mut self,
        items: Vec<crate::media::ClipboardImageItem>,
        ctx: &Context,
    ) -> bool {
        if items.is_empty() {
            return false;
        }
        if !self.ensure_writable(ctx, crate::i18n::trc("粘贴图片")) {
            return false;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点再粘贴图片"));
            return false;
        };
        let mut combined_markup = String::new();
        let mut last_src = String::new();
        let mut last_is_file = false;
        let mut last_err: Option<String> = None;
        let mut ok_count = 0usize;
        for item in items {
            match self.stage_clipboard_image_item(item) {
                Ok((src, dims, is_file)) => {
                    combined_markup.push_str(&crate::rich::image_markup_sized(
                        &src,
                        dims.map(|d| d.0),
                        dims.map(|d| d.1),
                    ));
                    last_src = src;
                    last_is_file = is_file;
                    ok_count += 1;
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }
        if ok_count == 0 {
            if let Some(err) = last_err {
                self.set_status(ctx, err);
            }
            return false;
        }
        if self.insert_image_markup_into_node(id, &combined_markup, ctx) {
            let msg = if ok_count == 1 {
                if last_is_file {
                    crate::ui_fmt!("已粘贴图片 {last_src}")
                } else {
                    crate::ui_fmt!("已粘贴截图 {last_src}")
                }
            } else {
                crate::ui_fmt!("已粘贴 {ok_count} 张图片")
            };
            self.set_status(ctx, msg);
            true
        } else {
            false
        }
    }

    /// 在行内编辑节点（含按 Tab/Enter 新建的空子节点）时直接粘贴图片。
    ///
    /// - 克隆保护或只读模式下拒绝修改并保留提示；
    /// - 全部图片暂存失败时保留原编辑状态；
    /// - 至少成功 1 张时退出行内编辑，新建节点复用建节点时的撤销记录，
    ///   已有节点压入一次撤销，保留已输入文字并追加 `<img>` 富文本标记。
    pub(crate) fn paste_clipboard_images_into_editing(
        &mut self,
        buf: String,
        edit_id: egui::Id,
        items: Vec<crate::media::ClipboardImageItem>,
        ctx: &Context,
    ) -> bool {
        if items.is_empty() {
            return false;
        }
        let Some(ed_id) = self.editing.as_ref().map(|e| e.id) else {
            return false;
        };
        if self.prefs.read_only {
            self.set_status(
                ctx,
                crate::i18n::trc("只读模式：已禁止插入图片或写入图片资源"),
            );
            return false;
        }
        if self.map.unsupported_clone_affects(ed_id) {
            self.set_status(
                ctx,
                crate::i18n::trc("该节点位于不支持的 FreeMind 克隆保护范围，已取消粘贴图片"),
            );
            return false;
        }
        let mut combined_markup = String::new();
        let mut last_src = String::new();
        let mut last_is_file = false;
        let mut last_err: Option<String> = None;
        let mut ok_count = 0usize;
        for item in items {
            match self.stage_clipboard_image_item(item) {
                Ok((src, dims, is_file)) => {
                    combined_markup.push_str(&crate::rich::image_markup_sized(
                        &src,
                        dims.map(|d| d.0),
                        dims.map(|d| d.1),
                    ));
                    last_src = src;
                    last_is_file = is_file;
                    ok_count += 1;
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }
        if ok_count == 0 {
            if let Some(err) = last_err {
                self.set_status(ctx, err);
            }
            return false;
        }
        let Some(ed) = self.editing.take() else {
            return false;
        };
        ctx.memory_mut(|m| {
            m.surrender_focus(edit_id);
        });
        let Some(node) = self.map.find(ed.id) else {
            return false;
        };
        let original = node.rich_html.clone();
        let text_trimmed = buf.trim_end();
        let text_inner = crate::rich::markup_from_plain(text_trimmed);
        let new_inner = format!("{text_inner}{combined_markup}");
        let full = crate::rich::rebuild_html(original.as_deref(), &new_inner);
        let plain = crate::rich::html_to_plain(&full);
        if !ed.is_new {
            self.push_undo();
        }
        if let Some(n) = self.map.find_mut(ed.id) {
            n.rich_html = Some(full);
            n.text = plain;
        }
        self.touch();
        self.set_primary_selection(ed.id);
        self.ensure_visible_pending = Some(ed.id);
        let msg = if ok_count == 1 {
            if last_is_file {
                crate::ui_fmt!("已粘贴图片 {last_src}")
            } else {
                crate::ui_fmt!("已粘贴截图 {last_src}")
            }
        } else {
            crate::ui_fmt!("已粘贴 {ok_count} 张图片")
        };
        self.set_status(ctx, msg);
        true
    }

    /// 尝试把系统剪贴板中的图片插入当前选中节点，并区分“已粘贴 / 有图但失败或受阻 / 无图”。
    pub(crate) fn try_paste_clipboard_image_detailed(
        &mut self,
        ctx: &Context,
    ) -> ClipboardImagePasteOutcome {
        if !self.ensure_writable(ctx, crate::i18n::trc("粘贴图片")) {
            return ClipboardImagePasteOutcome::HandledWithError;
        }
        let items = crate::media::clipboard_images();
        if items.is_empty() {
            return ClipboardImagePasteOutcome::NoImage;
        }
        if self.insert_clipboard_images_into_selected(items, ctx) {
            ClipboardImagePasteOutcome::Pasted
        } else {
            ClipboardImagePasteOutcome::HandledWithError
        }
    }

    /// 尝试把系统剪贴板中的图片插入当前选中节点；没有图片时返回 false（保持文字粘贴路径）。
    pub(crate) fn try_paste_clipboard_image(&mut self, ctx: &Context) -> bool {
        !matches!(
            self.try_paste_clipboard_image_detailed(ctx),
            ClipboardImagePasteOutcome::NoImage
        )
    }
}

/// 暂存后的剪贴板图片信息：`(资源引用, 可选像素尺寸, 是否来自本地图片文件)`。
type StagedClipboardImage = (String, Option<(u32, u32)>, bool);

/// 剪贴板图片粘贴结果（用于避免错误提示被后续文字粘贴逻辑覆盖）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClipboardImagePasteOutcome {
    Pasted,
    HandledWithError,
    NoImage,
}

impl FreemindApp {
    /// 打开图片放大查看窗口（T30）。
    pub(crate) fn open_image_viewer(&mut self, src: &str, node: Option<NodeId>) {
        self.image_viewer = Some(ImageViewer {
            src: src.to_string(),
            node,
            zoom: 1.0,
            fit: true,
        });
    }

    /// 把图片地址 `old_src` 重新定位到用户选择的本地文件（T30）：
    /// 复制/暂存新文件后改写全图引用，不移动或删除用户选择的外部原件。
    pub(crate) fn relocate_image(&mut self, old_src: &str, new_path: &Path, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("重新定位图片引用")) {
            return false;
        }
        let referenced = crate::media::collect_image_srcs(&self.map)
            .iter()
            .any(|s| s == old_src)
            || self
                .rich_editor
                .as_ref()
                .map(|e| {
                    crate::media::html_image_srcs(&e.html)
                        .iter()
                        .any(|s| s == old_src)
                })
                .unwrap_or(false);
        if !referenced {
            self.set_status(ctx, crate::ui_fmt!("未找到要重新定位的图片引用：{old_src}"));
            return false;
        }
        let new_src = match self.rich_image_src(new_path) {
            Ok(src) => src,
            Err(e) => {
                self.set_status(ctx, e);
                return false;
            }
        };
        let mut mapping = std::collections::HashMap::new();
        mapping.insert(old_src.to_string(), new_src.clone());
        self.push_undo();
        let changed = crate::media::rewrite_map_image_srcs(&mut self.map, &mapping);
        if let Some(editor) = self.rich_editor.as_mut() {
            let (new_html, _) = crate::media::rewrite_html_image_srcs(&editor.html, &mapping);
            editor.html = new_html;
        }
        if let Some(viewer) = self.image_viewer.as_mut() {
            if viewer.src == old_src {
                viewer.src = new_src.clone();
                viewer.fit = true;
                viewer.zoom = 1.0;
            }
        }
        if changed == 0 && !referenced {
            self.undo.pop();
            return false;
        }
        self.touch();
        self.set_status(
            ctx,
            crate::ui_fmt!("已把 {old_src} 重新定位到 {new_src}（原文件未移动）"),
        );
        true
    }

    /// 弹出文件选择框并重新定位缺失/任意图片（T30）。
    pub(crate) fn relocate_image_dialog(&mut self, old_src: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("重新定位图片引用")) {
            return;
        }
        let Some(path) =
            crate::platform::pick_file(crate::i18n::trc("重新定位图片"), crate::media::IMAGE_EXTS)
        else {
            return;
        };
        self.relocate_image(old_src, &path, ctx);
    }

    /// 生成未引用资源清理预览（T31）；确认前不移动任何文件。
    pub(crate) fn preview_unused_resources(&mut self, ctx: &Context) {
        let Some(base) = self.map_base_dir() else {
            self.set_status(
                ctx,
                crate::i18n::trc("未命名文档没有地图目录；保存后才会生成 images/ 资源"),
            );
            return;
        };
        match crate::media::scan_unused_images(&self.map, &base) {
            Ok(files) if files.is_empty() => {
                self.set_status(ctx, crate::i18n::trc("images/ 目录下没有未引用资源"));
                self.pending_cleanup = None;
            }
            Ok(files) => {
                let n = files.len();
                self.pending_cleanup = Some(CleanupPreview {
                    base_dir: base,
                    files,
                });
                self.set_status(
                    ctx,
                    crate::ui_fmt!("发现 {n} 个未引用资源，请预览后确认清理"),
                );
            }
            Err(e) => self.set_status(ctx, crate::ui_fmt!("扫描未引用资源失败：{e}")),
        }
    }

    /// 确认清理预览中的未引用文件：移入备份目录，不永久删除、不触碰外部原件（T31）。
    pub(crate) fn confirm_cleanup_unused(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("清理未引用资源")) {
            return;
        }
        let Some(preview) = self.pending_cleanup.take() else {
            return;
        };
        if preview.files.is_empty() {
            self.set_status(ctx, crate::i18n::trc("没有需要清理的未引用资源"));
            return;
        }
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let backup = self
            .backup_dir()
            .join("cleaned-images")
            .join(format!("{ts}"));
        match crate::media::cleanup_unused_images(&self.map, &preview.base_dir, &backup) {
            Ok(moved) => self.set_status(
                ctx,
                crate::ui_fmt!(
                    "已把 {} 个未引用资源移入备份目录 {}（未删除外部原件）",
                    moved.len(),
                    backup.display()
                ),
            ),
            Err(e) => self.set_status(ctx, crate::ui_fmt!("清理未引用资源失败：{e}")),
        }
    }

    /// 把当前地图与引用资源打包为 ZIP（T31），不修改当前文档或磁盘上的 .mm。
    pub(crate) fn pack_current_zip(&mut self, ctx: &Context) {
        let default_name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .map(|s| format!("{s}.zip"))
            .unwrap_or_else(|| crate::i18n::trc("未命名.zip").to_string());
        let start_dir = self.map_base_dir();
        let Some(mut path) = crate::platform::save_file(
            crate::i18n::trc("ZIP 资源包"),
            &["zip"],
            &default_name,
            start_dir.as_deref(),
        ) else {
            return;
        };
        if path.extension().is_none() {
            path = path.with_extension("zip");
        }
        let mm_name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| crate::i18n::trc("未命名.mm").to_string());
        let base = self.map_base_dir();
        match crate::media::pack_map_zip(&self.map, base.as_deref(), &mm_name) {
            Ok((bytes, summary)) => match write_file_atomic(&path, &bytes) {
                Ok(()) => {
                    let mut msg = crate::ui_fmt!(
                        "已打包 {} 个文件（{} 字节）到 {}",
                        summary.entry_count,
                        summary.bytes,
                        path.display()
                    );
                    if !summary.missing.is_empty() {
                        msg.push_str(&crate::ui_fmt!(
                            "；{} 个缺失资源未纳入：{}",
                            summary.missing.len(),
                            summary.missing.join("、")
                        ));
                    }
                    self.set_status(ctx, msg);
                }
                Err(e) => self.set_status(ctx, crate::ui_fmt!("写入 ZIP 失败：{e}")),
            },
            Err(e) => self.set_status(ctx, crate::ui_fmt!("打包失败：{e}")),
        }
    }

    /// 解包用户选择的 ZIP 到新目录，并打开其中第一个 `.mm`（T31）。
    pub(crate) fn unpack_zip_dialog(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("解包 ZIP")) {
            return;
        }
        let Some(zip_path) =
            crate::platform::pick_file(crate::i18n::trc("选择要解包的 ZIP"), &["zip"])
        else {
            return;
        };
        let Some(parent) = crate::platform::pick_folder(crate::i18n::trc("选择解包位置"))
        else {
            return;
        };
        let bytes = match std::fs::read(&zip_path) {
            Ok(b) => b,
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取 ZIP 失败：{e}"));
                return;
            }
        };
        let stem = zip_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(crate::i18n::trc("解包"));
        let mut dest = parent.join(stem);
        let mut seq = 1usize;
        while dest.exists() {
            dest = parent.join(format!("{stem}-{seq}"));
            seq += 1;
        }
        match crate::media::unpack_zip_bytes(&bytes, &dest) {
            Ok(result) => {
                let mm = result
                    .mm_files
                    .iter()
                    .find(|f| !f.contains('/'))
                    .or_else(|| result.mm_files.first())
                    .cloned();
                if let Some(mm) = mm {
                    let mm_path = dest.join(mm.replace('/', std::path::MAIN_SEPARATOR_STR));
                    self.open_path_with_backup(&mm_path, ctx);
                    self.set_status(
                        ctx,
                        crate::ui_fmt!(
                            "已解包 {} 个文件到 {} 并打开 {}",
                            result.files.len(),
                            dest.display(),
                            mm_path.display()
                        ),
                    );
                } else {
                    self.set_status(
                        ctx,
                        crate::ui_fmt!(
                            "已解包 {} 个文件到 {}（未发现 .mm 地图）",
                            result.files.len(),
                            dest.display()
                        ),
                    );
                }
            }
            Err(e) => self.set_status(ctx, crate::ui_fmt!("解包失败：{e}")),
        }
    }
}
