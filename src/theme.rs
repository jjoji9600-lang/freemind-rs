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

/// 常用 FreeMind 内置图标列表（供样式面板与右键菜单勾选）
pub const COMMON_ICONS: &[(&str, &str)] = &[
    ("idea", "灵感"),
    ("button_ok", "完成"),
    ("button_cancel", "取消"),
    ("warning", "警告"),
    ("info", "信息"),
    ("help", "疑问"),
    ("bookmark", "标记"),
    ("clock", "待办"),
    ("attach", "附件"),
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
}

/// 计算节点最终外观（浅色默认版本，兼容 SVG 导出与旧调用）。
pub fn node_visual(node: &Node, branch: usize, depth: usize) -> NodeVisual {
    node_visual_themed(node, branch, depth, ThemeMode::Light)
}

/// 按当前主题计算节点最终外观：优先使用 FreeMind 文件里的颜色设置。
pub fn node_visual_themed(node: &Node, branch: usize, depth: usize, mode: ThemeMode) -> NodeVisual {
    let base = branch_color(branch);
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
        .unwrap_or_else(|| contrast_text(fill));
    let border = if depth <= 1 {
        Stroke::new(1.0_f32, darken(fill, 0.25))
    } else {
        Stroke::new(
            1.0_f32,
            with_alpha(base, if mode.is_dark() { 170 } else { 120 }),
        )
    };
    NodeVisual { fill, text, border }
}

/// 解析云框颜色：未指定颜色（空串或非法颜色）时返回默认云框色。
pub fn cloud_color(raw: &str) -> Color32 {
    parse_hex(raw).unwrap_or(DEFAULT_CLOUD)
}

/// 分支连线颜色：优先使用子节点自定义的 `<edge COLOR="..."/>`。
pub fn edge_color_for(node: &Node, branch: usize) -> Color32 {
    node.edge
        .as_ref()
        .and_then(|e| e.color.as_deref())
        .and_then(parse_hex)
        .unwrap_or_else(|| with_alpha(branch_color(branch), 210))
}

/// 分支连线宽度：优先使用子节点自定义的 `<edge WIDTH="..."/>`。
pub fn edge_width_for(node: &Node) -> f32 {
    node.edge
        .as_ref()
        .and_then(|e| e.width)
        .map(|w| w.clamp(0.8, 8.0))
        .unwrap_or(2.0)
}

/// 分支连线是否为直线风格（`<edge STYLE="linear"/>`）。
pub fn edge_is_linear(node: &Node) -> bool {
    node.edge
        .as_ref()
        .and_then(|e| e.style.as_deref())
        .map(|s| s.eq_ignore_ascii_case("linear") || s.eq_ignore_ascii_case("sharp_linear"))
        .unwrap_or(false)
}

/// FreeMind 内置图标的视觉表示：彩色圆底 + 符号。
pub fn icon_style(name: &str) -> (Color32, &'static str) {
    match name.to_ascii_lowercase().as_str() {
        "idea" | "idea_2" => (Color32::from_rgb(0xF2, 0xA9, 0x1D), "★"),
        "help" => (Color32::from_rgb(0x2E, 0x86, 0xAB), "?"),
        "info" => (Color32::from_rgb(0x2E, 0x86, 0xAB), "i"),
        "warning" | "messagebox_warning" => (Color32::from_rgb(0xE4, 0x57, 0x2E), "!"),
        "button_ok" => (Color32::from_rgb(0x3B, 0xA5, 0x5C), "√"),
        "button_cancel" | "closed" | "stop-sign" => (Color32::from_rgb(0xD6, 0x45, 0x50), "x"),
        "attach" => (Color32::from_rgb(0x6B, 0x72, 0x80), "@"),
        "bookmark" | "flag" | "bookmark_red" => (Color32::from_rgb(0xD6, 0x45, 0x50), "F"),
        "clock" | "wait" => (Color32::from_rgb(0x6B, 0x72, 0x80), "t"),
        _ => (Color32::from_rgb(0x8E, 0x5D, 0xB8), "•"),
    }
}

/// 把颜色转成 `#rrggbb` 文本（SVG/OPML 导出用）。
pub fn to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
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
}
