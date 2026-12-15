//! FreeMind 内置图标（`<icon BUILTIN="...">`）的矢量实现。
//!
//! 这些图形是项目自绘的近似图标，不包含 FreeMind 的 GPL 图片资源，
//! 可以随本项目以 MIT 许可分发。同一套图元同时用于：
//! - egui 画布中的节点图标与图标选择器
//! - SVG 导出
//!
//! 坐标约定：以图标中心为原点，`1.0` 等于图标半径，范围约 `[-1, 1]`。

use crate::theme;
use egui::{vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

/// 图标分组，用于样式面板里的分类展示。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconGroup {
    Status,
    Mark,
    File,
    Media,
    Direction,
    Number,
}

impl IconGroup {
    pub const ALL: [IconGroup; 6] = [
        IconGroup::Status,
        IconGroup::Mark,
        IconGroup::File,
        IconGroup::Media,
        IconGroup::Direction,
        IconGroup::Number,
    ];

    pub fn label(self) -> &'static str {
        match self {
            IconGroup::Status => "状态与提示",
            IconGroup::Mark => "标记",
            IconGroup::File => "文件与设备",
            IconGroup::Media => "媒体",
            IconGroup::Direction => "方向",
            IconGroup::Number => "优先级",
        }
    }
}

/// 一个内置图标条目。
pub struct IconDef {
    /// `<icon BUILTIN="...">` 中的名称（小写）
    pub code: &'static str,
    /// 中文名称
    pub label: &'static str,
    pub group: IconGroup,
}

/// 全部内置图标（40 个）。
pub const CATALOG: &[IconDef] = &[
    IconDef {
        code: "idea",
        label: "灵感",
        group: IconGroup::Status,
    },
    IconDef {
        code: "help",
        label: "疑问",
        group: IconGroup::Status,
    },
    IconDef {
        code: "info",
        label: "信息",
        group: IconGroup::Status,
    },
    IconDef {
        code: "warning",
        label: "警告",
        group: IconGroup::Status,
    },
    IconDef {
        code: "button_ok",
        label: "完成",
        group: IconGroup::Status,
    },
    IconDef {
        code: "button_cancel",
        label: "取消",
        group: IconGroup::Status,
    },
    IconDef {
        code: "clock",
        label: "时间",
        group: IconGroup::Status,
    },
    IconDef {
        code: "stop-sign",
        label: "停止",
        group: IconGroup::Status,
    },
    IconDef {
        code: "bookmark",
        label: "书签",
        group: IconGroup::Mark,
    },
    IconDef {
        code: "flag",
        label: "旗帜",
        group: IconGroup::Mark,
    },
    IconDef {
        code: "star",
        label: "星标",
        group: IconGroup::Mark,
    },
    IconDef {
        code: "heart",
        label: "重点",
        group: IconGroup::Mark,
    },
    IconDef {
        code: "attach",
        label: "附件",
        group: IconGroup::Mark,
    },
    IconDef {
        code: "link",
        label: "链接",
        group: IconGroup::Mark,
    },
    IconDef {
        code: "search",
        label: "查找",
        group: IconGroup::Mark,
    },
    IconDef {
        code: "folder",
        label: "文件夹",
        group: IconGroup::File,
    },
    IconDef {
        code: "document",
        label: "文档",
        group: IconGroup::File,
    },
    IconDef {
        code: "home",
        label: "主页",
        group: IconGroup::File,
    },
    IconDef {
        code: "computer",
        label: "电脑",
        group: IconGroup::File,
    },
    IconDef {
        code: "network",
        label: "网络",
        group: IconGroup::File,
    },
    IconDef {
        code: "mail",
        label: "邮件",
        group: IconGroup::File,
    },
    IconDef {
        code: "calendar",
        label: "日程",
        group: IconGroup::File,
    },
    IconDef {
        code: "pencil",
        label: "编辑",
        group: IconGroup::File,
    },
    IconDef {
        code: "trash",
        label: "删除",
        group: IconGroup::File,
    },
    IconDef {
        code: "lock",
        label: "锁定",
        group: IconGroup::File,
    },
    IconDef {
        code: "key",
        label: "密钥",
        group: IconGroup::File,
    },
    IconDef {
        code: "camera",
        label: "拍照",
        group: IconGroup::Media,
    },
    IconDef {
        code: "music",
        label: "音乐",
        group: IconGroup::Media,
    },
    IconDef {
        code: "video",
        label: "视频",
        group: IconGroup::Media,
    },
    IconDef {
        code: "image",
        label: "图片",
        group: IconGroup::Media,
    },
    IconDef {
        code: "arrow_up",
        label: "向上",
        group: IconGroup::Direction,
    },
    IconDef {
        code: "arrow_down",
        label: "向下",
        group: IconGroup::Direction,
    },
    IconDef {
        code: "arrow_left",
        label: "向左",
        group: IconGroup::Direction,
    },
    IconDef {
        code: "arrow_right",
        label: "向右",
        group: IconGroup::Direction,
    },
    IconDef {
        code: "full-1",
        label: "优先级 1",
        group: IconGroup::Number,
    },
    IconDef {
        code: "full-2",
        label: "优先级 2",
        group: IconGroup::Number,
    },
    IconDef {
        code: "full-3",
        label: "优先级 3",
        group: IconGroup::Number,
    },
    IconDef {
        code: "full-4",
        label: "优先级 4",
        group: IconGroup::Number,
    },
    IconDef {
        code: "full-5",
        label: "优先级 5",
        group: IconGroup::Number,
    },
    IconDef {
        code: "full-6",
        label: "优先级 6",
        group: IconGroup::Number,
    },
];

