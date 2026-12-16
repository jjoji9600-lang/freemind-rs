//! 配色方案与颜色工具。
//!
//! 支持浅色纸张主题与深色护眼主题：深/亮色根节点 + 每根主分支一种颜色，子节点使用同色系柔色填充。

use crate::model::Node;
use egui::{Color32, Stroke};

/// 界面主题模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

impl ThemeMode {
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    pub fn canvas_bg(self) -> Color32 {
        match self {
            Self::Light => CANVAS_BG,
            Self::Dark => CANVAS_BG_DARK,
        }
    }

    pub fn root_fill(self) -> Color32 {
        match self {
            Self::Light => ROOT_FILL,
            Self::Dark => ROOT_FILL_DARK,
        }
    }

    pub fn text_muted(self) -> Color32 {
        match self {
            Self::Light => TEXT_MUTED,
            Self::Dark => TEXT_MUTED_DARK,
        }
    }
}

/// 浅色画布背景
pub const CANVAS_BG: Color32 = Color32::from_rgb(0xF5, 0xF6, 0xF8);
/// 深色画布背景
pub const CANVAS_BG_DARK: Color32 = Color32::from_rgb(0x16, 0x19, 0x22);
/// 浅色主题根节点填充色
pub const ROOT_FILL: Color32 = Color32::from_rgb(0x2B, 0x3A, 0x55);
/// 深色主题根节点填充色
pub const ROOT_FILL_DARK: Color32 = Color32::from_rgb(0x3B, 0x52, 0x7A);
/// 选中描边色
pub const SELECTION: Color32 = Color32::from_rgb(0x1A, 0x73, 0xE8);
/// 搜索命中高亮色
pub const SEARCH_MATCH: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
/// 搜索当前项高亮色
pub const SEARCH_CURRENT: Color32 = Color32::from_rgb(0xEA, 0x58, 0x0C);
/// 拖拽目标高亮色
pub const DROP_TARGET: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
/// 深色文字
pub const TEXT_DARK: Color32 = Color32::from_rgb(0x1F, 0x29, 0x37);
/// 浅色文字（深色主题下使用）
pub const TEXT_LIGHT: Color32 = Color32::from_rgb(0xF3, 0xF4, 0xF6);
/// 次要文字（浅色主题）
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x6B, 0x72, 0x80);
/// 次要文字（深色主题）
pub const TEXT_MUTED_DARK: Color32 = Color32::from_rgb(0x9C, 0xA3, 0xAF);
/// 默认云框颜色（FreeMind `<cloud/>` 未指定 COLOR 时使用）
pub const DEFAULT_CLOUD: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
/// 默认箭头链接颜色
pub const DEFAULT_ARROW: Color32 = Color32::from_rgb(0x64, 0x74, 0x8B);
/// 备注徽标颜色
pub const NOTE_BADGE: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
/// 链接徽标颜色
pub const LINK_BADGE: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);

/// 节点颜色预设（用于样式面板/右键菜单快速选色）
pub const PRESET_COLORS: &[(&str, &str)] = &[
    ("天空蓝", "#dbeafe"),
    ("薄荷绿", "#d1fae5"),
    ("暖杏黄", "#fef3c7"),
    ("珊瑚粉", "#ffe4e6"),
    ("淡薰紫", "#ede9fe"),
    ("浅灰纸", "#e5e7eb"),
    ("海蓝", "#2e86ab"),
    ("砖红", "#d64550"),
];

/// 八种主分支颜色
pub const BRANCH_COLORS: [Color32; 8] = [
    Color32::from_rgb(0x2E, 0x86, 0xAB), // 蓝
    Color32::from_rgb(0xE4, 0x57, 0x2E), // 橙红
    Color32::from_rgb(0x17, 0xA3, 0x98), // 青绿
    Color32::from_rgb(0x8E, 0x5D, 0xB8), // 紫
    Color32::from_rgb(0xD9, 0xA0, 0x16), // 金
    Color32::from_rgb(0xD6, 0x45, 0x50), // 红
    Color32::from_rgb(0x3F, 0x88, 0xC5), // 亮蓝
    Color32::from_rgb(0x6A, 0x99, 0x4E), // 绿
];

/// 取分支颜色。
pub fn branch_color(branch: usize) -> Color32 {
    BRANCH_COLORS[branch % BRANCH_COLORS.len()]
}

// ---------------------------------------------------------------------------
// 导图主题（T34）：与界面深浅分离的导图配色
// ---------------------------------------------------------------------------

/// 导图主题：只决定画布与节点/连线的默认配色，与界面深/浅色（[`ThemeMode`]）互不影响。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MapTheme {
    /// 经典：浅色纸张 + 八种主分支色（默认，与既有导出/画布一致）
    #[default]
    Classic,
    /// 商务：低饱和蓝灰/青绿，适合汇报与文档
    Business,
    /// 彩色：高饱和多色，适合头脑风暴
    Colorful,
    /// 打印：白底黑灰，减少彩色墨水
    Print,
    /// 自定义：用户指定画布背景、根节点填充与主色（其它分支色由主色派生）
    Custom,
}

