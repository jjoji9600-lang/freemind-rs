//! FreeMind 内置图标（`<icon BUILTIN="...">`）的矢量实现。
//!
//! 这些图形是项目自绘的近似图标，不包含 FreeMind 的 GPL 图片资源，
//! 可以随本项目以 MIT 许可分发。同一套图元同时用于：
//! - egui 画布中的节点图标与图标选择器
//! - SVG 导出
//!
//! 坐标约定：以图标中心为原点，`1.0` 等于图标半径，范围约 `[-1, 1]`。

use crate::model::{MindMap, Node, NodeId};
use crate::theme;
use base64::Engine as _;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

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
            IconGroup::Status => crate::i18n::trc("状态与提示"),
            IconGroup::Mark => crate::i18n::trc("标记"),
            IconGroup::File => crate::i18n::trc("文件与设备"),
            IconGroup::Media => crate::i18n::trc("媒体"),
            IconGroup::Direction => crate::i18n::trc("方向"),
            IconGroup::Number => crate::i18n::trc("优先级"),
            IconGroup::People => crate::i18n::trc("人员"),
            IconGroup::Smiley => crate::i18n::trc("表情"),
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

/// 图标图元（坐标约定见模块文档）。
pub(crate) enum Prim {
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

/// 带颜色的图元（T57：PDF 导出复用同一套矢量图元）。
pub(crate) struct Piece {
    pub(crate) prim: Prim,
    pub(crate) color: Color32,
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
            IconSort::Group => crate::i18n::trc("按分组"),
            IconSort::Code => crate::i18n::trc("按标识"),
            IconSort::Label => crate::i18n::trc("按名称"),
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
pub(crate) fn pieces(code: &str) -> Vec<Piece> {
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

// ---------------------------------------------------------------------------
// 自定义用户图标（T37）
// ---------------------------------------------------------------------------
//
// 存储与互操作约定：
// - 节点 `<icon BUILTIN="user:<文件名>"/>` 引用地图目录下 `icons/<文件名>`；
// - 未命名文档导入的图标先暂存内存（`pending-icon://…`），保存时写入 `icons/` 并改写引用；
// - 另存为/ZIP 打包时随 T31 资源迁移复制（目标同名不同内容时改名并改写引用，不覆盖）；
// - 图标文件缺失或名称非法时回退通用图形，原名称与顺序原样保留，不阻塞打开/保存；
// - 仅接受 PNG/JPEG/GIF/WebP/BMP 位图，拒绝 SVG 等可能携带脚本的格式；限制体积与像素尺寸。
// - 许可边界：图标完全由用户导入，项目不自带第三方图标资源；用户需确保有权使用所导入图标。

/// 自定义图标引用前缀（写回 FreeMind `BUILTIN` 属性，旧版/未知图标读取器会原样保留）。
pub const CUSTOM_PREFIX: &str = "user:";
/// 未保存文档中暂存图标的引用前缀（仅在内存中有效，保存时物化）。
pub const PENDING_ICON_PREFIX: &str = "pending-icon://";
/// 允许导入的自定义图标位图扩展名（与图片资源一致，不含 SVG）。
pub const CUSTOM_ICON_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];
/// 单个图标文件大小上限（2 MB）。
pub const CUSTOM_ICON_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// 自定义图标最大边长（像素），防止解码超大图片耗尽内存。
pub const CUSTOM_ICON_MAX_DIM: u32 = 1024;
/// 送入 GPU 纹理前的最大边长（超出时等比缩小，减小显存与每帧开销）。
const ICON_TEXTURE_MAX: u32 = 256;

/// 自定义图标状态（界面提示与缺失回退）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomIconState {
    /// 地图 `icons/` 下的本地文件存在
    Local,
    /// 未保存文档的内存暂存图标
    Pending,
    /// 文件缺失、名称非法或格式不支持
    Missing,
}

impl CustomIconState {
    pub fn label(self) -> &'static str {
        match self {
            CustomIconState::Local => crate::i18n::trc("本地"),
            CustomIconState::Pending => crate::i18n::trc("待保存"),
            CustomIconState::Missing => crate::i18n::trc("缺失"),
        }
    }
}

/// 一个自定义图标条目（供图标选择器/样式面板展示）。
#[derive(Clone, Debug)]
pub struct CustomIconInfo {
    /// 节点上保存的完整代码（`user:<文件名>` 或暂存 token）
    pub code: String,
    /// 用户可读名称（文件名）
    pub name: String,
    pub state: CustomIconState,
}

/// 一个内存中待保存的自定义图标。
struct PendingIcon {
    name: String,
    bytes: Vec<u8>,
}

static PENDING_ICONS: OnceLock<Mutex<HashMap<String, PendingIcon>>> = OnceLock::new();
static PENDING_ICON_SEQ: AtomicU64 = AtomicU64::new(1);

fn pending_icons() -> &'static Mutex<HashMap<String, PendingIcon>> {
    PENDING_ICONS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 图标文件允许的扩展名（不区分大小写）。
fn has_icon_ext(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| CUSTOM_ICON_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// 校验自定义图标文件名：只允许单层文件名、安全字符与位图扩展名，拒绝路径穿越。
pub fn is_safe_icon_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && has_icon_ext(name)
}

/// 解析 `user:<文件名>` 为已校验的文件名；非法名称返回 None（按缺失/未知回退）。
pub fn custom_icon_name(code: &str) -> Option<&str> {
    let name = code.strip_prefix(CUSTOM_PREFIX)?;
    is_safe_icon_name(name).then_some(name)
}

/// 取得 `user:` 前缀后的原始文本（不校验，用于界面显示保留的原名称）。
pub fn custom_icon_raw_name(code: &str) -> Option<&str> {
    code.strip_prefix(CUSTOM_PREFIX)
}

/// 是否为暂存自定义图标引用。
pub fn is_pending_icon(code: &str) -> bool {
    code.strip_prefix(PENDING_ICON_PREFIX)
        .map(|t| !t.is_empty())
        .unwrap_or(false)
}

