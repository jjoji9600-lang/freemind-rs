//! T70：增量撤销历史（结构共享的持久化快照栈）。
//!
//! 背景：T68 基线中 100k 节点宽树保存 120 个整图 `MindMap` 快照，进程工作集达到约
//! 6.66 GiB（默认 6 GiB 安全预算下只能完成 111 步）。本模块把撤销/重做快照改成
//! **按节点内容结构共享的持久化树**：
//! - 每次压栈时把当前地图与“上一个快照”逐节点比较（按运行期 `NodeId` 对应、比较节点
//!   内容，不含子节点列表），内容与子节点列表都未变化的节点/子树直接复用上一快照的存储，
//!   只有被修改节点到根路径上的记录和子节点块需要新分配；
//! - 子节点列表按 64 项分块存储，修改一个子节点时只有所在块及其前缀路径需要复制，
//!   同层其余块与旧快照共享；
//! - 记录与块使用引用计数，快照被弹出/淘汰（超过 120 条）/清空时立即归还不再被引用的
//!   记录和块，避免历史长期增长造成泄漏；
//! - 对外 `pop()` 返回完整 `MindMap`，语义与原整图快照一致（包括 `next_id`、版本、未知
//!   map 级元素，以及 T22 的“搜索临时展开不进入历史、过滤隐藏标记清除”约定）。
//!
//! 说明：节点比较忽略 `filter_hidden` / `filter_unfolded`（快照始终保存为 `false`，与
//! `clear_filter_visibility` 后的整图克隆一致）；`folded` 使用调用方传入的搜索折叠覆盖值，
//! 从而不必为快照克隆整棵地图。

use crate::model::{MindMap, Node, NodeId};
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};

/// 子节点列表分块大小：块越小，修改单个子节点时需要复制的条目越少。
const CHUNK: usize = 64;
/// 撤销历史保留上限（与原实现 `undo.len() > 120` 淘汰最旧快照一致）。
const MAX_SNAPSHOTS: usize = 120;

type RecordId = usize;
type ListId = usize;

/// 上一快照 `NodeId -> 记录` 索引；键是连续小整数节点 id，用轻量 FNV-1a 哈希代替默认 SipHash。
type IndexMap = HashMap<NodeId, RecordId, BuildHasherDefault<FastHasher>>;

/// FNV-1a 64 位哈希器（仅用于节点 id 索引；不用于持久化或安全场景）。
#[derive(Clone)]
struct FastHasher(u64);

impl Default for FastHasher {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for FastHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= byte as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// 节点记录：只保存节点自身内容（`children` 清空）与子节点列表头；`refs` 为引用计数。
struct NodeRecord {
    node: Node,
    children: Option<ListId>,
    refs: u32,
}

/// 子节点列表块：`items` 为子节点记录 id（按顺序），`tail` 指向下一块；`refs` 为引用计数。
///
/// 块自身持有每个 item 记录与 `tail` 块的各一个引用，因此复制/复用块时不需要额外的尾部引用。
struct ListChunk {
    items: Vec<RecordId>,
    tail: Option<ListId>,
    refs: u32,
}

/// 一个历史快照：根记录 + 导图级元数据模板（模板的根节点为占位节点）。
struct Snapshot {
    root: RecordId,
    template: MindMap,
}

/// 增量撤销历史栈。对外行为与旧的 `Vec<MindMap>` 一致：`push`/`pop`/`len`/`is_empty`/`clear`。
pub(crate) struct UndoStack {
    snapshots: VecDeque<Snapshot>,
    nodes: Vec<Option<NodeRecord>>,
    lists: Vec<Option<ListChunk>>,
    free_nodes: Vec<RecordId>,
    free_lists: Vec<ListId>,
    /// 仅供 `last`/`iter` 访问器按需实体化的缓存（测试读取历史快照内容用；生产路径不调用，
    /// 因而不会额外占用内存）。
    cache: Vec<MindMap>,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new()
    }
}

impl UndoStack {
    pub(crate) fn new() -> Self {
        Self {
            snapshots: VecDeque::new(),
            nodes: Vec::new(),
            lists: Vec::new(),
            free_nodes: Vec::new(),
            free_lists: Vec::new(),
            cache: Vec::new(),
        }
    }