impl MapTheme {
    pub const ALL: [MapTheme; 5] = [
        MapTheme::Classic,
        MapTheme::Business,
        MapTheme::Colorful,
        MapTheme::Print,
        MapTheme::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MapTheme::Classic => crate::i18n::trc("经典"),
            MapTheme::Business => crate::i18n::trc("商务"),
            MapTheme::Colorful => crate::i18n::trc("彩色"),
            MapTheme::Print => crate::i18n::trc("打印"),
            MapTheme::Custom => crate::i18n::trc("自定义"),
        }
    }

    /// 持久化用的稳定标识。
    pub fn id(self) -> &'static str {
        match self {
            MapTheme::Classic => "classic",
            MapTheme::Business => "business",
            MapTheme::Colorful => "colorful",
            MapTheme::Print => "print",
            MapTheme::Custom => "custom",
        }
    }

    /// 从偏好文本解析；未知值返回 None（调用方回退默认主题）。
    pub fn from_id(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "classic" => Some(MapTheme::Classic),
            "business" => Some(MapTheme::Business),
            "colorful" => Some(MapTheme::Colorful),
            "print" => Some(MapTheme::Print),
            "custom" => Some(MapTheme::Custom),
            _ => None,
        }
    }

    /// 主题说明（界面提示）。
    pub fn description(self) -> &'static str {
        match self {
            MapTheme::Classic => crate::i18n::trc("浅色纸张 + 经典八色分支"),
            MapTheme::Business => crate::i18n::trc("低饱和蓝灰/青绿，适合汇报"),
            MapTheme::Colorful => crate::i18n::trc("高饱和多色，适合头脑风暴"),
            MapTheme::Print => crate::i18n::trc("白底黑灰，节省彩色墨水"),
            MapTheme::Custom => crate::i18n::trc("自定义画布背景、根节点填充与主色"),
        }
    }
}

/// 自定义导图主题颜色（T34）：背景、根节点填充与主色（`#rrggbb`）。
///
/// 保存为用户可编辑的 HEX 文本；非法值在解析调色板时回退为经典主题的默认色。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomMapTheme {
    pub background: String,
    pub root_fill: String,
    pub accent: String,
}

impl Default for CustomMapTheme {
    fn default() -> Self {
        Self {
            background: "#f5f6f8".to_string(),
            root_fill: "#2b3a55".to_string(),
            accent: "#2e86ab".to_string(),
        }
    }
}

impl CustomMapTheme {
    /// 解析自定义颜色，非法值分别回退到经典主题默认色。
    pub fn colors(&self) -> (Color32, Color32, Color32) {
        (
            parse_hex(&self.background).unwrap_or(CANVAS_BG),
            parse_hex(&self.root_fill).unwrap_or(ROOT_FILL),
            parse_hex(&self.accent).unwrap_or(BRANCH_COLORS[0]),
        )
    }
}

/// 一组导图主题解析后的调色板。
#[derive(Clone, Debug, PartialEq)]
pub struct MapPalette {
    /// 画布是否深色（用于折叠标记底色等）
    pub dark: bool,
    pub canvas_bg: Color32,
    pub root_fill: Color32,
    /// 八个主分支颜色
    pub branch_colors: [Color32; 8],
    /// 子节点（深度 >= 2）填充的混合基底与占比
    pub tint_base: Color32,
    pub tint_amount: f32,
}

impl MapPalette {
    /// 取分支颜色（按分支序号循环）。
    pub fn branch_color(&self, branch: usize) -> Color32 {
        self.branch_colors[branch % self.branch_colors.len()]
    }

    /// 生成深度 >= 2 的默认填充色。
    pub fn tint_bg(&self, color: Color32) -> Color32 {
        mix(self.tint_base, color, self.tint_amount)
    }
}