/// 是否为自定义图标引用（包括暂存与缺失/非法名称）。
pub fn is_custom_icon(code: &str) -> bool {
    code.starts_with(CUSTOM_PREFIX) || is_pending_icon(code)
}

/// 自定义图标的当前状态（用于缺失提示与回退）。
pub fn custom_icon_state(base_dir: Option<&Path>, code: &str) -> CustomIconState {
    if is_pending_icon(code) {
        let exists = pending_icons()
            .lock()
            .map(|m| m.contains_key(code))
            .unwrap_or(false);
        return if exists {
            CustomIconState::Pending
        } else {
            CustomIconState::Missing
        };
    }
    let Some(name) = custom_icon_name(code) else {
        return CustomIconState::Missing;
    };
    let Some(base) = base_dir else {
        return CustomIconState::Missing;
    };
    let path = base.join("icons").join(name);
    if path.is_file() {
        CustomIconState::Local
    } else {
        CustomIconState::Missing
    }
}

/// 列出当前地图目录 `icons/` 与内存暂存中可供选择的自定义图标（按代码排序）。
pub fn available_custom_icons(base_dir: Option<&Path>) -> Vec<CustomIconInfo> {
    let mut out: Vec<CustomIconInfo> = Vec::new();
    if let Some(base) = base_dir {
        let dir = base.join("icons");
        if let Ok(read_dir) = std::fs::read_dir(&dir) {
            for entry in read_dir.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !is_safe_icon_name(name) {
                    continue;
                }
                out.push(CustomIconInfo {
                    code: format!("{CUSTOM_PREFIX}{name}"),
                    name: name.to_string(),
                    state: CustomIconState::Local,
                });
            }
        }
    }
    if let Ok(guard) = pending_icons().lock() {
        for (token, icon) in guard.iter() {
            out.push(CustomIconInfo {
                code: token.clone(),
                name: icon.name.clone(),
                state: CustomIconState::Pending,
            });
        }
    }
    out.sort_by(|a, b| a.code.cmp(&b.code));
    out
}

/// 全图实际引用的自定义图标（按文档顺序去重；含缺失/暂存状态与引用节点，供样式面板展示）。
#[derive(Clone, Debug)]
pub struct CustomIconUsage {
    pub code: String,
    /// 用户可读名称（`user:` 后的文件名或暂存图标的建议名）
    pub name: String,
    pub state: CustomIconState,
    /// 引用它的节点（文档顺序、去重）
    pub nodes: Vec<NodeId>,
    /// 引用次数
    pub references: usize,
}

/// 扫描地图中所有自定义图标引用及状态（不修改任何数据、不访问网络）。
pub fn collect_custom_icons(map: &MindMap, base_dir: Option<&Path>) -> Vec<CustomIconUsage> {
    let mut out: Vec<CustomIconUsage> = Vec::new();
    map.for_each(|node| {
        for code in &node.icons {
            if !is_custom_icon(code) {
                continue;
            }
            let idx = match out.iter().position(|e| &e.code == code) {
                Some(i) => i,
                None => {
                    let name = if is_pending_icon(code) {
                        pending_icon_bytes(code)
                            .map(|(_, n)| n)
                            .unwrap_or_else(|| code.clone())
                    } else {
                        custom_icon_raw_name(code).unwrap_or(code).to_string()
                    };
                    out.push(CustomIconUsage {
                        code: code.clone(),
                        name,
                        state: custom_icon_state(base_dir, code),
                        nodes: Vec::new(),
                        references: 0,
                    });
                    out.len() - 1
                }
            };
            out[idx].references += 1;
            if !out[idx].nodes.contains(&node.id) {
                out[idx].nodes.push(node.id);
            }
        }
    });
    out
}

/// 导出 SVG 时内嵌自定义图标的 MIME 类型（由文件名推断）。
fn icon_mime(name: &str) -> &'static str {
    match Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        _ => "image/png",
    }
}