/// 右键菜单/工具栏里优先展示的常用图标。
pub const COMMON: &[&str] = &[
    "idea",
    "warning",
    "info",
    "button_ok",
    "button_cancel",
    "star",
    "flag",
    "bookmark",
    "clock",
    "attach",
    "link",
    "full-1",
];

// ---------------------------------------------------------------------------
// 颜色
// ---------------------------------------------------------------------------

const BLUE: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
const SKY: Color32 = Color32::from_rgb(0x0E, 0xA5, 0xE9);
const SKY_LIGHT: Color32 = Color32::from_rgb(0xDB, 0xEA, 0xFE);
const GREEN: Color32 = Color32::from_rgb(0x16, 0xA3, 0x4A);
const GREEN_DARK: Color32 = Color32::from_rgb(0x15, 0x80, 0x3D);
const RED: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);
const AMBER: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
const YELLOW: Color32 = Color32::from_rgb(0xFA, 0xCC, 0x15);
const PINK: Color32 = Color32::from_rgb(0xEC, 0x48, 0x99);
const PURPLE: Color32 = Color32::from_rgb(0x7C, 0x3A, 0xED);
const TEAL: Color32 = Color32::from_rgb(0x0D, 0x94, 0x88);
const ORANGE: Color32 = Color32::from_rgb(0xEA, 0x58, 0x0C);
const GRAY: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
const SLATE: Color32 = Color32::from_rgb(0x47, 0x55, 0x69);
const WHITE: Color32 = Color32::WHITE;

// ---------------------------------------------------------------------------
// 图元与绘制
// ---------------------------------------------------------------------------

enum Prim {
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
    },
    Ring {
        cx: f32,
        cy: f32,
        r: f32,
        w: f32,
    },
    Rect {
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        round: f32,
    },
    RectStroke {
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        round: f32,
        w2: f32,
    },
    Poly(Vec<(f32, f32)>),
    Line {
        pts: Vec<(f32, f32)>,
        w: f32,
    },
    Text {
        cx: f32,
        cy: f32,
        text: &'static str,
        size: f32,
    },
}

struct Piece {
    prim: Prim,
    color: Color32,
}