    #[cfg_attr(not(test), allow(dead_code))] // 供自动测试断言历史长度/内容（生产路径用 is_empty）
    pub(crate) fn len(&self) -> usize {
        self.snapshots.len()
    }

    /// 内部存储统计：`(占用节点记录槽位数, 占用子节点块槽位数, 快照数)`，供 T70 基准与调试用。
    #[cfg_attr(not(feature = "perf"), allow(dead_code))]
    pub(crate) fn storage_stats(&self) -> (usize, usize, usize) {
        (
            self.nodes.iter().filter(|slot| slot.is_some()).count(),
            self.lists.iter().filter(|slot| slot.is_some()).count(),
            self.snapshots.len(),
        )
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.snapshots.is_empty()
    }

    /// 清空历史并归还全部记录/块。
    pub(crate) fn clear(&mut self) {
        self.cache.clear();
        while let Some(snapshot) = self.snapshots.pop_back() {
            self.release_node(snapshot.root);
        }
        debug_assert!(
            self.nodes.iter().all(Option::is_none) && self.lists.iter().all(Option::is_none),
            "清空撤销历史后仍存在未释放的记录或子节点块"
        );
        self.nodes.clear();
        self.lists.clear();
        self.free_nodes.clear();
        self.free_lists.clear();
    }

    /// 把当前地图压入历史（不复制整棵地图）。
    ///
    /// - `map`：当前地图的只读引用；
    /// - `search_folds`：T22 搜索临时展开的覆盖值 `(节点 id, 原折叠状态)`，历史快照按它保存
    ///   `folded`，保证搜索临时展开不进入历史；过滤视图标记 `filter_hidden` /
    ///   `filter_unfolded` 一律不保存。
    ///
    /// 超过 120 条时淘汰最旧快照并归还其独占存储。
    pub(crate) fn push_from(&mut self, map: &MindMap, search_folds: &[(NodeId, bool)]) {
        if map.root.id == 0 {
            // 占位根不是有效地图，忽略（防御内部误用）。
            return;
        }
        let fold_overrides: HashMap<NodeId, bool> = search_folds.iter().copied().collect();
        let prev_index = match self.snapshots.back() {
            Some(last) => self.index_snapshot(last.root),
            None => IndexMap::default(),
        };
        let root = self.intern_node(&map.root, &prev_index, &fold_overrides);
        let template = map.metadata_with_placeholder_root();
        self.cache.clear();
        self.snapshots.push_back(Snapshot { root, template });
        while self.snapshots.len() > MAX_SNAPSHOTS {
            if let Some(old) = self.snapshots.pop_front() {
                self.release_node(old.root);
            }
        }
    }

    /// 弹出最近一个快照并实体化为完整地图；没有历史时返回 `None`。
    pub(crate) fn pop(&mut self) -> Option<MindMap> {
        self.cache.clear();
        let snapshot = self.snapshots.pop_back()?;
        let mut map = snapshot.template;
        map.root = self.build_node(snapshot.root);
        self.release_node(snapshot.root);
        Some(map)
    }

    /// 读取最近一个快照的地图副本（测试/校验用；按需实体化，会额外复制一次地图）。
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn last(&mut self) -> Option<&MindMap> {
        self.cache.clear();
        let (root, mut map) = {
            let snapshot = self.snapshots.back()?;
            (snapshot.root, snapshot.template.clone())
        };
        map.root = self.build_node(root);
        self.cache.push(map);
        self.cache.last()
    }

