//! 思维导图自动布局。
//!
//! 采用经典"中心主题 + 左右分支"的树布局：
//! - 根节点位于原点，子节点分别向右、向左展开；
//! - 每个节点在自己的子树块内垂直居中，子树之间保持固定间距；
//! - 折叠的节点不参与布局，只记录被隐藏的子节点数量。
//!
//! 布局只依赖文本测量结果，不关心具体渲染，方便单元测试。

use crate::model::{AttributeRegistry, MindMap, Node, NodeId};
use crate::theme::{self, CustomMapTheme, MapPalette, MapTheme};
#[cfg(test)]
use egui::Pos2;
use egui::{pos2, vec2, Rect, Vec2};
use std::collections::HashMap;
use std::path::Path;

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
    /// 节点下方属性表矩形（无可见属性时为 None；与 `rect` 一同参与布局占位与导出边界）
    pub attr_rect: Option<Rect>,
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
        registry: &map.attribute_registry,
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
        if let Some(ar) = nb.attr_rect {
            bounds = bounds.union(ar);
        }
    }
    Layout {
        boxes: b.boxes,
        bounds,
    }
}

// ---------------------------------------------------------------------------
// T69 增量布局：测量结果跨次复用 + 无哈希表工作区 + 输出容器复用
// ---------------------------------------------------------------------------

/// 128 位测量内容指纹（T69 增量布局）。
///
/// 两个 64 位分量一起比较，随机内容/哈希碰撞概率可忽略（约 2^-128 量级）；仅用于进程内
/// 缓存键，不写入磁盘、不参与导出/保存。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct MeasureKey {
    pub h1: u64,
    pub h2: u64,
}