fn circle(cx: f32, cy: f32, r: f32, color: Color32) -> Piece {
    Piece {
        prim: Prim::Circle { cx, cy, r },
        color,
    }
}
fn ring(cx: f32, cy: f32, r: f32, w: f32, color: Color32) -> Piece {
    Piece {
        prim: Prim::Ring { cx, cy, r, w },
        color,
    }
}
fn rect(cx: f32, cy: f32, w: f32, h: f32, round: f32, color: Color32) -> Piece {
    Piece {
        prim: Prim::Rect {
            cx,
            cy,
            w,
            h,
            round,
        },
        color,
    }
}
fn rect_stroke(cx: f32, cy: f32, w: f32, h: f32, round: f32, sw: f32, color: Color32) -> Piece {
    Piece {
        prim: Prim::RectStroke {
            cx,
            cy,
            w,
            h,
            round,
            w2: sw,
        },
        color,
    }
}
fn poly(pts: &[(f32, f32)], color: Color32) -> Piece {
    Piece {
        prim: Prim::Poly(pts.to_vec()),
        color,
    }
}
fn line(pts: &[(f32, f32)], w: f32, color: Color32) -> Piece {
    Piece {
        prim: Prim::Line {
            pts: pts.to_vec(),
            w,
        },
        color,
    }
}
fn text(cx: f32, cy: f32, s: &'static str, size: f32, color: Color32) -> Piece {
    Piece {
        prim: Prim::Text {
            cx,
            cy,
            text: s,
            size,
        },
        color,
    }
}

/// 把 FreeMind/Freeplane 里的 BUILTIN 名称规范化为本地视觉 id。
pub fn resolve(code: &str) -> &'static str {
    let lower = code.trim().to_ascii_lowercase();
    let key = lower.as_str();
    let canonical = match key {
        "messagebox_warning" | "warning" => "warning",
        "closed" | "button_cancel" | "button_cancel-2" => "button_cancel",
        "stop-sign" | "stop" => "stop-sign",
        "wait" | "clock" | "reminder" => "clock",
        "idea" | "idea_2" => "idea",
        "help" | "help2" => "help",
        "info" | "info2" => "info",
        "button_ok" | "button_ok-2" => "button_ok",
        "bookmark" | "bookmark_red" | "bookmark-green" => "bookmark",
        "flag" | "flag-red" | "flag-green" => "flag",
        "attach" | "attachment" => "attach",
        "link" | "url" | "knot" => "link",
        "search" | "find" | "zoom" | "zoom-in" | "zoom-out" => "search",
        "folder" | "desktop_new" | "folder-new" => "folder",
        "document" | "file" | "desktop" => "document",
        "home" | "house" => "home",
        "computer" | "pc" => "computer",
        "network" | "net" => "network",
        "mail" | "email" => "mail",
        "calendar" | "date" => "calendar",
        "pencil" | "edit" | "note" => "pencil",
        "trash" | "delete" | "bin" => "trash",
        "lock" | "locked" => "lock",
        "camera" | "photo" => "camera",
        "music" | "sound" => "music",
        "video" | "film" => "video",
        "image" | "picture" => "image",
        "up" | "arrow-up" | "arrow_up" => "arrow_up",
        "down" | "arrow-down" | "arrow_down" => "arrow_down",
        "left" | "back" | "arrow-left" | "arrow_left" => "arrow_left",
        "right" | "go" | "forward" | "arrow-right" | "arrow_right" => "arrow_right",
        "full-1" => "full-1",
        "full-2" => "full-2",
        "full-3" => "full-3",
        "full-4" => "full-4",
        "full-5" => "full-5",
        "full-6" => "full-6",
        _ => "",
    };
    if !canonical.is_empty() {
        return canonical;
    }
    if let Some(def) = CATALOG.iter().find(|d| d.code == key) {
        return def.code;
    }
    "generic"
}

/// 图标的中文名称（未知图标返回“未知图标”）。
pub fn label_of(code: &str) -> &'static str {
    let canonical = resolve(code);
    CATALOG
        .iter()
        .find(|d| d.code == canonical)
        .map(|d| d.label)
        .unwrap_or("未知图标")
}