/// RGB → HSV（h 0..360，s/v 0..1）。
fn rgb_to_hsv(c: Color32) -> (f32, f32, f32) {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= f32::EPSILON {
        0.0
    } else if (max - r).abs() <= f32::EPSILON {
        60.0 * (((g - b) / d) % 6.0)
    } else if (max - g).abs() <= f32::EPSILON {
        60.0 * (((b - r) / d) + 2.0)
    } else {
        60.0 * (((r - g) / d) + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max <= f32::EPSILON { 0.0 } else { d / max };
    (h, s, max)
}

/// HSV → RGB。
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color32 {
    let h = h.rem_euclid(360.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to_u8 = |f: f32| ((f + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(to_u8(r), to_u8(g), to_u8(b))
}

/// 由主色派生的八种自定义分支颜色：主色本身 + 绕色相环每 45° 的变体。
fn derive_custom_branches(accent: Color32) -> [Color32; 8] {
    let (h, s, v) = rgb_to_hsv(accent);
    let sat = s.clamp(0.42, 0.85);
    let val = v.clamp(0.55, 0.86);
    let mut out = [accent; 8];
    for (i, slot) in out.iter_mut().enumerate().skip(1) {
        let hue = h + i as f32 * 45.0;
        // 明度轻微交替，保证相邻分支在灰度/打印时也可区分。
        let vv = if i % 2 == 0 {
            (val + 0.08).min(0.92)
        } else {
            (val - 0.06).max(0.45)
        };
        *slot = hsv_to_rgb(hue, sat, vv);
    }
    out
}

/// 解析导图主题调色板（T34）。不依赖界面深浅模式。
pub fn map_palette(theme: MapTheme, custom: &CustomMapTheme) -> MapPalette {
    let light_tint = |amount: f32| MapPalette {
        dark: false,
        canvas_bg: CANVAS_BG,
        root_fill: ROOT_FILL,
        branch_colors: BRANCH_COLORS,
        tint_base: Color32::WHITE,
        tint_amount: amount,
    };
    match theme {
        MapTheme::Classic => light_tint(0.16),
        MapTheme::Business => MapPalette {
            dark: false,
            canvas_bg: Color32::from_rgb(0xF8, 0xFA, 0xFC),
            root_fill: Color32::from_rgb(0x1E, 0x3A, 0x5F),
            branch_colors: [
                Color32::from_rgb(0x2B, 0x6C, 0xB0),
                Color32::from_rgb(0x0F, 0x76, 0x6E),
                Color32::from_rgb(0x4C, 0x1D, 0x95),
                Color32::from_rgb(0xB4, 0x53, 0x09),
                Color32::from_rgb(0x9F, 0x12, 0x39),
                Color32::from_rgb(0x47, 0x55, 0x69),
                Color32::from_rgb(0x0E, 0x74, 0x90),
                Color32::from_rgb(0x4D, 0x7C, 0x0F),
            ],
            tint_base: Color32::WHITE,
            tint_amount: 0.14,
        },
        MapTheme::Colorful => MapPalette {
            dark: false,
            canvas_bg: Color32::from_rgb(0xFF, 0xFD, 0xF7),
            root_fill: Color32::from_rgb(0x43, 0x38, 0xCA),
            branch_colors: [
                Color32::from_rgb(0xEF, 0x44, 0x44),
                Color32::from_rgb(0xF9, 0x73, 0x16),
                Color32::from_rgb(0xEA, 0xB3, 0x08),
                Color32::from_rgb(0x22, 0xC5, 0x5E),
                Color32::from_rgb(0x06, 0xB6, 0xD4),
                Color32::from_rgb(0x3B, 0x82, 0xF6),
                Color32::from_rgb(0x8B, 0x5C, 0xF6),
                Color32::from_rgb(0xEC, 0x48, 0x99),
            ],
            tint_base: Color32::WHITE,
            tint_amount: 0.22,
        },
        MapTheme::Print => MapPalette {
            dark: false,
            canvas_bg: Color32::WHITE,
            root_fill: Color32::WHITE,
            branch_colors: [
                Color32::from_rgb(0x33, 0x41, 0x55),
                Color32::from_rgb(0x47, 0x55, 0x69),
                Color32::from_rgb(0x64, 0x74, 0x8B),
                Color32::from_rgb(0x1F, 0x29, 0x37),
                Color32::from_rgb(0x52, 0x52, 0x5B),
                Color32::from_rgb(0x71, 0x71, 0x7A),
                Color32::from_rgb(0x3F, 0x3F, 0x46),
                Color32::from_rgb(0x6B, 0x72, 0x80),
            ],
            tint_base: Color32::WHITE,
            tint_amount: 0.12,
        },
        MapTheme::Custom => {
            let (bg, root, accent) = custom.colors();
            let dark = !is_light(bg);
            MapPalette {
                dark,
                canvas_bg: bg,
                root_fill: root,
                branch_colors: derive_custom_branches(accent),
                tint_base: if dark {
                    mix(bg, Color32::WHITE, 0.08)
                } else {
                    Color32::WHITE
                },
                tint_amount: 0.18,
            }
        }
    }
}

/// 按导图主题计算节点外观（T34）；与界面深浅无关。
#[allow(dead_code)] // 供外部/测试直接按主题取节点外观
pub fn node_visual_map(
    node: &Node,
    branch: usize,
    depth: usize,
    theme: MapTheme,
    custom: &CustomMapTheme,
) -> NodeVisual {
    let pal = map_palette(theme, custom);
    node_visual_with_palette(node, branch, depth, &pal)
}

/// 按给定导图调色板计算节点外观（画布、导出与测试共用）。
pub fn node_visual_with_palette(
    node: &Node,
    branch: usize,
    depth: usize,
    pal: &MapPalette,
) -> NodeVisual {
    let base = pal.branch_color(branch);
    let shape = node_shape(node);
    let default_fill = if depth == 0 {
        pal.root_fill
    } else if depth == 1 {
        base
    } else {
        pal.tint_bg(base)
    };
    let fill = node
        .background
        .as_deref()
        .and_then(parse_hex)
        .unwrap_or(default_fill);
    let text = node
        .color
        .as_deref()
        .and_then(parse_hex)
        .unwrap_or_else(|| {
            if shape == NodeShape::Fork {
                contrast_text(pal.canvas_bg)
            } else {
                contrast_text(fill)
            }
        });
    let base_border = if depth <= 1 {
        Stroke::new(1.0_f32, darken(fill, 0.25))
    } else {
        Stroke::new(1.0_f32, with_alpha(base, if pal.dark { 170 } else { 120 }))
    };
    let border = Stroke::new(
        node.border_width
            .map(|w| w.clamp(0.5, 8.0))
            .unwrap_or(base_border.width),
        node.border_color
            .as_deref()
            .and_then(parse_hex)
            .unwrap_or(base_border.color),
    );
    NodeVisual {
        fill,
        text,
        border,
        shape,
        border_dash: border_dash(node),
    }
}

/// 解析 `#rrggbb` / `#rgb` 形式的颜色。
pub fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    let parse = |h: &str| u8::from_str_radix(h, 16).ok();
    match s.len() {
        6 => Some(Color32::from_rgb(
            parse(&s[0..2])?,
            parse(&s[2..4])?,
            parse(&s[4..6])?,
        )),
        3 => {
            let r = parse(&s[0..1])?;
            let g = parse(&s[1..2])?;
            let b = parse(&s[2..3])?;
            Some(Color32::from_rgb(r * 17, g * 17, b * 17))
        }
        _ => None,
    }
}

/// 解析样式面板里输入的颜色（T32）：除 `#rgb` / `#rrggbb` 外，还接受
/// `rgb(r, g, b)`、`rgba(r, g, b, a)` 与 `r,g,b` / `r g b`（十进制 0..=255）。
pub fn parse_color_input(input: &str) -> Option<Color32> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    if s.starts_with('#') {
        return parse_hex(s);
    }
    let lower = s.to_ascii_lowercase();
    let inner = if let Some(rest) = lower
        .strip_prefix("rgb(")
        .or_else(|| lower.strip_prefix("rgba("))
    {
        rest.strip_suffix(')')?.trim()
    } else {
        lower.as_str()
    };
    let parts: Vec<&str> = if inner.contains(',') {
        inner.split(',').map(str::trim).collect()
    } else {
        inner.split_whitespace().collect()
    };
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    if parts.len() == 4 {
        // alpha 仅做合法性校验，颜色按不透明处理，避免误把 0..1 与 0..255 混用。
        let alpha: f32 = parts[3].parse().ok()?;
        if !(0.0..=255.0).contains(&alpha) {
            return None;
        }
    }
    let mut rgb = [0u8; 3];
    for (i, part) in parts.iter().take(3).enumerate() {
        let value: u32 = part.parse().ok()?;
        if value > 255 {
            return None;
        }
        rgb[i] = value as u8;
    }
    Some(Color32::from_rgb(rgb[0], rgb[1], rgb[2]))
}

/// 把 `#rrggbb` 或 RGB 文本规范化为小写 `#rrggbb`（无效输入返回 None）。
pub fn normalize_color_input(input: &str) -> Option<String> {
    parse_color_input(input).map(to_hex)
}

/// 相对亮度（0 黑 ~ 1 白）。
pub fn luminance(c: Color32) -> f32 {
    (0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0
}

/// 颜色是否偏亮。
pub fn is_light(c: Color32) -> bool {
    luminance(c) > 0.55
}

/// 设置透明度。
pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// 线性混合两色，`t` 为 `b` 的占比。
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// 变暗。
pub fn darken(c: Color32, amount: f32) -> Color32 {
    mix(c, Color32::BLACK, amount)
}

/// 生成子节点填充背景（浅色主题为淡白混合，深色主题为深灰底混合）。
pub fn tint_bg(color: Color32, mode: ThemeMode) -> Color32 {
    match mode {
        ThemeMode::Light => mix(Color32::WHITE, color, 0.16),
        ThemeMode::Dark => mix(Color32::from_rgb(0x24, 0x29, 0x36), color, 0.24),
    }
}

/// 根据背景取可读的文字颜色。
pub fn contrast_text(bg: Color32) -> Color32 {
    if is_light(bg) {
        TEXT_DARK
    } else {
        TEXT_LIGHT
    }
}

/// 节点的视觉样式。
#[derive(Clone, Copy, Debug)]
pub struct NodeVisual {
    pub fill: Color32,
    pub text: Color32,
    pub border: Stroke,
    /// 节点形状（FreeMind `STYLE`）
    pub shape: NodeShape,
    /// 边框线型（Freeplane `BORDER_DASH`；叉形时用于下划线）
    pub border_dash: DashKind,
}

/// 节点形状：默认圆角节点、气泡（胶囊）、叉形下划线，其他 `STYLE` 保留原值。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NodeShape {
    #[default]
    Default,
    Bubble,
    Fork,
    Unknown,
}

/// 解析节点 `STYLE`（`bubble` / `fork`；其余非空值原样保留并显示为未知样式）。
pub fn node_shape(node: &Node) -> NodeShape {
    match node
        .style
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => NodeShape::Default,
        Some(s) if s.eq_ignore_ascii_case("bubble") => NodeShape::Bubble,
        Some(s) if s.eq_ignore_ascii_case("fork") => NodeShape::Fork,
        Some(_) => NodeShape::Unknown,
    }
}

/// 线型（Freeplane `Dash` 枚举及兼容旧写法）；未知值保留并统一按实线显示。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DashKind {
    #[default]
    Solid,
    CloseDots,
    Dashes,
    DistantDots,
    DotsAndDashes,
    Unknown,
}

impl DashKind {
    /// 解析存储值：接受 Freeplane `Dash` 名（大小写不敏感）与常见别名。
    pub fn from_raw(raw: Option<&str>) -> Self {
        let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::Solid;
        };
        match s.to_ascii_uppercase().as_str() {
            "SOLID" => Self::Solid,
            "CLOSE_DOTS" => Self::CloseDots,
            "DASHES" | "DASH" | "DASHED" => Self::Dashes,
            "DISTANT_DOTS" | "DOTS" | "DOTTED" | "DOT" => Self::DistantDots,
            "DOTS_AND_DASHES" | "DOT_DASH" => Self::DotsAndDashes,
            _ => Self::Unknown,
        }
    }

    /// 写回文件/设置时使用的 Freeplane `Dash` 枚举名；未知值返回 None。
    pub fn freeplane_name(self) -> Option<&'static str> {
        match self {
            Self::Solid => Some("SOLID"),
            Self::CloseDots => Some("CLOSE_DOTS"),
            Self::Dashes => Some("DASHES"),
            Self::DistantDots => Some("DISTANT_DOTS"),
            Self::DotsAndDashes => Some("DOTS_AND_DASHES"),
            Self::Unknown => None,
        }
    }

    /// 画布与 SVG 共用的虚实节拍（像素；未乘缩放）；实线或未知返回空切片（按实线绘制）。
    pub fn pattern(self) -> &'static [f32] {
        match self {
            Self::Solid | Self::Unknown => &[],
            Self::CloseDots => &[3.0, 3.0],
            Self::Dashes => &[7.0, 7.0],
            Self::DistantDots => &[2.0, 7.0],
            Self::DotsAndDashes => &[2.0, 7.0, 7.0, 7.0],
        }
    }

    /// 面板显示名。
    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => crate::i18n::trc("实线"),
            Self::CloseDots => crate::i18n::trc("密点线"),
            Self::Dashes => crate::i18n::trc("虚线"),
            Self::DistantDots => crate::i18n::trc("点线"),
            Self::DotsAndDashes => crate::i18n::trc("点划线"),
            Self::Unknown => crate::i18n::trc("未知线型（保留原值，按实线显示）"),
        }
    }
}

