//! 思维导图自动布局。
//!
//! 采用经典"中心主题 + 左右分支"的树布局：
//! - 根节点位于原点，子节点分别向右、向左展开；
//! - 每个节点在自己的子树块内垂直居中，子树之间保持固定间距；
//! - 折叠的节点不参与布局，只记录被隐藏的子节点数量。
//!
//! 布局只依赖文本测量结果，不关心具体渲染，方便单元测试。

use crate::model::{MindMap, Node, NodeId};
use crate::theme::{self, CustomMapTheme, MapPalette, MapTheme};
use egui::{pos2, vec2, Pos2, Rect, Vec2};
use std::collections::HashMap;

/// 布局模式：经典双向思维导图 或 全向右逻辑图。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LayoutMode {
    /// 根节点居中，一级分支按 POSITION 分布在左右两侧
    #[default]
    MindMap,
    /// 所有分支统一向右展开（适合技术方案、大纲拆解）
    LogicRight,
}

/// 节点相对于父节点的分支方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Center,
}

/// 单个节点的布局结果。
#[derive(Clone, Debug)]
pub struct NodeBox {
    /// 节点矩形（世界坐标，根节点中心为原点）
    pub rect: Rect,
    /// 深度，根为 0
    pub depth: usize,
    /// 所在分支方向
    pub side: Side,
    /// 因折叠而隐藏的直接子节点数量（0 表示没有隐藏子节点）
    pub hidden_children: usize,
    /// 所属主分支序号（用于配色；左侧分支从 4 起偏移）
    pub branch: usize,
    /// 该节点及其全部可见后代的外接矩形（世界坐标；折叠节点以下不计）。
    /// 画布用它在视口裁剪时跳过整棵屏幕外子树，避免逐节点遍历/绘制不可见内容。
    pub subtree_bounds: Rect,
}

/// 整张图的布局结果。
#[derive(Clone, Debug)]
pub struct Layout {
    pub boxes: HashMap<NodeId, NodeBox>,
    /// 所有节点矩形的外接矩形
    pub bounds: Rect,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            boxes: HashMap::new(),
            bounds: Rect::ZERO,
        }
    }
}

impl Layout {
    /// 取节点矩形。
    #[cfg(test)]
    pub fn rect_of(&self, id: NodeId) -> Option<Rect> {
        self.boxes.get(&id).map(|b| b.rect)
    }
}

/// 布局参数（单位与 egui 的逻辑像素一致）。
#[derive(Clone, Debug)]
pub struct LayoutStyle {
    /// 父节点边缘到子节点边缘的水平距离
    pub h_gap: f32,
    /// 相邻兄弟节点之间的垂直距离
    pub v_gap: f32,
    /// 节点左右内边距
    pub pad_x: f32,
    /// 节点上下内边距
    pub pad_y: f32,
    /// 节点最小宽度
    pub min_w: f32,
    /// 节点最小高度
    pub min_h: f32,
    /// 根节点字号
    pub root_font: f32,
    /// 一级分支字号
    pub level1_font: f32,
    /// 其余节点字号
    pub node_font: f32,
    /// 单个图标的宽度
    pub icon_w: f32,
    /// 文本自动折行的最大宽度（None 表示不限制宽度）
    pub max_text_w: Option<f32>,
    /// 布局方向模式
    pub mode: LayoutMode,
    /// 导图主题（T34）：只影响画布/导出配色，与界面深浅无关
    pub map_theme: MapTheme,
    /// 自定义导图主题颜色（仅 `map_theme == Custom` 时生效）
    pub custom_map_theme: CustomMapTheme,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            h_gap: 46.0,
            v_gap: 14.0,
            pad_x: 12.0,
            pad_y: 7.0,
            min_w: 42.0,
            min_h: 28.0,
            root_font: 18.0,
            level1_font: 14.5,
            node_font: 13.0,
            icon_w: 19.0,
            max_text_w: Some(280.0),
            mode: LayoutMode::MindMap,
            map_theme: MapTheme::Classic,
            custom_map_theme: CustomMapTheme::default(),
        }
    }
}

impl LayoutStyle {
    /// 当前导图主题的调色板（画布、导出与测试共用；T34）。
    pub fn map_palette(&self) -> MapPalette {
        theme::map_palette(self.map_theme, &self.custom_map_theme)
    }
    /// 根据深度取默认字号。
    pub fn font_size(&self, depth: usize) -> f32 {
        match depth {
            0 => self.root_font,
            1 => self.level1_font,
            _ => self.node_font,
        }
    }