    /// 依次实体化全部快照（测试/校验用；按需复制，生产路径不调用）。
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn iter(&mut self) -> std::slice::Iter<'_, MindMap> {
        self.cache.clear();
        let mut materialized = Vec::with_capacity(self.snapshots.len());
        for snapshot in &self.snapshots {
            let mut map = snapshot.template.clone();
            map.root = self.build_node(snapshot.root);
            materialized.push(map);
        }
        self.cache = materialized;
        self.cache.iter()
    }

    // -----------------------------------------------------------------------
    // 持久化存储：分配、引用计数与实体化
    // -----------------------------------------------------------------------

    fn alloc_node(&mut self, record: NodeRecord) -> RecordId {
        if let Some(id) = self.free_nodes.pop() {
            self.nodes[id] = Some(record);
            id
        } else {
            self.nodes.push(Some(record));
            self.nodes.len() - 1
        }
    }

    fn alloc_list(&mut self, chunk: ListChunk) -> ListId {
        if let Some(id) = self.free_lists.pop() {
            self.lists[id] = Some(chunk);
            id
        } else {
            self.lists.push(Some(chunk));
            self.lists.len() - 1
        }
    }

    fn inc_node(&mut self, id: RecordId) {
        if let Some(record) = self.nodes.get_mut(id).and_then(Option::as_mut) {
            record.refs += 1;
        }
    }

    fn inc_list(&mut self, id: ListId) {
        if let Some(chunk) = self.lists.get_mut(id).and_then(Option::as_mut) {
            chunk.refs += 1;
        }
    }

    /// 归还一个节点记录引用；引用计数归零时递归归还其子节点列表。
    fn release_node(&mut self, id: RecordId) {
        let zero = match self.nodes.get_mut(id).and_then(Option::as_mut) {
            Some(record) => {
                debug_assert!(record.refs > 0, "撤销历史节点引用计数下溢");
                record.refs -= 1;
                record.refs == 0
            }
            None => return,
        };
        if zero {
            if let Some(record) = self.nodes[id].take() {
                self.free_nodes.push(id);
                if let Some(children) = record.children {
                    self.release_list(children);
                }
            }
        }
    }

    /// 归还一个子节点列表块引用；计数归零时释放块内各子节点与后续块（用循环避免长链递归过深）。
    fn release_list(&mut self, id: ListId) {
        let mut current = Some(id);
        while let Some(list_id) = current {
            let zero = match self.lists.get_mut(list_id).and_then(Option::as_mut) {
                Some(chunk) => {
                    debug_assert!(chunk.refs > 0, "撤销历史子节点块引用计数下溢");
                    chunk.refs -= 1;
                    chunk.refs == 0
                }
                None => break,
            };
            if !zero {
                break;
            }
            let Some(chunk) = self.lists[list_id].take() else {
                break;
            };
            self.free_lists.push(list_id);
            current = chunk.tail;
            for item in chunk.items {
                self.release_node(item);
            }
        }
    }

    /// 实体化一个节点记录（克隆其内容并递归重建子节点）。
    fn build_node(&self, id: RecordId) -> Node {
        let record = self.nodes[id]
            .as_ref()
            .expect("撤销历史节点记录缺失（内部不变量被破坏）");
        let mut node = record.node.clone();
        node.children = match record.children {
            Some(head) => self.build_children(head),
            None => Vec::new(),
        };
        node
    }

    /// 实体化一整串子节点块。
    fn build_children(&self, head: ListId) -> Vec<Node> {
        let mut children = Vec::new();
        let mut current = Some(head);
        while let Some(list_id) = current {
            let chunk = self.lists[list_id]
                .as_ref()
                .expect("撤销历史子节点块缺失（内部不变量被破坏）");
            for &item in &chunk.items {
                children.push(self.build_node(item));
            }
            current = chunk.tail;
        }
        children
    }

    /// 为上一个快照建立 `NodeId -> 节点记录` 索引（每次压栈时按需构建，用完即弃）。
    ///
    /// 使用 FNV-1a 的轻量哈希（NodeId 是连续小整数），比默认 SipHash 在大图（10 万节点）
    /// 下显著减少每次压栈的哈希开销；索引只在本次压栈期间存活，不随快照保留。
    fn index_snapshot(&self, root: RecordId) -> IndexMap {
        let mut index = IndexMap::default();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Some(record) = self.nodes[id].as_ref() else {
                continue;
            };
            index.insert(record.node.id, id);
            let mut current = record.children;
            while let Some(list_id) = current {
                let Some(chunk) = self.lists[list_id].as_ref() else {
                    break;
                };
                for &item in &chunk.items {
                    stack.push(item);
                }
                current = chunk.tail;
            }
        }
        index
    }

    /// 判断持久化记录 `record_id` 的整棵子树是否与当前地图中的 `live` 子树完全一致
    /// （节点自身内容按搜索折叠覆盖值比较，忽略过滤隐藏标记）。
    ///
    /// 只读比较、不做任何分配：未变化的子树据此整棵复用上一快照的记录。
    fn subtree_equals(
        &self,
        record_id: RecordId,
        live: &Node,
        folds: &HashMap<NodeId, bool>,
    ) -> bool {
        let Some(record) = self.nodes[record_id].as_ref() else {
            return false;
        };
        let effective_folded = folds.get(&live.id).copied().unwrap_or(live.folded);
        if !same_content(&record.node, live, effective_folded) {
            return false;
        }
        self.children_equal_live(record.children, &live.children, folds)
    }

    /// 判断持久化的子节点块链是否与当前子节点切片逐项一致（递归比较子树）。
    fn children_equal_live(
        &self,
        head: Option<ListId>,
        live: &[Node],
        folds: &HashMap<NodeId, bool>,
    ) -> bool {
        if live.is_empty() {
            return head.is_none();
        }
        let Some(mut current) = head else {
            return false;
        };
        let mut index = 0usize;
        loop {
            let Some(chunk) = self.lists[current].as_ref() else {
                return false;
            };
            for &item in &chunk.items {
                if index >= live.len() || !self.subtree_equals(item, &live[index], folds) {
                    return false;
                }
                index += 1;
            }
            match chunk.tail {
                Some(tail) => current = tail,
                None => return index == live.len(),
            }
        }
    }

    /// 把一个节点写入持久化存储（与上一快照共享未变化的部分），返回带一个所有权的记录 id。
    fn intern_node(
        &mut self,
        node: &Node,
        prev_index: &IndexMap,
        folds: &HashMap<NodeId, bool>,
    ) -> RecordId {
        let effective_folded = folds.get(&node.id).copied().unwrap_or(node.folded);
        let prev_id = prev_index.get(&node.id).copied();
        // 快速路径：整棵子树与上一快照相同则直接复用记录，不分配任何临时结构。
        if let Some(id) = prev_id {
            if self.subtree_equals(id, node, folds) {
                self.inc_node(id);
                return id;
            }
        }
        // 慢路径：子树有变化。读取上一快照中同 id 节点的子节点列表用于前缀复用，
        // 然后只为变化的节点/子节点块分配新记录。
        let prev_children = prev_id.and_then(|id| self.nodes[id].as_ref().and_then(|r| r.children));
        let children = self.intern_children(&node.children, prev_children, prev_index, folds);
        // 新建记录：只克隆节点自身内容（不克隆子树），`children` 置空。
        // 注意：不能写成 `node.clone()` 再清空 children——那会先复制整棵子树（时间与
        // 临时内存都是 O(子树大小)，深树首步甚至达到 O(n·深度)），也不能用 `clear()`
        // 保留空容量缓冲区（曾因此在 10 万节点宽树多占数百 MiB）。这里逐字段只复制
        // 节点自身内容，`children` 直接从空 Vec 开始。
        let mut stored = clone_node_without_children(node);
        stored.folded = effective_folded;
        let record = NodeRecord {
            node: stored,
            children,
            refs: 1,
        };
        self.alloc_node(record)
    }

    /// 把一段子节点列表按 64 项分块写入持久化存储，优先复用上一快照中相同的前缀块。
    ///
    /// 返回的列表头带一个所有权（调用方负责转入记录或释放）。
    fn intern_children(
        &mut self,
        children: &[Node],
        prev_list: Option<ListId>,
        prev_index: &IndexMap,
        folds: &HashMap<NodeId, bool>,
    ) -> Option<ListId> {
        if children.is_empty() {
            return None;
        }
        // 快速路径：整段子节点列表（含子树）与上一快照一致时整体复用块链。
        if let Some(list_id) = prev_list {
            if self.children_equal_live(Some(list_id), children, folds) {
                self.inc_list(list_id);
                return Some(list_id);
            }
        }
        let take = children.len().min(CHUNK);
        let mut first_ids = Vec::with_capacity(take);
        for child in &children[..take] {
            first_ids.push(self.intern_node(child, prev_index, folds));
        }
        if let Some(list_id) = prev_list {
            let same_head = self.lists[list_id]
                .as_ref()
                .map(|chunk| chunk.items == first_ids)
                .unwrap_or(false);
            if same_head {
                // 首块相同、整段不相同：只可能是尾部有变化，构造新首块并递归处理剩余块。
                // 整段相同的快速路径已在上方处理，因此这里无需再调用 release。
                let prev_tail = self.lists[list_id].as_ref().and_then(|chunk| chunk.tail);
                let tail = self.intern_children(&children[take..], prev_tail, prev_index, folds);
                let chunk = ListChunk {
                    items: first_ids,
                    tail,
                    refs: 1,
                };
                return Some(self.alloc_list(chunk));
            }
        }
        // 首块条目不同：后续块仅在本块长度与上一块相同时才可能对齐。
        let prev_tail = prev_list.and_then(|list_id| {
            let chunk = self.lists[list_id].as_ref()?;
            (chunk.items.len() == take).then_some(chunk.tail).flatten()
        });
        let tail = self.intern_children(&children[take..], prev_tail, prev_index, folds);
        let chunk = ListChunk {
            items: first_ids,
            tail,
            refs: 1,
        };
        Some(self.alloc_list(chunk))
    }
}