impl MeasureKey {
    /// 将两个独立指纹混合成一个新指纹（用于把“节点内容/测量输入指纹”与“样式尺寸指纹”合并）。
    pub fn combine(self, other: MeasureKey) -> MeasureKey {
        let mut a = self.h1 ^ other.h2.rotate_left(31);
        let mut b = other.h1 ^ self.h2.rotate_left(17);
        a = (a ^ (a >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
        a ^= a >> 33;
        b = (b ^ (b >> 29)).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        b ^= b >> 32;
        MeasureKey { h1: a, h2: b }
    }
}

/// 测量指纹构建器：按固定顺序把字节/整数/浮点喂入两个独立的 64 位哈希（FNV 风格 +
/// 不同乘子），仅用于进程内缓存键，不用于安全或持久化场景。
struct MeasureKeyBuilder {
    h1: u64,
    h2: u64,
}

impl MeasureKeyBuilder {
    fn new() -> Self {
        Self {
            h1: 0xcbf2_9ce4_8422_2325,
            h2: 0x8422_2325_cbf2_9ce4,
        }
    }

    fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        for &b in bytes {
            self.h1 ^= u64::from(b);
            self.h1 = self.h1.wrapping_mul(0x0000_0100_0000_01b3);
            self.h2 ^= u64::from(b);
            self.h2 = self.h2.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
        self
    }

    fn tag(&mut self, tag: u8) -> &mut Self {
        self.bytes(&[tag])
    }

    fn u32(&mut self, value: u32) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    fn u64(&mut self, value: u64) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    fn f32(&mut self, value: f32) -> &mut Self {
        self.bytes(&value.to_bits().to_le_bytes())
    }

    /// 带长度前缀的字符串，避免不同字段拼接后产生歧义。
    fn str(&mut self, value: &str) -> &mut Self {
        self.u64(value.len() as u64);
        self.bytes(value.as_bytes())
    }

    /// 带长度前缀的原始字节串。
    fn raw(&mut self, value: &[u8]) -> &mut Self {
        self.u64(value.len() as u64);
        self.bytes(value)
    }

    fn finish(self) -> MeasureKey {
        MeasureKey {
            h1: self.h1,
            h2: self.h2,
        }
    }
}

/// 计算画布/导出共用测量方式下的节点测量指纹（T69 增量布局）。
///
/// 指纹覆盖会影响“节点盒子尺寸”的全部输入，调用方的 `measure` 闭包必须只依赖这些输入：
/// - `node`：`text`（文本宽度/折行）、图标数量（图标区宽度）、备注/链接徽标数量、`rich_html` 原文、
///   T32 节点外观字段：`max_width` / `wrap`（节点级折行，最终有效宽度见 `max_text_w` 参数）、
///   `padding_x` / `padding_y`（节点级内边距，参与 `node_size_for`）、字体族名与粗体
///   （`<font NAME>` / `BOLD` 映射到比例/等宽/粗体命名族，影响 `measure_node_text`）；
/// - `font`：本次布局实际传入的字号（已包含节点自定义字号与层级默认字号）；
/// - `max_text_w`：本次节点的有效折行宽度（调用方传 `style.node_wrap_width(node)`，由全局
///   自动折行宽度与节点 `MAX_WIDTH` / `FMR_WRAP` 共同决定；None 表示不折行）；
/// - `base_dir`：富文本相对图片的解析目录（仅对富文本节点纳入，普通节点不因路径变化失效）；
/// - 富文本内本地图片文件的身份（路径/长度/修改时间，与 `rich` 图片缓存键一致）：图片文件
///   新增、缺失或内容变化会改变富文本测量尺寸，即使 `rich_html` 与 `base_dir` 未变（T29–T31）；
/// - `editing_lines`：内联编辑中的节点传编辑缓冲区行数（影响最小高度），否则 `None`。
///
/// 返回的指纹与 `LayoutStyle` 中影响节点尺寸的字段（内边距/最小尺寸/图标宽等）在
/// `layout_cached*` 内部再次混合，因此样式变化同样不会串用旧尺寸。
pub fn node_measure_key(
    node: &Node,
    font: f32,
    max_text_w: Option<f32>,
    base_dir: Option<&Path>,
    editing_lines: Option<usize>,
) -> MeasureKey {
    let mut b = MeasureKeyBuilder::new();
    // 域标记 + 文本内容。
    b.tag(0x4e).str(&node.text);
    // 字号与折行宽度。
    b.f32(font);
    match max_text_w {
        Some(w) => {
            b.tag(1).f32(w);
        }
        None => {
            b.tag(0);
        }
    };
    // 图标数量与备注/链接徽标数量影响节点盒子尺寸。
    b.u32(node.icons.len().min(u32::MAX as usize) as u32);
    b.u32(LayoutStyle::badge_count(node) as u32);
    // T32 节点级折行/内边距：即使调用方传入的有效折行宽度已覆盖，也显式纳入原始设置，
    // 避免直接调用方漏传 node_wrap_width 时把不同 MAX_WIDTH/FMR_WRAP 当成同一尺寸。
    match node.max_width {
        Some(w) => {
            b.tag(1).f32(w);
        }
        None => {
            b.tag(0);
        }
    };
    match node.wrap {
        Some(false) => {
            b.tag(1);
        }
        Some(true) => {
            b.tag(2);
        }
        None => {
            b.tag(0);
        }
    };
    match node.padding_x {
        Some(v) => {
            b.tag(1).f32(v);
        }
        None => {
            b.tag(0);
        }
    };
    match node.padding_y {
        Some(v) => {
            b.tag(1).f32(v);
        }
        None => {
            b.tag(0);
        }
    };
    // T32 字体族/粗体映射：同一字号下等宽名、粗体族与默认比例族的排版宽度不同。
    match node.font.as_ref() {
        Some(font_cfg) => {
            b.tag(1);
            match font_cfg.name.as_deref() {
                Some(name) => {
                    b.tag(1).str(name);
                }
                None => {
                    b.tag(0);
                }
            };
            b.tag(u8::from(font_cfg.bold));
        }
        None => {
            b.tag(0);
        }
    };
    // 富文本：原文与图片基目录（仅富文本节点纳入，避免普通节点在换目录时整体失效）。
    match node.rich_html.as_deref() {
        Some(html) => {
            b.tag(1).str(html);
            match base_dir {
                Some(dir) => {
                    b.tag(1).raw(dir.as_os_str().as_encoded_bytes());
                }
                None => {
                    b.tag(0);
                }
            };
            // T29–T31：本地图片文件的状态（是否可读、长度、修改时间）参与测量结果；
            // 与 rich::measure_node 的图片解析/缓存键保持一致，避免文件变化后沿用旧尺寸。
            let image_salt = rich_local_images_salt(html, base_dir);
            b.u64(image_salt.h1).u64(image_salt.h2);
        }
        None => {
            b.tag(0);
        }
    };
    // 内联编辑状态（行数）。
    match editing_lines {
        Some(lines) => {
            b.tag(1).u64(lines as u64);
        }
        None => {
            b.tag(0);
        }
    };
    b.finish()
}

/// 富文本内本地图片文件的身份指纹（T29–T31 媒体接入 T69 增量布局）。
///
/// `rich::measure_node` 按图片自然宽高与 `<img width/height>` 计算显示尺寸；图片文件后来
/// 出现/消失或内容、长度、修改时间变化时，即使 `rich_html` 原文与 `base_dir` 不变，测量
/// 结果也可能改变（后续重排由其它编辑触发时旧布局会重新读取图片）。因此把每个本地图片
/// 解析后的文件长度与修改时间（秒，与 `rich` 图片缓存键一致）纳入测量指纹：
/// - `pending-image://` 暂存引用：token 唯一且回滚恢复时字节不变，其状态已由 `rich_html` 覆盖；
/// - `data:` 内嵌图片：原文字节已在 `rich_html` 指纹中；
/// - 远程图片：测量统一取缺图占位，不读取文件系统；
/// - 本地路径：解析目录后读取元数据，缺失/不可读用不同标记区分，避免占位尺寸被缓存复用。
fn rich_local_images_salt(html: &str, base_dir: Option<&Path>) -> MeasureKey {
    let mut b = MeasureKeyBuilder::new();
    b.tag(0x49);
    for src in crate::media::html_image_srcs(html) {
        b.str(&src);
        if crate::media::is_pending_image(&src)
            || crate::media::is_data_src(&src)
            || crate::media::is_remote_src(&src)
        {
            b.tag(0);
            continue;
        }
        match crate::media::resolve_local_src(&src, base_dir) {
            Some(path) => match std::fs::metadata(&path) {
                Ok(meta) => {
                    b.tag(1).u64(meta.len());
                    let mtime = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    b.u64(mtime);
                }
                Err(_) => {
                    b.tag(2);
                }
            },
            None => {
                b.tag(3);
            }
        }
    }
    b.finish()
}

/// 将字体定义/回退链版本混合进节点测量键（T69+T71）。
///
/// 重新安装字体或清空文字测量缓存后，即便地图、节点内容与样式未变，旧尺寸缓存也不再命中，
/// 下一帧按新字体族/回退链重新测量（画布同时把版本作为重排触发条件）。
pub fn with_font_epoch(key: MeasureKey, epoch: u64) -> MeasureKey {
    let mut b = MeasureKeyBuilder::new();
    b.tag(0x46).u64(epoch);
    key.combine(b.finish())
}

/// 样式里影响节点盒子尺寸的字段指纹（不含只影响位置、不影响测量的间距/模式/配色）。
fn style_size_salt(style: &LayoutStyle) -> MeasureKey {
    let mut b = MeasureKeyBuilder::new();
    b.tag(0x53);
    b.f32(style.pad_x);
    b.f32(style.pad_y);
    b.f32(style.min_w);
    b.f32(style.min_h);
    b.f32(style.icon_w);
    match style.max_text_w {
        Some(w) => {
            b.tag(1).f32(w);
        }
        None => {
            b.tag(0);
        }
    };
    b.finish()
}

/// 单个可见节点的内部工作区数据（前序排列，供自顶向下放置时按索引读取）。
#[derive(Clone, Copy)]
struct ArenaMetrics {
    /// 节点占位外框（宽 = max(气泡宽, 属性表宽)，高 = 气泡高 + 属性表高）
    own_size: Vec2,
    /// 节点气泡自身尺寸（含内边距/图标/徽标；测量缓存只存此值）
    bubble_size: Vec2,
    /// 属性表尺寸（无可见属性时为 None）
    attr_size: Option<Vec2>,
    /// 该节点子树块高度（折叠或叶节点即自身高度）
    block_h: f32,
    /// 以该节点为根的可见子树节点数（含自身）
    subtree_len: u32,
}

/// 节点测量结果的缓存条目上限：100k 节点的不同文本可完整缓存；跨多次编辑累积超过上限
/// 后整体清空，避免长期编辑/切换大图后无限增长（每条约 30 字节）。
const SIZE_CACHE_MAX_ENTRIES: usize = 262_144;

/// 增量布局缓存（T69）。
///
/// - `sizes`：测量指纹 → 节点盒子尺寸。地图编辑触发重排时，未变化的节点直接复用尺寸，
///   只重新测量发生变化的节点（文本、字号、图标/徽标、富文本、编辑状态、折行/样式等
///   任一变化都会换键，不会串用旧结果）；
/// - `arena`：前序工作区，记录每个可见节点的自身尺寸/子树块高度/子树节点数，使测量、
///   块高度计算与放置都不再依赖临时哈希表；
/// - 输出 `Layout.boxes` 复用调用方传入的容器（保留容量，规模骤减时收缩）。
///
/// 缓存不保存地图数据，只按内容键复用；`layout_cached*` 的结果与旧 `layout` 完全一致
/// （相同输入产生逐位相同的矩形）。缓存不跨进程/不写盘。
#[derive(Default)]
pub struct LayoutCache {
    sizes: HashMap<MeasureKey, Vec2>,
    arena: Vec<ArenaMetrics>,
    /// 最近一次缓存的命中/未命中计数（仅测试使用）
    #[cfg(test)]
    stats: CacheStats,
}

#[cfg(test)]
#[derive(Default, Clone, Copy)]
struct CacheStats {
    measure_hits: u64,
    measure_misses: u64,
}

impl LayoutCache {
    /// 返回最近一次（累计）测量命中/未命中次数（仅测试使用）。
    #[cfg(test)]
    pub(crate) fn measure_stats(&self) -> (u64, u64) {
        (self.stats.measure_hits, self.stats.measure_misses)
    }

    /// 重置统计计数（仅测试使用）。
    #[cfg(test)]
    pub(crate) fn reset_measure_stats(&mut self) {
        self.stats = CacheStats::default();
    }

    /// 清空所有缓存状态（测试用；字体等排版条件整体变化时由调用方重建缓存）。
    #[cfg(test)]
    pub fn clear(&mut self) {
        self.sizes.clear();
        self.arena.clear();
        #[cfg(test)]
        {
            self.stats = CacheStats::default();
        }
    }
}

/// 增量布局并写入调用方提供的输出容器（T69）。
///
/// 语义与 [`layout`] 完全一致：相同的 `map`、`style` 与 `measure` 得到相同的节点矩形、
/// 分支/深度/隐藏子节点数与 `bounds`。区别在于：
/// - 节点自身尺寸按 `key(node, font)` 指纹缓存，命中时跳过 `measure` 与 `node_size`；
/// - 内部不再临时分配 `sizes`/`block_h`/`boxes` 三张哈希表，改用可复用前序工作区；
/// - 输出 `out.boxes` 复用原有容量（`out.bounds` 每次重算）。
///
/// `key` 必须覆盖 `measure` 的全部尺寸相关输入（本项目使用 [`node_measure_key`]）；
/// `style` 中影响节点尺寸的字段由本函数自动纳入，无需在 `key` 中重复。
pub fn layout_cached_into(
    map: &MindMap,
    style: &LayoutStyle,
    cache: &mut LayoutCache,
    out: &mut Layout,
    key: impl Fn(&Node, f32) -> MeasureKey,
    measure: impl Fn(&Node, f32) -> Vec2,
) {
    // 跨多次编辑累积的旧内容键超过上限时整体清空，控制内存。
    if cache.sizes.len() > SIZE_CACHE_MAX_ENTRIES {
        cache.sizes.clear();
    }
    let visible = map.visible_nodes();
    cache.arena.clear();
    cache.arena.reserve(visible);
    // 输出容器复用：clear 保留容量；旧容量远大于本次规模时收缩，避免大图切小图后长期占用。
    out.boxes.clear();
    if out.boxes.capacity() > visible.saturating_mul(4).saturating_add(1024) {
        out.boxes.shrink_to(visible.max(16));
    }
    out.boxes.reserve(visible);

    let style_salt = style_size_salt(style);
    let mut work = CachedBuilder {
        style,
        registry: &map.attribute_registry,
        cache,
        key,
        measure,
        style_salt,
    };
    // 阶段一：自底向上测量并计算子树块高度（前序写入 arena）。
    let _ = work.build(&map.root, 0);
    // 阶段二：自顶向下放置并回填输出盒子。
    let mut bounds = Rect::NOTHING;
    work.place_root(&map.root, &mut out.boxes, &mut bounds);
    out.bounds = bounds;
}

/// 增量布局的便捷入口：返回新的 `Layout`（不复用旧输出容器；等同
/// `layout_cached_into` 配合 `Layout::default()`）。测试与一次性布局使用。
#[cfg(test)]
pub(crate) fn layout_cached(
    map: &MindMap,
    style: &LayoutStyle,
    cache: &mut LayoutCache,
    key: impl Fn(&Node, f32) -> MeasureKey,
    measure: impl Fn(&Node, f32) -> Vec2,
) -> Layout {
    let mut out = Layout::default();
    layout_cached_into(map, style, cache, &mut out, key, measure);
    out
}

/// 增量布局的构建器：借用缓存中的工作区与尺寸表。
struct CachedBuilder<'a, K, M> {
    style: &'a LayoutStyle,
    registry: &'a AttributeRegistry,
    cache: &'a mut LayoutCache,
    key: K,
    measure: M,
    style_salt: MeasureKey,
}

/// 布局构建器：缓存尺寸与子树块高度，避免重复测量。
struct Builder<'a, F> {
    style: &'a LayoutStyle,
    registry: &'a AttributeRegistry,
    measure: F,
    sizes: HashMap<NodeId, NodeMetrics>,
    block_h: HashMap<NodeId, f32>,
    boxes: HashMap<NodeId, NodeBox>,
}

