//! 三区拖拽提交逻辑。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 三区拖拽提交
    // -----------------------------------------------------------------------

    /// 结束节点拖拽：支持多选整组移动/复制、顶层去重、按文档顺序、循环拒绝与
    /// 原子失败；一次撤销（T21）。
    pub(crate) fn finish_drag(&mut self, ctx: &Context) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let Some(drop) = self.drop_target.take() else {
            self.clear_drag_source_tracking();
            return;
        };
        // T26：拖拽源文档与当前扁平文档不同 → 跨图拖放（默认复制整棵子树，源文档不变）。
        let source_uid = self.tabs.drag_source_uid.take();
        // 拖拽启动时源窗格的专注/仅路径视图约束（T46/T47）：约束跨图复制的源节点可见性。
        let source_focus_root = self.tabs.drag_source_focus_root.take();
        let source_path_only = self.tabs.drag_source_path_only.take();
        let same_doc = source_uid
            .map(|u| u == self.current_doc_uid())
            .unwrap_or(true);
        // T47 只读：禁止任何拖动提交（同图移动/复制与跨图复制/资源写入都受保护）。
        if !self.ensure_writable(ctx, crate::i18n::trc("拖动节点")) {
            return;
        }
        if !same_doc {
            self.finish_cross_doc_drop(
                drag,
                drop,
                source_uid.unwrap_or(0),
                source_focus_root,
                source_path_only,
                ctx,
            );
            return;
        }
        let copy = drag.copy || ctx.input(|i| i.modifiers.command);
        let group = self.drag_group_for(drag.id);
        if group.is_empty() {
            return;
        }
        if group
            .iter()
            .any(|id| self.map.is_root(*id) || self.focus_root == Some(*id))
        {
            self.set_status(
                ctx,
                if copy {
                    crate::i18n::trc("根节点/专注临时根不能复制为其他分支")
                } else {
                    crate::i18n::trc("根节点/专注临时根不能移动")
                },
            );
            return;
        }
        // 组内节点不能充当落点；遇到时整次操作拒绝，避免任何部分执行。
        if group.contains(&drop.node_id) {
            return;
        }
        if !copy
            && group
                .iter()
                .any(|id| self.map.is_descendant_of(drop.node_id, *id))
        {
            self.set_status(
                ctx,
                crate::i18n::trc("不能把选中的节点移动到自己或自己的子节点下"),
            );
            return;
        }

        let view_root = self.view_root_id();
        let (new_parent, base_index, new_pos) = match drop.zone {
            DropZone::RootLeft => {
                let idx = self
                    .map
                    .find(view_root)
                    .map(|n| n.children.len())
                    .unwrap_or(0);
                let pos = if view_root == self.map.root.id {
                    Some("left".to_string())
                } else {
                    None
                };
                (view_root, idx, pos)
            }
            DropZone::RootRight => {
                let idx = self
                    .map
                    .find(view_root)
                    .map(|n| n.children.len())
                    .unwrap_or(0);
                let pos = if view_root == self.map.root.id {
                    Some("right".to_string())
                } else {
                    None
                };
                (view_root, idx, pos)
            }
            DropZone::Into => {
                let Some(node) = self.map.find(drop.node_id) else {
                    return;
                };
                let idx = node.children.len();
                (drop.node_id, idx, None)
            }
            DropZone::Before | DropZone::After => {
                let Some(parent) = self.map.parent_of(drop.node_id) else {
                    return;
                };
                let Some(target_idx) = self.map.index_of(parent, drop.node_id) else {
                    return;
                };
                let idx = if drop.zone == DropZone::Before {
                    target_idx
                } else {
                    target_idx + 1
                };
                let pos = if parent == self.map.root.id {
                    self.map.find(drop.node_id).and_then(|n| n.position.clone())
                } else {
                    None
                };
                (parent, idx, pos)
            }
        };
        // 目标父节点必须存在；移动时还不能位于任一源节点自身或子树内（阻止循环）。
        if self.map.find(new_parent).is_none() {
            return;
        }
        if !copy
            && group
                .iter()
                .any(|id| *id == new_parent || self.map.is_descendant_of(new_parent, *id))
        {
            self.set_status(
                ctx,
                crate::i18n::trc("不能把选中的节点移动到自己或自己的子节点下"),
            );
            return;
        }

        let root_id = self.map.root.id;
        let before_dirty = self.dirty;
        if copy {
            let mut subtrees = Vec::with_capacity(group.len());
            for id in &group {
                let Some(subtree) = self.map.find(*id).cloned() else {
                    return;
                };
                subtrees.push(subtree);
            }
            self.push_undo();
            let mut new_ids = Vec::with_capacity(group.len());
            for (offset, subtree) in subtrees.into_iter().enumerate() {
                let Some(new_id) =
                    self.map
                        .insert_subtree(new_parent, subtree, Some(base_index + offset))
                else {
                    if let Some(prev) = self.undo.pop() {
                        self.map = prev;
                        self.dirty = before_dirty;
                    }
                    self.set_status(ctx, crate::i18n::trc("复制失败；未修改文档"));
                    return;
                };
                if let Some(node) = self.map.find_mut(new_id) {
                    // 根级节点才保留分支方向；复制到非根层级时清除根级 POSITION。
                    node.position = if new_parent == root_id {
                        new_pos.clone()
                    } else {
                        None
                    };
                }
                new_ids.push(new_id);
            }
            let Some(&fallback) = new_ids.first() else {
                if let Some(prev) = self.undo.pop() {
                    self.map = prev;
                    self.dirty = before_dirty;
                }
                return;
            };
            let primary = group
                .iter()
                .position(|id| *id == drag.id)
                .and_then(|idx| new_ids.get(idx).copied())
                .unwrap_or(fallback);
            self.touch();
            self.select_group(&new_ids, primary);
            self.ensure_visible_pending = Some(primary);
            let status = if group.len() == 1 {
                crate::i18n::trc("已复制节点（Ctrl 拖动）").to_string()
            } else {
                crate::ui_fmt!("已复制 {} 个节点（Ctrl 拖动）", group.len())
            };
            self.set_status(ctx, status);
            return;
        }

        // 移动：先计算组内处于目标位置之前的节点数，摘除后修正插入下标。
        let removed_before = group
            .iter()
            .filter(|id| {
                self.map.parent_of(**id) == Some(new_parent)
                    && self
                        .map
                        .index_of(new_parent, **id)
                        .map(|idx| idx < base_index)
                        .unwrap_or(false)
            })
            .count();
        let insert_index = base_index.saturating_sub(removed_before);
        self.push_undo();
        let Some(detached) = self.detach_nodes_for_move(&group) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = before_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("移动失败；未修改文档"));
            return;
        };
        if let Some(parent_node) = self.map.find_mut(new_parent) {
            let at = insert_index.min(parent_node.children.len());
            parent_node.children.splice(at..at, detached);
            parent_node.folded = false;
        } else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = before_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("移动失败；未修改文档"));
            return;
        }
        for id in &group {
            if let Some(node) = self.map.find_mut(*id) {
                if new_parent == root_id {
                    if let Some(pos) = &new_pos {
                        node.position = Some(pos.clone());
                    }
                }
            }
        }
        self.touch();
        self.select_group(&group, drag.id);
        self.ensure_visible_pending = Some(drag.id);
        let status = if group.len() == 1 {
            crate::i18n::trc("已移动节点").to_string()
        } else {
            crate::ui_fmt!("已移动 {} 个节点", group.len())
        };
        self.set_status(ctx, status);
    }

    /// T26：跨图拖放结算——把源文档的拖拽组整棵子树**复制**到当前（目标）文档的落点位置。
    ///
    /// - 源文档完全不修改（不删除/不移动节点，不写文件）；只读模式（T47）下即使直接调用也会拒绝；
    /// - 源拖拽组按源文档选区与拖拽启动时源窗格的专注/仅路径视图约束计算：根节点/专注临时根拒绝，
    ///   T23 过滤隐藏或投影之外的节点不参与复制（T46/T47/T23 与分屏的隔离）；
    /// - 复制沿用既有复制规则（`MindMap::insert_subtree`）：目标分配全新运行期 ID，复制节点清除文件内 ID、
    ///   全部箭头链接与保存风险标记，并清掉源文档的 T23 过滤隐藏标记（到目标后由目标过滤重新计算）；
    /// - 落点换算与同图拖放一致：专注模式（T47）下的根区块以当前专注临时根为插入父节点；根级落点才保留分支方向；
    /// - 图片资源交给 [`crate::media::migrate_copied_resources`]（T29–T31 同一套规则）：目标已保存时复制到目标
    ///   目录并改写为相对路径（不覆盖同名不同内容、相同内容复用、缺失保留原引用、暂存图片写入目标 images/ 且
    ///   不消费源 token）；目标未保存时相对引用改写为绝对路径、暂存图片注册为新的独立 token；失败由 media
    ///   回滚本次新建文件并整体放弃，不留下半套目标修改；源文件/源图绝不修改或删除；
    /// - 根节点、源节点缺失、目标父节点无效、源标签页已关闭等失败情况不修改目标文档与撤销/重做栈。
    pub(in crate::app) fn finish_cross_doc_drop(
        &mut self,
        drag: Dragging,
        drop: DropTarget,
        source_uid: u64,
        source_focus_root: Option<NodeId>,
        source_path_only: Option<NodeId>,
        ctx: &Context,
    ) {
        // T47 只读模式：直接调用也要阻止跨图复制与资源写入（finish_drag 已先给出提示）。
        if !self.ensure_writable(ctx, crate::i18n::trc("拖动节点")) {
            return;
        }
        // 源文档：正常流程中它是另一窗格的文档（临时交换后位于 split_other_idx）；兜底查找同 uid 的非活动条目。
        let Some(src_idx) = self
            .split_other_idx()
            .filter(|&i| self.tabs.entries[i].uid == source_uid)
            .or_else(|| {
                self.tabs
                    .entries
                    .iter()
                    .position(|t| t.uid == source_uid && t.uid != self.current_doc_uid())
            })
        else {
            self.set_status(
                ctx,
                crate::i18n::trc("跨图拖放失败：源标签页已关闭；文档未修改"),
            );
            return;
        };
        let (group, subtrees, source_dir) = {
            let src_doc = &self.tabs.entries[src_idx].doc;
            let group = drag_group_in_doc(src_doc, drag.id, source_focus_root, source_path_only);
            if group.is_empty() {
                self.set_status(
                    ctx,
                    crate::i18n::trc("跨图拖放失败：源节点已不存在或不在当前视图内（被过滤/专注/仅路径隐藏）；文档未修改"),
                );
                return;
            }
            if group
                .iter()
                .any(|id| src_doc.map.is_root(*id) || source_focus_root == Some(*id))
            {
                self.set_status(
                    ctx,
                    crate::i18n::trc("根节点/专注临时根不能跨图拖放；文档未修改"),
                );
                return;
            }
            let mut subtrees: Vec<Node> = group
                .iter()
                .filter_map(|id| src_doc.map.find(*id).cloned())
                .collect();
            if subtrees.len() != group.len() {
                self.set_status(
                    ctx,
                    crate::i18n::trc("跨图拖放失败：源节点已不存在；文档未修改"),
                );
                return;
            }
            // T23 过滤隐藏标记只属于源文档视图，不能随复制带到目标文档；由目标 touch 重新计算可见性。
            for node in &mut subtrees {
                clear_filter_hidden_in_subtree(node);
            }
            let source_dir = src_doc
                .file_path
                .as_ref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf());
            (group, subtrees, source_dir)
        };

        // 目标落点换算（与同图拖放一致）：专注模式下根区块插入到专注临时根下（T47），其余按真实根。
        let view_root = self.view_root_id();
        let root_id = self.map.root.id;
        let (new_parent, base_index, new_pos) = match drop.zone {
            DropZone::RootLeft | DropZone::RootRight => {
                let idx = self
                    .map
                    .find(view_root)
                    .map(|n| n.children.len())
                    .unwrap_or(0);
                let pos = if view_root == root_id {
                    Some(
                        if drop.zone == DropZone::RootLeft {
                            "left"
                        } else {
                            "right"
                        }
                        .to_string(),
                    )
                } else {
                    None
                };
                (view_root, idx, pos)
            }
            DropZone::Into => {
                let Some(node) = self.map.find(drop.node_id) else {
                    self.set_status(
                        ctx,
                        crate::i18n::trc("跨图拖放失败：目标节点不存在；文档未修改"),
                    );
                    return;
                };
                let idx = node.children.len();
                (drop.node_id, idx, None)
            }
            DropZone::Before | DropZone::After => {
                let Some(parent) = self.map.parent_of(drop.node_id) else {
                    self.set_status(
                        ctx,
                        crate::i18n::trc("跨图拖放失败：目标节点不存在；文档未修改"),
                    );
                    return;
                };
                let Some(target_idx) = self.map.index_of(parent, drop.node_id) else {
                    self.set_status(
                        ctx,
                        crate::i18n::trc("跨图拖放失败：目标节点不存在；文档未修改"),
                    );
                    return;
                };
                let idx = if drop.zone == DropZone::Before {
                    target_idx
                } else {
                    target_idx + 1
                };
                let pos = if parent == root_id {
                    self.map.find(drop.node_id).and_then(|n| n.position.clone())
                } else {
                    None
                };
                (parent, idx, pos)
            }
        };
        if self.map.find(new_parent).is_none() {
            self.set_status(
                ctx,
                crate::i18n::trc("跨图拖放失败：目标父节点不存在；文档未修改"),
            );
            return;
        }
        let target_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());

        // 1) 先在目标地图副本上完成插入（纯内存；失败直接放弃，不触碰目标文档与撤销/重做栈）。
        let mut staged = self.map.clone();
        let mut new_ids: Vec<NodeId> = Vec::with_capacity(subtrees.len());
        for (offset, subtree) in subtrees.into_iter().enumerate() {
            let Some(new_id) =
                staged.insert_subtree(new_parent, subtree, Some(base_index + offset))
            else {
                self.set_status(
                    ctx,
                    crate::i18n::trc("跨图复制失败：目标地图未能插入子树；文档未修改"),
                );
                return;
            };
            if let Some(node) = staged.find_mut(new_id) {
                // 与同图 Ctrl 复制一致：只有插入到根级时才保留分支方向，非根层级清除根级 POSITION。
                node.position = if new_parent == root_id {
                    new_pos.clone()
                } else {
                    None
                };
            }
            new_ids.push(new_id);
        }
        let Some(&primary_fallback) = new_ids.first() else {
            return;
        };

        // 2a) 自定义图标资源迁移（T37 + T26）：对齐 T31 资源迁移规则；先迁移图标，若随后
        //     图片迁移失败则删除本次已写入的图标文件，不留下半套目标修改。
        let (icon_mapping, icon_report, icon_created) = {
            let copied_nodes: Vec<&Node> =
                new_ids.iter().filter_map(|id| staged.find(*id)).collect();
            match crate::icons::migrate_copied_icons(
                &copied_nodes,
                source_dir.as_deref(),
                target_dir.as_deref(),
            ) {
                Ok(v) => v,
                Err(e) => {
                    self.set_status(ctx, crate::ui_fmt!("跨图复制失败：{e}；文档未修改"));
                    return;
                }
            }
        };
        // 2b) 图片资源迁移：复用 media.rs 的 T29–T31 规则（扫描/唯一命名/复制/改写/暂存图片/失败回滚）。
        let (mapping, report) = {
            let copied_nodes: Vec<&Node> =
                new_ids.iter().filter_map(|id| staged.find(*id)).collect();
            match crate::media::migrate_copied_resources(
                &copied_nodes,
                source_dir.as_deref(),
                target_dir.as_deref(),
            ) {
                Ok(v) => v,
                Err(e) => {
                    // 图片迁移失败：回滚本次已写入目标目录的图标文件。
                    for path in &icon_created {
                        let _ = std::fs::remove_file(path);
                    }
                    self.set_status(ctx, crate::ui_fmt!("跨图复制失败：{e}；文档未修改"));
                    return;
                }
            }
        };
        // 只改写本次复制出的新节点；目标文档原有节点的同名 src/图标引用保持不动。
        if !mapping.is_empty() {
            for &id in &new_ids {
                if let Some(node) = staged.find_mut(id) {
                    rewrite_node_img_srcs_with_mapping(node, &mapping);
                }
            }
        }
        if !icon_mapping.is_empty() {
            for &id in &new_ids {
                if let Some(node) = staged.find_mut(id) {
                    rewrite_node_icon_codes_with_mapping(node, &icon_mapping);
                }
            }
        }

        // 3) 提交：一次撤销记录（目标文档），选中新节点并保证其可见；重做栈按正常编辑清空。
        let primary = group
            .iter()
            .position(|id| *id == drag.id)
            .and_then(|idx| new_ids.get(idx).copied())
            .unwrap_or(primary_fallback);
        self.push_undo();
        self.map = staged;
        self.touch();
        self.select_group(&new_ids, primary);
        self.ensure_visible_pending = Some(primary);
        let image_note = if report.copied + report.reused == 0 && report.missing.is_empty() {
            String::new()
        } else {
            crate::ui_fmt!(
                "图片资源：复制 {}、复用/保留 {}、缺失 {}",
                report.copied,
                report.reused,
                report.missing.len()
            )
        };
        let icon_note =
            if icon_report.copied + icon_report.reused == 0 && icon_report.missing.is_empty() {
                String::new()
            } else {
                crate::ui_fmt!(
                    "自定义图标：复制 {}、复用/保留 {}、缺失 {}",
                    icon_report.copied,
                    icon_report.reused,
                    icon_report.missing.len()
                )
            };
        let resource_note = match (image_note.is_empty(), icon_note.is_empty()) {
            (true, true) => String::new(),
            (false, true) => crate::ui_fmt!("，{image_note}"),
            (true, false) => crate::ui_fmt!("，{icon_note}"),
            (false, false) => crate::ui_fmt!("，{image_note}；{icon_note}"),
        };
        let status = if new_ids.len() == 1 {
            crate::ui_fmt!("已跨图复制 1 个节点（默认复制，源图未修改）{resource_note}")
        } else {
            crate::ui_fmt!(
                "已跨图复制 {} 个顶层节点（默认复制，源图未修改）{resource_note}",
                new_ids.len()
            )
        };
        self.set_status(ctx, status);
    }
}
