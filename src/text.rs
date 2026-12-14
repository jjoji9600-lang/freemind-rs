//! 系统字体加载与文本测量。
//!
//! egui 自带字体不含中文字形，启动时从 Windows 字体目录加载一款中文字体，
//! 并放到比例字体族首位（ASCII 也一起用同一字体，风格统一）。

use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Vec2};
use std::sync::Arc;

/// 候选中文字体（按优先级）：等线、黑体、微软雅黑、宋体
const CJK_CANDIDATES: &[&str] = &[
    "C:\\Windows\\Fonts\\Deng.ttf",
    "C:\\Windows\\Fonts\\simhei.ttf",
    "C:\\Windows\\Fonts\\msyh.ttc",
    "C:\\Windows\\Fonts\\msyh.ttf",
    "C:\\Windows\\Fonts\\simsun.ttc",
    "C:\\Windows\\Fonts\\simkai.ttf",
];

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
    ctx.set_fonts(fonts);
    loaded
}

/// 测量单行/多行文本的显示尺寸（支持 `\n` 换行）。
pub fn measure_text(ctx: &Context, text: &str, font_size: f32) -> Vec2 {
    let font = FontId::proportional(font_size);
    let mut w: f32 = 0.0;
    let mut h: f32 = 0.0;
    if text.is_empty() {
        // 空节点保留一个字符的宽度，便于双击选中
        let galley = ctx.fonts(|f| f.layout_no_wrap("　".to_owned(), font, Color32::WHITE));
        return galley.size();
    }
    for line in text.split('\n') {
        let galley = ctx.fonts(|f| f.layout_no_wrap(line.to_owned(), font.clone(), Color32::WHITE));
        w = w.max(galley.size().x);
        h += galley.size().y;
    }
    if h <= 0.0 {
        h = font_size * 1.2;
    }
    Vec2::new(w, h)
}
