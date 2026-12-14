//! 配色方案与颜色工具。
//!
//! 界面风格：浅色纸张背景 + 深色根节点 + 每根主分支一种颜色，子节点使用同色系浅色填充。

use crate::model::Node;
use egui::{Color32, Stroke};

/// 画布背景
pub const CANVAS_BG: Color32 = Color32::from_rgb(0xF5, 0xF6, 0xF8);
/// 根节点填充色
pub const ROOT_FILL: Color32 = Color32::from_rgb(0x2B, 0x3A, 0x55);
/// 选中描边色
pub const SELECTION: Color32 = Color32::from_rgb(0x1A, 0x73, 0xE8);
/// 拖拽目标高亮色
pub const DROP_TARGET: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
/// 深色文字
pub const TEXT_DARK: Color32 = Color32::from_rgb(0x1F, 0x29, 0x37);
/// 次要文字
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x6B, 0x72, 0x80);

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

/// 生成浅色填充背景（分支色的淡色版）。
pub fn tint_bg(color: Color32) -> Color32 {
    mix(Color32::WHITE, color, 0.16)
}

/// 根据背景取可读的文字颜色。
pub fn contrast_text(bg: Color32) -> Color32 {
    if is_light(bg) {
        TEXT_DARK
    } else {
        Color32::WHITE
    }
}

/// 节点的视觉样式。
#[derive(Clone, Copy, Debug)]
pub struct NodeVisual {
    pub fill: Color32,
    pub text: Color32,
    pub border: Stroke,
}

/// 计算节点最终外观：优先使用 FreeMind 文件里的颜色设置。
pub fn node_visual(node: &Node, branch: usize, depth: usize) -> NodeVisual {
    let base = branch_color(branch);
    let default_fill = if depth == 0 {
        ROOT_FILL
    } else if depth == 1 {
        base
    } else {
        tint_bg(base)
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
        Stroke::new(1.0, darken(fill, 0.25))
    } else {
        Stroke::new(1.0, with_alpha(base, 120))
    };
    NodeVisual { fill, text, border }
}

/// 分支连线颜色。
pub fn edge_color(branch: usize) -> Color32 {
    with_alpha(branch_color(branch), 210)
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
        assert_eq!(contrast_text(ROOT_FILL), Color32::WHITE);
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
