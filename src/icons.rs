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
    People,
    Smiley,
}

impl IconGroup {
    pub const ALL: [IconGroup; 8] = [
        IconGroup::Status,
        IconGroup::Mark,
        IconGroup::File,
        IconGroup::Media,
        IconGroup::Direction,
        IconGroup::Number,
        IconGroup::People,
        IconGroup::Smiley,
    ];

    pub fn label(self) -> &'static str {
        match self {
            IconGroup::Status => "状态与提示",
            IconGroup::Mark => "标记",
            IconGroup::File => "文件与设备",
            IconGroup::Media => "媒体",
            IconGroup::Direction => "方向",
            IconGroup::Number => "优先级",
            IconGroup::People => "人员",
            IconGroup::Smiley => "表情",
        }
    }
}

/// 一个内置图标条目。
pub struct IconDef {
    /// `<icon BUILTIN="...">` 中的 FreeMind 标识（保留原大小写，如 `Mail`）
    pub code: &'static str,
    /// 中文名称
    pub label: &'static str,
    pub group: IconGroup,
}

/// 清单内全部图形为本项目自绘原创矢量图元（MIT），未拷贝或改写 FreeMind 的
/// GPL 图片资源；FreeMind 仅作为 `BUILTIN` 标识与语义的对照。
pub const CATALOG_LICENSE: &str =
    "自绘原创矢量图元，随本项目以 MIT 许可分发；未使用 FreeMind GPL 图片资源";

/// 用紧凑表格声明图标清单。
macro_rules! icon_defs {
    ($(($code:literal, $label:literal, $group:ident)),* $(,)?) => {
        &[$(IconDef { code: $code, label: $label, group: IconGroup::$group }),*]
    };
}

/// 全部内置图标：覆盖 FreeMind 1.0.1 `images/icons` 的 75 个 `BUILTIN` 标识，
/// 并保留本项目扩展图标（星标、链接、文档等）。同一 `code` 仅出现一次。
pub const CATALOG: &[IconDef] = icon_defs![
    // 状态与提示
    ("idea", "灵感", Status),
    ("help", "帮助", Status),
    ("info", "信息", Status),
    ("messagebox_warning", "警告", Status),
    ("button_ok", "完成", Status),
    ("button_cancel", "取消", Status),
    ("closed", "已关闭", Status),
    ("stop-sign", "停止", Status),
    ("stop", "停止（小）", Status),
    ("clock", "时间", Status),
    ("clock2", "计时", Status),
    ("bell", "提醒", Status),
    ("hourglass", "沙漏/等待", Status),
    ("yes", "确认", Status),
    ("broken-line", "断开", Status),
    ("encrypted", "已加密", Status),
    ("decrypted", "已解密", Status),
    ("password", "口令", Status),
    // 标记
    ("bookmark", "书签", Mark),
    ("flag", "旗帜", Mark),
    ("flag-black", "黑旗", Mark),
    ("flag-blue", "蓝旗", Mark),
    ("flag-green", "绿旗", Mark),
    ("flag-orange", "橙旗", Mark),
    ("flag-pink", "粉旗", Mark),
    ("flag-yellow", "黄旗", Mark),
    ("attach", "附件", Mark),
    ("star", "星标", Mark),
    ("heart", "重点", Mark),
    ("link", "链接", Mark),
    ("search", "查找", Mark),
    ("list", "列表", Mark),
    ("launch", "启动", Mark),
    ("prepare", "准备", Mark),
    ("redo", "重做", Mark),
    ("wizard", "向导", Mark),
    ("xmag", "放大检查", Mark),
    ("key", "密钥", Mark),
    // 文件与设备
    ("folder", "文件夹", File),
    ("desktop_new", "新建桌面", File),
    ("document", "文档", File),
    ("home", "主页", File),
    ("computer", "电脑", File),
    ("network", "网络", File),
    ("Mail", "邮件", File),
    ("calendar", "日程", File),
    ("pencil", "铅笔/编辑", File),
    ("edit", "编辑", File),
    ("trash", "删除", File),
    ("lock", "锁定", File),
    ("kaddressbook", "通讯录", File),
    ("kmail", "邮件客户端", File),
    ("knotify", "通知", File),
    ("korn", "邮件检查", File),
    ("licq", "即时通讯", File),
    // 媒体
    ("camera", "拍照", Media),
    ("music", "音乐", Media),
    ("video", "视频", Media),
    ("image", "图片", Media),
    ("clanbomber", "炸弹人", Media),
    ("penguin", "企鹅", Media),
    ("freemind_butterfly", "蝴蝶（FreeMind 标志）", Media),
    // 方向
    ("back", "后退", Direction),
    ("forward", "前进", Direction),
    ("up", "向上", Direction),
    ("down", "向下", Direction),
    ("go", "前往", Direction),
    ("gohome", "回到起点", Direction),
    ("arrow_up", "向上箭头", Direction),
    ("arrow_down", "向下箭头", Direction),
    ("arrow_left", "向左箭头", Direction),
    ("arrow_right", "向右箭头", Direction),
    // 优先级
    ("full-0", "优先级 0", Number),
    ("full-1", "优先级 1", Number),
    ("full-2", "优先级 2", Number),
    ("full-3", "优先级 3", Number),
    ("full-4", "优先级 4", Number),
    ("full-5", "优先级 5", Number),
    ("full-6", "优先级 6", Number),
    ("full-7", "优先级 7", Number),
    ("full-8", "优先级 8", Number),
    ("full-9", "优先级 9", Number),
    // 人员
    ("group", "群组", People),
    ("family", "家庭", People),
    ("fema", "女性", People),
    ("female1", "女性（一）", People),
    ("female2", "女性（二）", People),
    ("male1", "男性（一）", People),
    ("male2", "男性（二）", People),
    // 表情
    ("smiley-angry", "生气", Smiley),
    ("smiley-neutral", "平静", Smiley),
    ("smiley-oh", "惊讶", Smiley),
    ("smily_bad", "难过", Smiley),
    ("ksmiletris", "笑脸（KDE）", Smiley),
];