/// 解码后的自定义图标（纹理像素与原始字节均缓存）。
struct LoadedIcon {
    /// 缓存键（含文件元数据或暂存 token）
    key: String,
    /// 原始文件字节（SVG 导出内嵌 data URI 用）
    bytes: Vec<u8>,
    mime: &'static str,
    /// 纹理尺寸（超过 256 时等比缩小）
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

static CUSTOM_ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<LoadedIcon>>>>> =
    OnceLock::new();

fn custom_icon_cache() -> &'static Mutex<HashMap<String, Option<Arc<LoadedIcon>>>> {
    CUSTOM_ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

const CUSTOM_ICON_CACHE_MAX_ENTRIES: usize = 256;

/// 读取并解码自定义图标；缺失/非法/解码失败返回 None（由调用方回退通用图形）。
///
/// 先按文件元信息（路径 + 长度 + 修改时间）查询缓存，仅未命中时才读盘与解码，
/// 避免画布每帧绘制自定义图标时重复执行同步磁盘 I/O。
fn load_custom_icon(base_dir: Option<&Path>, code: &str) -> Option<Arc<LoadedIcon>> {
    enum IconSource {
        Pending { bytes: Vec<u8>, mime: &'static str },
        File { path: PathBuf, mime: &'static str },
    }

    let (key, source) = if is_pending_icon(code) {
        let (bytes, name) = pending_icon_bytes(code)?;
        let key = format!("pending|{code}|{}", bytes.len());
        (
            key,
            IconSource::Pending {
                bytes,
                mime: icon_mime(&name),
            },
        )
    } else {
        let name = custom_icon_name(code)?;
        let base = base_dir?;
        let path = base.join("icons").join(name);
        let meta = std::fs::metadata(&path).ok()?;
        if !meta.is_file() {
            return None;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let key = format!("file|{}|{}|{}", path.display(), meta.len(), mtime);
        (
            key,
            IconSource::File {
                path,
                mime: icon_mime(name),
            },
        )
    };
    {
        let cache = custom_icon_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
    }
    let (bytes, mime) = match source {
        IconSource::Pending { bytes, mime } => (bytes, mime),
        IconSource::File { path, mime } => (std::fs::read(&path).ok()?, mime),
    };
    let decoded = image::load_from_memory(&bytes).ok().and_then(|img| {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 {
            return None;
        }
        let (w, h, rgba) = if w > ICON_TEXTURE_MAX || h > ICON_TEXTURE_MAX {
            let thumb = image::imageops::thumbnail(&rgba, ICON_TEXTURE_MAX, ICON_TEXTURE_MAX);
            let (tw, th) = thumb.dimensions();
            (tw, th, thumb.into_raw())
        } else {
            (w, h, rgba.into_raw())
        };
        Some(Arc::new(LoadedIcon {
            key: key.clone(),
            bytes: bytes.clone(),
            mime,
            width: w,
            height: h,
            rgba,
        }))
    });
    let mut cache = custom_icon_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if cache.len() >= CUSTOM_ICON_CACHE_MAX_ENTRIES {
        cache.clear();
    }
    cache.insert(key, decoded.clone());
    decoded
}

/// 为自定义图标准备 egui 纹理（按 Context 临时存储缓存，超上限时清空重建以释放 GPU 纹理）。
fn custom_icon_texture(ctx: &egui::Context, img: &LoadedIcon) -> Option<egui::TextureHandle> {
    let map_id = egui::Id::new("fm_custom_icon_textures");
    let existing: Option<egui::TextureHandle> = ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with::<HashMap<String, egui::TextureHandle>>(map_id, HashMap::new)
            .get(&img.key)
            .cloned()
    });
    if let Some(handle) = existing {
        return Some(handle);
    }
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [img.width as usize, img.height as usize],
        &img.rgba,
    );
    let handle = ctx.load_texture(
        format!("fm-custom-icon-{}", img.key),
        color_image,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| {
        let map = d.get_temp_mut_or_insert_with::<HashMap<String, egui::TextureHandle>>(
            map_id,
            HashMap::new,
        );
        if map.len() >= CUSTOM_ICON_CACHE_MAX_ENTRIES {
            map.clear();
        }
        map.insert(img.key.clone(), handle.clone());
    });
    Some(handle)
}

/// 在画布/面板绘制节点图标（T37）：内置图标走矢量绘制，自定义图标加载位图；
/// 自定义图标缺失或不可解码时回退通用图形并加一个琥珀色提示点，原代码保持不变。
pub fn paint_node_icon(
    ctx: &egui::Context,
    painter: &Painter,
    center: Pos2,
    size: f32,
    code: &str,
    base_dir: Option<&Path>,
) {
    if !is_custom_icon(code) {
        paint(painter, center, size, code);
        return;
    }
    if let Some(img) = load_custom_icon(base_dir, code) {
        if let Some(tex) = custom_icon_texture(ctx, &img) {
            let s = size.max(1.0);
            let scale = (s / img.width.max(1) as f32).min(s / img.height.max(1) as f32);
            let w = (img.width as f32 * scale).max(1.0);
            let h = (img.height as f32 * scale).max(1.0);
            let rect = Rect::from_center_size(center, vec2(w, h));
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            return;
        }
    }
    // 缺失/非法回退：通用图形 + 琥珀色提示点
    paint(painter, center, size, "generic");
    let warn_r = (size * 0.13).max(1.5);
    painter.circle_filled(
        center + vec2(size * 0.32, -size * 0.32),
        warn_r,
        Color32::from_rgb(0xF5, 0x9E, 0x0B),
    );
}

/// 生成自定义图标的 SVG 片段（T37）：存在且格式可识别时内嵌 base64 data URI；
/// 缺失/损坏/过大时回退通用矢量图形，不因缺失文件导致导出失败。
pub fn svg_node_icon(code: &str, cx: f32, cy: f32, size: f32, base_dir: Option<&Path>) -> String {
    if !is_custom_icon(code) {
        return svg(code, cx, cy, size);
    }
    if let Some(img) = load_custom_icon(base_dir, code) {
        if img.bytes.len() <= CUSTOM_ICON_MAX_BYTES as usize
            && image::guess_format(&img.bytes)
                .map(|f| {
                    matches!(
                        f,
                        image::ImageFormat::Png
                            | image::ImageFormat::Jpeg
                            | image::ImageFormat::Gif
                            | image::ImageFormat::WebP
                            | image::ImageFormat::Bmp
                    )
                })
                .unwrap_or(false)
        {
            let half = (size * 0.5).max(1.0);
            let b64 = base64::engine::general_purpose::STANDARD.encode(&img.bytes);
            return format!(
                "<image x=\"{:.1}\" y=\"{:.1}\" width=\"{size:.1}\" height=\"{size:.1}\" preserveAspectRatio=\"xMidYMid meet\" href=\"data:{};base64,{b64}\"/>\n",
                cx - half,
                cy - half,
                img.mime
            );
        }
    }
    svg("generic", cx, cy, size)
}

/// T57：PDF 导出读取自定义图标原始字节与 MIME；缺失/损坏返回 None。
///
/// 自定义图标导入只接受 PNG/JPG/GIF/WebP/BMP 位图（拒绝 SVG/脚本），所以只能以位图
/// XObject 嵌入；这里返回原始文件字节，由导出模块按原分辨率解码（含透明软蒙版）并嵌入，
/// 避免使用画布纹理的 256px 缩略图而损失放大清晰度。
pub(crate) fn pdf_custom_icon(
    code: &str,
    base_dir: Option<&Path>,
) -> Option<(Vec<u8>, &'static str)> {
    let img = load_custom_icon(base_dir, code)?;
    Some((img.bytes.clone(), img.mime))
}

/// 暂存一个自定义图标到内存，返回 `pending-icon://…` 引用。
fn register_pending_icon(name: &str, bytes: Vec<u8>) -> String {
    let seq = PENDING_ICON_SEQ.fetch_add(1, Ordering::Relaxed);
    let token = format!("{PENDING_ICON_PREFIX}icon-{}-{seq}", std::process::id());
    if let Ok(mut guard) = pending_icons().lock() {
        guard.insert(
            token.clone(),
            PendingIcon {
                name: name.to_string(),
                bytes,
            },
        );
    }
    token
}

/// 读取暂存图标（字节与原始建议文件名）。
pub fn pending_icon_bytes(code: &str) -> Option<(Vec<u8>, String)> {
    let guard = pending_icons().lock().ok()?;
    let icon = guard.get(code)?;
    Some((icon.bytes.clone(), icon.name.clone()))
}

/// 保存成功后丢弃不再被引用的暂存图标（按保存前地图中的引用清理）。
pub fn discard_pending_icons_in_map(map: &MindMap) {
    let mut tokens: Vec<String> = Vec::new();
    map.for_each(|n| {
        for code in &n.icons {
            if is_pending_icon(code) && !tokens.contains(code) {
                tokens.push(code.clone());
            }
        }
    });
    if tokens.is_empty() {
        return;
    }
    if let Ok(mut guard) = pending_icons().lock() {
        for token in tokens {
            guard.remove(&token);
        }
    }
}

/// 导入自定义图标的结果。
#[derive(Clone, Debug)]
pub struct ImportedIcon {
    /// 写入节点图标列表的代码（`user:<文件名>` 或暂存 token）
    pub code: String,
    /// 文件名/显示名
    pub name: String,
    pub state: CustomIconState,
}

/// 把文件名主干清理为安全字符，供新图标命名。
fn sanitize_icon_stem(raw: &str) -> String {
    let s: String = raw
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        .take(48)
        .collect();
    if s.is_empty() {
        "icon".to_string()
    } else {
        s
    }
}

/// 生成 `icons/` 目录内不冲突的新文件名（不存在的名字）。
fn unique_icon_name(dir: &Path, preferred: &str) -> String {
    let p = Path::new(preferred);
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .map(sanitize_icon_stem)
        .unwrap_or_else(|| "icon".to_string());
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| CUSTOM_ICON_EXTS.contains(&s.as_str()))
        .unwrap_or_else(|| "png".to_string());
    for i in 1..=9999 {
        let candidate = if i == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{i}.{ext}")
        };
        if !dir.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("icon-{}.{ext}", std::process::id())
}

