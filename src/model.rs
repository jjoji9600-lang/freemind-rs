//! 思维导图核心数据模型。
//!
//! 结构尽量与 FreeMind `.mm` 文件中的 XML 一一对应，方便无损导入/导出：
//!
//! ```xml
//! <node TEXT="..." POSITION="left|right" FOLDED="true" COLOR="#123456"
//!       BACKGROUND_COLOR="#ffffcc" LINK="https://..." STYLE="bubble">
//!   <font NAME="SansSerif" SIZE="12" BOLD="true" ITALIC="true"/>
//!   <icon BUILTIN="idea"/>
//!   <cloud COLOR="#ff0000"/>
//!   <edge COLOR="#00ff00" STYLE="bezier" WIDTH="2"/>
//!   <richcontent TYPE="NOTE"><html><body><p>备注</p></body></html></richcontent>
//!   <attribute NAME="k" VALUE="v"/>
//!   <arrowlink DESTINATION="ID_123"/>
//!   <node .../>  <!-- 子节点 -->
//! </node>
//! ```
//!
//! 节点 `id` 仅用于运行期的选中、布局与拖拽引用，不依赖文件里的 `ID_xxx`。

use std::collections::HashMap;

/// 运行期节点唯一 id（自增分配）。
pub type NodeId = u64;

/// 节点字体样式（对应 `<font>` 元素）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeFont {
    /// 字体名称，如 `SansSerif`
    pub name: Option<String>,
    /// 字号（FreeMind 以整数点存储）
    pub size: Option<f32>,
    pub bold: bool,
    pub italic: bool,
}

/// 分支连线样式（对应 `<edge>` 元素）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EdgeStyle {
    /// `#rrggbb` 形式的颜色
    pub color: Option<String>,
    /// `bezier` / `linear` 等
    pub style: Option<String>,
    /// 线宽
    pub width: Option<f32>,
}

/// 箭头链接（对应 `<arrowlink>`，Freeplane/FreeMind 1.0 支持）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArrowLink {
    /// 目标节点的文件内 id，如 `ID_12345`（保存时写回）
    pub destination: String,
    /// 解析后解析出的运行期目标节点 id，用于删除节点时清理悬空链接
    pub target: Option<NodeId>,
    pub start_arrow: Option<String>,
    pub end_arrow: Option<String>,
    pub color: Option<String>,
}

/// 思维导图节点。
#[derive(Clone, Debug)]
pub struct Node {
    /// 运行期 id
    pub id: NodeId,
    /// 节点文字
    pub text: String,
    /// 子节点
    pub children: Vec<Node>,
    /// 是否折叠（`FOLDED="true"`）
    pub folded: bool,
    /// 根节点子节点的分支方向：`left` / `right`（`POSITION`）
    pub position: Option<String>,
    /// 文字颜色 `COLOR`
    pub color: Option<String>,
    /// 背景色 `BACKGROUND_COLOR`
    pub background: Option<String>,
    /// 超链接 `LINK`
    pub link: Option<String>,
    /// 节点样式 `STYLE`，如 `bubble`
    pub style: Option<String>,
    /// 字体设置
    pub font: Option<NodeFont>,
    /// 内置图标（`<icon BUILTIN="...">`），可多个
    pub icons: Vec<String>,
    /// 云框颜色（`<cloud COLOR="...">`）
    pub cloud: Option<String>,
    /// 分支连线样式
    pub edge: Option<EdgeStyle>,
    /// 备注（`<richcontent TYPE="NOTE">` 中的纯文本）
    pub note: Option<String>,
    /// Freeplane 自定义属性 `<attribute NAME VALUE>`
    pub attributes: Vec<(String, String)>,
    /// 箭头链接
    pub arrowlinks: Vec<ArrowLink>,
    /// 文件里的节点 id（`ID_xxx`），用于恢复 arrowlink 目标
    pub file_id: Option<String>,
    /// 不认识的属性原样保留，保证往返不丢信息
    pub extra_attrs: Vec<(String, String)>,
}