/// 生成一个图标的全部图元。
fn pieces(code: &str) -> Vec<Piece> {
    match resolve(code) {
        "idea" => vec![
            circle(0.0, -0.2, 0.52, YELLOW),
            circle(-0.16, -0.36, 0.12, WHITE),
            line(&[(-0.55, -0.5), (-0.74, -0.7)], 0.07, AMBER),
            line(&[(0.55, -0.5), (0.74, -0.7)], 0.07, AMBER),
            rect(0.0, 0.42, 0.34, 0.26, 0.06, GRAY),
            rect(0.0, 0.62, 0.24, 0.1, 0.03, SLATE),
        ],
        "help" => vec![
            circle(0.0, 0.0, 0.9, BLUE),
            text(0.0, 0.03, "?", 0.62, WHITE),
        ],
        "info" => vec![
            circle(0.0, 0.0, 0.9, BLUE),
            text(0.0, 0.02, "i", 0.6, WHITE),
        ],
        "warning" => vec![
            poly(&[(0.0, -0.88), (-0.92, 0.7), (0.92, 0.7)], AMBER),
            text(0.0, 0.14, "!", 0.55, SLATE),
        ],
        "button_ok" => vec![
            circle(0.0, 0.0, 0.9, GREEN),
            line(&[(-0.45, 0.02), (-0.1, 0.38), (0.44, -0.42)], 0.17, WHITE),
        ],
        "button_cancel" => vec![
            circle(0.0, 0.0, 0.9, RED),
            line(&[(-0.35, -0.35), (0.35, 0.35)], 0.17, WHITE),
            line(&[(-0.35, 0.35), (0.35, -0.35)], 0.17, WHITE),
        ],
        "clock" => vec![
            circle(0.0, 0.0, 0.9, WHITE),
            ring(0.0, 0.0, 0.88, 0.1, SLATE),
            line(&[(0.0, 0.0), (0.0, -0.55)], 0.09, SLATE),
            line(&[(0.0, 0.0), (0.4, 0.12)], 0.09, SLATE),
            circle(0.0, 0.0, 0.09, SLATE),
        ],
        "stop-sign" => {
            let mut pieces = vec![];
            let mut pts = Vec::new();
            for i in 0..8 {
                let a = std::f32::consts::FRAC_PI_8 + i as f32 * std::f32::consts::FRAC_PI_4;
                pts.push((a.cos() * 0.92, a.sin() * 0.92));
            }
            pieces.push(poly(&pts, RED));
            pieces.push(rect(0.0, 0.0, 0.9, 0.2, 0.09, WHITE));
            pieces
        }
        "bookmark" => vec![
            poly(&[(-0.4, -0.8), (0.0, -0.8), (0.0, 0.45), (-0.4, 0.9)], BLUE),
            poly(&[(0.0, -0.8), (0.4, -0.8), (0.4, 0.9), (0.0, 0.45)], BLUE),
        ],
        "flag" => vec![
            line(&[(-0.55, 0.92), (-0.55, -0.85)], 0.1, GRAY),
            poly(&[(-0.55, -0.8), (0.8, -0.5), (-0.55, -0.05)], RED),
        ],
        "star" => {
            let mut pieces = vec![];
            let mut outer = Vec::new();
            let mut inner = Vec::new();
            for i in 0..5 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
                outer.push((a.cos() * 0.95, a.sin() * 0.95 + 0.02));
            }
            for i in 0..5 {
                let a =
                    -std::f32::consts::FRAC_PI_2 + (i as f32 + 0.5) * std::f32::consts::TAU / 5.0;
                inner.push((a.cos() * 0.42, a.sin() * 0.42 + 0.02));
            }
            pieces.push(poly(&inner, YELLOW));
            for i in 0..5 {
                let prev = (i + 4) % 5;
                pieces.push(poly(&[outer[i], inner[prev], inner[i]], YELLOW));
            }
            pieces
        }
        "heart" => vec![
            circle(-0.3, -0.2, 0.4, RED),
            circle(0.3, -0.2, 0.4, RED),
            poly(&[(-0.7, 0.05), (0.7, 0.05), (0.0, 0.9)], RED),
        ],
        "attach" => vec![line(
            &[
                (-0.38, 0.55),
                (-0.38, -0.4),
                (-0.1, -0.72),
                (0.28, -0.72),
                (0.55, -0.45),
                (0.55, 0.25),
                (0.2, 0.6),
                (-0.05, 0.6),
                (-0.05, -0.25),
            ],
            0.12,
            GRAY,
        )],
        "link" => vec![
            ring(-0.32, 0.0, 0.4, 0.13, BLUE),
            ring(0.32, 0.0, 0.4, 0.13, BLUE),
            line(&[(-0.32, 0.0), (0.32, 0.0)], 0.1, BLUE),
        ],
        "search" => vec![
            ring(-0.1, -0.1, 0.52, 0.13, SLATE),
            line(&[(0.28, 0.28), (0.78, 0.78)], 0.15, SLATE),
        ],
        "folder" => vec![
            rect(0.0, 0.12, 1.4, 0.88, 0.06, AMBER),
            rect(-0.28, -0.42, 0.55, 0.28, 0.04, AMBER),
            line(&[(-0.68, -0.3), (0.68, -0.3)], 0.05, ORANGE),
        ],
        "document" => vec![
            rect(0.0, 0.0, 1.0, 1.35, 0.06, WHITE),
            rect_stroke(0.0, 0.0, 1.0, 1.35, 0.06, 0.06, GRAY),
            line(&[(-0.3, -0.32), (0.3, -0.32)], 0.05, GRAY),
            line(&[(-0.3, 0.0), (0.3, 0.0)], 0.05, GRAY),
            line(&[(-0.3, 0.32), (0.1, 0.32)], 0.05, GRAY),
        ],
        "home" => vec![
            poly(&[(0.0, -0.85), (-0.9, 0.0), (0.9, 0.0)], BLUE),
            rect(0.0, 0.45, 1.3, 0.85, 0.05, SLATE),
            rect(0.0, 0.55, 0.28, 0.5, 0.02, WHITE),
        ],
        "computer" => vec![
            rect_stroke(0.0, -0.15, 1.5, 1.0, 0.08, 0.09, SLATE),
            line(&[(0.0, 0.35), (0.0, 0.7)], 0.1, SLATE),
            line(&[(-0.35, 0.72), (0.35, 0.72)], 0.1, SLATE),
        ],
        "network" => vec![
            circle(-0.58, 0.55, 0.2, BLUE),
            circle(0.58, 0.55, 0.2, TEAL),
            circle(0.0, -0.58, 0.2, PURPLE),
            line(&[(-0.58, 0.55), (0.0, -0.58)], 0.08, GRAY),
            line(&[(0.58, 0.55), (0.0, -0.58)], 0.08, GRAY),
            line(&[(-0.58, 0.55), (0.58, 0.55)], 0.08, GRAY),
        ],
        "mail" => vec![
            rect(0.0, 0.0, 1.6, 1.0, 0.08, BLUE),
            line(&[(-0.72, -0.38), (0.0, 0.18), (0.72, -0.38)], 0.1, WHITE),
        ],
        "calendar" => vec![
            rect(0.0, 0.1, 1.4, 1.25, 0.08, WHITE),
            rect_stroke(0.0, 0.1, 1.4, 1.25, 0.08, 0.05, GRAY),
            rect(0.0, -0.48, 1.4, 0.32, 0.05, RED),
            line(&[(-0.45, -0.6), (-0.45, -0.75)], 0.07, SLATE),
            line(&[(0.45, -0.6), (0.45, -0.75)], 0.07, SLATE),
            circle(-0.35, 0.05, 0.07, GRAY),
            circle(0.0, 0.05, 0.07, GRAY),
            circle(0.35, 0.05, 0.07, GRAY),
            circle(-0.35, 0.4, 0.07, GRAY),
            circle(0.0, 0.4, 0.07, GRAY),
            circle(0.35, 0.4, 0.07, GRAY),
        ],
        "pencil" => vec![
            poly(
                &[
                    (-0.3, -0.55),
                    (0.3, -0.55),
                    (0.3, 0.55),
                    (0.0, 0.85),
                    (-0.3, 0.55),
                ],
                AMBER,
            ),
            poly(&[(-0.12, 0.68), (0.0, 0.85), (0.12, 0.68)], SLATE),
            rect(0.0, -0.62, 0.6, 0.16, 0.03, PINK),
        ],
        "trash" => vec![
            rect(0.0, -0.62, 1.1, 0.2, 0.04, GRAY),
            rect(0.0, 0.15, 0.95, 1.0, 0.08, SLATE),
            line(&[(-0.3, -0.2), (-0.25, 0.75)], 0.05, WHITE),
            line(&[(0.0, -0.2), (0.0, 0.75)], 0.05, WHITE),
            line(&[(0.3, -0.2), (0.25, 0.75)], 0.05, WHITE),
        ],
        "lock" => vec![
            line(
                &[
                    (-0.35, -0.1),
                    (-0.35, -0.4),
                    (-0.1, -0.65),
                    (0.1, -0.65),
                    (0.35, -0.4),
                    (0.35, -0.1),
                ],
                0.12,
                GRAY,
            ),
            rect(0.0, 0.25, 1.0, 0.85, 0.1, AMBER),
            circle(0.0, 0.1, 0.09, SLATE),
            line(&[(0.0, 0.15), (0.0, 0.5)], 0.07, SLATE),
        ],
        "key" => vec![
            ring(-0.5, 0.0, 0.33, 0.14, AMBER),
            line(&[(-0.2, 0.0), (0.8, 0.0)], 0.12, AMBER),
            line(&[(0.45, 0.0), (0.45, 0.32)], 0.1, AMBER),
            line(&[(0.7, 0.0), (0.7, 0.26)], 0.1, AMBER),
        ],
        "camera" => vec![
            rect(0.0, 0.1, 1.55, 0.95, 0.1, SLATE),
            rect(0.0, -0.6, 0.5, 0.24, 0.04, SLATE),
            ring(0.0, 0.12, 0.4, 0.12, WHITE),
            circle(0.0, 0.12, 0.18, SKY),
        ],
        "music" => vec![
            circle(-0.35, 0.55, 0.24, SLATE),
            circle(0.45, 0.75, 0.24, SLATE),
            line(&[(-0.13, 0.55), (-0.13, -0.65)], 0.09, SLATE),
            line(&[(0.67, 0.75), (0.67, -0.45)], 0.09, SLATE),
            line(&[(-0.13, -0.65), (0.67, -0.45)], 0.09, SLATE),
        ],
        "video" => vec![
            rect(0.0, 0.0, 1.6, 1.0, 0.1, SLATE),
            poly(&[(-0.25, -0.32), (-0.25, 0.32), (0.4, 0.0)], WHITE),
        ],
        "image" => vec![
            rect(0.0, 0.0, 1.55, 1.25, 0.08, SKY_LIGHT),
            rect_stroke(0.0, 0.0, 1.55, 1.25, 0.08, 0.05, SKY),
            poly(&[(-0.55, 0.5), (-0.2, -0.05), (0.05, 0.3)], GREEN),
            poly(&[(-0.05, 0.5), (0.25, 0.05), (0.65, 0.5)], GREEN_DARK),
            circle(0.35, -0.35, 0.13, YELLOW),
        ],
        "arrow_up" => vec![
            poly(&[(0.0, -0.85), (-0.7, 0.05), (0.7, 0.05)], BLUE),
            rect(0.0, 0.42, 0.28, 0.82, 0.04, BLUE),
        ],
        "arrow_down" => vec![
            poly(&[(0.0, 0.85), (-0.7, -0.05), (0.7, -0.05)], BLUE),
            rect(0.0, -0.42, 0.28, 0.82, 0.04, BLUE),
        ],
        "arrow_left" => vec![
            poly(&[(-0.85, 0.0), (-0.05, -0.7), (-0.05, 0.7)], BLUE),
            rect(-0.42, 0.0, 0.82, 0.28, 0.04, BLUE),
        ],
        "arrow_right" => vec![
            poly(&[(0.85, 0.0), (0.05, -0.7), (0.05, 0.7)], BLUE),
            rect(0.42, 0.0, 0.82, 0.28, 0.04, BLUE),
        ],
        "full-1" => vec![circle(0.0, 0.0, 0.9, RED), text(0.0, 0.02, "1", 0.8, WHITE)],
        "full-2" => vec![
            circle(0.0, 0.0, 0.9, ORANGE),
            text(0.0, 0.02, "2", 0.8, WHITE),
        ],
        "full-3" => vec![
            circle(0.0, 0.0, 0.9, AMBER),
            text(0.0, 0.02, "3", 0.8, WHITE),
        ],
        "full-4" => vec![
            circle(0.0, 0.0, 0.9, GREEN),
            text(0.0, 0.02, "4", 0.8, WHITE),
        ],
        "full-5" => vec![
            circle(0.0, 0.0, 0.9, BLUE),
            text(0.0, 0.02, "5", 0.8, WHITE),
        ],
        "full-6" => vec![
            circle(0.0, 0.0, 0.9, PURPLE),
            text(0.0, 0.02, "6", 0.8, WHITE),
        ],
        _ => vec![
            poly(
                &[
                    (-0.7, -0.4),
                    (0.2, -0.4),
                    (0.7, 0.0),
                    (0.2, 0.4),
                    (-0.7, 0.4),
                ],
                PURPLE,
            ),
            circle(-0.35, 0.0, 0.12, WHITE),
        ],
    }
}