/// 节点气泡 + 属性表的内部尺寸。
#[derive(Clone, Copy)]
struct NodeMetrics {
    bubble: Vec2,
    attr: Option<Vec2>,
}

impl NodeMetrics {
    /// 占位外框宽度：属性表比节点宽时以属性表为准，保证子节点不与属性表重叠。
    fn outer_w(&self) -> f32 {
        self.attr
            .map(|a| self.bubble.x.max(a.x))
            .unwrap_or(self.bubble.x)
    }
    /// 属性表高度（无表为 0）。
    fn attr_h(&self) -> f32 {
        self.attr.map(|a| a.y).unwrap_or(0.0)
    }
    /// 占位外框高度：气泡 + 属性表。
    fn outer_h(&self) -> f32 {
        self.bubble.y + self.attr_h()
    }
}

/// 读取节点属性表尺寸（N-03）；布局与画布共用同一显示规则。
fn attr_size_for(node: &Node, registry: &AttributeRegistry) -> Option<Vec2> {
    crate::attributes::table_metrics(node, registry).map(|m| vec2(m.width, m.height))
}

/// 由“占位外框中心”计算节点气泡矩形与下方属性表矩形。
///
/// 气泡位于外框顶部，属性表紧贴在气泡下方；整个外框在块内垂直居中，因此气泡中心
/// 相对外框中心上移 `属性表高度 / 2`。
fn node_rects(cx: f32, cy: f32, m: &NodeMetrics) -> (Rect, Option<Rect>) {
    let attr_h = m.attr_h();
    let bubble = Rect::from_center_size(pos2(cx, cy - attr_h / 2.0), m.bubble);
    let attr = m.attr.map(|a| {
        Rect::from_min_max(
            pos2(cx - a.x / 2.0, bubble.bottom()),
            pos2(cx + a.x / 2.0, bubble.bottom() + a.y),
        )
    });
    (bubble, attr)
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
        let metrics = NodeMetrics {
            bubble: self.style.node_size_for(n, text_size),
            attr: attr_size_for(n, self.registry),
        };
        self.sizes.insert(n.id, metrics);
        if n.is_folded_for_view() {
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
        let own_h = self.sizes[&n.id].outer_h();
        // T23：过滤隐藏的兄弟不占据高度，也不产生间距。
        if n.is_folded_for_view() || !n.children.iter().any(|c| !c.filter_hidden) {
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
        let metrics = self.sizes[&root.id];
        let (rect, attr_rect) = node_rects(0.0, 0.0, &metrics);
        let outer_w = metrics.outer_w();
        let hidden = if root.is_folded_for_view() {
            root.children.iter().filter(|c| !c.filter_hidden).count()
        } else {
            0
        };
        self.boxes.insert(
            root.id,
            NodeBox {
                rect,
                attr_rect,
                depth: 0,
                side: Side::Center,
                hidden_children: hidden,
                branch: 0,
                subtree_bounds: attr_rect.map(|ar| rect.union(ar)).unwrap_or(rect),
            },
        );
        if root.is_folded_for_view() {
            return;
        }

        // 根节点的子树外接矩形 = 自身 + 左右两组分支的并集。
        let mut subtree = attr_rect.map(|ar| rect.union(ar)).unwrap_or(rect);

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
                let cx = outer_w / 2.0 + self.style.h_gap + self.sizes[&c.id].outer_w() / 2.0;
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
                let cx = -outer_w / 2.0 - self.style.h_gap - self.sizes[&c.id].outer_w() / 2.0;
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
        let metrics = self.sizes[&n.id];
        let (rect, attr_rect) = node_rects(cx, cy, &metrics);
        let outer_w = metrics.outer_w();
        let hidden = if n.is_folded_for_view() {
            n.children.iter().filter(|c| !c.filter_hidden).count()
        } else {
            0
        };
        self.boxes.insert(
            n.id,
            NodeBox {
                rect,
                attr_rect,
                depth,
                side,
                hidden_children: hidden,
                branch,
                subtree_bounds: attr_rect.map(|ar| rect.union(ar)).unwrap_or(rect),
            },
        );
        let mut subtree = attr_rect.map(|ar| rect.union(ar)).unwrap_or(rect);
        if n.is_folded_for_view() || !n.children.iter().any(|c| !c.filter_hidden) {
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
                Side::Left => cx - outer_w / 2.0 - self.style.h_gap - cs.outer_w() / 2.0,
                _ => cx + outer_w / 2.0 + self.style.h_gap + cs.outer_w() / 2.0,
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

impl<K: Fn(&Node, f32) -> MeasureKey, M: Fn(&Node, f32) -> Vec2> CachedBuilder<'_, K, M> {
    /// 自底向上：为节点计算自身尺寸与子树块高度，并把结果按前序写入 `cache.arena`。
    /// 返回 `(自身尺寸, 子树块高度, 子树节点数)`，中间量通过返回值传递，不再查哈希表。
    fn build(&mut self, node: &Node, depth: usize) -> (Vec2, f32, u32) {
        // T23：条件过滤隐藏的节点不参与布局，不写入 arena，也不触发测量。
        if node.filter_hidden {
            return (Vec2::ZERO, 0.0, 0);
        }
        let idx = self.cache.arena.len();
        // 先占位，待子节点递归完成后回填，保证 arena 前序顺序与树遍历一致。
        self.cache.arena.push(ArenaMetrics {
            own_size: Vec2::ZERO,
            bubble_size: Vec2::ZERO,
            attr_size: None,
            block_h: 0.0,
            subtree_len: 1,
        });
        let font = self.style.node_font_size(node, depth);
        let effective_key = (self.key)(node, font).combine(self.style_salt);
        let bubble_size = if let Some(size) = self.cache.sizes.get(&effective_key).copied() {
            #[cfg(test)]
            {
                self.cache.stats.measure_hits += 1;
            }
            size
        } else {
            let text_size = (self.measure)(node, font);
            // T32：节点盒子尺寸使用节点级内边距（padding_x/padding_y）与全局最小尺寸/图标宽。
            let size = self.style.node_size_for(node, text_size);
            self.cache.sizes.insert(effective_key, size);
            #[cfg(test)]
            {
                self.cache.stats.measure_misses += 1;
            }
            size
        };
        let attr_size = attr_size_for(node, self.registry);
        let own_size = vec2(
            bubble_size.x.max(attr_size.map(|a| a.x).unwrap_or(0.0)),
            bubble_size.y + attr_size.map(|a| a.y).unwrap_or(0.0),
        );
        let (block_h, subtree_len) =
            if node.is_folded_for_view() || !node.children.iter().any(|c| !c.filter_hidden) {
                (own_size.y, 1u32)
            } else {
                // 累加顺序与旧实现 calc_block 完全一致：先间隔、再加子块高度，最后与自身高度取大。
                let mut total = 0.0_f32;
                let mut len = 1u32;
                let mut first_visible = true;
                for c in &node.children {
                    if c.filter_hidden {
                        continue;
                    }
                    let (_, child_block_h, child_len) = self.build(c, depth + 1);
                    if !first_visible {
                        total += self.style.v_gap;
                    }
                    first_visible = false;
                    total += child_block_h;
                    len = len.saturating_add(child_len);
                }
                (total.max(own_size.y), len)
            };
        self.cache.arena[idx] = ArenaMetrics {
            own_size,
            bubble_size,
            attr_size,
            block_h,
            subtree_len,
        };
        (own_size, block_h, subtree_len)
    }

    /// 放置根节点及其左右两组分支（顺序与浮点累加方式与旧实现 `place_root` 一致）。
    fn place_root(&mut self, root: &Node, boxes: &mut HashMap<NodeId, NodeBox>, bounds: &mut Rect) {
        let m = self.cache.arena[0];
        let metrics = NodeMetrics {
            bubble: m.bubble_size,
            attr: m.attr_size,
        };
        let (rect, attr_rect) = node_rects(0.0, 0.0, &metrics);
        let outer_w = m.own_size.x;
        let hidden = if root.is_folded_for_view() {
            root.children.iter().filter(|c| !c.filter_hidden).count()
        } else {
            0
        };
        if root.is_folded_for_view() {
            boxes.insert(
                root.id,
                NodeBox {
                    rect,
                    attr_rect,
                    depth: 0,
                    side: Side::Center,
                    hidden_children: hidden,
                    branch: 0,
                    subtree_bounds: attr_rect.map(|ar| rect.union(ar)).unwrap_or(rect),
                },
            );
            *bounds = attr_rect.map(|ar| rect.union(ar)).unwrap_or(rect);
            return;
        }
        let mut subtree = attr_rect.map(|ar| rect.union(ar)).unwrap_or(rect);
        let is_right = |c: &Node| {
            self.style.mode == LayoutMode::LogicRight || c.position.as_deref() != Some("left")
        };
        // 右侧组
        if root
            .children
            .iter()
            .any(|c| !c.filter_hidden && is_right(c))
        {
            let total = self.group_height(root, true);
            let mut y = -total / 2.0;
            let mut cidx = 1usize;
            for (branch, c) in root.children.iter().enumerate() {
                if c.filter_hidden {
                    continue;
                }
                if !is_right(c) {
                    cidx += self.cache.arena[cidx].subtree_len as usize;
                    continue;
                }
                let cm = self.cache.arena[cidx];
                let cy = y + cm.block_h / 2.0;
                let cx = outer_w / 2.0 + self.style.h_gap + cm.own_size.x / 2.0;
                let child_rect = self.place(c, cidx, cx, cy, Side::Right, 1, branch, boxes);
                subtree = subtree.union(child_rect);
                cidx += cm.subtree_len as usize;
                y += cm.block_h + self.style.v_gap;
            }
        }
        // 左侧组（配色从色板后半段开始；仅思维导图模式存在左分支）
        if self.style.mode == LayoutMode::MindMap
            && root
                .children
                .iter()
                .any(|c| !c.filter_hidden && c.position.as_deref() == Some("left"))
        {
            let total = self.group_height(root, false);
            let mut y = -total / 2.0;
            let mut cidx = 1usize;
            for (branch, c) in root.children.iter().enumerate() {
                if c.filter_hidden {
                    continue;
                }
                if c.position.as_deref() != Some("left") {
                    cidx += self.cache.arena[cidx].subtree_len as usize;
                    continue;
                }
                let cm = self.cache.arena[cidx];
                let cy = y + cm.block_h / 2.0;
                let cx = -outer_w / 2.0 - self.style.h_gap - cm.own_size.x / 2.0;
                let child_rect = self.place(c, cidx, cx, cy, Side::Left, 1, branch + 4, boxes);
                subtree = subtree.union(child_rect);
                cidx += cm.subtree_len as usize;
                y += cm.block_h + self.style.v_gap;
            }
        }
        boxes.insert(
            root.id,
            NodeBox {
                rect,
                attr_rect,
                depth: 0,
                side: Side::Center,
                hidden_children: hidden,
                branch: 0,
                subtree_bounds: subtree,
            },
        );
        *bounds = subtree;
    }

    /// 一组根子节点的总块高度（累加顺序与旧实现 `group_height` 一致）。
    fn group_height(&self, root: &Node, right: bool) -> f32 {
        let mut total = 0.0_f32;
        let mut cidx = 1usize;
        let mut first = true;
        for c in &root.children {
            if c.filter_hidden {
                continue;
            }
            let chosen = if right {
                self.style.mode == LayoutMode::LogicRight || c.position.as_deref() != Some("left")
            } else {
                c.position.as_deref() == Some("left")
            };
            // 子树在 arena 中按前序连续排列，按子树的节点数即可跳到下一个兄弟。
            let cm = self.cache.arena[cidx];
            cidx += cm.subtree_len as usize;
            if !chosen {
                continue;
            }
            if !first {
                total += self.style.v_gap;
            }
            first = false;
            total += cm.block_h;
        }
        total
    }

    /// 自顶向下放置一个节点及其子树，返回子树外接矩形。
    #[allow(clippy::too_many_arguments)]
    fn place(
        &mut self,
        node: &Node,
        idx: usize,
        cx: f32,
        cy: f32,
        side: Side,
        depth: usize,
        branch: usize,
        boxes: &mut HashMap<NodeId, NodeBox>,
    ) -> Rect {
        let m = self.cache.arena[idx];
        let metrics = NodeMetrics {
            bubble: m.bubble_size,
            attr: m.attr_size,
        };
        let (rect, attr_rect) = node_rects(cx, cy, &metrics);
        let hidden = if node.is_folded_for_view() {
            node.children.iter().filter(|c| !c.filter_hidden).count()
        } else {
            0
        };
        let mut subtree = attr_rect.map(|ar| rect.union(ar)).unwrap_or(rect);
        if !node.is_folded_for_view() && node.children.iter().any(|c| !c.filter_hidden) {
            let block_top = cy - m.block_h / 2.0;
            let mut y = block_top;
            let mut cidx = idx + 1;
            for c in &node.children {
                // T23：过滤隐藏的子节点不占位，也不推进 arena 游标。
                if c.filter_hidden {
                    continue;
                }
                // 先复制子节点指标（Copy），避免可变借用 arena 后无法再读。
                let cm = self.cache.arena[cidx];
                let ccy = y + cm.block_h / 2.0;
                let ccx = match side {
                    Side::Left => cx - m.own_size.x / 2.0 - self.style.h_gap - cm.own_size.x / 2.0,
                    _ => cx + m.own_size.x / 2.0 + self.style.h_gap + cm.own_size.x / 2.0,
                };
                let child_rect = self.place(c, cidx, ccx, ccy, side, depth + 1, branch, boxes);
                subtree = subtree.union(child_rect);
                y += cm.block_h + self.style.v_gap;
                cidx += cm.subtree_len as usize;
            }
        }
        boxes.insert(
            node.id,
            NodeBox {
                rect,
                attr_rect,
                depth,
                side,
                hidden_children: hidden,
                branch,
                subtree_bounds: subtree,
            },
        );
        subtree
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// 测试用文本测量：中文按 13px/字，英文按 7px/字符，行高 = 字号 * 1.2。
    fn fake_measure(n: &Node, font: f32) -> Vec2 {
        let w: f32 = n
            .text
            .chars()
            .map(|c| if c.is_ascii() { font * 0.55 } else { font })
            .sum();
        vec2(w, font * 1.2)
    }

    /// 依赖全部尺寸输入的测试测量：文本、字号、折行、富文本内容/图片目录、编辑行数。
    fn test_measure(
        n: &Node,
        font: f32,
        max_w: Option<f32>,
        base_dir: Option<&Path>,
        editing_lines: Option<usize>,
    ) -> Vec2 {
        let lines = editing_lines.unwrap_or(1);
        let mut w: f32 = n
            .text
            .chars()
            .map(|c| if c.is_ascii() { font * 0.55 } else { font })
            .sum();
        if n.rich_html.is_some() {
            w += 25.0;
            if let Some(dir) = base_dir {
                w += dir.as_os_str().len() as f32;
            }
        }
        if let Some(m) = max_w {
            if w > m {
                w = m;
            }
        }
        vec2(w, font * 1.2 * lines as f32)
    }

    /// 旧实现（参考）：使用 `test_measure` 作为测量规则。
    fn plain_layout(
        map: &MindMap,
        style: &LayoutStyle,
        base_dir: Option<&Path>,
        editing: Option<(NodeId, usize)>,
    ) -> Layout {
        layout(map, style, |n, font| {
            test_measure(
                n,
                font,
                style.node_wrap_width(n),
                base_dir,
                editing.filter(|(id, _)| *id == n.id).map(|(_, l)| l),
            )
        })
    }

    /// 增量实现：键与测量共享同一组输入（与画布接线一致）。
    fn cached_layout(
        map: &MindMap,
        style: &LayoutStyle,
        cache: &mut LayoutCache,
        base_dir: Option<&Path>,
        editing: Option<(NodeId, usize)>,
    ) -> Layout {
        layout_cached(
            map,
            style,
            cache,
            |n, font| {
                node_measure_key(
                    n,
                    font,
                    style.node_wrap_width(n),
                    base_dir,
                    editing.filter(|(id, _)| *id == n.id).map(|(_, l)| l),
                )
            },
            |n, font| {
                test_measure(
                    n,
                    font,
                    style.node_wrap_width(n),
                    base_dir,
                    editing.filter(|(id, _)| *id == n.id).map(|(_, l)| l),
                )
            },
        )
    }

    /// 逐个节点比较两种布局结果（矩形/深度/侧别/隐藏数/分支/子树外接矩形/整图边界）。
    fn assert_same_layout(expected: &Layout, got: &Layout, label: &str) {
        assert_eq!(
            expected.boxes.len(),
            got.boxes.len(),
            "{label}: 布局节点数不同"
        );
        for (id, eb) in &expected.boxes {
            let gb = got
                .boxes
                .get(id)
                .unwrap_or_else(|| panic!("{label}: 缺少节点 {id}"));
            assert_eq!(eb.rect, gb.rect, "{label}: 节点 {id} 矩形不同");
            assert_eq!(
                eb.attr_rect, gb.attr_rect,
                "{label}: 节点 {id} 属性表矩形不同"
            );
            assert_eq!(eb.depth, gb.depth, "{label}: 节点 {id} depth 不同");
            assert_eq!(eb.side, gb.side, "{label}: 节点 {id} side 不同");
            assert_eq!(
                eb.hidden_children, gb.hidden_children,
                "{label}: 节点 {id} hidden_children 不同"
            );
            assert_eq!(eb.branch, gb.branch, "{label}: 节点 {id} branch 不同");
            assert_eq!(
                eb.subtree_bounds, gb.subtree_bounds,
                "{label}: 节点 {id} subtree_bounds 不同"
            );
        }
        assert_eq!(expected.bounds, got.bounds, "{label}: bounds 不同");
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

    #[test]
    fn 测量指纹覆盖尺寸输入且忽略与尺寸无关字段() {
        let mut map = MindMap::with_root_text("根");
        map.add_child(1, "子", None).unwrap();
        let n = map.root.clone();
        let base = node_measure_key(&n, 14.0, Some(280.0), None, None);
        assert_eq!(base, node_measure_key(&n, 14.0, Some(280.0), None, None));

        // 文本、字号、折行宽度、编辑行数任一变化都换键。
        let mut m = n.clone();
        m.text.push('!');
        assert_ne!(base, node_measure_key(&m, 14.0, Some(280.0), None, None));
        assert_ne!(base, node_measure_key(&n, 15.0, Some(280.0), None, None));
        assert_ne!(base, node_measure_key(&n, 14.0, Some(200.0), None, None));
        assert_ne!(base, node_measure_key(&n, 14.0, None, None, None));
        assert_ne!(base, node_measure_key(&n, 14.0, Some(280.0), None, Some(2)));
        // 普通（非富文本）节点不因图片基目录变化而换键。
        assert_eq!(
            base,
            node_measure_key(&n, 14.0, Some(280.0), Some(Path::new("C:/img")), None)
        );
        // 折叠状态、运行期 id 与盒子尺寸无关，不应导致重新测量。
        let mut m = n.clone();
        m.folded = true;
        m.id = 999;
        assert_eq!(base, node_measure_key(&m, 14.0, Some(280.0), None, None));
        // 图标数量、备注/链接徽标（右侧徽标占位）影响盒子尺寸。
        let mut m = n.clone();
        m.icons.push("flag".into());
        assert_ne!(base, node_measure_key(&m, 14.0, Some(280.0), None, None));
        let mut m = n.clone();
        m.note = Some("备注".into());
        assert_ne!(base, node_measure_key(&m, 14.0, Some(280.0), None, None));
        let mut m = n.clone();
        m.link = Some("https://example.com".into());
        assert_ne!(base, node_measure_key(&m, 14.0, Some(280.0), None, None));
        // 富文本正文、富文本节点的图片基目录分别纳入。
        let mut m = n.clone();
        m.rich_html = Some("<html><body><b>富</b></body></html>".into());
        let rich = node_measure_key(&m, 14.0, Some(280.0), None, None);
        assert_ne!(base, rich);
        assert_ne!(
            rich,
            node_measure_key(&m, 14.0, Some(280.0), Some(Path::new("C:/a")), None)
        );
        assert_ne!(
            node_measure_key(&m, 14.0, Some(280.0), Some(Path::new("C:/a")), None),
            node_measure_key(&m, 14.0, Some(280.0), Some(Path::new("C:/b")), None)
        );
        let mut m2 = m.clone();
        m2.rich_html = Some("<html><body><i>富</i></body></html>".into());
        assert_ne!(rich, node_measure_key(&m2, 14.0, Some(280.0), None, None));

        // T32：节点级折行/最大宽度、内边距、字体族名与粗体都改变测量结果，必须换键。
        let style = LayoutStyle::default();
        let mut m = n.clone();
        m.max_width = Some(120.0);
        assert_ne!(
            base,
            node_measure_key(&m, 14.0, style.node_wrap_width(&m), None, None),
            "MAX_WIDTH 应换键"
        );
        let mut m = n.clone();
        m.wrap = Some(false);
        assert_ne!(
            base,
            node_measure_key(&m, 14.0, style.node_wrap_width(&m), None, None),
            "FMR_WRAP=false 应换键"
        );
        let mut m = n.clone();
        m.wrap = Some(true);
        assert_ne!(
            base,
            node_measure_key(&m, 14.0, style.node_wrap_width(&m), None, None),
            "FMR_WRAP=true 应与跟随全局不同键"
        );
        let mut m = n.clone();
        m.padding_x = Some(20.0);
        assert_ne!(
            base,
            node_measure_key(&m, 14.0, Some(280.0), None, None),
            "padding_x 应换键"
        );
        let mut m = n.clone();
        m.padding_y = Some(12.0);
        assert_ne!(
            base,
            node_measure_key(&m, 14.0, Some(280.0), None, None),
            "padding_y 应换键"
        );
        let mut m = n.clone();
        m.font = Some(crate::model::NodeFont {
            name: Some("Monospaced".into()),
            size: None,
            bold: false,
            italic: false,
        });
        let mono = node_measure_key(&m, 14.0, Some(280.0), None, None);
        assert_ne!(base, mono, "字体族名应换键");
        let mut bold = m.clone();
        bold.font.as_mut().unwrap().bold = true;
        let bold_key = node_measure_key(&bold, 14.0, Some(280.0), None, None);
        assert_ne!(mono, bold_key, "粗体字体族应换键");
        let mut italic = m.clone();
        italic.font.as_mut().unwrap().italic = true;
        assert_eq!(
            mono,
            node_measure_key(&italic, 14.0, Some(280.0), None, None),
            "斜体不参与 T32 节点盒子测量（与 node_font_id 实现一致），不应导致重测"
        );

        // T32/T35/T36：气泡/叉形、边框、云框与颜色只影响绘制，不改变节点布局尺寸。
        let mut m = n.clone();
        m.style = Some("bubble".into());
        m.border_width = Some(3.0);
        m.border_color = Some("#ff0000".into());
        m.border_dash = Some("DASHES".into());
        m.cloud_shape = Some("STAR".into());
        m.cloud = Some("#00ff00".into());
        m.background = Some("#ffffff".into());
        m.color = Some("#000000".into());
        m.position = Some("left".into());
        assert_eq!(
            base,
            node_measure_key(&m, 14.0, Some(280.0), None, None),
            "外观绘制字段不影响节点盒子尺寸，不应使测量键失效"
        );
    }

    /// T69 + T32/T35：节点级内边距/最大宽度/折行/字体族变化时增量布局逐位一致且仅重测
    /// 变化节点；纯外观字段（气泡/叉形/边框/云框/颜色）不导致重测或几何变化。
    #[test]
    fn t69_增量布局与旧布局在t32节点外观字段变化后逐位一致() {
        let mut map = MindMap::with_root_text("根");
        let a = map
            .add_child(
                1,
                "这是一段很长很长的中文节点文字用于验证折行宽度变化",
                None,
            )
            .unwrap();
        let a1 = map.add_child(a, "子节点", None).unwrap();
        let b = map.add_child(1, "另一分支", None).unwrap();
        let mut style = LayoutStyle::default();
        let mut cache = LayoutCache::default();
        let check = |label: &str, map: &MindMap, style: &LayoutStyle, cache: &mut LayoutCache| {
            let expected = plain_layout(map, style, None, None);
            let got = cached_layout(map, style, cache, None, None);
            assert_same_layout(&expected, &got, label);
            got
        };
        let _ = check("初始", &map, &style, &mut cache);
        assert_eq!(cache.measure_stats(), (0, 4));

        // 节点级 MAX_WIDTH / 折行开关：只重测该节点，几何与旧布局一致。
        map.find_mut(a).unwrap().max_width = Some(80.0);
        cache.reset_measure_stats();
        let _ = check("节点 MAX_WIDTH", &map, &style, &mut cache);
        assert_eq!(cache.measure_stats(), (3, 1));
        map.find_mut(a).unwrap().padding_x = Some(20.0);
        cache.reset_measure_stats();
        let _ = check("节点水平内边距", &map, &style, &mut cache);
        assert_eq!(cache.measure_stats(), (3, 1));
        map.find_mut(a1).unwrap().padding_y = Some(12.0);
        cache.reset_measure_stats();
        let _ = check("节点垂直内边距", &map, &style, &mut cache);
        assert_eq!(cache.measure_stats(), (3, 1));
        map.find_mut(a).unwrap().max_width = None;
        map.find_mut(a).unwrap().wrap = Some(false);
        cache.reset_measure_stats();
        let _ = check("节点关闭折行", &map, &style, &mut cache);
        assert_eq!(cache.measure_stats(), (3, 1));

        // 字体族名/粗体：T32 字体映射影响真实测量，键变化只重测该节点。
        map.find_mut(b).unwrap().font = Some(crate::model::NodeFont {
            name: Some("Monospaced".into()),
            size: None,
            bold: false,
            italic: false,
        });
        cache.reset_measure_stats();
        let _ = check("等宽字体族", &map, &style, &mut cache);
        assert_eq!(cache.measure_stats(), (3, 1));
        map.find_mut(b).unwrap().font.as_mut().unwrap().bold = true;
        cache.reset_measure_stats();
        let _ = check("粗体字体族", &map, &style, &mut cache);
        assert_eq!(cache.measure_stats(), (3, 1));

        // 纯外观字段（形状/边框/云框/颜色）：不改变布局尺寸，全部命中缓存。
        {
            let n = map.find_mut(a1).unwrap();
            n.style = Some("bubble".into());
            n.border_width = Some(3.0);
            n.border_color = Some("#ff0000".into());
            n.border_dash = Some("DASHES".into());
            n.cloud_shape = Some("STAR".into());
            n.cloud = Some("#00ff00".into());
            n.background = Some("#ffffff".into());
            n.color = Some("#000000".into());
        }
        cache.reset_measure_stats();
        let _ = check("纯外观变化", &map, &style, &mut cache);
        assert_eq!(
            cache.measure_stats(),
            (4, 0),
            "气泡/边框/云框/颜色不改变布局尺寸，应全部命中尺寸缓存"
        );

        // 全局内边距/折行样式变化：样式盐使相关节点重测，几何与旧实现一致。
        style.pad_x += 5.0;
        cache.reset_measure_stats();
        let _ = check("全局内边距变化", &map, &style, &mut cache);
        assert_eq!(cache.measure_stats(), (0, 4));
        style.max_text_w = None;
        map.find_mut(a).unwrap().wrap = Some(true);
        cache.reset_measure_stats();
        let _ = check("全局折行关闭且节点显式开启", &map, &style, &mut cache);
        assert_eq!(cache.measure_stats(), (0, 4));
    }

    #[test]
    fn 增量布局与旧布局在各编辑操作后逐位一致() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        let a1 = map.add_child(a, "甲一", None).unwrap();
        let a2 = map.add_child(a, "甲二", None).unwrap();
        let b = map.add_child(1, "乙", None).unwrap();
        map.find_mut(b).unwrap().position = Some("left".into());
        let b1 = map.add_child(b, "乙一", None).unwrap();
        let c = map.add_child(1, "丙", None).unwrap();
        let c1 = map.add_child(c, "丙一", None).unwrap();
        map.find_mut(c1).unwrap().rich_html =
            Some("<html><body><b>富文本</b></body></html>".into());
        for i in 0..60 {
            let id = map.add_child(1, format!("分支 {i}"), None).unwrap();
            if i % 5 == 0 {
                map.add_child(id, format!("子节点 {i}"), None).unwrap();
                map.add_child(id, format!("子节点 {i}b"), None).unwrap();
            }
        }
        let style = LayoutStyle::default();
        let mut cache = LayoutCache::default();
        let mut base_dir: Option<PathBuf> = None;
        let mut editing: Option<(NodeId, usize)> = None;
        let visible = map.visible_nodes() as u64;

        let check = |label: &str,
                     map: &MindMap,
                     style: &LayoutStyle,
                     cache: &mut LayoutCache,
                     base_dir: Option<&Path>,
                     editing: Option<(NodeId, usize)>| {
            let expected = plain_layout(map, style, base_dir, editing);
            let got = cached_layout(map, style, cache, base_dir, editing);
            assert_same_layout(&expected, &got, label);
        };

        // 首次：全部未命中，建立缓存。
        check(
            "首次布局",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (0, visible), "首次布局应全部未命中");

        // 相同内容再次布局：全部命中，但几何仍与旧实现一致。
        cache.reset_measure_stats();
        check(
            "内容未变",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible, 0), "内容未变应全部命中");

        // 编辑单个节点文本：只重测该节点。
        map.find_mut(a2).unwrap().text = "甲二已改".into();
        cache.reset_measure_stats();
        check(
            "改文本",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));

        // 改字号 / 加图标（都影响盒子尺寸）：各只重测该节点。
        map.find_mut(a1).unwrap().font = Some(crate::model::NodeFont {
            size: Some(20.0),
            ..Default::default()
        });
        cache.reset_measure_stats();
        check(
            "改字号",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));
        map.find_mut(a1).unwrap().icons.push("flag".into());
        cache.reset_measure_stats();
        check(
            "加图标",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));

        // 备注 / 链接徽标：改变节点右侧徽标占位宽度。
        map.find_mut(b1).unwrap().note = Some("备注内容".into());
        cache.reset_measure_stats();
        check(
            "加备注",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));
        map.find_mut(b1).unwrap().link = Some("https://example.com".into());
        cache.reset_measure_stats();
        check(
            "加链接",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));

        // 普通节点转富文本：只重测该节点。
        map.find_mut(a2).unwrap().rich_html =
            Some("<html><body><b>甲二富文本</b></body></html>".into());
        cache.reset_measure_stats();
        check(
            "转富文本",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));

        // 图片基目录变化：只影响两个富文本节点（a2、c1）。
        base_dir = Some(PathBuf::from("img-root"));
        cache.reset_measure_stats();
        check(
            "改基目录",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 2, 2));

        // 编辑行数变化：只影响正在编辑的富文本节点。
        editing = Some((a2, 3));
        cache.reset_measure_stats();
        check(
            "进入编辑(3行)",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));
        editing = Some((a2, 5));
        cache.reset_measure_stats();
        check(
            "编辑换行(5行)",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));
        // 编辑目标从 a2 换到 a1：a1 的新编辑键未缓存需重测；a2 退出编辑后回到此前
        // 已缓存的无编辑键（步骤“改基目录”后测过一次），直接命中旧条目。
        editing = Some((a1, 2));
        cache.reset_measure_stats();
        check(
            "切换编辑节点",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));
        // 退出编辑：两个节点回到此前已缓存过的键，全部命中。
        editing = None;
        cache.reset_measure_stats();
        check(
            "退出编辑",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible, 0));

        // 折叠：遍历跳过隐藏后代，键都不变；折叠期间修改隐藏节点不会触发测量。
        map.find_mut(a).unwrap().folded = true;
        let visible_folded = map.visible_nodes() as u64;
        cache.reset_measure_stats();
        check(
            "折叠分支",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible_folded, 0));
        map.find_mut(a2).unwrap().text = "折叠中修改".into();
        cache.reset_measure_stats();
        check(
            "折叠中改隐藏节点",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible_folded, 0));
        map.find_mut(a).unwrap().folded = false;
        cache.reset_measure_stats();
        check(
            "展开分支",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        // 只有折叠期间被改的 a2 新键未命中。
        assert_eq!(cache.measure_stats(), (visible - 1, 1));

        // 跨层级移动 b1（二级→一级）：默认字号 13→14.5，只重测 b1。
        let target_index = map.root.children.len();
        assert!(map.move_node(b1, 1, target_index));
        cache.reset_measure_stats();
        check(
            "移动节点跨层级",
            &map,
            &style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));

        // 仅影响位置/排序的样式变化（间距、布局模式）不触发重新测量。
        let mut geom_style = style.clone();
        geom_style.v_gap = 6.0;
        geom_style.h_gap = 30.0;
        cache.reset_measure_stats();
        check(
            "改间距",
            &map,
            &geom_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible, 0));
        geom_style.mode = LayoutMode::LogicRight;
        cache.reset_measure_stats();
        check(
            "切逻辑图模式",
            &map,
            &geom_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible, 0));
        geom_style.mode = LayoutMode::MindMap;
        check(
            "切回思维导图",
            &map,
            &geom_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );

        // 影响盒子尺寸的样式变化：不会串用旧尺寸（按新样式全部重测）。
        let mut size_style = geom_style.clone();
        size_style.pad_x += 5.0;
        cache.reset_measure_stats();
        check(
            "改内边距",
            &map,
            &size_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (0, visible));
        size_style.max_text_w = Some(120.0);
        cache.reset_measure_stats();
        check(
            "改折行宽度",
            &map,
            &size_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (0, visible));
        size_style.icon_w = 12.0;
        cache.reset_measure_stats();
        check(
            "改图标宽",
            &map,
            &size_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (0, visible));
        size_style.min_w = 80.0;
        cache.reset_measure_stats();
        check(
            "改最小宽度",
            &map,
            &size_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (0, visible));
        // 只改根节点默认字号：仅根节点换键。
        size_style.root_font = 20.0;
        cache.reset_measure_stats();
        check(
            "改根字号",
            &map,
            &size_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));

        // 富文本正文修改、清除图标：仅相关节点重测。
        map.find_mut(c1).unwrap().rich_html =
            Some("<html><body><b>富文本</b><i>改</i></body></html>".into());
        cache.reset_measure_stats();
        check(
            "改富文本正文",
            &map,
            &size_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));
        map.find_mut(a1).unwrap().icons.clear();
        cache.reset_measure_stats();
        check(
            "清除图标",
            &map,
            &size_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (visible - 1, 1));

        // 清空缓存后重新全量测量，仍与旧实现一致。
        cache.clear();
        check(
            "清空缓存后重算",
            &map,
            &size_style,
            &mut cache,
            base_dir.as_deref(),
            editing,
        );
        assert_eq!(cache.measure_stats(), (0, visible));
    }

    #[test]
    fn t69_增量布局在过滤隐藏变化后与旧布局逐位一致() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "A", None).unwrap();
        let a1 = map.add_child(a, "A1", None).unwrap();
        let a2 = map.add_child(a, "A2", None).unwrap();
        let b = map.add_child(1, "B", None).unwrap();
        map.find_mut(b).unwrap().position = Some("left".into());
        let b1 = map.add_child(b, "B1", None).unwrap();
        let c = map.add_child(1, "C", None).unwrap();
        let c1 = map.add_child(c, "C1", None).unwrap();

        let mut style = LayoutStyle::default();
        let mut cache = LayoutCache::default();
        let check = |label: &str, map: &MindMap, style: &LayoutStyle, cache: &mut LayoutCache| {
            let expected = plain_layout(map, style, None, None);
            let got = cached_layout(map, style, cache, None, None);
            assert_same_layout(&expected, &got, label);
            assert_eq!(
                got.boxes.len(),
                map.visible_nodes(),
                "{label}: 布局盒子数应等于过滤后的可见节点数"
            );
            got
        };

        let all = check("全量", &map, &style, &mut cache);
        assert_eq!(all.boxes.len(), 8);

        // 仅 A1 匹配：根 + A（祖先）+ A1 可见；A2/B/C 隐藏且不参与几何与测量。
        map.apply_filter_visibility(&[a1]);
        assert_eq!(map.visible_nodes(), 3);
        cache.reset_measure_stats();
        let filtered = check("仅 A1 命中", &map, &style, &mut cache);
        assert_eq!(filtered.boxes.len(), 3);
        assert!(filtered.boxes.contains_key(&1));
        assert!(filtered.boxes.contains_key(&a));
        assert!(filtered.boxes.contains_key(&a1));
        assert!(!filtered.boxes.contains_key(&a2));
        assert!(!filtered.boxes.contains_key(&b));
        assert_eq!(
            cache.measure_stats(),
            (3, 0),
            "过滤后只测量可见节点，且可见节点可命中旧尺寸缓存"
        );
        assert_eq!(filtered.bounds, {
            let mut bounds = Rect::NOTHING;
            for nb in filtered.boxes.values() {
                bounds = bounds.union(nb.rect);
            }
            bounds
        });

        // 过滤生效时折叠祖先：隐藏后代不再布局，arena 游标与旧实现的 hidden_children 计数一致。
        map.find_mut(a).unwrap().folded = true;
        cache.reset_measure_stats();
        let folded = check("过滤 + 折叠祖先", &map, &style, &mut cache);
        assert_eq!(map.visible_nodes(), 2);
        assert!(folded.boxes.contains_key(&a));
        assert!(!folded.boxes.contains_key(&a1));
        assert_eq!(
            folded.boxes[&a].hidden_children, 1,
            "折叠时只计过滤后仍可见的子节点"
        );
        map.find_mut(a).unwrap().folded = false;

        // 左分支命中：过滤隐藏右分支后左分支布局与旧实现一致。
        map.apply_filter_visibility(&[b1]);
        cache.reset_measure_stats();
        let left = check("左分支 B1 命中", &map, &style, &mut cache);
        assert_eq!(left.boxes.len(), 3);
        assert!(left.boxes.contains_key(&b));
        assert!(left.boxes.contains_key(&b1));
        assert_eq!(left.boxes[&b].side, Side::Left);
        assert_eq!(cache.measure_stats(), (3, 0));

        // 仅根匹配：只剩根节点布局，不 panic，且不测量任何隐藏子节点。
        map.apply_filter_visibility(&[1]);
        cache.reset_measure_stats();
        let root_only = check("仅根命中", &map, &style, &mut cache);
        assert_eq!(root_only.boxes.len(), 1);
        assert_eq!(cache.measure_stats(), (1, 0));

        // 清除过滤：恢复完整布局与边界，全部命中此前缓存。
        assert!(map.clear_filter_visibility());
        cache.reset_measure_stats();
        let restored = check("清除过滤", &map, &style, &mut cache);
        assert_eq!(restored.boxes.len(), all.boxes.len());
        assert_eq!(restored.bounds, all.bounds);
        assert_eq!(cache.measure_stats(), (8, 0));

        // 逻辑右模式 + 过滤：分支编号/坐标同样与旧布局逐位一致。
        style.mode = LayoutMode::LogicRight;
        map.apply_filter_visibility(&[a1, b1]);
        cache.reset_measure_stats();
        let logic = check("逻辑右 + 过滤", &map, &style, &mut cache);
        assert_eq!(logic.boxes.len(), 5);
        assert!(logic.boxes.contains_key(&a1));
        assert!(logic.boxes.contains_key(&b1));
        assert!(!logic.boxes.contains_key(&a2));
        assert!(!logic.boxes.contains_key(&c));
        assert!(!logic.boxes.contains_key(&c1));

        // 恢复默认模式，清除过滤并折叠根：仍与旧布局一致。
        style.mode = LayoutMode::MindMap;
        assert!(map.clear_filter_visibility());
        map.root.folded = true;
        let root_folded = check("根折叠", &map, &style, &mut cache);
        assert_eq!(root_folded.boxes.len(), 1);
        assert_eq!(root_folded.boxes[&1].hidden_children, 3);
    }

    #[test]
    fn 增量布局复用输出容器且不残留旧节点() {
        let mut map = MindMap::with_root_text("根");
        for i in 0..200 {
            map.add_child(1, format!("节点 {i}"), None).unwrap();
        }
        let style = LayoutStyle::default();
        let mut cache = LayoutCache::default();
        let mut out = Layout::default();
        layout_cached_into(
            &map,
            &style,
            &mut cache,
            &mut out,
            |n, font| node_measure_key(n, font, style.node_wrap_width(n), None, None),
            fake_measure,
        );
        let expected = layout(&map, &style, fake_measure);
        assert_same_layout(&expected, &out, "大图首帧");
        let capacity = out.boxes.capacity();
        assert!(capacity >= 200, "应预分配输出容器容量，实际 {capacity}");

        // 删除大部分节点后写入同一输出容器：旧节点不残留，容量保留复用。
        for _ in 0..190 {
            let id = map.root.children.last().unwrap().id;
            map.remove_node(id);
        }
        layout_cached_into(
            &map,
            &style,
            &mut cache,
            &mut out,
            |n, font| node_measure_key(n, font, style.node_wrap_width(n), None, None),
            fake_measure,
        );
        let expected = layout(&map, &style, fake_measure);
        assert_same_layout(&expected, &out, "删减后");
        assert_eq!(out.boxes.len(), expected.boxes.len());
        assert!(
            out.boxes.capacity() >= capacity,
            "小规模删减后容量应保留复用"
        );

        // 折叠根节点：只有根节点盒子，隐藏数为剩余子节点数，边界即根节点矩形。
        map.find_mut(1).unwrap().folded = true;
        layout_cached_into(
            &map,
            &style,
            &mut cache,
            &mut out,
            |n, font| node_measure_key(n, font, style.node_wrap_width(n), None, None),
            fake_measure,
        );
        let expected = layout(&map, &style, fake_measure);
        assert_same_layout(&expected, &out, "折叠根节点");
        assert_eq!(out.boxes.len(), 1);
        assert_eq!(out.boxes[&1].hidden_children, 10);
    }

    /// T69 性能基准（手动运行）：`cargo test --release -- --ignored --nocapture t69_增量布局`
    #[test]
    #[ignore = "性能基准，手动使用 release 运行"]
    fn t69_增量布局性能基准() {
        for &(shape, nodes) in &[("wide", 100_000usize), ("deep", 100_000usize)] {
            // 构造与基准工具一致的形状，并找一个用于“改文字”的节点。
            let mut map = MindMap::with_root_text("性能根");
            let root = map.root.id;
            let mut edit_target = root;
            if shape == "wide" {
                for i in 0..nodes - 1 {
                    let id = map.add_child(root, format!("节点 {i}"), None).unwrap();
                    if i == nodes / 2 {
                        edit_target = id;
                    }
                }
            } else {
                let mut parent = root;
                for i in 0..200 {
                    parent = map.add_child(parent, format!("脊 {i}"), None).unwrap();
                }
                for i in 0..nodes - 201 {
                    let id = map.add_child(parent, format!("节点 {i}"), None).unwrap();
                    if i == nodes / 2 {
                        edit_target = id;
                    }
                }
            }
            let style = LayoutStyle::default();
            let measure = |n: &Node, font: f32| fake_measure(n, font);
            let key = |n: &Node, font: f32| {
                node_measure_key(n, font, style.node_wrap_width(n), None, None)
            };

            // 旧实现全量布局（无缓存）。
            let t = std::time::Instant::now();
            let old = layout(&map, &style, measure);
            let old_ms = t.elapsed().as_secs_f64() * 1000.0;
            // 增量实现首次：冷启动填满缓存。
            let mut cache = LayoutCache::default();
            let mut out = Layout::default();
            let t = std::time::Instant::now();
            layout_cached_into(&map, &style, &mut cache, &mut out, key, measure);
            let cold_ms = t.elapsed().as_secs_f64() * 1000.0;
            assert_same_layout(&old, &out, "基准首次");

            // 内容未变再次布局：全部命中测量缓存（结构重排仍执行）。
            let t = std::time::Instant::now();
            layout_cached_into(&map, &style, &mut cache, &mut out, key, measure);
            let warm_ms = t.elapsed().as_secs_f64() * 1000.0;
            assert_same_layout(&old, &out, "基准重复");

            // 模拟一次编辑（只改一个节点文字）后重排：旧实现全量、增量实现只重测该节点。
            map.find_mut(edit_target).unwrap().text.push_str(" 改");
            let t = std::time::Instant::now();
            let old2 = layout(&map, &style, measure);
            let old_after_edit_ms = t.elapsed().as_secs_f64() * 1000.0;
            let t = std::time::Instant::now();
            layout_cached_into(&map, &style, &mut cache, &mut out, key, measure);
            let inc_ms = t.elapsed().as_secs_f64() * 1000.0;
            assert_same_layout(&old2, &out, "基准编辑后");
            println!(
                "layout_bench shape={shape} nodes={nodes} old_ms={old_ms:.2} cached_cold_ms={cold_ms:.2} cached_repeat_ms={warm_ms:.2} old_after_edit_ms={old_after_edit_ms:.2} cached_after_edit_ms={inc_ms:.2}"
            );
        }
    }

    /// N-03：属性表位于节点气泡下方，占据布局高度并参与子树/整图边界；子节点不与属性表重叠。
    #[test]
    fn 属性表参与布局高度与边界且不与子节点重叠() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        let style = LayoutStyle::default();
        let base = layout(&map, &style, fake_measure);
        assert!(base.boxes[&1].attr_rect.is_none());
        let base_height = base.bounds.height();

        let root = map.find_mut(1).unwrap();
        root.attributes = vec![
            ("优先级".into(), "高".into()),
            ("负责人".into(), "甲".into()),
        ];
        let child = map.find_mut(a).unwrap();
        child.attributes = vec![("状态".into(), "进行中".into())];
        child.attribute_layout.name_width = 120;
        let lay = layout(&map, &style, fake_measure);
        let root_box = &lay.boxes[&1];
        let root_attr = root_box.attr_rect.expect("根节点应有属性表");
        assert!((root_attr.top() - root_box.rect.bottom()).abs() < 0.01);
        assert_eq!(root_attr.width(), 150.0);
        assert_eq!(root_attr.center().x, root_box.rect.center().x);
        let child_box = &lay.boxes[&a];
        let child_attr = child_box.attr_rect.expect("子节点应有属性表");
        assert_eq!(child_attr.width(), 195.0);
        assert!(lay.bounds.height() > base_height);
        assert!(lay.bounds.contains_rect(root_attr));
        assert!(lay.bounds.contains_rect(child_attr));
        // 子节点气泡与根属性表不重叠（属性表占位参与垂直排布与水平间距）
        assert!(
            !child_box.rect.intersects(root_attr),
            "子节点气泡不应与父节点属性表重叠"
        );
        assert!(!child_attr.intersects(root_attr), "两个属性表不应重叠");
    }

    /// N-03：显示模式（全部/仅可见/隐藏）与节点属性编辑后，增量布局与全量布局一致（缓存不串用）。
    #[test]
    fn 属性表显示模式与增量布局一致() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        let b = map.add_child(1, "乙", None).unwrap();
        map.find_mut(1).unwrap().attributes = vec![("优先级".into(), "高".into())];
        map.find_mut(a).unwrap().attributes = vec![
            ("优先级".into(), "低".into()),
            ("负责人".into(), "甲".into()),
        ];
        map.find_mut(b).unwrap().attributes = vec![("负责人".into(), "乙".into())];
        map.attribute_registry.ensure_entry("优先级").visible = true;
        let style = LayoutStyle::default();
        let mut cache = LayoutCache::default();

        // 默认 extended：全部属性显示
        let expected = plain_layout(&map, &style, None, None);
        let got = cached_layout(&map, &style, &mut cache, None, None);
        assert_same_layout(&expected, &got, "extended");
        assert!(got.boxes[&a].attr_rect.is_some());

        // selected：仅“优先级”可见，甲的属性表行数从 2 变 1（高度降低）
        map.attribute_registry.show_attributes = AttributeRegistry::SHOW_SELECTED.to_string();
        let expected = plain_layout(&map, &style, None, None);
        let got = cached_layout(&map, &style, &mut cache, None, None);
        assert_same_layout(&expected, &got, "selected");
        let h_selected = got.boxes[&a].attr_rect.expect("甲仍有可见属性").height();
        assert!(h_selected > 0.0);
        assert!(got.boxes[&b].attr_rect.is_none(), "乙的负责人未标记可见");

        // 修改节点属性（同长度替换不改变尺寸；增删改变尺寸）后缓存仍正确
        map.find_mut(a)
            .unwrap()
            .attributes
            .push(("优先级".into(), "紧急".into()));
        let expected = plain_layout(&map, &style, None, None);
        let got = cached_layout(&map, &style, &mut cache, None, None);
        assert_same_layout(&expected, &got, "selected+新增属性");
        let h_more = got.boxes[&a].attr_rect.expect("仍有可见属性").height();
        assert!(h_more > h_selected);

        // hide：全部隐藏，恢复为无属性表的布局
        map.attribute_registry.show_attributes = AttributeRegistry::SHOW_HIDE.to_string();
        let expected = plain_layout(&map, &style, None, None);
        let got = cached_layout(&map, &style, &mut cache, None, None);
        assert_same_layout(&expected, &got, "hide");
        for nb in got.boxes.values() {
            assert!(nb.attr_rect.is_none());
        }
    }

    /// N-03：折叠节点自身属性表保留、隐藏后代不参与布局；过滤隐藏节点不显示属性表。
    #[test]
    fn 折叠与过滤不破坏属性表布局() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "甲", None).unwrap();
        let a1 = map.add_child(a, "甲1", None).unwrap();
        map.find_mut(a).unwrap().attributes = vec![("k".into(), "v".into())];
        map.find_mut(a1).unwrap().attributes = vec![("k".into(), "v".into())];
        let style = LayoutStyle::default();
        map.find_mut(a).unwrap().folded = true;
        let lay = layout(&map, &style, fake_measure);
        assert!(
            lay.boxes[&a].attr_rect.is_some(),
            "折叠节点自身属性表仍显示"
        );
        assert!(!lay.boxes.contains_key(&a1), "折叠后代不进入布局/属性表");

        map.find_mut(a).unwrap().folded = false;
        map.find_mut(a1).unwrap().filter_hidden = true;
        let lay = layout(&map, &style, fake_measure);
        assert!(!lay.boxes.contains_key(&a1));
        assert!(lay.boxes[&a].attr_rect.is_some());
        // 过滤隐藏节点自身属性表也不进入布局
        map.find_mut(a).unwrap().filter_hidden = true;
        let lay = layout(&map, &style, fake_measure);
        assert!(!lay.boxes.contains_key(&a));
    }
}