/// 校验图标源文件并读取字节；返回（字节，规范扩展名）。
fn validate_icon_file(source: &Path) -> Result<(Vec<u8>, String), String> {
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !CUSTOM_ICON_EXTS.contains(&ext.as_str()) {
        return Err(
            "仅支持 PNG/JPG/GIF/WebP/BMP 位图图标（不支持 SVG/ICO 等可能含脚本或未支持的格式）"
                .to_string(),
        );
    }
    let meta = std::fs::metadata(source)
        .map_err(|e| format!("读取图标文件失败 {}：{e}", source.display()))?;
    if !meta.is_file() {
        return Err("所选路径不是普通文件".to_string());
    }
    if meta.len() == 0 || meta.len() > CUSTOM_ICON_MAX_BYTES {
        return Err(format!(
            "图标文件大小必须在 1 字节到 {} MB 之间",
            CUSTOM_ICON_MAX_BYTES / (1024 * 1024)
        ));
    }
    let bytes =
        std::fs::read(source).map_err(|e| format!("读取图标文件失败 {}：{e}", source.display()))?;
    let format = image::guess_format(&bytes)
        .map_err(|_| "图标文件不是可识别的位图（已拒绝 SVG/文本/脚本）".to_string())?;
    let canonical = match format {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::Gif => "gif",
        image::ImageFormat::WebP => "webp",
        image::ImageFormat::Bmp => "bmp",
        _ => return Err("仅支持 PNG/JPG/GIF/WebP/BMP 位图（不支持 SVG 等格式）".to_string()),
    };
    let decoded = image::load_from_memory(&bytes).map_err(|e| format!("图标解码失败：{e}"))?;
    let (w, h) = (decoded.width(), decoded.height());
    if w == 0 || h == 0 || w > CUSTOM_ICON_MAX_DIM || h > CUSTOM_ICON_MAX_DIM {
        return Err(format!(
            "图标尺寸必须在 1×1 到 {CUSTOM_ICON_MAX_DIM}×{CUSTOM_ICON_MAX_DIM} 像素之间（当前 {w}×{h}）"
        ));
    }
    Ok((bytes, canonical.to_string()))
}

/// 导入一个用户图标（T37）。
///
/// - 已保存地图（`base_dir` 为 Some）：校验后复制到 `<地图目录>/icons/`，同名不同内容自动改名；
/// - 未命名地图（base_dir 为 None）：暂存内存，保存时由 [`prepare_save_icons`] 写入 `icons/`；
/// - 只读取源文件，不移动/删除/改写用户原件；拒绝路径穿越文件名、SVG/脚本与超大/损坏文件。
pub fn import_custom_icon(base_dir: Option<&Path>, source: &Path) -> Result<ImportedIcon, String> {
    let (bytes, ext) = validate_icon_file(source)?;
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .map(sanitize_icon_stem)
        .unwrap_or_else(|| "icon".to_string());
    let preferred = format!("{stem}.{ext}");
    if let Some(base) = base_dir {
        let dir = base.join("icons");
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("无法创建图标目录 {}：{e}", dir.display()))?;
        let mut seq = 1usize;
        loop {
            let name = if seq == 1 {
                preferred.clone()
            } else {
                format!("{stem}-{seq}.{ext}")
            };
            let dest = dir.join(&name);
            if dest.exists() {
                // 已存在相同内容的图标直接复用；不同内容则换名，避免覆盖。
                if std::fs::read(&dest).map(|b| b == bytes).unwrap_or(false) {
                    return Ok(ImportedIcon {
                        code: format!("{CUSTOM_PREFIX}{name}"),
                        name,
                        state: CustomIconState::Local,
                    });
                }
                seq += 1;
                if seq > 9999 {
                    return Err("图标目录中同名文件过多，无法生成新名称".to_string());
                }
                continue;
            }
            std::fs::write(&dest, &bytes)
                .map_err(|e| format!("写入图标文件 {} 失败：{e}", dest.display()))?;
            return Ok(ImportedIcon {
                code: format!("{CUSTOM_PREFIX}{name}"),
                name,
                state: CustomIconState::Local,
            });
        }
    }
    let token = register_pending_icon(&preferred, bytes);
    Ok(ImportedIcon {
        code: token,
        name: preferred,
        state: CustomIconState::Pending,
    })
}

