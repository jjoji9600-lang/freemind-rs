//! 系统字体加载与文本测量。
//!
//! egui 自带字体不含中文字形，启动时按平台从系统字体目录加载一款中文字体，
//! 并放到比例字体族首位（ASCII 也一起用同一字体，风格统一）。

use crate::model::Node;
use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Vec2};
use std::sync::Arc;

/// 候选中文字体（按操作系统与清晰度排序）
#[cfg(target_os = "windows")]
const CJK_CANDIDATES: &[&str] = &[
    "C:\\Windows\\Fonts\\Deng.ttf",
    "C:\\Windows\\Fonts\\simhei.ttf",
    "C:\\Windows\\Fonts\\msyh.ttc",
    "C:\\Windows\\Fonts\\msyh.ttf",
    "C:\\Windows\\Fonts\\simsun.ttc",
    "C:\\Windows\\Fonts\\simkai.ttf",
];

/// 粗体字体候选（Windows）
#[cfg(target_os = "windows")]
const BOLD_CANDIDATES: &[&str] = &[
    "C:\\Windows\\Fonts\\Dengb.ttf",
    "C:\\Windows\\Fonts\\msyhbd.ttc",
    "C:\\Windows\\Fonts\\simhei.ttf",
];

#[cfg(target_os = "macos")]
const CJK_CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/PingFang.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
    "/System/Library/Fonts/STHeiti Light.ttc",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/Library/Fonts/Arial Unicode.ttf",
];

#[cfg(target_os = "macos")]
const BOLD_CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/STHeiti Medium.ttc",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
];

/// Android 系统字体候选（不同厂商/版本路径略有差异）。
#[cfg(target_os = "android")]
const CJK_CANDIDATES: &[&str] = &[
    "/system/fonts/NotoSansCJK-Regular.ttc",
    "/system/fonts/NotoSansCJKsc-Regular.otf",
    "/system/fonts/NotoSansSC-Regular.otf",
    "/system/fonts/DroidSansFallbackFull.ttf",
    "/system/fonts/DroidSansFallback.ttf",
];

/// Android 粗体字体候选。
#[cfg(target_os = "android")]
const BOLD_CANDIDATES: &[&str] = &[
    "/system/fonts/NotoSansCJK-Bold.ttc",
    "/system/fonts/NotoSansCJKsc-Bold.otf",
    "/system/fonts/NotoSansSC-Bold.otf",
];

#[cfg(all(
    not(target_os = "windows"),
    not(target_os = "macos"),
    not(target_os = "android")
))]
const CJK_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
];

#[cfg(all(
    not(target_os = "windows"),
    not(target_os = "macos"),
    not(target_os = "android")
))]
const BOLD_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansCJK-Bold.ttc",
];

/// 粗体字体族的名称（供富文本 `<b>/<strong>` 使用）
pub const BOLD_FAMILY: &str = "freemind-bold";

/// 富文本局部字体族（T27）：衬线（宋体）与楷体。未加载到字体文件时
/// 仍注册为比例字体族的别名，保证测量与绘制不会缺字。
pub const SERIF_FAMILY: &str = "freemind-serif";
pub const KAI_FAMILY: &str = "freemind-kai";
pub const YAHEI_FAMILY: &str = "freemind-yahei";

/// 衬线（宋体）候选字体
#[cfg(target_os = "windows")]
const SERIF_CANDIDATES: &[&str] = &[
    "C:\\Windows\\Fonts\\simsun.ttc",
    "C:\\Windows\\Fonts\\simsun.ttf",
    "C:\\Windows\\Fonts\\Songti.ttc",
];
#[cfg(target_os = "macos")]
const SERIF_CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/Songti.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
];
#[cfg(target_os = "android")]
const SERIF_CANDIDATES: &[&str] = &["/system/fonts/NotoSerifCJK-Regular.ttc"];
#[cfg(all(
    not(target_os = "windows"),
    not(target_os = "macos"),
    not(target_os = "android")
))]
const SERIF_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSerifCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
];