/// 只复制节点自身内容（浅克隆各字段），`children` 为空、过滤隐藏标记清除。
///
/// 与 `Node::clone` 的区别是不复制子树：撤销历史的每条新记录只需要节点自身数据，
/// 子节点由持久化的分块列表单独保存，从而避免每次压栈都为整棵子树做一次克隆。
fn clone_node_without_children(node: &Node) -> Node {
    Node {
        id: node.id,
        text: node.text.clone(),
        children: Vec::new(),
        folded: node.folded,
        created: node.created.clone(),
        modified: node.modified.clone(),
        filter_hidden: false,
        filter_unfolded: false,
        position: node.position.clone(),
        color: node.color.clone(),
        background: node.background.clone(),
        link: node.link.clone(),
        extra_links: node.extra_links.clone(),
        style: node.style.clone(),
        max_width: node.max_width,
        wrap: node.wrap,
        padding_x: node.padding_x,
        padding_y: node.padding_y,
        border_color: node.border_color.clone(),
        border_width: node.border_width,
        border_dash: node.border_dash.clone(),
        font: node.font.clone(),
        icons: node.icons.clone(),
        cloud: node.cloud.clone(),
        cloud_shape: node.cloud_shape.clone(),
        edge: node.edge.clone(),
        note: node.note.clone(),
        note_html: node.note_html.clone(),
        rich_html: node.rich_html.clone(),
        attributes: node.attributes.clone(),
        attribute_layout: node.attribute_layout.clone(),
        arrowlinks: node.arrowlinks.clone(),
        file_id: node.file_id.clone(),
        extra_attrs: node.extra_attrs.clone(),
        extra_xml: node.extra_xml.clone(),
        save_risks: node.save_risks.clone(),
    }
}