/// 保存/打包时的自定义图标迁移报告。
#[derive(Clone, Debug, Default)]
pub struct IconMigrationReport {
    /// 复制/写入到目标 `icons/` 的图标数
    pub copied: usize,
    /// 目标已有相同内容文件而直接复用/原地的图标数
    pub reused: usize,
    /// 缺失/非法而未复制的引用（保留原代码，不阻塞保存）
    pub missing: Vec<String>,
    /// 因改名或暂存物化而改写的节点图标引用处数
    pub rewritten: usize,
}

/// 递归改写节点图标代码。
fn rewrite_icon_codes(node: &mut Node, mapping: &HashMap<String, String>, rewritten: &mut usize) {
    for icon in &mut node.icons {
        if let Some(new_code) = mapping.get(icon) {
            if new_code != icon {
                *icon = new_code.clone();
                *rewritten += 1;
            }
        }
    }
    for child in &mut node.children {
        rewrite_icon_codes(child, mapping, rewritten);
    }
}

fn copy_icon_file(from: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("无法创建图标目录 {}：{e}", parent.display()))?;
    }
    std::fs::copy(from, dest).map_err(|e| {
        format!(
            "复制图标 {} 到 {} 失败：{e}",
            from.display(),
            dest.display()
        )
    })?;
    Ok(())
}

/// 保存/另存/打包前迁移自定义图标（T37 + 随 T31 资源迁移）。
///
/// - 暂存图标写入 `new_base/icons/`，并把 `pending-icon://…` 改写为 `user:<文件名>`；
/// - `user:<文件名>` 从旧地图目录复制到新目录；目标同名同内容复用，不同内容改名并改写引用；
/// - 缺失/非法图标仅记录到 `missing` 并保留原代码，**不阻塞保存**；
/// - 不删除也不修改旧目录与用户原件；`consume_pending` 为 true 时在成功后清理暂存。
pub fn prepare_save_icons(
    map: &mut MindMap,
    old_base: Option<&Path>,
    new_base: &Path,
    consume_pending: bool,
) -> Result<IconMigrationReport, String> {
    let new_base = if new_base.as_os_str().is_empty() {
        Path::new(".")
    } else {
        new_base
    };
    let icons_dir = new_base.join("icons");
    let mut codes: Vec<String> = Vec::new();
    map.for_each(|n| {
        for code in &n.icons {
            if is_custom_icon(code) && !codes.contains(code) {
                codes.push(code.clone());
            }
        }
    });
    let mut report = IconMigrationReport::default();
    let mut mapping: HashMap<String, String> = HashMap::new();
    let mut written_pending: Vec<String> = Vec::new();
    for code in codes {
        if is_pending_icon(&code) {
            let Some((bytes, original_name)) = pending_icon_bytes(&code) else {
                report.missing.push(code);
                continue;
            };
            let p = Path::new(&original_name);
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .map(sanitize_icon_stem)
                .unwrap_or_else(|| "icon".to_string());
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .filter(|s| CUSTOM_ICON_EXTS.contains(&s.as_str()))
                .unwrap_or_else(|| "png".to_string());
            std::fs::create_dir_all(&icons_dir)
                .map_err(|e| format!("无法创建图标目录 {}：{e}", icons_dir.display()))?;
            let mut seq = 1usize;
            let mut chosen: Option<String> = None;
            while seq <= 9999 {
                let name = if seq == 1 {
                    format!("{stem}.{ext}")
                } else {
                    format!("{stem}-{seq}.{ext}")
                };
                let dest = icons_dir.join(&name);
                if dest.exists() {
                    if std::fs::read(&dest).map(|b| b == bytes).unwrap_or(false) {
                        report.reused += 1;
                        chosen = Some(name);
                        break;
                    }
                    seq += 1;
                    continue;
                }
                std::fs::write(&dest, &bytes)
                    .map_err(|e| format!("写入图标文件 {} 失败：{e}", dest.display()))?;
                report.copied += 1;
                chosen = Some(name);
                break;
            }
            match chosen {
                Some(name) => {
                    mapping.insert(code.clone(), format!("{CUSTOM_PREFIX}{name}"));
                    written_pending.push(code);
                }
                None => report.missing.push(code),
            }
            continue;
        }
        let Some(name) = custom_icon_name(&code) else {
            // 非法自定义图标名：保留原代码，不访问任何路径。
            report.missing.push(code);
            continue;
        };
        let src_base = old_base.unwrap_or(new_base);
        let src = src_base.join("icons").join(name);
        if !src.is_file() {
            report.missing.push(code);
            continue;
        }
        let dest = icons_dir.join(name);
        if crate::media::normalize_path(&src) == crate::media::normalize_path(&dest) {
            // 原地保存：无需复制。
            continue;
        }
        if dest.exists() {
            if std::fs::read(&dest)
                .map(|b| std::fs::read(&src).map(|s| s == b).unwrap_or(false))
                .unwrap_or(false)
            {
                report.reused += 1;
            } else {
                let unique = unique_icon_name(&icons_dir, name);
                copy_icon_file(&src, &icons_dir.join(&unique))?;
                report.copied += 1;
                mapping.insert(code.clone(), format!("{CUSTOM_PREFIX}{unique}"));
            }
        } else {
            copy_icon_file(&src, &dest)?;
            report.copied += 1;
        }
    }
    let mut rewritten = 0usize;
    if !mapping.is_empty() {
        rewrite_icon_codes(&mut map.root, &mapping, &mut rewritten);
    }
    report.rewritten = rewritten;
    if consume_pending {
        if let Ok(mut guard) = pending_icons().lock() {
            for token in written_pending {
                guard.remove(&token);
            }
        }
    }
    Ok(report)
}