/// 右键菜单/工具栏里优先展示的常用图标。
pub const COMMON: &[&str] = &[
    "idea",
    "messagebox_warning",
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

/// 把 FreeMind/Freeplane 里的 BUILTIN 名称解析为本地视觉规范代码。
///
/// - 清单中的 FreeMind 标识（含大小写不同的 `Mail`）原样返回规范代码；
/// - 常见旧别名映射到对应图标；
/// - 未知名称返回 `None`，调用方按“未知图标”处理并在写回时保留原名。
pub fn canonical(code: &str) -> Option<&'static str> {
    let key = code.trim().to_ascii_lowercase();
    if let Some(def) = CATALOG.iter().find(|d| d.code.eq_ignore_ascii_case(&key)) {
        return Some(def.code);
    }
    let alias = match key.as_str() {
        "idea_2" => "idea",
        "warning" => "messagebox_warning",
        "bookmark_red" | "bookmark-green" => "bookmark",
        "flag-red" => "flag",
        "button_cancel-2" => "button_cancel",
        "attachment" => "attach",
        "url" | "knot" => "link",
        "find" | "zoom" | "zoom-in" | "zoom-out" => "search",
        "file" => "document",
        "house" => "home",
        "pc" => "computer",
        "net" => "network",
        "email" => "Mail",
        "date" => "calendar",
        "note" => "pencil",
        "delete" | "bin" => "trash",
        "locked" => "lock",
        "photo" => "camera",
        "sound" => "music",
        "film" => "video",
        "picture" => "image",
        "wait" => "clock",
        "reminder" => "bell",
        "arrow-up" => "arrow_up",
        "arrow-down" => "arrow_down",
        "arrow-left" => "arrow_left",
        "arrow-right" => "arrow_right",
        _ => return None,
    };
    Some(alias)
}

/// 把 FreeMind/Freeplane 里的 BUILTIN 名称规范化为本地视觉 id。
pub fn resolve(code: &str) -> &'static str {
    canonical(code).unwrap_or("generic")
}

/// 两个图标标识是否指向同一个已知图标；未知图标只按原名精确比较。
///
/// 用于按图标移除/高亮时兼容别名（例如 `Mail` 与 `mail`、`warning` 与
/// `messagebox_warning`），同时避免把所有未知图标误判成同一个。
pub fn same_icon(a: &str, b: &str) -> bool {
    match (canonical(a), canonical(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// 是否为清单内可识别的图标（含旧别名）。
pub fn is_known(code: &str) -> bool {
    canonical(code).is_some()
}

/// 图标的中文名称（未知图标返回“未知图标”）。
pub fn label_of(code: &str) -> &'static str {
    canonical(code)
        .and_then(|c| CATALOG.iter().find(|d| d.code == c))
        .map(|d| d.label)
        .unwrap_or("未知图标")
}

/// 图标选择器的排序方式（T36：检索/排序）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum IconSort {
    /// 按分组排列（分组内按代码）
    #[default]
    Group,
    /// 按图标代码（FreeMind 标识）排序
    Code,
    /// 按中文名称排序
    Label,
}

impl IconSort {
    pub const ALL: [IconSort; 3] = [IconSort::Group, IconSort::Code, IconSort::Label];

    pub fn label(self) -> &'static str {
        match self {
            IconSort::Group => "按分组",
            IconSort::Code => "按标识",
            IconSort::Label => "按名称",
        }
    }
}