/// 面板提供的线型选项（不包括未知值）。
pub const DASH_OPTIONS: [DashKind; 5] = [
    DashKind::Solid,
    DashKind::Dashes,
    DashKind::DistantDots,
    DashKind::CloseDots,
    DashKind::DotsAndDashes,
];

/// 分支连线线型（`<edge DASH="...">`）。
pub fn edge_dash(node: &Node) -> DashKind {
    DashKind::from_raw(node.edge.as_ref().and_then(|e| e.dash.as_deref()))
}

/// 节点边框线型（`BORDER_DASH`）。
pub fn border_dash(node: &Node) -> DashKind {
    DashKind::from_raw(node.border_dash.as_deref())
}

/// 分支连线形状（Freeplane `EdgeStyle` 名称）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EdgeShape {
    #[default]
    Bezier,
    Straight,
    Elbow,
    Hidden,
    Unknown,
}

/// 解析连线形状；未知 `STYLE` 保留原值并统一按贝塞尔曲线显示/导出。
pub fn edge_shape(node: &Node) -> EdgeShape {
    match node
        .edge
        .as_ref()
        .and_then(|e| e.style.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => EdgeShape::Bezier,
        Some(s) => match s.to_ascii_lowercase().as_str() {
            "bezier" | "sharp_bezier" | "summary" => EdgeShape::Bezier,
            "linear" | "sharp_linear" => EdgeShape::Straight,
            "horizontal" => EdgeShape::Elbow,
            "hide_edge" => EdgeShape::Hidden,
            _ => EdgeShape::Unknown,
        },
    }
}

