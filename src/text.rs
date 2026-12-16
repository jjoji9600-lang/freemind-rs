//! 系统字体加载与文本测量。
//!
//! egui 自带字体不含中文字形，启动时按平台从系统字体目录加载一款中文字体，
//! 并放到比例字体族首位（ASCII 也一起用同一字体，风格统一）。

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
    ctx.set_fonts(fonts);
    loaded
}

/// 测量文本显示尺寸（支持 `\n` 换行；当 `max_width` 为 `Some` 时按最大宽度自动折行）。
pub fn measure_text(ctx: &Context, text: &str, font_size: f32, max_width: Option<f32>) -> Vec2 {
    let font = FontId::proportional(font_size);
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
}