/// 图标分组顺序。
pub fn group_index(group: IconGroup) -> usize {
    IconGroup::ALL
        .iter()
        .position(|g| *g == group)
        .unwrap_or(usize::MAX)
}

/// 按检索词与排序方式返回图标清单（不修改原始清单顺序）。
///
/// 检索同时匹配 FreeMind 标识与中文名称（不区分大小写）；空检索返回全部。
pub fn filter_sorted(query: &str, sort: IconSort) -> Vec<&'static IconDef> {
    let q = query.trim().to_lowercase();
    let mut defs: Vec<&'static IconDef> = CATALOG
        .iter()
        .filter(|d| {
            q.is_empty()
                || d.code.to_lowercase().contains(&q)
                || d.label.to_lowercase().contains(&q)
        })
        .collect();
    match sort {
        IconSort::Group => defs.sort_by_key(|d| (group_index(d.group), d.code.to_lowercase())),
        IconSort::Code => defs.sort_by_key(|d| d.code.to_lowercase()),
        IconSort::Label => {
            defs.sort_by(|a, b| a.label.cmp(b.label).then_with(|| a.code.cmp(b.code)))
        }
    }
    defs
}

/// 生成一个图标的全部图元（图形均为项目自绘，坐标范围约 `[-1, 1]`）。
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
        "messagebox_warning" => vec![
            poly(&[(0.0, -0.88), (-0.92, 0.7), (0.92, 0.7)], AMBER),
            text(0.0, 0.14, "!", 0.55, SLATE),
        ],
        "button_ok" | "yes" => vec![
            circle(0.0, 0.0, 0.9, GREEN),
            line(&[(-0.45, 0.02), (-0.1, 0.38), (0.44, -0.42)], 0.17, WHITE),
        ],
        "button_cancel" | "closed" => vec![
            circle(0.0, 0.0, 0.9, RED),
            line(&[(-0.35, -0.35), (0.35, 0.35)], 0.17, WHITE),
            line(&[(-0.35, 0.35), (0.35, -0.35)], 0.17, WHITE),
        ],
        "stop-sign" | "stop" => {
            let mut pts = Vec::new();
            for i in 0..8 {
                let a = std::f32::consts::FRAC_PI_8 + i as f32 * std::f32::consts::FRAC_PI_4;
                pts.push((a.cos() * 0.92, a.sin() * 0.92));
            }
            vec![poly(&pts, RED), rect(0.0, 0.0, 0.9, 0.2, 0.09, WHITE)]
        }
        "clock" => vec![
            circle(0.0, 0.0, 0.9, WHITE),
            ring(0.0, 0.0, 0.88, 0.1, SLATE),
            line(&[(0.0, 0.0), (0.0, -0.55)], 0.09, SLATE),
            line(&[(0.0, 0.0), (0.4, 0.12)], 0.09, SLATE),
            circle(0.0, 0.0, 0.09, SLATE),
        ],
        "clock2" => vec![
            circle(0.0, 0.0, 0.9, SKY_LIGHT),
            ring(0.0, 0.0, 0.88, 0.1, BLUE),
            line(&[(0.0, 0.0), (0.0, -0.55)], 0.09, RED),
            line(&[(0.0, 0.0), (-0.42, 0.2)], 0.09, RED),
            circle(0.0, 0.0, 0.09, SLATE),
        ],
        "bell" | "knotify" | "reminder" => vec![
            ring(0.0, -0.66, 0.14, 0.1, AMBER),
            poly(
                &[(-0.14, -0.5), (0.14, -0.5), (0.56, 0.42), (-0.56, 0.42)],
                AMBER,
            ),
            rect(0.0, 0.5, 1.3, 0.16, 0.08, YELLOW),
            circle(0.0, 0.76, 0.16, SLATE),
        ],
        "hourglass" | "prepare" => vec![
            line(&[(-0.55, -0.8), (-0.55, 0.8)], 0.1, SLATE),
            line(&[(0.55, -0.8), (0.55, 0.8)], 0.1, SLATE),
            line(&[(-0.55, -0.8), (0.55, -0.8)], 0.1, SLATE),
            line(&[(-0.55, 0.8), (0.55, 0.8)], 0.1, SLATE),
            poly(&[(-0.42, -0.66), (0.42, -0.66), (0.0, 0.0)], AMBER),
            poly(&[(-0.42, 0.66), (0.42, 0.66), (0.0, 0.0)], ORANGE),
        ],
        "bookmark" => vec![
            poly(&[(-0.4, -0.8), (0.0, -0.8), (0.0, 0.45), (-0.4, 0.9)], BLUE),
            poly(&[(0.0, -0.8), (0.4, -0.8), (0.4, 0.9), (0.0, 0.45)], BLUE),
        ],
        "flag" => colored_flag(RED),
        "flag-black" => colored_flag(Color32::from_rgb(0x11, 0x18, 0x27)),
        "flag-blue" => colored_flag(BLUE),
        "flag-green" => colored_flag(GREEN),
        "flag-orange" => colored_flag(ORANGE),
        "flag-pink" => colored_flag(PINK),
        "flag-yellow" => colored_flag(YELLOW),
        "star" => {
            let mut pieces = Vec::new();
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
        "xmag" => vec![
            ring(-0.12, -0.12, 0.55, 0.12, SKY),
            line(&[(0.28, 0.28), (0.78, 0.78)], 0.14, SKY),
            line(&[(-0.36, -0.12), (0.12, -0.12)], 0.09, WHITE),
            line(&[(-0.12, -0.36), (-0.12, 0.12)], 0.09, WHITE),
        ],
        "folder" => vec![
            rect(0.0, 0.12, 1.4, 0.88, 0.06, AMBER),
            rect(-0.28, -0.42, 0.55, 0.28, 0.04, AMBER),
            line(&[(-0.68, -0.3), (0.68, -0.3)], 0.05, ORANGE),
        ],
        "desktop_new" => vec![
            rect_stroke(0.0, -0.1, 1.5, 1.05, 0.08, 0.09, SLATE),
            line(&[(0.0, 0.45), (0.0, 0.78)], 0.1, SLATE),
            line(&[(-0.38, 0.8), (0.38, 0.8)], 0.1, SLATE),
            line(&[(-0.18, -0.1), (0.18, -0.1)], 0.14, GREEN),
            line(&[(0.0, -0.28), (0.0, 0.08)], 0.14, GREEN),
        ],
        "document" => vec![
            rect(0.0, 0.0, 1.0, 1.35, 0.06, WHITE),
            rect_stroke(0.0, 0.0, 1.0, 1.35, 0.06, 0.06, GRAY),
            line(&[(-0.3, -0.32), (0.3, -0.32)], 0.05, GRAY),
            line(&[(-0.3, 0.0), (0.3, 0.0)], 0.05, GRAY),
            line(&[(-0.3, 0.32), (0.1, 0.32)], 0.05, GRAY),
        ],
        "home" | "gohome" => vec![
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
        "Mail" | "kmail" => vec![
            rect(
                0.0,
                0.0,
                1.6,
                1.0,
                0.08,
                if resolve(code) == "kmail" { TEAL } else { BLUE },
            ),
            line(&[(-0.72, -0.38), (0.0, 0.18), (0.72, -0.38)], 0.1, WHITE),
        ],
        "korn" => vec![
            rect(0.0, 0.0, 1.6, 1.0, 0.08, TEAL),
            line(&[(-0.72, -0.38), (0.0, 0.18), (0.72, -0.38)], 0.1, WHITE),
            circle(0.72, -0.55, 0.24, RED),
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
        "pencil" | "edit" => vec![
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
        "lock" | "encrypted" | "password" => vec![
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
            rect(
                0.0,
                0.25,
                1.0,
                0.85,
                0.1,
                if matches!(resolve(code), "password") {
                    BLUE
                } else {
                    AMBER
                },
            ),
            circle(0.0, 0.1, 0.09, SLATE),
            line(&[(0.0, 0.15), (0.0, 0.5)], 0.07, SLATE),
        ],
        "decrypted" => vec![
            line(
                &[
                    (0.05, -0.1),
                    (0.05, -0.4),
                    (0.2, -0.65),
                    (0.5, -0.65),
                    (0.68, -0.45),
                ],
                0.12,
                GREEN,
            ),
            rect(0.0, 0.25, 1.0, 0.85, 0.1, GREEN),
            circle(0.0, 0.1, 0.09, WHITE),
            line(&[(0.0, 0.15), (0.0, 0.5)], 0.07, WHITE),
        ],
        "key" => vec![
            ring(-0.5, 0.0, 0.33, 0.14, AMBER),
            line(&[(-0.2, 0.0), (0.8, 0.0)], 0.12, AMBER),
            line(&[(0.45, 0.0), (0.45, 0.32)], 0.1, AMBER),
            line(&[(0.7, 0.0), (0.7, 0.26)], 0.1, AMBER),
        ],
        "kaddressbook" => vec![
            rect_stroke(0.0, 0.0, 1.25, 1.55, 0.08, 0.08, BLUE),
            line(&[(-0.42, -0.7), (-0.42, 0.7)], 0.1, AMBER),
            circle(0.1, -0.28, 0.22, SKY),
            poly(&[(-0.3, 0.55), (0.5, 0.55), (0.4, 0.05), (-0.2, 0.05)], SKY),
        ],
        "licq" => vec![
            poly(
                &[
                    (-0.75, -0.55),
                    (0.75, -0.55),
                    (0.75, 0.35),
                    (0.05, 0.35),
                    (-0.25, 0.75),
                    (-0.25, 0.35),
                    (-0.75, 0.35),
                ],
                GREEN,
            ),
            circle(-0.35, -0.1, 0.1, WHITE),
            circle(0.0, -0.1, 0.1, WHITE),
            circle(0.35, -0.1, 0.1, WHITE),
        ],
        "list" => vec![
            circle(-0.55, -0.45, 0.1, BLUE),
            circle(-0.55, 0.0, 0.1, BLUE),
            circle(-0.55, 0.45, 0.1, BLUE),
            line(&[(-0.3, -0.45), (0.7, -0.45)], 0.11, SLATE),
            line(&[(-0.3, 0.0), (0.7, 0.0)], 0.11, SLATE),
            line(&[(-0.3, 0.45), (0.7, 0.45)], 0.11, SLATE),
        ],
        "launch" => vec![
            rect_stroke(0.0, 0.05, 1.4, 1.25, 0.1, 0.1, SLATE),
            line(&[(-0.3, 0.35), (0.35, -0.3)], 0.14, GREEN),
            poly(&[(0.5, -0.5), (0.05, -0.45), (0.45, -0.05)], GREEN),
        ],
        "redo" => vec![
            line(
                &[
                    (-0.45, -0.2),
                    (-0.15, -0.5),
                    (0.3, -0.45),
                    (0.55, 0.0),
                    (0.3, 0.45),
                    (-0.15, 0.5),
                    (-0.45, 0.25),
                ],
                0.15,
                BLUE,
            ),
            poly(&[(-0.6, -0.55), (-0.7, -0.05), (-0.2, -0.25)], BLUE),
        ],
        "wizard" => vec![
            line(&[(-0.5, 0.55), (0.3, -0.25)], 0.15, AMBER),
            poly(&[(0.6, -0.6), (0.3, -0.15), (0.15, -0.3)], PURPLE),
            poly(&[(0.6, -0.6), (0.15, -0.3), (0.0, -0.6)], YELLOW),
        ],
        "broken-line" => vec![
            line(&[(-0.75, -0.45), (-0.2, -0.12)], 0.13, SLATE),
            line(&[(0.2, 0.12), (0.75, 0.45)], 0.13, SLATE),
            line(&[(-0.15, -0.2), (0.2, 0.2)], 0.09, RED),
            line(&[(-0.15, 0.2), (0.2, -0.2)], 0.09, RED),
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
        "clanbomber" => vec![
            circle(-0.05, 0.15, 0.62, SLATE),
            circle(-0.3, -0.1, 0.14, Color32::from_rgb(0x64, 0x74, 0x8B)),
            line(&[(0.3, -0.35), (0.55, -0.7), (0.75, -0.55)], 0.1, AMBER),
            circle(0.78, -0.5, 0.16, ORANGE),
            circle(0.82, -0.55, 0.08, YELLOW),
        ],
        "penguin" => vec![
            circle(0.0, 0.05, 0.72, SLATE),
            circle(0.0, 0.2, 0.45, WHITE),
            circle(-0.25, -0.35, 0.1, WHITE),
            circle(0.25, -0.35, 0.1, WHITE),
            poly(&[(-0.15, -0.2), (0.15, -0.2), (0.0, 0.0)], ORANGE),
            poly(&[(-0.72, 0.05), (-0.9, 0.4), (-0.5, 0.35)], SLATE),
            poly(&[(0.72, 0.05), (0.9, 0.4), (0.5, 0.35)], SLATE),
            poly(&[(-0.28, 0.78), (-0.5, 0.92), (-0.12, 0.9)], ORANGE),
            poly(&[(0.28, 0.78), (0.5, 0.92), (0.12, 0.9)], ORANGE),
        ],
        "freemind_butterfly" => vec![
            circle(-0.38, -0.25, 0.42, SKY),
            circle(0.38, -0.25, 0.42, BLUE),
            circle(-0.28, 0.38, 0.3, SKY_LIGHT),
            circle(0.28, 0.38, 0.3, SKY_LIGHT),
            line(&[(0.0, -0.55), (0.0, 0.65)], 0.11, SLATE),
            line(&[(0.0, -0.55), (-0.25, -0.85)], 0.06, SLATE),
            line(&[(0.0, -0.55), (0.25, -0.85)], 0.06, SLATE),
        ],
        "arrow_up" | "up" => vec![
            poly(&[(0.0, -0.85), (-0.7, 0.05), (0.7, 0.05)], BLUE),
            rect(0.0, 0.42, 0.28, 0.82, 0.04, BLUE),
        ],
        "arrow_down" | "down" => vec![
            poly(&[(0.0, 0.85), (-0.7, -0.05), (0.7, -0.05)], BLUE),
            rect(0.0, -0.42, 0.28, 0.82, 0.04, BLUE),
        ],
        "arrow_left" | "back" => vec![
            poly(&[(-0.85, 0.0), (-0.05, -0.7), (-0.05, 0.7)], BLUE),
            rect(-0.42, 0.0, 0.82, 0.28, 0.04, BLUE),
        ],
        "arrow_right" | "forward" => vec![
            poly(&[(0.85, 0.0), (0.05, -0.7), (0.05, 0.7)], BLUE),
            rect(0.42, 0.0, 0.82, 0.28, 0.04, BLUE),
        ],
        "go" => vec![
            poly(&[(0.85, 0.0), (0.05, -0.7), (0.05, 0.7)], GREEN),
            rect(0.42, 0.0, 0.82, 0.28, 0.04, GREEN),
        ],
        "full-0" => numbered("0", GRAY),
        "full-1" => numbered("1", RED),
        "full-2" => numbered("2", ORANGE),
        "full-3" => numbered("3", AMBER),
        "full-4" => numbered("4", GREEN),
        "full-5" => numbered("5", BLUE),
        "full-6" => numbered("6", PURPLE),
        "full-7" => numbered("7", PINK),
        "full-8" => numbered("8", TEAL),
        "full-9" => numbered("9", SLATE),
        "group" => {
            let mut pieces = Vec::new();
            for (x, color, scale) in [(-0.5, SKY, 0.75), (0.0, BLUE, 0.9), (0.5, PURPLE, 0.75)] {
                pieces.push(circle(x, -0.35 * scale - 0.1, 0.26 * scale, color));
                pieces.push(rect(
                    x,
                    0.42 * scale + 0.05,
                    0.44 * scale,
                    0.85 * scale,
                    0.14,
                    color,
                ));
            }
            pieces
        }
        "family" => {
            let mut pieces = Vec::new();
            for (x, color, skirt, scale) in [
                (-0.42, BLUE, false, 0.82),
                (0.42, PINK, true, 0.82),
                (0.0, AMBER, false, 0.52),
            ] {
                for mut p in person(color, skirt, scale) {
                    if let Prim::Circle { cx, cy, .. } = &mut p.prim {
                        *cx += x;
                        *cy += 0.42;
                    } else if let Prim::Rect { cx, cy, .. } = &mut p.prim {
                        *cx += x;
                        *cy += 0.42;
                    } else if let Prim::Poly(pts) = &mut p.prim {
                        for (px, py) in pts.iter_mut() {
                            *px += x;
                            *py += 0.42;
                        }
                    }
                    pieces.push(p);
                }
            }
            pieces
        }
        "fema" | "female1" | "female2" => {
            let color = match resolve(code) {
                "female1" => PURPLE,
                "female2" => ORANGE,
                _ => PINK,
            };
            person(color, true, 0.9)
        }
        "male1" => person(BLUE, false, 0.9),
        "male2" => person(SKY, false, 0.9),
        "smiley-angry" => smiley_face(YELLOW, "angry"),
        "smiley-neutral" => smiley_face(YELLOW, "neutral"),
        "smiley-oh" => smiley_face(YELLOW, "oh"),
        "smily_bad" => smiley_face(SKY_LIGHT, "sad"),
        "ksmiletris" => smiley_face(Color32::from_rgb(0xFD, 0xE6, 0x8A), "smile"),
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

/// 编号圆牌（`full-N` 优先级图标）。
fn numbered(n: &'static str, color: Color32) -> Vec<Piece> {
    vec![circle(0.0, 0.0, 0.9, color), text(0.0, 0.02, n, 0.8, WHITE)]
}

/// 彩色旗帜（FreeMind 的 `flag-*` 系列共用旗形，仅换颜色）。
fn colored_flag(color: Color32) -> Vec<Piece> {
    vec![
        line(&[(-0.55, 0.92), (-0.55, -0.85)], 0.1, GRAY),
        poly(&[(-0.55, -0.8), (0.8, -0.5), (-0.55, -0.05)], color),
    ]
}

/// 简单笑脸：`mouth` 取 `smile` / `neutral` / `angry` / `sad` / `oh`。
fn smiley_face(tint: Color32, mouth: &'static str) -> Vec<Piece> {
    let mut pieces = vec![
        circle(0.0, 0.0, 0.9, tint),
        circle(-0.32, -0.25, 0.1, SLATE),
        circle(0.32, -0.25, 0.1, SLATE),
    ];
    match mouth {
        "smile" => pieces.push(line(
            &[(-0.42, 0.25), (-0.2, 0.48), (0.2, 0.48), (0.42, 0.25)],
            0.09,
            SLATE,
        )),
        "angry" => pieces.push(line(
            &[(-0.42, 0.5), (-0.15, 0.32), (0.15, 0.32), (0.42, 0.5)],
            0.09,
            SLATE,
        )),
        "sad" => pieces.push(line(
            &[(-0.42, 0.52), (-0.2, 0.3), (0.2, 0.3), (0.42, 0.52)],
            0.09,
            SLATE,
        )),
        "oh" => pieces.push(ring(0.0, 0.35, 0.17, 0.09, SLATE)),
        _ => pieces.push(line(&[(-0.35, 0.38), (0.35, 0.38)], 0.09, SLATE)),
    }
    pieces
}

/// 简化人形（`skirt=true` 表示裙装；`scale` 用于家庭图标里的儿童）。
fn person(color: Color32, skirt: bool, scale: f32) -> Vec<Piece> {
    let mut pieces = vec![circle(0.0, -0.55 * scale, 0.3 * scale, color)];
    if skirt {
        pieces.push(poly(
            &[
                (-0.25 * scale, -0.2 * scale),
                (0.25 * scale, -0.2 * scale),
                (0.5 * scale, 0.75 * scale),
                (-0.5 * scale, 0.75 * scale),
            ],
            color,
        ));
    } else {
        pieces.push(rect(
            0.0,
            0.35 * scale,
            0.5 * scale,
            1.1 * scale,
            0.12 * scale,
            color,
        ));
    }
    pieces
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

    /// FreeMind 1.0.1 源码包 `images/icons/` 下的全部 75 个内置图标标识
    /// （按目录清单整理，用于核对清单覆盖度）。
    const FREEMIND_1_0_1_ICONS: &[&str] = &[
        "attach",
        "back",
        "bell",
        "bookmark",
        "broken-line",
        "button_cancel",
        "button_ok",
        "calendar",
        "clanbomber",
        "clock",
        "clock2",
        "closed",
        "decrypted",
        "desktop_new",
        "down",
        "edit",
        "encrypted",
        "family",
        "fema",
        "female1",
        "female2",
        "flag-black",
        "flag-blue",
        "flag-green",
        "flag-orange",
        "flag-pink",
        "flag-yellow",
        "flag",
        "folder",
        "forward",
        "freemind_butterfly",
        "full-0",
        "full-1",
        "full-2",
        "full-3",
        "full-4",
        "full-5",
        "full-6",
        "full-7",
        "full-8",
        "full-9",
        "go",
        "gohome",
        "group",
        "help",
        "hourglass",
        "idea",
        "info",
        "kaddressbook",
        "kmail",
        "knotify",
        "korn",
        "ksmiletris",
        "launch",
        "licq",
        "list",
        "Mail",
        "male1",
        "male2",
        "messagebox_warning",
        "password",
        "penguin",
        "pencil",
        "prepare",
        "redo",
        "smiley-angry",
        "smiley-neutral",
        "smiley-oh",
        "smily_bad",
        "stop-sign",
        "stop",
        "up",
        "wizard",
        "xmag",
        "yes",
    ];

    #[test]
    fn 图标目录完整且代码唯一() {
        assert!(CATALOG.len() >= FREEMIND_1_0_1_ICONS.len());
        let mut codes = HashSet::new();
        let mut lower_codes = HashSet::new();
        for def in CATALOG {
            assert!(codes.insert(def.code), "重复的图标代码：{}", def.code);
            assert!(
                lower_codes.insert(def.code.to_ascii_lowercase()),
                "仅大小写不同的重复图标代码：{}",
                def.code
            );
            assert!(!def.label.is_empty());
            assert!(canonical(def.code) == Some(def.code));
        }
        for group in IconGroup::ALL {
            assert!(
                CATALOG.iter().any(|d| d.group == group),
                "{:?} 分组为空",
                group
            );
            assert!(!group.label().is_empty());
        }
        assert!(!CATALOG_LICENSE.is_empty());
    }

    #[test]
    fn freemind_1_0_1_内置图标清单齐全() {
        assert_eq!(FREEMIND_1_0_1_ICONS.len(), 75);
        for code in FREEMIND_1_0_1_ICONS {
            assert!(
                CATALOG.iter().any(|d| d.code == *code),
                "清单缺少 FreeMind 1.0.1 内置图标：{code}"
            );
            assert!(is_known(code), "{code} 应能解析");
            assert!(!pieces(code).is_empty(), "{code} 缺少图元");
        }
    }

    #[test]
    fn 常见别名可以解析() {
        // 规范标识保持 FreeMind 原名，旧别名映射到对应规范图标
        assert_eq!(resolve("messagebox_warning"), "messagebox_warning");
        assert_eq!(resolve("warning"), "messagebox_warning");
        assert_eq!(resolve("closed"), "closed");
        assert_eq!(resolve("button_cancel-2"), "button_cancel");
        assert_eq!(resolve("stop"), "stop");
        assert_eq!(resolve("stop-sign"), "stop-sign");
        assert_eq!(resolve("wait"), "clock");
        assert_eq!(resolve("Mail"), "Mail");
        assert_eq!(resolve("mail"), "Mail");
        assert_eq!(resolve("email"), "Mail");
        assert_eq!(resolve("desktop_new"), "desktop_new");
        assert_eq!(resolve("knot"), "link");
        assert_eq!(resolve("full-3"), "full-3");
        assert_eq!(resolve("custom-unknown"), "generic");
        assert_eq!(label_of("messagebox_warning"), "警告");
        assert_eq!(label_of("custom-unknown"), "未知图标");
        assert!(!is_known("custom-unknown"));
        // 同一图标的别名判定；未知图标仅按原名相等
        assert!(same_icon("Mail", "mail"));
        assert!(same_icon("warning", "messagebox_warning"));
        assert!(same_icon("idea_2", "idea"));
        assert!(!same_icon("idea", "star"));
        assert!(same_icon("custom-a", "custom-a"));
        assert!(!same_icon("custom-a", "custom-b"));
    }

    #[test]
    fn 图标检索与排序() {
        let all = filter_sorted("", IconSort::Group);
        assert_eq!(all.len(), CATALOG.len());
        // 分组排序：分组下标单调不减
        for pair in all.windows(2) {
            assert!(group_index(pair[0].group) <= group_index(pair[1].group));
        }
        // 检索同时匹配名称与标识，且不区分大小写
        let mail = filter_sorted("MAIL", IconSort::Code);
        assert!(mail.iter().any(|d| d.code == "Mail"));
        assert!(mail.iter().any(|d| d.code == "kmail"));
        let warn = filter_sorted("警告", IconSort::Code);
        assert!(warn.iter().any(|d| d.code == "messagebox_warning"));
        assert!(filter_sorted("不存在的图标xyz", IconSort::Group).is_empty());
        // 按标识与按名称排序
        let by_code = filter_sorted("", IconSort::Code);
        for pair in by_code.windows(2) {
            assert!(pair[0].code.to_lowercase() <= pair[1].code.to_lowercase());
        }
        let by_label = filter_sorted("", IconSort::Label);
        for pair in by_label.windows(2) {
            assert!(pair[0].label <= pair[1].label);
        }
        // 已知常用图标都在清单中
        for code in COMMON {
            assert!(is_known(code), "COMMON 中 {code} 不在清单");
        }
    }

    #[test]
    fn 每个图标都有可绘制图元() {
        for def in CATALOG {
            assert!(!pieces(def.code).is_empty(), "图标没有图元：{}", def.code);
        }
        assert!(!pieces("custom-unknown").is_empty());
        // 未知图标仍输出通用紫色标签，名称不丢失
        assert_eq!(resolve("custom-unknown"), "generic");
        assert!(svg("custom-unknown", 20.0, 20.0, 14.0).contains("<polygon"));
    }

    #[test]
    fn svg_输出包含基本形状() {
        let idea = svg("idea", 20.0, 20.0, 14.0);
        assert!(idea.contains("<circle"));
        let star = svg("star", 20.0, 20.0, 14.0);
        assert!(star.contains("<polygon"));
        let attach = svg("attach", 20.0, 20.0, 14.0);
        assert!(attach.contains("<polyline"));
        let mail = svg("Mail", 20.0, 20.0, 14.0);
        assert!(mail.contains("<rect"));
        let flag = svg("flag-blue", 20.0, 20.0, 14.0);
        assert!(flag.contains("<polygon"));
    }
}