/// 节点自身内容比较（不含 `children`、`filter_hidden` 与 `filter_unfolded`）；
/// `folded` 使用覆盖后的有效值（过滤视图展开不进入快照）。
///
/// 与 `Node` 的全部内容字段逐项比较，保证“内容相同即共享存储”不会漏掉任何会影响
/// 撤销/重做结果的字段（备注、富文本、属性、箭头、未知元素、保存风险等）。
fn same_content(prev: &Node, cur: &Node, effective_folded: bool) -> bool {
    prev.id == cur.id
        && prev.text == cur.text
        && prev.folded == effective_folded
        && prev.created == cur.created
        && prev.modified == cur.modified
        && prev.position == cur.position
        && prev.color == cur.color
        && prev.background == cur.background
        && prev.link == cur.link
        && prev.extra_links == cur.extra_links
        && prev.style == cur.style
        && prev.max_width == cur.max_width
        && prev.wrap == cur.wrap
        && prev.padding_x == cur.padding_x
        && prev.padding_y == cur.padding_y
        && prev.border_color == cur.border_color
        && prev.border_width == cur.border_width
        && prev.border_dash == cur.border_dash
        && prev.font == cur.font
        && prev.icons == cur.icons
        && prev.cloud == cur.cloud
        && prev.cloud_shape == cur.cloud_shape
        && prev.edge == cur.edge
        && prev.note == cur.note
        && prev.note_html == cur.note_html
        && prev.rich_html == cur.rich_html
        && prev.attributes == cur.attributes
        && prev.attribute_layout == cur.attribute_layout
        && prev.arrowlinks == cur.arrowlinks
        && prev.file_id == cur.file_id
        && prev.extra_attrs == cur.extra_attrs
        && prev.extra_xml == cur.extra_xml
        && prev.save_risks == cur.save_risks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_map() -> MindMap {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "A", None).unwrap();
        map.add_child(a, "A1", None).unwrap();
        map.add_child(1, "B", None).unwrap();
        map
    }

    /// 结构共享：修改一个节点后，新快照只新增修改路径上的记录/块，其余节点复用旧记录。
    #[test]
    fn 增量快照复用未变化记录并正确还原() {
        let mut map = sample_map();
        let mut stack = UndoStack::new();
        stack.push_from(&map, &[]);
        let nodes_before = stack.nodes.len();
        // 只改根文字：根记录新增、子节点与子节点块全部复用（子节点 id 不变）。
        map.root.text = "根2".into();
        stack.push_from(&map, &[]);
        let nodes_after = stack.nodes.len();
        assert!(
            nodes_after <= nodes_before + 1,
            "只修改根节点时应只新增根记录：before={nodes_before} after={nodes_after}"
        );
        // 弹出顺序与内容正确。
        let top = stack.pop().unwrap();
        assert_eq!(top.root.text, "根2");
        assert_eq!(top.total_nodes(), 4);
        let prev = stack.pop().unwrap();
        assert_eq!(prev.root.text, "根");
        assert_eq!(prev.total_nodes(), 4);
        assert!(stack.pop().is_none());
        // 两个快照都释放后，存储应完全归还（无泄漏）。
        assert!(stack.nodes.iter().all(Option::is_none));
        assert!(stack.lists.iter().all(Option::is_none));
    }

    /// 宽树下修改第一个子节点：只有根路径与首块被复制，其余块共享。
    #[test]
    fn 宽树单点修改只复制前缀块() {
        let mut map = MindMap::with_root_text("宽根");
        for i in 0..300 {
            map.add_child(1, format!("节点 {i}"), None).unwrap();
        }
        let mut stack = UndoStack::new();
        stack.push_from(&map, &[]);
        let first_nodes = stack.nodes.len();
        let first_lists = stack.lists.len();
        let first_child = map.root.children[0].id;
        map.find_mut(first_child).unwrap().text = "被修改".into();
        stack.push_from(&map, &[]);
        assert!(
            stack.nodes.len() <= first_nodes + 2,
            "300 子节点宽树只改一个节点，新增节点记录应不超过 2 个"
        );
        assert!(
            stack.lists.len() <= first_lists + 2,
            "300 子节点宽树只改一个节点，新增子节点块应不超过 2 个"
        );
        let top = stack.pop().unwrap();
        assert_eq!(top.total_nodes(), 301);
        assert!(top.root.children.iter().any(|c| c.text == "被修改"));
        let prev = stack.pop().unwrap();
        assert!(prev.root.children.iter().all(|c| c.text != "被修改"));
        assert_eq!(prev.total_nodes(), 301);
    }

    /// 超过 120 条时淘汰最旧快照并归还存储；新节点增删、折叠覆盖与过滤隐藏按约定保存。
    #[test]
    fn 淘汰最旧快照并归还存储且应用折叠覆盖() {
        let mut map = sample_map();
        let mut stack = UndoStack::new();
        for i in 0..130 {
            map.root.text = format!("根 {i}");
            stack.push_from(&map, &[]);
        }
        assert_eq!(stack.len(), 120);
        // 淘汰后最旧快照应是“根 10”。
        assert_eq!(stack.last().unwrap().root.text, "根 129");
        let mut len_check = 0;
        let mut first_text = String::new();
        for (i, snapshot) in stack.iter().enumerate() {
            len_check += 1;
            if i == 0 {
                first_text = snapshot.root.text.clone();
            }
        }
        assert_eq!(len_check, 120);
        assert_eq!(first_text, "根 10");
        // 折叠覆盖与过滤视图：搜索临时展开（folded 覆盖为 true）进入历史，
        // filter_hidden/filter_unfolded 被清除。
        let a = map.root.children[0].id;
        map.find_mut(a).unwrap().folded = false;
        map.find_mut(a).unwrap().filter_hidden = true;
        map.find_mut(a).unwrap().filter_unfolded = true;
        let mut with_folds = UndoStack::new();
        with_folds.push_from(&map, &[(a, true)]);
        let snap = with_folds.last().unwrap();
        let node = snap.find(a).unwrap();
        assert!(node.folded, "搜索折叠覆盖值应写入历史快照");
        assert!(!node.filter_hidden, "过滤临时隐藏标记不应进入历史");
        assert!(!node.filter_unfolded, "过滤临时展开标记不应进入历史");
        // 清空后存储完全归还。
        stack.clear();
        assert!(stack.is_empty());
        assert!(stack.nodes.iter().all(Option::is_none));
        assert!(stack.lists.iter().all(Option::is_none));
    }

    /// 重做栈复用同样结构，push_from/pop 往返后地图的元数据（next_id、未知 map 元素）保留。
    #[test]
    fn 快照保留导图元数据与下一次节点编号() {
        let mut map = sample_map();
        map.extra_attrs.push(("KEY".into(), "V".into()));
        map.extra_xml_before.push("<before/>".into());
        map.extra_xml_after.push("<after/>".into());
        let added = map.add_child(1, "尾部", None).unwrap();
        let mut stack = UndoStack::new();
        stack.push_from(&map, &[]);
        let mut restored = stack.pop().unwrap();
        assert_eq!(restored.extra_attrs, map.extra_attrs);
        assert_eq!(restored.extra_xml_before, map.extra_xml_before);
        assert_eq!(restored.extra_xml_after, map.extra_xml_after);
        assert_eq!(restored.total_nodes(), 5);
        // 下一次分配的节点编号应与原地图一致（next_id 随快照保留）。
        let mut original = map.clone();
        let next_restored = restored.add_child(1, "新节点", None).unwrap();
        let next_original = original.add_child(1, "新节点", None).unwrap();
        assert_eq!(next_restored, next_original);
        assert_ne!(next_restored, added);
    }

    /// 宽树连续 120 步编辑根节点：每步只应新增根记录，子节点块应全部复用（内存不随步数线性增长）。
    #[test]
    fn 宽树连续编辑根节点共享子节点块() {
        let mut map = MindMap::with_root_text("宽根");
        for i in 0..5000 {
            map.add_child(1, format!("节点 {i}"), None).unwrap();
        }
        let mut stack = UndoStack::new();
        for step in 0..120 {
            stack.push_from(&map, &[]);
            map.root.text = format!("根 {step}");
        }
        // 120 个根记录 + 5001 个节点记录（根每步内容不同；子节点全部共享）。
        assert!(
            stack.nodes.len() <= 5001 + 120,
            "节点记录数异常：{}",
            stack.nodes.len()
        );
        // 子节点列表：首块每步被新根记录引用（内容不变可共享），
        // 列表块总数应远小于 120 * (5000/64)。
        assert!(
            stack.lists.len() <= 120 + 80,
            "子节点块数异常：{}",
            stack.lists.len()
        );
        // 记录里清空 children 后不能保留整棵子树的空容量缓冲区，否则每步仍会占 O(子节点数) 内存。
        let retained_capacity: usize = stack
            .nodes
            .iter()
            .flatten()
            .map(|record| record.node.children.capacity())
            .sum();
        assert_eq!(retained_capacity, 0, "记录不应保留子节点缓冲区");
    }
}