    /// 节点的实际字号：优先使用 `<font SIZE="..."/>`（限制在 8..=48 避免异常值）。
    pub fn node_font_size(&self, node: &Node, depth: usize) -> f32 {
        node.font
            .as_ref()
            .and_then(|f| f.size)
            .map(|s| s.clamp(8.0, 48.0))
            .unwrap_or_else(|| self.font_size(depth))
    }

    /// 节点实际内边距（T32）：`SHAPE_HORIZONTAL_MARGIN` / `SHAPE_VERTICAL_MARGIN`
    /// 优先，否则使用全局布局内边距。
    pub fn node_pad(&self, node: &Node) -> (f32, f32) {
        (
            node.padding_x
                .map(|v| v.clamp(0.0, 60.0))
                .unwrap_or(self.pad_x),
            node.padding_y
                .map(|v| v.clamp(0.0, 60.0))
                .unwrap_or(self.pad_y),
        )
    }

    /// 节点文字折行宽度（T32）：`FMR_WRAP=false` 不折行；`MAX_WIDTH` 覆盖全局
    /// 折行宽度；`FMR_WRAP=true` 在全局关闭折行时仍启用（默认 280）。
    pub fn node_wrap_width(&self, node: &Node) -> Option<f32> {
        if node.wrap == Some(false) {
            return None;
        }
        if let Some(m) = node.max_width {
            return Some(m.clamp(40.0, 2000.0));
        }
        if node.wrap == Some(true) {
            return Some(self.max_text_w.unwrap_or(280.0));
        }
        self.max_text_w
    }

    /// 节点尺寸（含节点内边距、图标与备注/链接徽标占位；T32）。
    pub fn node_size_for(&self, node: &Node, text_size: Vec2) -> Vec2 {
        let icon_count = node.icons.len();
        let badge_count = Self::badge_count(node);
        let (pad_x, pad_y) = self.node_pad(node);
        let icon_w = icon_count as f32 * self.icon_w;
        // 图标与文字之间留一点空隙，避免贴在一起
        let gap = if icon_count > 0 { 3.0 } else { 0.0 };
        let badge_w = if badge_count > 0 {
            badge_count as f32 * 13.0 + 4.0
        } else {
            0.0
        };
        let w = (text_size.x + icon_w + gap + badge_w + 2.0 * pad_x).max(self.min_w);
        let h = (text_size.y + 2.0 * pad_y).max(self.min_h);
        vec2(w, h)
    }

    /// 图标区在节点内的宽度。
    pub fn icons_width(&self, icon_count: usize) -> f32 {
        icon_count as f32 * self.icon_w
    }

    /// 节点右侧状态徽标（备注 / 链接）数量。
    pub fn badge_count(node: &Node) -> usize {
        let has_note = node
            .note
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let has_link = node
            .link
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        usize::from(has_note) + usize::from(has_link)
    }
}

/// 计算整张图的布局。
///
/// `measure(node, font_size)` 返回该节点文本在指定字号下的宽高，由调用方（egui）提供。
pub fn layout(map: &MindMap, style: &LayoutStyle, measure: impl Fn(&Node, f32) -> Vec2) -> Layout {
    // 可见节点数用于预分配三个映射，避免大图逐次扩容/重哈希（只多一次 O(N) 计数）。
    let capacity = map.visible_nodes();
    let mut b = Builder {
        style,
        measure,
        sizes: HashMap::with_capacity(capacity),
        block_h: HashMap::with_capacity(capacity),
        boxes: HashMap::with_capacity(capacity),
    };
    b.measure_node(&map.root, 0);
    b.calc_block(&map.root);
    b.place_root(&map.root);

    let mut bounds = Rect::NOTHING;
    for nb in b.boxes.values() {
        bounds = bounds.union(nb.rect);
    }
    Layout {
        boxes: b.boxes,
        bounds,
    }
}

/// 布局构建器：缓存尺寸与子树块高度，避免重复测量。
struct Builder<'a, F> {
    style: &'a LayoutStyle,
    measure: F,
    sizes: HashMap<NodeId, Vec2>,
    block_h: HashMap<NodeId, f32>,
    boxes: HashMap<NodeId, NodeBox>,
}