/// 云框形状（Freeplane `CloudShape`）；未知值保留原值并按 `ARC` 显示。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CloudShape {
    #[default]
    Arc,
    Star,
    Rect,
    RoundRect,
    Unknown,
}

/// 解析云框形状（`<cloud SHAPE="...">`）；缺省为 `ARC`。
pub fn cloud_shape_from(raw: Option<&str>) -> CloudShape {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => CloudShape::Arc,
        Some(s) => match s.to_ascii_uppercase().as_str() {
            "ARC" => CloudShape::Arc,
            "STAR" => CloudShape::Star,
            "RECT" => CloudShape::Rect,
            "ROUND_RECT" => CloudShape::RoundRect,
            _ => CloudShape::Unknown,
        },
    }
}

/// 节点云框形状。
pub fn cloud_shape(node: &Node) -> CloudShape {
    cloud_shape_from(node.cloud_shape.as_deref())
}

/// 云框填充色（画布与 SVG 统一使用 18% 透明度）。
pub fn cloud_fill_color(c: Color32) -> Color32 {
    with_alpha(c, 46)
}

/// 云框描边色（画布、SVG 与离屏位图统一使用不透明描边；填充仍为 18% 透明）。
pub fn cloud_stroke_color(c: Color32) -> Color32 {
    c
}

/// 云框描边宽度。
pub const CLOUD_STROKE_WIDTH: f32 = 1.5;

/// 云框 SVG 填充透明度（与画布 `cloud_fill_color` 的 46/255≈0.18 对齐）。
pub const CLOUD_FILL_OPACITY: &str = "0.18";

/// 圆角半径：气泡为半高胶囊，默认节点 6。
pub fn node_corner_radius(shape: NodeShape, height: f32) -> f32 {
    match shape {
        NodeShape::Bubble => (height * 0.5).max(0.0),
        _ => 6.0,
    }
}

/// 星形云框顶点（外/内半径交替）；画布与 SVG 导出共用同一几何，保证形状一致。
pub fn star_points(center: egui::Pos2, rx: f32, ry: f32, spikes: usize) -> Vec<egui::Pos2> {
    let n = spikes.max(3);
    let mut pts = Vec::with_capacity(n * 2);
    for i in 0..n * 2 {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / (n * 2) as f32;
        let k = if i % 2 == 0 { 1.0 } else { 0.62 };
        pts.push(egui::pos2(
            center.x + a.cos() * rx * k,
            center.y + a.sin() * ry * k,
        ));
    }
    pts
}

/// 沿折线按虚实节拍切出需要绘制的线段（T35：画布与离屏位图共用）。
///
/// `pattern` 为像素长度交替数组（绘制段、空白段、绘制段……）；为空或不足两点时返回空。
pub fn dash_segments(points: &[egui::Pos2], pattern: &[f32]) -> Vec<[egui::Pos2; 2]> {
    let mut out = Vec::new();
    if pattern.is_empty() || points.len() < 2 {
        return out;
    }
    let mut pat_idx = 0usize;
    let mut remain = pattern[0];
    let mut draw = true;
    for pair in points.windows(2) {
        let mut a = pair[0];
        let b = pair[1];
        let mut seg_len = (b - a).length();
        if !seg_len.is_finite() || seg_len <= 1e-4 {
            continue;
        }
        let dir = (b - a) / seg_len;
        // 防止极端参数（零长度节拍）导致死循环
        let mut guard = 0usize;
        while seg_len > 1e-4 && guard < 20000 {
            guard += 1;
            let step = remain.min(seg_len);
            let nxt = a + dir * step;
            if draw && step > 0.01 {
                out.push([a, nxt]);
            }
            a = nxt;
            seg_len -= step;
            remain -= step;
            if remain <= 1e-4 {
                pat_idx = (pat_idx + 1) % pattern.len();
                remain = pattern[pat_idx];
                draw = pat_idx.is_multiple_of(2);
            }
        }
    }
    out
}

/// 圆角矩形轮廓采样点（顺时针闭合），用于绘制虚线边框（T35）。
pub fn rounded_rect_points(rect: egui::Rect, radius: f32, steps: usize) -> Vec<egui::Pos2> {
    let r = radius.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    let steps = steps.max(1);
    let corners = [
        (rect.right() - r, rect.bottom() - r, 0.0_f32),
        (
            rect.left() + r,
            rect.bottom() - r,
            std::f32::consts::FRAC_PI_2,
        ),
        (rect.left() + r, rect.top() + r, std::f32::consts::PI),
        (
            rect.right() - r,
            rect.top() + r,
            3.0 * std::f32::consts::FRAC_PI_2,
        ),
    ];
    let mut pts = Vec::with_capacity(corners.len() * (steps + 1));
    for (cx, cy, start) in corners {
        for i in 0..=steps {
            let a = start + std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
            pts.push(egui::pos2(cx + a.cos() * r, cy + a.sin() * r));
        }
    }
    pts
}