/// 在 egui 画布上绘制图标。`size` 为图标外接正方形边长。
pub fn paint(painter: &Painter, center: Pos2, size: f32, code: &str) {
    let half = (size * 0.5).max(1.0);
    for p in pieces(code) {
        match p.prim {
            Prim::Circle { cx, cy, r } => {
                painter.circle_filled(center + vec2(cx, cy) * half, r * half, p.color);
            }
            Prim::Ring { cx, cy, r, w } => {
                painter.circle_stroke(
                    center + vec2(cx, cy) * half,
                    (r * half).max(1.0),
                    Stroke::new((w * half).max(0.8), p.color),
                );
            }
            Prim::Rect {
                cx,
                cy,
                w,
                h,
                round,
            } => {
                painter.rect_filled(
                    Rect::from_center_size(center + vec2(cx, cy) * half, vec2(w, h) * half),
                    (round * half).max(0.0),
                    p.color,
                );
            }
            Prim::RectStroke {
                cx,
                cy,
                w,
                h,
                round,
                w2,
            } => {
                painter.rect_stroke(
                    Rect::from_center_size(center + vec2(cx, cy) * half, vec2(w, h) * half),
                    (round * half).max(0.0),
                    Stroke::new((w2 * half).max(0.8), p.color),
                    StrokeKind::Inside,
                );
            }
            Prim::Poly(pts) => {
                let pts: Vec<Pos2> = pts
                    .iter()
                    .map(|(x, y)| center + vec2(*x, *y) * half)
                    .collect();
                painter.add(Shape::convex_polygon(pts, p.color, Stroke::NONE));
            }
            Prim::Line { pts, w } => {
                let pts: Vec<Pos2> = pts
                    .iter()
                    .map(|(x, y)| center + vec2(*x, *y) * half)
                    .collect();
                painter.add(Shape::line(pts, Stroke::new((w * half).max(0.8), p.color)));
            }
            Prim::Text {
                cx,
                cy,
                text,
                size: tsize,
            } => {
                painter.text(
                    center + vec2(cx, cy) * half,
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional((size * tsize).max(6.0)),
                    p.color,
                );
            }
        }
    }
}