/// 楷体候选字体
#[cfg(target_os = "windows")]
const KAI_CANDIDATES: &[&str] = &[
    "C:\\Windows\\Fonts\\simkai.ttf",
    "C:\\Windows\\Fonts\\simkai.ttc",
];
#[cfg(target_os = "macos")]
const KAI_CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/Kaiti.ttc",
    "/Library/Fonts/Kaiti.ttc",
];
#[cfg(target_os = "android")]
const KAI_CANDIDATES: &[&str] = &[];
#[cfg(all(
    not(target_os = "windows"),
    not(target_os = "macos"),
    not(target_os = "android")
))]
const KAI_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/truetype/arphic/ukai.ttc",
    "/usr/share/fonts/truetype/arphic/ukai.ttf",
];

/// 雅黑/黑体候选字体
#[cfg(target_os = "windows")]
const YAHEI_CANDIDATES: &[&str] = &[
    "C:\\Windows\\Fonts\\msyh.ttc",
    "C:\\Windows\\Fonts\\msyh.ttf",
    "C:\\Windows\\Fonts\\simhei.ttf",
];
#[cfg(target_os = "macos")]
const YAHEI_CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/PingFang.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
];
#[cfg(target_os = "android")]
const YAHEI_CANDIDATES: &[&str] = &["/system/fonts/NotoSansCJK-Regular.ttc"];
#[cfg(all(
    not(target_os = "windows"),
    not(target_os = "macos"),
    not(target_os = "android")
))]
const YAHEI_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
];

/// 把富文本 `font-family`/`font face` 名称映射到 egui 字体族（T27）。
///
/// - 等宽类名称（Consolas、Courier、monospace、Menlo 等）使用等宽字体族；
/// - 宋体/衬线类、楷体类与雅黑/黑体类返回命名族；渲染时若上下文尚未注册
///   该命名族（无界面测试等），`rich::run_font` 会回退到比例字体；
/// - 其余（Arial 等）统一使用比例字体族，避免缺字。
pub fn rich_font_family(name: Option<&str>) -> FontFamily {
    let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) else {
        return FontFamily::Proportional;
    };
    let lower = name.to_ascii_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| lower.contains(k));
    if has(&[
        "mono",
        "courier",
        "consolas",
        "menlo",
        "monaco",
        "lucida console",
        "等宽",
    ]) {
        return FontFamily::Monospace;
    }
    if has(&["楷", "kai"]) {
        return FontFamily::Name(Arc::from(KAI_FAMILY));
    }
    if has(&["宋", "simsun", "song", "serif", "times", "georgia"]) {
        return FontFamily::Name(Arc::from(SERIF_FAMILY));
    }
    if has(&["雅黑", "yahei", "黑体", "simhei", "hei", "pingfang", "微软"]) {
        return FontFamily::Name(Arc::from(YAHEI_FAMILY));
    }
    FontFamily::Proportional
}

/// 返回粗体字体族；如果系统没有粗体字体，会回退到常规字体族。
pub fn bold_family() -> FontFamily {
    FontFamily::Name(std::sync::Arc::from(BOLD_FAMILY))
}

/// 加载中文字体，返回实际加载的字体路径（失败返回 None）。
pub fn install_fonts(ctx: &Context) -> Option<String> {
    let mut fonts = FontDefinitions::default();
    let mut loaded = None;
    for path in CJK_CANDIDATES {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk".to_owned(), Arc::new(FontData::from_owned(bytes)));
            // 作为首选字体，保证界面与导图文字一致；同时补进等宽字体族做兜底
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, "cjk".to_owned());
            }
            loaded = Some((*path).to_string());
            break;
        }
    }
    // 粗体字体族（富文本用）：加载失败时退化为常规字体族
    let mut bold_loaded = false;
    for path in BOLD_CANDIDATES {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk-bold".to_owned(), Arc::new(FontData::from_owned(bytes)));
            let mut list = vec!["cjk-bold".to_owned()];
            if let Some(base) = fonts.families.get(&FontFamily::Proportional) {
                list.extend(base.iter().cloned());
            }
            fonts
                .families
                .insert(FontFamily::Name(Arc::from(BOLD_FAMILY)), list);
            bold_loaded = true;
            break;
        }
    }
    if !bold_loaded {
        let list = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(FontFamily::Name(Arc::from(BOLD_FAMILY)), list);
    }
    // T27：局部字体族（宋体/楷体）。即使系统没有对应字体文件也注册为比例字体别名，
    // 这样渲染器可以统一使用命名族，不会因族缺失导致文字不可见。
    let base_list = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (family, data_key, candidates) in [
        (SERIF_FAMILY, "cjk-serif", SERIF_CANDIDATES),
        (KAI_FAMILY, "cjk-kai", KAI_CANDIDATES),
        (YAHEI_FAMILY, "cjk-yahei", YAHEI_CANDIDATES),
    ] {
        let mut list: Vec<String> = Vec::new();
        for path in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert(data_key.to_owned(), Arc::new(FontData::from_owned(bytes)));
                list.push(data_key.to_owned());
                break;
            }
        }
        list.extend(base_list.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(Arc::from(family)), list);
    }
    ctx.set_fonts(fonts);
    loaded
}