/// 计算节点最终外观（浅色默认版本，兼容 SVG 导出与旧调用）。
#[allow(dead_code)] // 兼容旧调用与既有测试（浅色经典主题）
pub fn node_visual(node: &Node, branch: usize, depth: usize) -> NodeVisual {
    node_visual_themed(node, branch, depth, ThemeMode::Light)
}

/// 按当前主题计算节点最终外观：优先使用 FreeMind 文件里的颜色设置。
#[allow(dead_code)] // 兼容旧调用与既有测试（界面深浅驱动的旧语义）
pub fn node_visual_themed(node: &Node, branch: usize, depth: usize, mode: ThemeMode) -> NodeVisual {
    let base = branch_color(branch);
    let shape = node_shape(node);
    let default_fill = if depth == 0 {
        mode.root_fill()
    } else if depth == 1 {
        base
    } else {
        tint_bg(base, mode)
    };
    let fill = node
        .background
        .as_deref()
        .and_then(parse_hex)
        .unwrap_or(default_fill);
    let text = node
        .color
        .as_deref()
        .and_then(parse_hex)
        .unwrap_or_else(|| {
            if shape == NodeShape::Fork {
                // 叉形不绘制节点底色，默认文字色应与画布背景形成对比，避免浅色画布上出现白字
                contrast_text(mode.canvas_bg())
            } else {
                contrast_text(fill)
            }
        });
    let base_border = if depth <= 1 {
        Stroke::new(1.0_f32, darken(fill, 0.25))
    } else {
        Stroke::new(
            1.0_f32,
            with_alpha(base, if mode.is_dark() { 170 } else { 120 }),
        )
    };
    // 自定义边框（T32）：颜色/宽度任一显式设置即覆盖默认描边。
    let border = Stroke::new(
        node.border_width
            .map(|w| w.clamp(0.5, 8.0))
            .unwrap_or(base_border.width),
        node.border_color
            .as_deref()
            .and_then(parse_hex)
            .unwrap_or(base_border.color),
    );
    NodeVisual {
        fill,
        text,
        border,
        shape,
        border_dash: border_dash(node),
    }
}

/// 解析云框颜色：未指定颜色（空串或非法颜色）时返回默认云框色。
pub fn cloud_color(raw: &str) -> Color32 {
    parse_hex(raw).unwrap_or(DEFAULT_CLOUD)
}

/// 分支连线颜色：优先使用子节点自定义的 `<edge COLOR="..."/>`。
#[allow(dead_code)] // 兼容旧调用（浅色经典主题）
pub fn edge_color_for(node: &Node, branch: usize) -> Color32 {
    node.edge
        .as_ref()
        .and_then(|e| e.color.as_deref())
        .and_then(parse_hex)
        .unwrap_or_else(|| with_alpha(branch_color(branch), 210))
}

/// 按导图主题调色板取分支连线颜色（T34：与界面深浅分离）。
pub fn edge_color_for_palette(node: &Node, branch: usize, pal: &MapPalette) -> Color32 {
    node.edge
        .as_ref()
        .and_then(|e| e.color.as_deref())
        .and_then(parse_hex)
        .unwrap_or_else(|| with_alpha(pal.branch_color(branch), 210))
}

/// 分支连线宽度：优先使用子节点自定义的 `<edge WIDTH="..."/>`。
pub fn edge_width_for(node: &Node) -> f32 {
    node.edge
        .as_ref()
        .and_then(|e| e.width)
        .map(|w| w.clamp(0.8, 8.0))
        .unwrap_or(2.0)
}

/// 把颜色转成 `#rrggbb` 文本（SVG/OPML 导出用）。
pub fn to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

// ---------------------------------------------------------------------------
// 节点外观快照（T33：格式刷 / 按层级套用 / 批量清除）
// ---------------------------------------------------------------------------

/// 一个节点的完整外观快照。
///
/// 只包含 T32/T35 的可视样式字段，不包含文字、链接、备注、富文本、属性、图标、
/// 箭头链接与 CREATED/MODIFIED，因此格式刷不会改动节点内容或内容时间戳。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeAppearance {
    pub style: Option<String>,
    pub color: Option<String>,
    pub background: Option<String>,
    pub max_width: Option<f32>,
    pub wrap: Option<bool>,
    pub padding_x: Option<f32>,
    pub padding_y: Option<f32>,
    pub border_color: Option<String>,
    pub border_width: Option<f32>,
    pub border_dash: Option<String>,
    pub font: Option<crate::model::NodeFont>,
    pub cloud: Option<String>,
    pub cloud_shape: Option<String>,
    pub edge: Option<crate::model::EdgeStyle>,
}

impl NodeAppearance {
    /// 读取节点当前外观（克隆样式字段）。
    pub fn capture(node: &Node) -> Self {
        Self {
            style: node.style.clone(),
            color: node.color.clone(),
            background: node.background.clone(),
            max_width: node.max_width,
            wrap: node.wrap,
            padding_x: node.padding_x,
            padding_y: node.padding_y,
            border_color: node.border_color.clone(),
            border_width: node.border_width,
            border_dash: node.border_dash.clone(),
            font: node.font.clone(),
            cloud: node.cloud.clone(),
            cloud_shape: node.cloud_shape.clone(),
            edge: node.edge.clone(),
        }
    }

    /// 把快照完整写入节点；返回外观是否真的发生变化。
    ///
    /// 采用“整体替换”语义：来源未设置的字段在目标上也会恢复默认，
    /// 这样格式刷的结果与来源节点完全一致，不会残留目标节点原有的旧样式。
    pub fn apply_to(&self, node: &mut Node) -> bool {
        if Self::capture(node) == *self {
            return false;
        }
        node.style = self.style.clone();
        node.color = self.color.clone();
        node.background = self.background.clone();
        node.max_width = self.max_width;
        node.wrap = self.wrap;
        node.padding_x = self.padding_x;
        node.padding_y = self.padding_y;
        node.border_color = self.border_color.clone();
        node.border_width = self.border_width;
        node.border_dash = self.border_dash.clone();
        node.font = self.font.clone();
        node.cloud = self.cloud.clone();
        node.cloud_shape = self.cloud_shape.clone();
        node.edge = self.edge.clone();
        true
    }
}