impl<F: Fn(&Node, f32) -> Vec2> Builder<'_, F> {
    /// 递归测量所有可见节点的尺寸。
    fn measure_node(&mut self, n: &Node, depth: usize) {
        // T23：条件过滤视图隐藏的节点不参与布局。
        if n.filter_hidden {
            return;
        }
        let font = self.style.node_font_size(n, depth);
        let text_size = (self.measure)(n, font);
        let size = self.style.node_size_for(n, text_size);
        self.sizes.insert(n.id, size);
        if n.folded {
            return;
        }
        for c in &n.children {
            if c.filter_hidden {
                continue;
            }
            self.measure_node(c, depth + 1);
        }
    }

    /// 递归计算每个节点所属"子树块"的高度。
    fn calc_block(&mut self, n: &Node) {
        let own_h = self.sizes[&n.id].y;
        // T23：过滤隐藏的兄弟不占据高度，也不产生间距。
        if n.folded || !n.children.iter().any(|c| !c.filter_hidden) {
            self.block_h.insert(n.id, own_h);
            return;
        }
        let mut total = 0.0;
        let mut first_visible = true;
        for c in &n.children {
            if c.filter_hidden {
                continue;
            }
            self.calc_block(c);
            if !first_visible {
                total += self.style.v_gap;
            }
            first_visible = false;
            total += self.block_h[&c.id];
        }
        self.block_h.insert(n.id, total.max(own_h));
    }

    /// 放置根节点及其左右两棵子树。
    fn place_root(&mut self, root: &Node) {
        let size = self.sizes[&root.id];
        let rect = Rect::from_center_size(Pos2::ZERO, size);
        let hidden = if root.folded {
            root.children.iter().filter(|c| !c.filter_hidden).count()
        } else {
            0
        };
        self.boxes.insert(
            root.id,
            NodeBox {
                rect,
                depth: 0,
                side: Side::Center,
                hidden_children: hidden,
                branch: 0,
                subtree_bounds: rect,
            },
        );
        if root.folded {
            return;
        }

        // 根节点的子树外接矩形 = 自身 + 左右两组分支的并集。
        let mut subtree = rect;

        // 逻辑图模式所有分支统一向右；思维导图模式按 POSITION 分为左右两组
        let (right, left) = match self.style.mode {
            LayoutMode::LogicRight => (
                root.children
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| !c.filter_hidden)
                    .collect::<Vec<_>>(),
                Vec::new(),
            ),
            LayoutMode::MindMap => (
                root.children
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| !c.filter_hidden && c.position.as_deref() != Some("left"))
                    .collect::<Vec<_>>(),
                root.children
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| !c.filter_hidden && c.position.as_deref() == Some("left"))
                    .collect::<Vec<_>>(),
            ),
        };

        // 右侧
        if !right.is_empty() {
            let total = self.group_height(&right);
            let mut y = -total / 2.0;
            for (branch, c) in &right {
                let ch = self.block_h[&c.id];
                let cy = y + ch / 2.0;
                let cx = rect.right() + self.style.h_gap + self.sizes[&c.id].x / 2.0;
                subtree = subtree.union(self.place(c, cx, cy, Side::Right, 1, *branch));
                y += ch + self.style.v_gap;
            }
        }
        // 左侧（配色从色板后半段开始，左右更容易区分）
        if !left.is_empty() {
            let total = self.group_height(&left);
            let mut y = -total / 2.0;
            for (branch, c) in &left {
                let ch = self.block_h[&c.id];
                let cy = y + ch / 2.0;
                let cx = rect.left() - self.style.h_gap - self.sizes[&c.id].x / 2.0;
                subtree = subtree.union(self.place(c, cx, cy, Side::Left, 1, *branch + 4));
                y += ch + self.style.v_gap;
            }
        }
        if let Some(nb) = self.boxes.get_mut(&root.id) {
            nb.subtree_bounds = subtree;
        }
    }

    /// 一组兄弟节点占据的总高度。
    fn group_height(&self, nodes: &[(usize, &Node)]) -> f32 {
        let mut total = 0.0;
        for (i, (_, c)) in nodes.iter().enumerate() {
            if i > 0 {
                total += self.style.v_gap;
            }
            total += self.block_h[&c.id];
        }
        total
    }

    /// 递归放置一个节点及其子树（`cx` 为节点中心 x），返回该子树的世界坐标外接矩形。
    fn place(
        &mut self,
        n: &Node,
        cx: f32,
        cy: f32,
        side: Side,
        depth: usize,
        branch: usize,
    ) -> Rect {
        let size = self.sizes[&n.id];
        let rect = Rect::from_center_size(pos2(cx, cy), size);
        let hidden = if n.folded {
            n.children.iter().filter(|c| !c.filter_hidden).count()
        } else {
            0
        };
        self.boxes.insert(
            n.id,
            NodeBox {
                rect,
                depth,
                side,
                hidden_children: hidden,
                branch,
                subtree_bounds: rect,
            },
        );
        let mut subtree = rect;
        if n.folded || !n.children.iter().any(|c| !c.filter_hidden) {
            return subtree;
        }

        let block_top = cy - self.block_h[&n.id] / 2.0;
        let mut y = block_top;
        for c in &n.children {
            if c.filter_hidden {
                continue;
            }
            let cs = self.sizes[&c.id];
            let ccy = y + self.block_h[&c.id] / 2.0;
            let ccx = match side {
                Side::Left => rect.left() - self.style.h_gap - cs.x / 2.0,
                _ => rect.right() + self.style.h_gap + cs.x / 2.0,
            };
            subtree = subtree.union(self.place(c, ccx, ccy, side, depth + 1, branch));
            y += self.block_h[&c.id] + self.style.v_gap;
        }
        if let Some(nb) = self.boxes.get_mut(&n.id) {
            nb.subtree_bounds = subtree;
        }
        subtree
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试用文本测量：中文按 13px/字，英文按 7px/字符，行高 = 字号 * 1.2。
    fn fake_measure(n: &Node, font: f32) -> Vec2 {
        let w: f32 = n
            .text
            .chars()
            .map(|c| if c.is_ascii() { font * 0.55 } else { font })
            .sum();
        vec2(w, font * 1.2)
    }

    #[test]
    fn 根节点在原点且子节点在右侧() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        let b = map.add_child(1, "乙", None).unwrap();
        let style = LayoutStyle::default();
        let l = layout(&map, &style, fake_measure);

        let root = l.rect_of(1).unwrap();
        assert_eq!(root.center(), Pos2::ZERO);
        let ra = l.rect_of(a).unwrap();
        let rb = l.rect_of(b).unwrap();
        // 右侧分支
        assert!(ra.left() > root.right(), "子节点应在根节点右侧");
        assert!(rb.left() > root.right());
        // 兄弟节点不重叠
        assert!(ra.bottom() <= rb.top(), "兄弟节点垂直方向不应重叠");
        // 全部在根右侧时，根应垂直居中于两子节点之间
        let mid = (ra.center().y + rb.center().y) / 2.0;
        assert!((mid - root.center().y).abs() < 0.01);
    }

    #[test]
    fn 左侧分支镜像() {
        let mut map = MindMap::with_root_text("根");
        let l = map.add_child(1, "左", None).unwrap();
        map.find_mut(l).unwrap().position = Some("left".into());
        let r = map.add_child(1, "右", None).unwrap();
        let style = LayoutStyle::default();
        let lay = layout(&map, &style, fake_measure);
        let root = lay.rect_of(1).unwrap();
        assert!(lay.rect_of(l).unwrap().right() < root.left());
        assert!(lay.rect_of(r).unwrap().left() > root.right());
        assert_eq!(lay.boxes[&l].side, Side::Left);
        assert_eq!(lay.boxes[&r].side, Side::Right);
    }

    #[test]
    fn 折叠节点不产生子节点布局() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        let a1 = map.add_child(a, "甲1", None).unwrap();
        let style = LayoutStyle::default();
        let open = layout(&map, &style, fake_measure);
        assert!(open.rect_of(a1).is_some());
        assert!(open.rect_of(a).unwrap().bottom() > open.rect_of(a1).unwrap().top());

        map.find_mut(a).unwrap().folded = true;
        let closed = layout(&map, &style, fake_measure);
        assert!(closed.rect_of(a1).is_none(), "折叠后孙节点不应出现在布局中");
        assert_eq!(closed.boxes[&a].hidden_children, 1);
    }

    #[test]
    fn 子树在垂直方向居中于父节点() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        map.add_child(a, "甲1", None);
        map.add_child(a, "甲2", None);
        map.add_child(a, "甲3", None);
        let style = LayoutStyle::default();
        let lay = layout(&map, &style, fake_measure);
        let pa = lay.rect_of(a).unwrap();
        let kids: Vec<Rect> = map
            .find(a)
            .unwrap()
            .children
            .iter()
            .map(|c| lay.rect_of(c.id).unwrap())
            .collect();
        let top = kids.iter().map(|r| r.top()).fold(f32::INFINITY, f32::min);
        let bottom = kids
            .iter()
            .map(|r| r.bottom())
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(((top + bottom) / 2.0 - pa.center().y).abs() < 0.01);
    }

    #[test]
    fn 布局边界包含所有节点() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "一个比较长的子节点名称", None).unwrap();
        map.add_child(a, "孙节点", None);
        let style = LayoutStyle::default();
        let lay = layout(&map, &style, fake_measure);
        for nb in lay.boxes.values() {
            assert!(lay.bounds.contains_rect(nb.rect));
        }
    }

    #[test]
    fn 逻辑图模式所有分支统一向右() {
        let mut map = MindMap::with_root_text("根");
        let l = map.add_child(1, "原本在左", None).unwrap();
        map.find_mut(l).unwrap().position = Some("left".into());
        let r = map.add_child(1, "原本在右", None).unwrap();
        let style = LayoutStyle {
            mode: LayoutMode::LogicRight,
            ..Default::default()
        };
        let lay = layout(&map, &style, fake_measure);
        let root = lay.rect_of(1).unwrap();
        assert_eq!(lay.boxes[&l].side, Side::Right);
        assert_eq!(lay.boxes[&r].side, Side::Right);
        assert!(lay.rect_of(l).unwrap().left() > root.right());
        assert!(lay.rect_of(r).unwrap().left() > root.right());
    }

    #[test]
    fn 子树外接矩形包含自身与全部可见后代() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        let a1 = map.add_child(a, "甲1", None).unwrap();
        let a2 = map.add_child(a, "甲2", None).unwrap();
        let b = map.add_child(1, "乙", None).unwrap();
        map.find_mut(b).unwrap().position = Some("left".into());
        let lay = layout(&map, &LayoutStyle::default(), fake_measure);

        // 根节点的子树外接矩形覆盖所有可见节点，且与整图 bounds 一致。
        let root_sub = lay.boxes[&1].subtree_bounds;
        for nb in lay.boxes.values() {
            assert!(
                root_sub.contains_rect(nb.rect),
                "根子树外接矩形应包含所有节点"
            );
        }
        assert_eq!(root_sub.min, lay.bounds.min);
        assert_eq!(root_sub.max, lay.bounds.max);

        // 中间节点的子树包含自身与全部后代，但不包含兄弟分支。
        let a_sub = lay.boxes[&a].subtree_bounds;
        assert!(a_sub.contains_rect(lay.rect_of(a).unwrap()));
        assert!(a_sub.contains_rect(lay.rect_of(a1).unwrap()));
        assert!(a_sub.contains_rect(lay.rect_of(a2).unwrap()));
        assert!(!a_sub.contains_rect(lay.rect_of(b).unwrap()));
        // 叶子节点的子树矩形就是自身矩形。
        assert_eq!(lay.boxes[&a1].subtree_bounds, lay.rect_of(a1).unwrap());
        assert_eq!(lay.boxes[&b].subtree_bounds, lay.rect_of(b).unwrap());
    }

    #[test]
    fn 折叠后子树外接矩形收缩为节点自身矩形() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        let a1 = map.add_child(a, "甲1", None).unwrap();
        map.add_child(a, "甲2", None);
        let b = map.add_child(1, "乙", None).unwrap();
        let style = LayoutStyle::default();
        let open = layout(&map, &style, fake_measure);
        assert!(open.boxes[&a]
            .subtree_bounds
            .contains_rect(open.rect_of(a1).unwrap()));

        map.find_mut(a).unwrap().folded = true;
        let closed = layout(&map, &style, fake_measure);
        // 折叠节点的后代不在布局中，子树矩形收缩为自身矩形。
        assert!(!closed.boxes.contains_key(&a1));
        assert_eq!(closed.boxes[&a].subtree_bounds, closed.rect_of(a).unwrap());
        // 根节点的子树外接矩形也不再包含被隐藏的后代（仍包含 a 与 b）。
        let root_sub = closed.boxes[&1].subtree_bounds;
        assert!(root_sub.contains_rect(closed.rect_of(a).unwrap()));
        assert!(root_sub.contains_rect(closed.rect_of(b).unwrap()));
        assert_eq!(root_sub.min, closed.bounds.min);
        assert_eq!(root_sub.max, closed.bounds.max);
    }

    /// T23：条件过滤隐藏的节点不参与布局；清除后恢复完整布局。
    #[test]
    fn t23_布局忽略过滤隐藏节点() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "A", None).unwrap();
        let a1 = map.add_child(a, "A1", None).unwrap();
        let a2 = map.add_child(a, "A2", None).unwrap();
        let b = map.add_child(1, "B", None).unwrap();
        let all = layout(&map, &LayoutStyle::default(), fake_measure);
        assert_eq!(all.boxes.len(), 5);

        // 仅 A1 匹配：根、A、A1 参与布局；A2 与 B 不占位。
        map.apply_filter_visibility(&[a1]);
        let filtered = layout(&map, &LayoutStyle::default(), fake_measure);
        assert_eq!(filtered.boxes.len(), 3);
        assert!(filtered.boxes.contains_key(&1));
        assert!(filtered.boxes.contains_key(&a));
        assert!(filtered.boxes.contains_key(&a1));
        assert!(!filtered.boxes.contains_key(&a2));
        assert!(!filtered.boxes.contains_key(&b));
        assert_eq!(map.visible_nodes(), 3);
        assert_eq!(filtered.bounds, {
            let mut bounds = Rect::NOTHING;
            for nb in filtered.boxes.values() {
                bounds = bounds.union(nb.rect);
            }
            bounds
        });

        // 仅根匹配：只剩根节点布局，不 panic。
        map.apply_filter_visibility(&[1]);
        let root_only = layout(&map, &LayoutStyle::default(), fake_measure);
        assert_eq!(root_only.boxes.len(), 1);
        assert!(root_only.boxes.contains_key(&1));

        // 清除过滤后恢复全部节点布局。
        assert!(map.clear_filter_visibility());
        let restored = layout(&map, &LayoutStyle::default(), fake_measure);
        assert_eq!(restored.boxes.len(), all.boxes.len());
        assert_eq!(restored.bounds, all.bounds);
    }

    #[test]
    fn 节点内边距与折行宽度覆盖全局设置() {
        let style = LayoutStyle::default();
        let mut n = Node::new(1, "节点");
        // 默认跟随全局
        assert_eq!(style.node_pad(&n), (style.pad_x, style.pad_y));
        assert_eq!(style.node_wrap_width(&n), Some(280.0));
        // 显式内边距（越界值被限制）
        n.padding_x = Some(20.0);
        n.padding_y = Some(100.0);
        assert_eq!(style.node_pad(&n), (20.0, 60.0));
        // MAX_WIDTH 覆盖全局折行宽度；FMR_WRAP=false 关闭折行
        n.max_width = Some(120.0);
        assert_eq!(style.node_wrap_width(&n), Some(120.0));
        n.wrap = Some(false);
        assert_eq!(style.node_wrap_width(&n), None);
        // 全局关闭折行时，节点显式开启仍按 MAX_WIDTH/280 折行
        let global_off = LayoutStyle {
            max_text_w: None,
            ..Default::default()
        };
        n.wrap = Some(true);
        n.max_width = None;
        assert_eq!(global_off.node_wrap_width(&n), Some(280.0));
        n.max_width = Some(10.0);
        assert_eq!(
            global_off.node_wrap_width(&n),
            Some(40.0),
            "最小折行宽度为 40"
        );
        // 尺寸计算使用节点内边距
        n.padding_x = Some(20.0);
        n.padding_y = Some(2.0);
        let size = style.node_size_for(&n, vec2(100.0, 20.0));
        assert_eq!(size, vec2(140.0, 28.0).max(vec2(style.min_w, style.min_h)));
        assert_eq!(size.x, 140.0);
        assert_eq!(size.y, 28.0);
    }

    #[test]
    fn 最大宽度折行后节点变窄变高() {
        let mut map = MindMap::with_root_text("根");
        let long = "这是一段很长很长的中文节点文字用于验证最大宽度折行";
        let a = map.add_child(1, long, None).unwrap();
        let b = map.add_child(1, long, None).unwrap();
        map.find_mut(b).unwrap().max_width = Some(80.0);
        let style = LayoutStyle::default();
        // 测量闭包按节点折行宽度模拟真实排版（行高 = 字号 * 1.2）
        let lay = layout(&map, &style, |n, font| {
            let wrap = style.node_wrap_width(n);
            let lines = crate::text::wrap_text_approx(&n.text, font, wrap);
            let max_w = lines
                .iter()
                .map(|line| {
                    line.chars()
                        .map(|c| if c.is_ascii() { font * 0.55 } else { font })
                        .sum::<f32>()
                })
                .fold(0.0f32, f32::max);
            vec2(max_w, font * 1.2 * lines.len() as f32)
        });
        let ra = lay.rect_of(a).unwrap();
        let rb = lay.rect_of(b).unwrap();
        assert!(rb.width() < ra.width(), "限制最大宽度后节点应更窄");
        assert!(rb.height() > ra.height(), "折行后节点应更高");
        assert!(rb.width() <= 80.0 + 2.0 * style.pad_x);
    }

    #[test]
    fn 叉形与气泡不改变节点尺寸规则() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "形状测试", None).unwrap();
        let b = map.add_child(1, "形状测试", None).unwrap();
        map.find_mut(a).unwrap().style = Some("bubble".into());
        map.find_mut(b).unwrap().style = Some("fork".into());
        let lay = layout(&map, &LayoutStyle::default(), fake_measure);
        assert_eq!(
            lay.rect_of(a).unwrap().size(),
            lay.rect_of(b).unwrap().size()
        );
    }

    /// 集成（T23 + T32）：过滤隐藏节点仍被布局跳过、不占位；可见节点套用
    /// 节点级内边距/折行尺寸，清除过滤后恢复完整布局。
    #[test]
    fn t23_t32_过滤隐藏跳过且节点内边距折行尺寸生效() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "可见节点", None).unwrap();
        let h = map.add_child(1, "被过滤隐藏节点", None).unwrap();
        for (id, pad_x, pad_y, max_w) in [(a, 20.0, 10.0, 60.0), (h, 30.0, 20.0, 60.0)] {
            let n = map.find_mut(id).unwrap();
            n.padding_x = Some(pad_x);
            n.padding_y = Some(pad_y);
            n.max_width = Some(max_w);
        }
        let style = LayoutStyle::default();
        let full = layout(&map, &style, fake_measure);
        assert!(full.boxes.contains_key(&a) && full.boxes.contains_key(&h));

        // 仅 a 匹配：h 不参与布局、不占位；a 使用自己的内边距与折行宽度
        map.apply_filter_visibility(&[a]);
        let filtered = layout(&map, &style, fake_measure);
        assert!(
            !filtered.boxes.contains_key(&h),
            "过滤隐藏节点不应出现在布局中"
        );
        assert!(filtered.boxes.contains_key(&a));
        let na = map.find(a).unwrap();
        let font_a = style.node_font_size(na, 1);
        let expected_a = style.node_size_for(na, fake_measure(na, font_a));
        let ra = filtered.rect_of(a).unwrap();
        assert_eq!(ra.size(), expected_a, "可见节点应使用节点级内边距/尺寸");
        assert!(ra.width() >= 20.0 * 2.0);
        let root_rect = filtered.rect_of(1).unwrap();
        assert!(ra.left() > root_rect.right());
        // 隐藏节点不参与根节点子树高度：根节点只围绕 a 居中
        assert!((root_rect.center().y - ra.center().y).abs() < 0.01);

        // 清除过滤后隐藏节点回来，套用自己的内边距
        assert!(map.clear_filter_visibility());
        let restored = layout(&map, &style, fake_measure);
        let nh = map.find(h).unwrap();
        let font_h = style.node_font_size(nh, 1);
        let expected_h = style.node_size_for(nh, fake_measure(nh, font_h));
        assert_eq!(restored.rect_of(h).unwrap().size(), expected_h);
        assert!(expected_h.x >= 30.0 * 2.0);
    }
}