/// 跨图复制（T26 + T37）：为复制子树迁移自定义图标资源（对齐 T31 资源迁移规则）。
///
/// 与 [`prepare_save_icons`] 相同的命名/复用/缺失语义，但只处理 `nodes` 复制子树中的
/// 图标引用（不触碰目标图原有节点；不消费源文档的暂存 token）：
/// - 目标已保存：
///   * `pending-icon://…` 写入 `<目标目录>/icons/`（同名同内容复用，不同内容唯一改名），
///     并把引用改写为 `user:<文件名>`；
///   * `user:<文件名>`：与源地图同目录时原地保留；不同目录时从源 `icons/` 复制到目标
///     `icons/`（相同内容复用、不同内容唯一改名并改写引用）；缺失/非法名保留原代码并记入 `missing`；
/// - 目标未保存：
///   * 暂存图标与源地图 `icons/` 下本地图标均以相同字节注册为**新的**独立暂存 token 并改写引用
///     （目标可立即显示，保存时写入自己的 `icons/`；与源文档/源 token 生命周期解耦）；
///   * 缺失/非法名保留原代码并记入 `missing`；
/// - 失败（创建目录/复制/写入失败）删除本次新建的全部目标图标文件后返回 `Err`；
/// - 成功返回 `(代码改写映射, 报告, 本次新建的目标文件列表)`；调用方若后续资源/提交步骤失败，
///   可删除返回的文件列表回滚图标副作用（源文件永不修改/删除，目标已有文件不覆盖）。
///
/// 跨图复制图标迁移结果：`(代码改写映射, 报告, 本次新建的目标文件列表)`（供调用方失败时清理）。
pub type IconMigrationOutcome = (HashMap<String, String>, IconMigrationReport, Vec<PathBuf>);