impl Node {
    pub fn new(id: NodeId, text: impl Into<String>) -> Self {
        Self {
            id,
            text: text.into(),
            children: Vec::new(),
            folded: false,
            position: None,
            color: None,
            background: None,
            link: None,
            style: None,
            font: None,
            icons: Vec::new(),
            cloud: None,
            edge: None,
            note: None,
            attributes: Vec::new(),
            arrowlinks: Vec::new(),
            file_id: None,
            extra_attrs: Vec::new(),
        }
    }

    /// 文本是否为空
    #[allow(dead_code)]
    pub fn is_text_empty(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// 整张思维导图。
#[derive(Clone, Debug)]
pub struct MindMap {
    /// 根节点（中心主题）
    pub root: Node,
    /// FreeMind 文件版本号，如 `1.0.1` 或 `freeplane 1.9.0`
    pub version: String,
    /// 是否在保存时写出节点 `ID`（存在 arrowlink 时必须写）
    pub serialize_ids: bool,
    next_id: NodeId,
}

impl Default for MindMap {
    fn default() -> Self {
        Self::new()
    }
}

impl MindMap {
    /// 新建一张空地图（带一个中心主题）。
    pub fn new() -> Self {
        let mut map = Self {
            root: Node::new(1, "中心主题"),
            version: "1.0.1".to_string(),
            serialize_ids: false,
            next_id: 2,
        };
        // 给一个可直接上手的初始结构，用户可随时删改
        map.add_child(1, "双击节点可编辑", None);
        map.add_child(1, "Tab 添加子节点，Enter 添加兄弟节点", None);
        map.add_child(1, "拖动节点可挂到别的节点下", None);
        map
    }

    /// 以指定文本创建全新地图（只有根节点）。测试与 "新建空白导图" 场景使用。
    #[allow(dead_code)]
    pub fn with_root_text(text: impl Into<String>) -> Self {
        Self {
            root: Node::new(1, text),
            version: "1.0.1".to_string(),
            serialize_ids: false,
            next_id: 2,
        }
    }

    /// 用解析得到的根节点构造地图（会重新校正内部 id 计数器）。
    pub fn from_root(root: Node, version: impl Into<String>) -> Self {
        let mut map = Self {
            root,
            version: version.into(),
            serialize_ids: false,
            next_id: 1,
        };
        map.refresh_next_id();
        map
    }

    /// 分配一个运行期 id。
    pub fn alloc_id(&mut self) -> NodeId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// 保证 `next_id` 大于树中已有的所有 id（解析文件后调用）。
    pub fn refresh_next_id(&mut self) {
        fn max_id(n: &Node) -> NodeId {
            n.children.iter().map(max_id).fold(n.id, u64::max)
        }
        self.next_id = max_id(&self.root) + 1;
    }

    /// 节点总数（含被折叠隐藏的）。
    pub fn total_nodes(&self) -> usize {
        fn count(n: &Node) -> usize {
            1 + n.children.iter().map(count).sum::<usize>()
        }
        count(&self.root)
    }

    /// 当前可见节点数（处于折叠节点之下的不计入）。
    pub fn visible_nodes(&self) -> usize {
        fn count(n: &Node) -> usize {
            if n.folded {
                1
            } else {
                1 + n.children.iter().map(count).sum::<usize>()
            }
        }
        count(&self.root)
    }

    /// 按 id 查找节点。
    pub fn find(&self, id: NodeId) -> Option<&Node> {
        find_in(&self.root, id)
    }

    /// 按 id 可变查找节点。
    pub fn find_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        find_in_mut(&mut self.root, id)
    }

    /// 查找父节点。
    pub fn parent_of(&self, id: NodeId) -> Option<NodeId> {
        fn rec(n: &Node, id: NodeId) -> Option<NodeId> {
            for c in &n.children {
                if c.id == id {
                    return Some(n.id);
                }
                if let Some(p) = rec(c, id) {
                    return Some(p);
                }
            }
            None
        }
        if self.root.id == id {
            None
        } else {
            rec(&self.root, id)
        }
    }

    /// 节点在父节点中的下标。
    pub fn index_of(&self, parent: NodeId, child: NodeId) -> Option<usize> {
        let p = self.find(parent)?;
        p.children.iter().position(|c| c.id == child)
    }

    /// 节点深度（根为 0）。
    #[allow(dead_code)]
    pub fn depth_of(&self, id: NodeId) -> Option<usize> {
        fn rec(n: &Node, id: NodeId, d: usize) -> Option<usize> {
            if n.id == id {
                return Some(d);
            }
            for c in &n.children {
                if let Some(v) = rec(c, id, d + 1) {
                    return Some(v);
                }
            }
            None
        }
        rec(&self.root, id, 0)
    }

    pub fn is_root(&self, id: NodeId) -> bool {
        self.root.id == id
    }

    /// `id` 是否是 `ancestor` 的后代（用于阻止把节点拖到自己的子树里）。
    pub fn is_descendant_of(&self, id: NodeId, ancestor: NodeId) -> bool {
        fn contains(n: &Node, id: NodeId) -> bool {
            n.id == id || n.children.iter().any(|c| contains(c, id))
        }
        if id == ancestor {
            return false;
        }
        match self.find(ancestor) {
            Some(n) => contains(n, id),
            None => false,
        }
    }

    /// 在 `parent` 下插入一个新子节点，返回新节点 id。
    /// `index` 为插入位置（None 表示追加到末尾）。
    pub fn add_child(
        &mut self,
        parent: NodeId,
        text: impl Into<String>,
        index: Option<usize>,
    ) -> Option<NodeId> {
        let id = self.alloc_id();
        let node = Node::new(id, text);
        let p = self.find_mut(parent)?;
        match index {
            Some(i) => p.children.insert(i.min(p.children.len()), node),
            None => p.children.push(node),
        }
        if p.folded {
            p.folded = false; // 新增子节点时自动展开，避免"看不到"
        }
        Some(id)
    }

    /// 在 `id` 之后（或之前）插入兄弟节点，返回新节点 id。根节点没有兄弟，会自动变成子节点。
    pub fn add_sibling(
        &mut self,
        id: NodeId,
        text: impl Into<String>,
        after: bool,
    ) -> Option<NodeId> {
        if self.is_root(id) {
            return self.add_child(id, text, None);
        }
        let parent = self.parent_of(id)?;
        let idx = self.index_of(parent, id)?;
        let pos = if after { idx + 1 } else { idx };
        self.add_child(parent, text, Some(pos))
    }

    /// 删除节点及其子树，返回被删除的节点。根节点不可删除。
    pub fn remove_node(&mut self, id: NodeId) -> Option<Node> {
        if self.is_root(id) {
            return None;
        }
        let parent = self.parent_of(id)?;
        let idx = self.index_of(parent, id)?;
        let p = self.find_mut(parent)?;
        let removed = p.children.remove(idx);
        // 清理指向被删节点的箭头链接，避免产生悬空引用
        let ids: Vec<NodeId> = descend_ids(&removed);
        fn clean(n: &mut Node, gone: &[NodeId]) {
            n.arrowlinks
                .retain(|a| !a.target.map(|t| gone.contains(&t)).unwrap_or(false));
            for c in &mut n.children {
                clean(c, gone);
            }
        }
        clean(&mut self.root, &ids);
        Some(removed)
    }

    /// 把节点移动到 `new_parent` 下的 `index` 位置。禁止移动到自身或后代节点下。
    pub fn move_node(&mut self, id: NodeId, new_parent: NodeId, index: usize) -> bool {
        if self.is_root(id) || id == new_parent {
            return false;
        }
        if self.is_descendant_of(new_parent, id) {
            return false;
        }
        if self.parent_of(new_parent).is_none() && new_parent != self.root.id {
            return false;
        }
        let old_parent = match self.parent_of(id) {
            Some(p) => p,
            None => return false,
        };
        let old_index = match self.index_of(old_parent, id) {
            Some(i) => i,
            None => return false,
        };
        let node = {
            let p = match self.find_mut(old_parent) {
                Some(p) => p,
                None => return false,
            };
            p.children.remove(old_index)
        };
        // 移动后目标父节点自动展开，保证被移动的节点可见
        let p = match self.find_mut(new_parent) {
            Some(p) => p,
            None => {
                // 目标意外消失：回滚
                if let Some(op) = self.find_mut(old_parent) {
                    op.children.insert(old_index.min(op.children.len()), node);
                }
                return false;
            }
        };
        p.folded = false;
        let idx = index.min(p.children.len());
        p.children.insert(idx, node);
        true
    }

    /// 收集某个节点的全部后代 id（含自身）。
    #[allow(dead_code)]
    pub fn subtree_ids(&self, id: NodeId) -> Vec<NodeId> {
        match self.find(id) {
            Some(n) => descend_ids(n),
            None => Vec::new(),
        }
    }

    /// 深度优先遍历所有节点。
    pub fn for_each(&self, mut f: impl FnMut(&Node)) {
        fn rec(n: &Node, f: &mut impl FnMut(&Node)) {
            f(n);
            for c in &n.children {
                rec(c, f);
            }
        }
        rec(&self.root, &mut f);
    }

    /// 建立"文件内 ID → 运行期 id"的映射（解析后调用，用于 arrowlink）。
    pub fn build_file_id_map(&self) -> HashMap<String, NodeId> {
        let mut m = HashMap::new();
        self.for_each(|n| {
            if let Some(fid) = &n.file_id {
                m.insert(fid.clone(), n.id);
            }
        });
        m
    }

    /// 把 arrowlink 的 DESTINATION 字符串解析为运行期目标 id。
    pub fn resolve_arrowlinks(&mut self) {
        let map = self.build_file_id_map();
        fn rec(n: &mut Node, map: &HashMap<String, NodeId>) {
            for a in &mut n.arrowlinks {
                if a.target.is_none() {
                    a.target = map.get(&a.destination).copied();
                }
            }
            for c in &mut n.children {
                rec(c, map);
            }
        }
        rec(&mut self.root, &map);
    }
}

fn find_in(n: &Node, id: NodeId) -> Option<&Node> {
    if n.id == id {
        return Some(n);
    }
    n.children.iter().find_map(|c| find_in(c, id))
}

fn find_in_mut(n: &mut Node, id: NodeId) -> Option<&mut Node> {
    if n.id == id {
        return Some(n);
    }
    n.children.iter_mut().find_map(|c| find_in_mut(c, id))
}

fn descend_ids(n: &Node) -> Vec<NodeId> {
    let mut v = vec![n.id];
    for c in &n.children {
        v.extend(descend_ids(c));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 树操作基本行为() {
        let mut m = MindMap::with_root_text("根");
        let a = m.add_child(1, "A", None).unwrap();
        let b = m.add_child(1, "B", None).unwrap();
        assert_eq!(m.total_nodes(), 3);
        assert_eq!(m.parent_of(a), Some(1));
        assert_eq!(m.depth_of(b), Some(1));
        assert!(m.is_descendant_of(a, 1));
        assert!(!m.is_descendant_of(1, a));

        // 移动：B 挂到 A 下
        assert!(m.move_node(b, a, 0));
        assert_eq!(m.parent_of(b), Some(a));
        // 禁止把 A 拖进 B 的子树
        assert!(!m.move_node(a, b, 0));

        // 删除
        let removed = m.remove_node(a).unwrap();
        assert_eq!(removed.id, a);
        assert!(m.find(a).is_none());
        assert_eq!(m.total_nodes(), 1);
        assert!(m.remove_node(1).is_none());
    }

    #[test]
    fn 兄弟节点插入顺序() {
        let mut m = MindMap::with_root_text("根");
        let a = m.add_child(1, "A", None).unwrap();
        let b = m.add_sibling(a, "B", true).unwrap();
        m.add_sibling(a, "C", false).unwrap();
        let root = m.find(1).unwrap();
        let texts: Vec<&str> = root.children.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, vec!["C", "A", "B"]);
        assert_eq!(m.index_of(1, b), Some(2));
    }

    #[test]
    fn 节点数量统计() {
        let mut m = MindMap::with_root_text("根");
        let a = m.add_child(1, "A", None).unwrap();
        m.add_child(a, "A1", None);
        m.add_child(a, "A2", None);
        assert_eq!(m.total_nodes(), 4);
        assert_eq!(m.visible_nodes(), 4);
        m.find_mut(a).unwrap().folded = true;
        assert_eq!(m.total_nodes(), 4);
        assert_eq!(m.visible_nodes(), 2);
    }
}