/// 按指定字体族/字号测量文本（`max_width` 为 `Some` 时按最大宽度折行）。
pub fn measure_text_with_font(
    ctx: &Context,
    text: &str,
    font: FontId,
    max_width: Option<f32>,
) -> Vec2 {
    let font_size = font.size;
    if text.is_empty() {
        // 空节点保留一个字符的宽度，便于双击选中
        let galley = ctx.fonts(|f| f.layout_no_wrap("　".to_owned(), font, Color32::WHITE));
        return galley.size();
    }
    let wrap = max_width.unwrap_or(f32::INFINITY);
    let galley = ctx.fonts(|f| f.layout(text.to_owned(), font, Color32::WHITE, wrap));
    let sz = galley.size();
    Vec2::new(sz.x, sz.y.max(font_size * 1.2))
}

/// 根据 `<font NAME>` 选择界面可用的字体族（T32）。
///
/// egui 只加载了比例/等宽两个系统字体族，因此等宽类名称映射到 `Monospace`，
/// 其余（含衬线与中文字体名）回退到已加载的中文比例字体；导出 SVG/界面仍写入
/// 原始 `NAME`，保证重开与导出不丢字体名。
pub fn family_for(name: Option<&str>) -> FontFamily {
    match name.map(|n| n.to_ascii_lowercase()).as_deref() {
        Some(n) if n.contains("mono") || n.contains("courier") || n.contains("consolas") => {
            FontFamily::Monospace
        }
        _ => FontFamily::Proportional,
    }
}

/// 按字体名生成界面文本字体。
pub fn font_id(size: f32, name: Option<&str>) -> FontId {
    FontId::new(size, family_for(name))
}

/// 节点文字字体：显式粗体或根/一级节点默认加粗时使用粗体族。
pub fn node_font_id(size: f32, node: &Node, bold: bool) -> FontId {
    if bold {
        FontId::new(size, bold_family())
    } else {
        font_id(size, node.font.as_ref().and_then(|f| f.name.as_deref()))
    }
}

/// 节点的实际粗体规则（界面与 SVG 共用）：显式 `BOLD="true"` 或根/一级节点默认加粗。
pub fn node_is_bold(node: &Node, depth: usize) -> bool {
    depth <= 1 || node.font.as_ref().map(|f| f.bold).unwrap_or(false)
}

/// SVG `font-family` 值（T32）：逻辑字体名映射为 CSS 通用族，自定义字体名写入原名称。
pub fn css_font_family(name: Option<&str>) -> Option<String> {
    let n = name?.trim();
    if n.is_empty() {
        return None;
    }
    let lower = n.to_ascii_lowercase();
    Some(match lower.as_str() {
        "sansserif" | "sans-serif" => "sans-serif".to_string(),
        "serif" => "serif".to_string(),
        "monospaced" | "monospace" => "monospace".to_string(),
        _ => {
            let generic = if lower.contains("mono")
                || lower.contains("courier")
                || lower.contains("consolas")
            {
                "monospace"
            } else {
                "sans-serif"
            };
            format!("\"{}\", {}", n.replace('"', ""), generic)
        }
    })
}