pub fn migrate_copied_icons(
    nodes: &[&Node],
    source_base: Option<&Path>,
    target_base: Option<&Path>,
) -> Result<IconMigrationOutcome, String> {
    fn collect(node: &Node, out: &mut Vec<String>) {
        for code in &node.icons {
            if is_custom_icon(code) && !out.contains(code) {
                out.push(code.clone());
            }
        }
        for child in &node.children {
            collect(child, out);
        }
    }
    fn rollback(created: &[PathBuf]) {
        for path in created {
            let _ = std::fs::remove_file(path);
        }
    }
    let mut codes: Vec<String> = Vec::new();
    for node in nodes {
        collect(node, &mut codes);
    }
    let old_norm = source_base
        .filter(|p| !p.as_os_str().is_empty())
        .map(crate::media::normalize_path);
    let mut report = IconMigrationReport::default();
    let mut mapping: HashMap<String, String> = HashMap::new();
    let mut created: Vec<PathBuf> = Vec::new();

    let Some(target_base) = target_base else {
        // 目标未保存：不写文件；为每个自定义图标注册新的独立暂存 token。
        for code in &codes {
            if is_pending_icon(code) {
                if let Some((bytes, name)) = pending_icon_bytes(code) {
                    let new_code = register_pending_icon(&name, bytes);
                    if new_code != *code {
                        mapping.insert(code.clone(), new_code);
                    }
                    report.reused += 1;
                } else {
                    report.missing.push(code.clone());
                }
                continue;
            }
            let Some(name) = custom_icon_name(code) else {
                report.missing.push(code.clone());
                continue;
            };
            let src = old_norm
                .as_ref()
                .map(|base| base.join("icons").join(name))
                .filter(|p| p.is_file());
            let Some(src) = src else {
                report.missing.push(code.clone());
                continue;
            };
            let Ok(bytes) = std::fs::read(&src) else {
                report.missing.push(code.clone());
                continue;
            };
            let new_code = register_pending_icon(name, bytes);
            mapping.insert(code.clone(), new_code);
            report.reused += 1;
        }
        let mut rewritten = 0usize;
        if !mapping.is_empty() {
            fn count(node: &Node, mapping: &HashMap<String, String>, rewritten: &mut usize) {
                for icon in &node.icons {
                    if mapping.get(icon).map(|n| n != icon).unwrap_or(false) {
                        *rewritten += 1;
                    }
                }
                for child in &node.children {
                    count(child, mapping, rewritten);
                }
            }
            for node in nodes {
                count(node, &mapping, &mut rewritten);
            }
        }
        report.rewritten = rewritten;
        return Ok((mapping, report, created));
    };

    let new_base = if target_base.as_os_str().is_empty() {
        Path::new(".")
    } else {
        target_base
    };
    let new_norm = crate::media::normalize_path(new_base);
    let icons_dir = new_norm.join("icons");
    for code in &codes {
        if is_pending_icon(code) {
            let Some((bytes, original_name)) = pending_icon_bytes(code) else {
                report.missing.push(code.clone());
                continue;
            };
            let p = Path::new(&original_name);
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .map(sanitize_icon_stem)
                .unwrap_or_else(|| "icon".to_string());
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .filter(|s| CUSTOM_ICON_EXTS.contains(&s.as_str()))
                .unwrap_or_else(|| "png".to_string());
            if let Err(e) = std::fs::create_dir_all(&icons_dir) {
                rollback(&created);
                return Err(format!(
                    "无法创建图标目录 {}：{e}（已回滚本次复制的图标文件）",
                    icons_dir.display()
                ));
            }
            let mut seq = 1usize;
            let mut chosen: Option<String> = None;
            while seq <= 9999 {
                let name = if seq == 1 {
                    format!("{stem}.{ext}")
                } else {
                    format!("{stem}-{seq}.{ext}")
                };
                let dest = icons_dir.join(&name);
                if dest.exists() {
                    if std::fs::read(&dest).map(|b| b == bytes).unwrap_or(false) {
                        report.reused += 1;
                        chosen = Some(name);
                        break;
                    }
                    seq += 1;
                    continue;
                }
                if let Err(e) = std::fs::write(&dest, &bytes) {
                    rollback(&created);
                    return Err(format!(
                        "写入图标文件 {} 失败：{e}（已回滚本次复制的图标文件）",
                        dest.display()
                    ));
                }
                created.push(dest);
                report.copied += 1;
                chosen = Some(name);
                break;
            }
            match chosen {
                Some(name) => {
                    mapping.insert(code.clone(), format!("{CUSTOM_PREFIX}{name}"));
                }
                None => report.missing.push(code.clone()),
            }
            continue;
        }
        let Some(name) = custom_icon_name(code) else {
            report.missing.push(code.clone());
            continue;
        };
        let src_base = old_norm.as_deref().unwrap_or(new_norm.as_path());
        let src = src_base.join("icons").join(name);
        if !src.is_file() {
            report.missing.push(code.clone());
            continue;
        }
        let dest = icons_dir.join(name);
        if crate::media::normalize_path(&src) == crate::media::normalize_path(&dest) {
            // 同目录：原地有效，无需复制。
            report.reused += 1;
            continue;
        }
        if dest.exists() {
            if std::fs::read(&dest)
                .ok()
                .zip(std::fs::read(&src).ok())
                .map(|(a, b)| a == b)
                .unwrap_or(false)
            {
                report.reused += 1;
            } else {
                let unique = unique_icon_name(&icons_dir, name);
                let dest2 = icons_dir.join(&unique);
                if let Err(e) = copy_icon_file(&src, &dest2) {
                    rollback(&created);
                    return Err(format!("{e}（已回滚本次复制的图标文件）"));
                }
                created.push(dest2);
                report.copied += 1;
                mapping.insert(code.clone(), format!("{CUSTOM_PREFIX}{unique}"));
            }
        } else {
            if let Err(e) = copy_icon_file(&src, &dest) {
                rollback(&created);
                return Err(format!("{e}（已回滚本次复制的图标文件）"));
            }
            created.push(dest);
            report.copied += 1;
        }
    }
    let mut rewritten = 0usize;
    if !mapping.is_empty() {
        fn count(node: &Node, mapping: &HashMap<String, String>, rewritten: &mut usize) {
            for icon in &node.icons {
                if mapping.get(icon).map(|n| n != icon).unwrap_or(false) {
                    *rewritten += 1;
                }
            }
            for child in &node.children {
                count(child, mapping, rewritten);
            }
        }
        for node in nodes {
            count(node, &mapping, &mut rewritten);
        }
    }
    report.rewritten = rewritten;
    Ok((mapping, report, created))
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

    fn t37_temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("icons-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn t37_png(color: [u8; 3], size: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(
            size,
            size,
            image::Rgba([color[0], color[1], color[2], 255]),
        );
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn t37_图标名称校验导入与暂存物化() {
        let dir = t37_temp_dir("import");
        let src = dir.join("red.png");
        std::fs::write(&src, t37_png([255, 0, 0], 8)).unwrap();
        // 合法导入：写入 <地图目录>/icons/，代码为 user:<文件名>；不修改源文件。
        let first = import_custom_icon(Some(&dir), &src).unwrap();
        assert_eq!(first.code, "user:red.png");
        assert_eq!(first.name, "red.png");
        assert_eq!(first.state, CustomIconState::Local);
        assert!(dir.join("icons/red.png").is_file());
        assert_eq!(std::fs::read(&src).unwrap(), t37_png([255, 0, 0], 8));
        // 重复导入相同内容：复用同一文件/代码，不生成冗余副本。
        let again = import_custom_icon(Some(&dir), &src).unwrap();
        assert_eq!(again.code, "user:red.png");
        // 同名不同内容：自动改名，绝不覆盖已有图标。
        let other_dir = t37_temp_dir("import-src");
        let other_src = other_dir.join("red.png");
        std::fs::write(&other_src, t37_png([0, 0, 255], 8)).unwrap();
        let second = import_custom_icon(Some(&dir), &other_src).unwrap();
        assert_eq!(second.code, "user:red-2.png");
        assert_eq!(
            std::fs::read(dir.join("icons/red.png")).unwrap(),
            t37_png([255, 0, 0], 8)
        );
        assert_eq!(
            std::fs::read(dir.join("icons/red-2.png")).unwrap(),
            t37_png([0, 0, 255], 8)
        );
        // 非法源文件：SVG 与伪装成 PNG 的文本被拒绝。
        let svg_src = dir.join("x.svg");
        std::fs::write(
            &svg_src,
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>",
        )
        .unwrap();
        assert!(import_custom_icon(Some(&dir), &svg_src).is_err());
        let fake = dir.join("evil.png");
        std::fs::write(&fake, "not an image").unwrap();
        assert!(import_custom_icon(Some(&dir), &fake).is_err());
        assert!(!dir.join("icons/x.svg").exists());
        assert!(!dir.join("icons/evil.png").exists());
        // 名称校验：路径穿越/非法路径/不支持扩展名均不可解析为自定义图标。
        for bad in [
            "user:../evil.png",
            "user:a/b.png",
            "user:a\\b.png",
            "user:..",
            "user:",
            "user:noext",
            "user:evil.svg",
            "user:.hidden.png",
        ] {
            assert!(
                !is_custom_icon(bad) || custom_icon_name(bad).is_none(),
                "应拒绝 {bad}"
            );
            assert!(custom_icon_name(bad).is_none(), "应拒绝 {bad}");
        }
        assert_eq!(
            custom_icon_state(Some(&dir), "user:red.png"),
            CustomIconState::Local
        );
        assert_eq!(
            custom_icon_state(Some(&dir), "user:missing.png"),
            CustomIconState::Missing
        );
        assert_eq!(
            custom_icon_state(Some(&dir), "user:../evil.png"),
            CustomIconState::Missing
        );
        assert!(load_custom_icon(Some(&dir), "user:../evil.png").is_none());
        assert!(
            !svg_node_icon("user:missing.png", 10.0, 10.0, 14.0, Some(&dir)).contains("<image")
        );
        assert!(svg_node_icon("user:red.png", 10.0, 10.0, 14.0, Some(&dir))
            .contains("data:image/png;base64,"));
        // 可用图标列表同时包含本地图标与暂存图标。
        let pending = import_custom_icon(None, &src).unwrap();
        assert_eq!(pending.state, CustomIconState::Pending);
        assert!(pending.code.starts_with(PENDING_ICON_PREFIX));
        assert!(available_custom_icons(Some(&dir))
            .iter()
            .any(|e| e.code == pending.code && e.state == CustomIconState::Pending));
        assert!(available_custom_icons(Some(&dir))
            .iter()
            .any(|e| e.code == "user:red.png"));
        // 暂存图标物化到 icons/：改写引用并清理暂存。
        let mut map = MindMap::new();
        map.root.text = "根".into();
        map.root.icons = vec![pending.code.clone()];
        let report = prepare_save_icons(&mut map, None, &dir, true).unwrap();
        assert_eq!(report.copied + report.reused, 1);
        assert_eq!(report.missing.len(), 0);
        assert_eq!(map.root.icons.len(), 1);
        assert!(map.root.icons[0].starts_with("user:"));
        assert!(map.root.icons[0].ends_with(".png"));
        assert!(dir
            .join("icons")
            .join(map.root.icons[0].trim_start_matches("user:"))
            .is_file());
        assert!(
            pending_icon_bytes(&pending.code).is_none(),
            "物化成功后应清理暂存"
        );
        assert!(collect_custom_icons(&map, Some(&dir))
            .iter()
            .all(|u| u.state == CustomIconState::Local));
    }

    #[test]
    fn t37_图标随保存迁移不改名覆盖且缺失保留() {
        let old = t37_temp_dir("mig-old");
        let new = t37_temp_dir("mig-new");
        std::fs::create_dir_all(old.join("icons")).unwrap();
        std::fs::create_dir_all(new.join("icons")).unwrap();
        std::fs::write(old.join("icons/icon.png"), t37_png([10, 20, 30], 6)).unwrap();
        // 目标目录已有同名但不同内容的图标：必须改名并改写引用，不覆盖。
        std::fs::write(new.join("icons/icon.png"), t37_png([200, 100, 50], 6)).unwrap();
        let mut map = MindMap::new();
        map.root.text = "根".into();
        map.root.icons = vec![
            "user:icon.png".into(),
            "idea".into(),
            "user:missing.png".into(),
            "custom-unknown".into(),
        ];
        let report = prepare_save_icons(&mut map, Some(&old), &new, false).unwrap();
        assert_eq!(report.copied, 1);
        assert_eq!(report.missing, vec!["user:missing.png".to_string()]);
        assert!(map.root.icons[0].starts_with("user:icon-"));
        assert!(map.root.icons[0].ends_with(".png"));
        assert_eq!(map.root.icons[1], "idea");
        assert_eq!(map.root.icons[2], "user:missing.png");
        assert_eq!(map.root.icons[3], "custom-unknown");
        assert_eq!(report.rewritten, 1);
        // 目标原文件未被覆盖；新文件为旧目录图标内容。
        assert_eq!(
            std::fs::read(new.join("icons/icon.png")).unwrap(),
            t37_png([200, 100, 50], 6)
        );
        let copied_name = map.root.icons[0].trim_start_matches("user:");
        assert_eq!(
            std::fs::read(new.join("icons").join(copied_name)).unwrap(),
            t37_png([10, 20, 30], 6)
        );
        // 旧目录与原件保持不动。
        assert!(old.join("icons/icon.png").is_file());
        // 目标已有相同内容：复用，不改名。
        let mut same_map = MindMap::new();
        same_map.root.text = "根".into();
        same_map.root.icons = vec!["user:icon.png".into()];
        let new2 = t37_temp_dir("mig-same");
        std::fs::create_dir_all(new2.join("icons")).unwrap();
        std::fs::copy(old.join("icons/icon.png"), new2.join("icons/icon.png")).unwrap();
        let report = prepare_save_icons(&mut same_map, Some(&old), &new2, false).unwrap();
        assert_eq!(report.reused, 1);
        assert_eq!(same_map.root.icons, vec!["user:icon.png".to_string()]);
        // 缺失图标不阻塞序列化/重开，名称与顺序保留。
        let xml = crate::mm::to_xml(&map).unwrap();
        assert!(xml.contains("user:missing.png"));
        let back = crate::mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(back.root.icons, map.root.icons);
        // 同目录保存：不复制、不缺失（文件存在时）。
        let report = prepare_save_icons(&mut same_map, Some(&new2), &new2, false).unwrap();
        assert!(report.missing.is_empty());
        assert_eq!(same_map.root.icons, vec!["user:icon.png".to_string()]);
        // 导出 SVG 内嵌自定义图标；自定义图标缺失时回退通用图形。
        let svg = svg_node_icon("user:icon.png", 10.0, 10.0, 14.0, Some(&new2));
        assert!(svg.contains("<image") && svg.contains("data:image/png;base64,"));
        let fallback = svg_node_icon("user:gone.png", 10.0, 10.0, 14.0, Some(&new2));
        assert!(!fallback.contains("<image"));
        assert!(
            fallback.contains("<polygon"),
            "缺失自定义图标应回退通用矢量图形"
        );
        // 缓存命中验证：二次加载同一磁盘图标返回相同 Arc，不重复解码。
        let first = load_custom_icon(Some(&new2), "user:icon.png").unwrap();
        let second = load_custom_icon(Some(&new2), "user:icon.png").unwrap();
        assert!(Arc::ptr_eq(&first, &second));
    }
}