/// 清空节点的全部自定义外观；返回是否发生变化（T32/T33 共用）。
pub fn clear_node_appearance(node: &mut Node) -> bool {
    if !node_has_custom_appearance(node) {
        return false;
    }
    node.style = None;
    node.color = None;
    node.background = None;
    node.max_width = None;
    node.wrap = None;
    node.padding_x = None;
    node.padding_y = None;
    node.border_color = None;
    node.border_width = None;
    node.border_dash = None;
    node.font = None;
    node.cloud = None;
    node.cloud_shape = None;
    node.edge = None;
    true
}

/// 节点是否存在可被“重置外观 / 批量清除”清除的自定义外观字段（T32/T33）。
pub fn node_has_custom_appearance(n: &Node) -> bool {
    n.style.is_some()
        || n.color.is_some()
        || n.background.is_some()
        || n.max_width.is_some()
        || n.wrap.is_some()
        || n.padding_x.is_some()
        || n.padding_y.is_some()
        || n.border_color.is_some()
        || n.border_width.is_some()
        || n.border_dash.is_some()
        || n.font.is_some()
        || n.cloud.is_some()
        || n.cloud_shape.is_some()
        || n.edge.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 颜色解析() {
        assert_eq!(
            parse_hex("#2e86ab"),
            Some(Color32::from_rgb(0x2E, 0x86, 0xAB))
        );
        assert_eq!(parse_hex("fff"), Some(Color32::WHITE));
        assert_eq!(parse_hex("not-a-color"), None);
        assert_eq!(to_hex(Color32::from_rgb(1, 2, 3)), "#010203");
    }

    #[test]
    fn 深浅判断() {
        assert!(is_light(Color32::WHITE));
        assert!(!is_light(ROOT_FILL));
        assert_eq!(contrast_text(Color32::WHITE), TEXT_DARK);
        assert_eq!(contrast_text(ROOT_FILL), TEXT_LIGHT);
    }

    #[test]
    fn 节点样式优先使用自定义颜色() {
        let mut n = crate::model::Node::new(1, "x");
        n.background = Some("#ffff00".into());
        let v = node_visual(&n, 0, 3);
        assert_eq!(v.fill, Color32::from_rgb(0xFF, 0xFF, 0x00));
        assert_eq!(v.text, TEXT_DARK);
        n.color = Some("#123456".into());
        assert_eq!(
            node_visual(&n, 0, 3).text,
            Color32::from_rgb(0x12, 0x34, 0x56)
        );
    }

    #[test]
    fn 取色输入支持hex与rgb() {
        assert_eq!(
            parse_color_input("#abc"),
            Some(Color32::from_rgb(0xAA, 0xBB, 0xCC))
        );
        assert_eq!(
            parse_color_input("  #2E86AB "),
            Some(Color32::from_rgb(0x2E, 0x86, 0xAB))
        );
        assert_eq!(
            parse_color_input("rgb(46, 134, 171)"),
            Some(Color32::from_rgb(0x2E, 0x86, 0xAB))
        );
        assert_eq!(
            parse_color_input("RGBA(1, 2, 3, 0.5)"),
            Some(Color32::from_rgb(1, 2, 3))
        );
        assert_eq!(
            parse_color_input("46,134,171"),
            Some(Color32::from_rgb(0x2E, 0x86, 0xAB))
        );
        assert_eq!(
            parse_color_input("46 134 171"),
            Some(Color32::from_rgb(0x2E, 0x86, 0xAB))
        );
        // 非法输入返回 None，不产生错误颜色
        for bad in [
            "",
            "  ",
            "#12",
            "#gggggg",
            "rgb(256, 0, 0)",
            "rgb(1, 2)",
            "rgb(1, 2, 3, x)",
            "1 2 3 4 5",
            "not-a-color",
            "-1,2,3",
        ] {
            assert_eq!(parse_color_input(bad), None, "应拒绝：{bad:?}");
        }
        assert_eq!(
            normalize_color_input("rgb(255, 204, 0)").as_deref(),
            Some("#ffcc00")
        );
    }

    #[test]
    fn 节点形状与连线云框样式解析() {
        let mut n = crate::model::Node::new(1, "x");
        assert_eq!(node_shape(&n), NodeShape::Default);
        n.style = Some("bubble".into());
        assert_eq!(node_shape(&n), NodeShape::Bubble);
        n.style = Some("FORK".into());
        assert_eq!(node_shape(&n), NodeShape::Fork);
        n.style = Some("oval".into());
        assert_eq!(node_shape(&n), NodeShape::Unknown);

        // 连线形状：已知 Freeplane 名称映射，未知值保留为 Unknown（渲染回退贝塞尔）
        for (raw, expected) in [
            ("bezier", EdgeShape::Bezier),
            ("linear", EdgeShape::Straight),
            ("sharp_linear", EdgeShape::Straight),
            ("sharp_bezier", EdgeShape::Bezier),
            ("horizontal", EdgeShape::Elbow),
            ("hide_edge", EdgeShape::Hidden),
            ("summary", EdgeShape::Bezier),
            ("weird_style", EdgeShape::Unknown),
        ] {
            n.edge = Some(crate::model::EdgeStyle {
                style: Some(raw.into()),
                ..Default::default()
            });
            assert_eq!(edge_shape(&n), expected, "style={raw}");
        }

        // 线型：Freeplane Dash 名 + 常见别名；未知非空值保留为 Unknown
        for (raw, expected) in [
            (None, DashKind::Solid),
            (Some("SOLID"), DashKind::Solid),
            (Some("DASHES"), DashKind::Dashes),
            (Some("dashed"), DashKind::Dashes),
            (Some("DISTANT_DOTS"), DashKind::DistantDots),
            (Some("dotted"), DashKind::DistantDots),
            (Some("CLOSE_DOTS"), DashKind::CloseDots),
            (Some("DOTS_AND_DASHES"), DashKind::DotsAndDashes),
            (Some("zigzag"), DashKind::Unknown),
        ] {
            assert_eq!(DashKind::from_raw(raw), expected, "dash={raw:?}");
        }
        n.edge = Some(crate::model::EdgeStyle {
            dash: Some("DASHES".into()),
            ..Default::default()
        });
        assert_eq!(edge_dash(&n), DashKind::Dashes);
        assert_eq!(DashKind::Dashes.freeplane_name(), Some("DASHES"));
        assert_eq!(DashKind::Unknown.freeplane_name(), None);
        assert!(DashKind::Unknown.pattern().is_empty());
        assert!(DashKind::Solid.pattern().is_empty());
        assert_eq!(DashKind::DotsAndDashes.pattern(), &[2.0, 7.0, 7.0, 7.0]);
        n.border_dash = Some("DISTANT_DOTS".into());
        assert_eq!(border_dash(&n), DashKind::DistantDots);

        // 云框形状
        for (raw, expected) in [
            (None, CloudShape::Arc),
            (Some("ARC"), CloudShape::Arc),
            (Some("star"), CloudShape::Star),
            (Some("RECT"), CloudShape::Rect),
            (Some("ROUND_RECT"), CloudShape::RoundRect),
            (Some("HEX"), CloudShape::Unknown),
        ] {
            assert_eq!(cloud_shape_from(raw), expected, "shape={raw:?}");
        }
    }

    #[test]
    fn 自定义边框与气泡叉形进入视觉结果() {
        let mut n = crate::model::Node::new(1, "x");
        n.border_color = Some("#ff0000".into());
        n.border_width = Some(99.0);
        n.border_dash = Some("DASHES".into());
        n.style = Some("bubble".into());
        let v = node_visual(&n, 0, 2);
        assert_eq!(v.border.color, Color32::from_rgb(0xFF, 0x00, 0x00));
        assert_eq!(v.border.width, 8.0, "边框宽度应限制在可绘制范围");
        assert_eq!(v.border_dash, DashKind::Dashes);
        assert_eq!(v.shape, NodeShape::Bubble);
        assert_eq!(node_corner_radius(NodeShape::Bubble, 30.0), 15.0);
        assert_eq!(node_corner_radius(NodeShape::Default, 30.0), 6.0);
        // 非法边框颜色回退默认描边色
        n.border_color = Some("bad".into());
        n.border_width = Some(0.1);
        let v = node_visual(&n, 0, 2);
        assert_eq!(v.border.width, 0.5);
        assert_ne!(v.border.color, Color32::from_rgb(0xFF, 0x00, 0x00));
        // 叉形不绘制底色：默认文字色按画布背景取对比色（浅色画布深字、深色画布浅字）
        let mut fork = crate::model::Node::new(2, "fork");
        fork.style = Some("fork".into());
        assert_eq!(
            node_visual_themed(&fork, 0, 1, ThemeMode::Light).text,
            TEXT_DARK
        );
        assert_eq!(
            node_visual_themed(&fork, 0, 1, ThemeMode::Dark).text,
            TEXT_LIGHT
        );
        fork.color = Some("#abcdef".into());
        assert_eq!(
            node_visual_themed(&fork, 0, 1, ThemeMode::Light).text,
            Color32::from_rgb(0xAB, 0xCD, 0xEF)
        );
    }

    #[test]
    fn 外观快照只读写样式字段并保留节点内容() {
        let mut src = crate::model::Node::new(1, "来源");
        src.text = "来源".into();
        src.style = Some("bubble".into());
        src.background = Some("#eef2ff".into());
        src.border_width = Some(2.0);
        src.cloud = Some("#60a5fa".into());
        src.cloud_shape = Some("STAR".into());
        src.edge = Some(crate::model::EdgeStyle {
            style: Some("horizontal".into()),
            width: Some(3.0),
            ..Default::default()
        });
        let appearance = NodeAppearance::capture(&src);
        let mut dst = crate::model::Node::new(2, "目标");
        dst.text = "目标".into();
        dst.link = Some("https://example.com".into());
        dst.note = Some("备注".into());
        dst.icons = vec!["idea".into()];
        dst.attributes.push(("k".into(), "v".into()));
        dst.background = Some("#000000".into());
        dst.style = Some("fork".into());
        dst.edge = Some(crate::model::EdgeStyle {
            style: Some("linear".into()),
            ..Default::default()
        });
        assert!(appearance.apply_to(&mut dst));
        assert_eq!(NodeAppearance::capture(&dst), appearance);
        // 外观被整体替换（旧目标独有的边线样式不残留），内容字段保持原样。
        assert_eq!(
            dst.edge.as_ref().and_then(|e| e.style.as_deref()),
            Some("horizontal")
        );
        assert_eq!(dst.text, "目标");
        assert_eq!(dst.link.as_deref(), Some("https://example.com"));
        assert_eq!(dst.note.as_deref(), Some("备注"));
        assert_eq!(dst.icons, vec!["idea".to_string()]);
        assert_eq!(dst.attributes, vec![("k".to_string(), "v".to_string())]);
        // 再次套用无变化
        assert!(!appearance.apply_to(&mut dst));
        // 批量清除只清外观并保留内容
        assert!(clear_node_appearance(&mut dst));
        assert!(!node_has_custom_appearance(&dst));
        assert_eq!(NodeAppearance::capture(&dst), NodeAppearance::default());
        assert_eq!(dst.link.as_deref(), Some("https://example.com"));
        assert!(!clear_node_appearance(&mut dst));
    }
}