/// 测量节点文字：使用 `<font NAME>` 对应的字体族与显式粗体。
pub fn measure_node_text(
    ctx: &Context,
    node: &Node,
    font_size: f32,
    max_width: Option<f32>,
) -> Vec2 {
    let bold = node.font.as_ref().map(|f| f.bold).unwrap_or(false);
    let font = node_font_id(font_size, node, bold);
    measure_text_with_font(ctx, &node.text, font, max_width)
}

/// 按最大像素宽度把文本折成多行（供 SVG 导出与画布排版保持一致；不依赖 egui 上下文时按字符估算）。
pub fn wrap_text_approx(text: &str, font_size: f32, max_width: Option<f32>) -> Vec<String> {
    let Some(max_w) = max_width.filter(|w| w.is_finite() && *w > font_size) else {
        return if text.is_empty() {
            vec![String::new()]
        } else {
            text.split('\n').map(str::to_string).collect()
        };
    };
    let mut lines = Vec::new();
    for para in text.split('\n') {
        if para.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut cur = String::new();
        let mut cur_w = 0.0f32;
        for ch in para.chars() {
            let cw = if ch.is_ascii() {
                font_size * 0.56
            } else {
                font_size
            };
            if !cur.is_empty() && cur_w + cw > max_w {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0.0;
            }
            cur.push(ch);
            cur_w += cw;
        }
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 长文本按最大宽度折行() {
        let lines = wrap_text_approx(
            "这是一段非常非常长的中文节点内容用于测试自动折行",
            14.0,
            Some(100.0),
        );
        assert!(lines.len() >= 3);
        let joined: String = lines.concat();
        assert_eq!(joined, "这是一段非常非常长的中文节点内容用于测试自动折行");

        // 关闭折行时保留单行
        let single = wrap_text_approx("单行文本", 14.0, None);
        assert_eq!(single, vec!["单行文本"]);
    }

    #[test]
    fn 字体名映射与svg字体族() {
        assert_eq!(family_for(None), FontFamily::Proportional);
        assert_eq!(family_for(Some("Monospaced")), FontFamily::Monospace);
        assert_eq!(family_for(Some("Courier New")), FontFamily::Monospace);
        assert_eq!(
            family_for(Some("Microsoft YaHei")),
            FontFamily::Proportional
        );
        assert_eq!(css_font_family(None), None);
        assert_eq!(css_font_family(Some(" ")), None);
        assert_eq!(
            css_font_family(Some("SansSerif")).as_deref(),
            Some("sans-serif")
        );
        assert_eq!(css_font_family(Some("serif")).as_deref(), Some("serif"));
        assert_eq!(
            css_font_family(Some("Monospaced")).as_deref(),
            Some("monospace")
        );
        assert_eq!(
            css_font_family(Some("Microsoft YaHei")).as_deref(),
            Some("\"Microsoft YaHei\", sans-serif")
        );
        assert_eq!(
            css_font_family(Some("Courier New")).as_deref(),
            Some("\"Courier New\", monospace")
        );
        // 字体名中的引号被去除，避免破坏 SVG 属性
        assert_eq!(
            css_font_family(Some("Bad\"Font")).as_deref(),
            Some("\"BadFont\", sans-serif")
        );
    }

    #[test]
    fn t27_局部字体映射到字体族() {
        assert_eq!(rich_font_family(Some("Consolas")), FontFamily::Monospace);
        assert_eq!(rich_font_family(Some("等宽")), FontFamily::Monospace);
        assert_eq!(
            rich_font_family(Some("SimSun")),
            FontFamily::Name(Arc::from(SERIF_FAMILY))
        );
        assert_eq!(
            rich_font_family(Some("楷体")),
            FontFamily::Name(Arc::from(KAI_FAMILY))
        );
        assert_eq!(
            rich_font_family(Some("Microsoft YaHei")),
            FontFamily::Name(Arc::from(YAHEI_FAMILY))
        );
        assert_eq!(rich_font_family(None), FontFamily::Proportional);
        assert_eq!(rich_font_family(Some("Arial")), FontFamily::Proportional);
    }
}