/// 生成 SVG 片段（用于 SVG 导出）。
pub fn svg(code: &str, cx: f32, cy: f32, size: f32) -> String {
    let half = (size * 0.5).max(1.0);
    let mut out = String::new();
    for p in pieces(code) {
        let color = theme::to_hex(p.color);
        match p.prim {
            Prim::Circle { cx: x, cy: y, r } => {
                out.push_str(&format!(
                    "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"{}\"/>\n",
                    cx + x * half,
                    cy + y * half,
                    r * half,
                    color
                ));
            }
            Prim::Ring { cx: x, cy: y, r, w } => {
                out.push_str(&format!(
                    "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\"/>\n",
                    cx + x * half,
                    cy + y * half,
                    r * half,
                    color,
                    (w * half).max(0.8)
                ));
            }
            Prim::Rect {
                cx: x,
                cy: y,
                w,
                h,
                round,
            } => {
                out.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\"/>\n",
                    cx + (x - w * 0.5) * half,
                    cy + (y - h * 0.5) * half,
                    w * half,
                    h * half,
                    round * half,
                    color
                ));
            }
            Prim::RectStroke {
                cx: x,
                cy: y,
                w,
                h,
                round,
                w2,
            } => {
                out.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\"/>\n",
                    cx + (x - w * 0.5) * half,
                    cy + (y - h * 0.5) * half,
                    w * half,
                    h * half,
                    round * half,
                    color,
                    (w2 * half).max(0.8)
                ));
            }
            Prim::Poly(pts) => {
                let points: Vec<String> = pts
                    .iter()
                    .map(|(x, y)| format!("{:.1},{:.1}", cx + x * half, cy + y * half))
                    .collect();
                out.push_str(&format!(
                    "<polygon points=\"{}\" fill=\"{}\"/>\n",
                    points.join(" "),
                    color
                ));
            }
            Prim::Line { pts, w } => {
                let points: Vec<String> = pts
                    .iter()
                    .map(|(x, y)| format!("{:.1},{:.1}", cx + x * half, cy + y * half))
                    .collect();
                out.push_str(&format!(
                    "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n",
                    points.join(" "),
                    color,
                    (w * half).max(0.8)
                ));
            }
            Prim::Text {
                cx: x,
                cy: y,
                text,
                size: tsize,
            } => {
                out.push_str(&format!(
                    "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-weight=\"bold\" fill=\"{}\">{}</text>\n",
                    cx + x * half,
                    cy + y * half,
                    (size * tsize).max(6.0),
                    color,
                    text
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn 图标目录完整且代码唯一() {
        assert!(CATALOG.len() >= 30, "图标数量太少：{}", CATALOG.len());
        let mut codes = HashSet::new();
        for def in CATALOG {
            assert!(codes.insert(def.code), "重复的图标代码：{}", def.code);
            assert!(!def.label.is_empty());
        }
        for group in IconGroup::ALL {
            assert!(
                CATALOG.iter().any(|d| d.group == group),
                "{:?} 分组为空",
                group
            );
            assert!(!group.label().is_empty());
        }
    }

    #[test]
    fn 常见别名可以解析() {
        assert_eq!(resolve("messagebox_warning"), "warning");
        assert_eq!(resolve("closed"), "button_cancel");
        assert_eq!(resolve("stop"), "stop-sign");
        assert_eq!(resolve("wait"), "clock");
        assert_eq!(resolve("Mail"), "mail");
        assert_eq!(resolve("desktop_new"), "folder");
        assert_eq!(resolve("knot"), "link");
        assert_eq!(resolve("full-3"), "full-3");
        assert_eq!(resolve("custom-unknown"), "generic");
        assert_eq!(label_of("messagebox_warning"), "警告");
    }

    #[test]
    fn 每个图标都有可绘制图元() {
        for def in CATALOG {
            assert!(!pieces(def.code).is_empty(), "图标没有图元：{}", def.code);
        }
        assert!(!pieces("custom-unknown").is_empty());
    }

    #[test]
    fn svg_输出包含基本形状() {
        let idea = svg("idea", 20.0, 20.0, 14.0);
        assert!(idea.contains("<circle"));
        let star = svg("star", 20.0, 20.0, 14.0);
        assert!(star.contains("<polygon"));
        let attach = svg("attach", 20.0, 20.0, 14.0);
        assert!(attach.contains("<polyline"));
    }
}
