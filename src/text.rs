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
    let (loaded, _) = apply_cjk_fonts(&mut fonts, CJK_CANDIDATES, BOLD_CANDIDATES, &|path| {
        std::fs::read(path).ok()
    });
    // T27：局部字体族（宋体/楷体/雅黑）。即使系统没有对应字体文件也注册为比例字体别名，
    // 这样渲染器可以统一使用命名族，不会因族缺失导致文字不可见。
    // T71：基链现在包含 cjk、cjk-fallback 与默认回退字体，局部族同样继承完整回退链。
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
/// 把候选中文字体装入字体定义并建立回退链（T71 字体回退）。
///
/// - 首选首个可读候选作为 `cjk`，额外最多再加载一个可读候选作为 `cjk-fallback`，
///   两者都排进比例/等宽字体族最前（顺序：cjk、cjk-fallback、egui 默认字体含 emoji）；
///   保留默认字体作为后续回退，缺字形（如 emoji、生僻字、拉丁符号）继续回退到系统字体与
///   egui 自带 emoji 字体；
/// - 粗体族 `freemind-bold` 优先粗体字体，失败时与比例族共用同一回退链；
/// - 返回（实际加载的首选路径，是否加载粗体）。抽成纯函数便于无真实字体环境下测试回退顺序。
fn apply_cjk_fonts(
    fonts: &mut FontDefinitions,
    candidates: &[&str],
    bold_candidates: &[&str],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> (Option<String>, bool) {
    let mut loaded_primary: Option<String> = None;
    let mut loaded_fallback = false;
    for path in candidates {
        if loaded_primary.as_deref() == Some(*path) {
            continue;
        }
        let Some(bytes) = read(path) else {
            continue;
        };
        if loaded_primary.is_none() {
            fonts
                .font_data
                .insert("cjk".to_owned(), Arc::new(FontData::from_owned(bytes)));
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, "cjk".to_owned());
            }
            loaded_primary = Some((*path).to_string());
        } else if !loaded_fallback {
            // 只额外加载一款回退中文字体：在常见缺字场景（繁体/生僻字）补充覆盖，
            // 同时限制额外内存占用。
            fonts.font_data.insert(
                "cjk-fallback".to_owned(),
                Arc::new(FontData::from_owned(bytes)),
            );
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                let list = fonts.families.entry(family).or_default();
                let at = list
                    .iter()
                    .position(|name| name == "cjk")
                    .map(|i| i + 1)
                    .unwrap_or(0);
                list.insert(at, "cjk-fallback".to_owned());
            }
            loaded_fallback = true;
        } else {
            break;
        }
    }
    // 粗体字体族（富文本用）：加载失败时退化为常规字体族（含回退链）。
    let mut bold_loaded = false;
    for path in bold_candidates {
        let Some(bytes) = read(path) else {
            continue;
        };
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
    (loaded_primary, bold_loaded)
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

/// 近似字素簇切分（不引入额外 Unicode 依赖）：组合记号、变体选择符、emoji 修饰符、
/// ZWJ 连接序列与区域指示符成对组合保持在同一簇中，折行时不截断（T71 emoji/组合字符）。
fn approx_graphemes(text: &str) -> Vec<&str> {
    fn is_extend(ch: char) -> bool {
        matches!(
            ch,
            '\u{200D}'
                | '\u{20E3}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{0300}'..='\u{036F}'
                | '\u{1AB0}'..='\u{1AFF}'
                | '\u{1DC0}'..='\u{1DFF}'
                | '\u{20D0}'..='\u{20FF}'
                | '\u{FE20}'..='\u{FE2F}'
                | '\u{1F3FB}'..='\u{1F3FF}'
                | '\u{E0020}'..='\u{E007F}'
        )
    }
    fn is_regional_indicator(ch: char) -> bool {
        ('\u{1F1E6}'..='\u{1F1FF}').contains(&ch)
    }
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut prev_zwj = false;
    let mut pending_regional = false;
    for (idx, ch) in text.char_indices() {
        let join_zwj = prev_zwj || is_extend(ch);
        let join_regional = is_regional_indicator(ch) && pending_regional;
        let join = idx > start && (join_zwj || join_regional);
        if !join && idx > start {
            out.push(&text[start..idx]);
            start = idx;
            pending_regional = false;
        }
        if is_regional_indicator(ch) {
            pending_regional = !join_regional;
        } else if !join_zwj && !join_regional {
            pending_regional = false;
        }
        prev_zwj = ch == '\u{200D}';
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// 单个近似字素簇的估算宽度：ASCII 约 0.56 em，其它（中文、标点、emoji）约 1 em；
/// 纯组合记号（无独立基字符）宽度按 0 处理。
fn cluster_width(cluster: &str, font_size: f32) -> f32 {
    let mut chars = cluster.chars();
    let Some(first) = chars.next() else {
        return 0.0;
    };
    if matches!(
        first,
        '\u{200D}'
            | '\u{20E3}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE20}'..='\u{FE2F}'
            | '\u{1F3FB}'..='\u{1F3FF}'
            | '\u{E0020}'..='\u{E007F}'
    ) {
        return 0.0;
    }
    if first.is_ascii() {
        font_size * 0.56
    } else {
        font_size
    }
}

/// 避头点：不能出现在行首的标点（折行时宁可略微溢出挂在上一行末尾）。
fn no_line_start(ch: char) -> bool {
    matches!(
        ch,
        '，' | '。'
            | '、'
            | '；'
            | '：'
            | '！'
            | '？'
            | '）'
            | '》'
            | '」'
            | '』'
            | '】'
            | '〉'
            | '…'
            | '—'
            | ','
            | '.'
            | ';'
            | ':'
            | '!'
            | '?'
            | ')'
            | ']'
            | '}'
            | '%'
            | '”'
            | '’'
    )
}

/// 避尾点：不能单独留在行尾的开始标点（折行时移到下一行行首）。
fn no_line_end(ch: char) -> bool {
    matches!(
        ch,
        '（' | '《' | '「' | '『' | '【' | '〈' | '(' | '[' | '{' | '“' | '‘'
    )
}

/// 按最大像素宽度把文本折成多行（供 SVG 导出与画布排版保持一致；不依赖 egui 上下文时按字符估算）。
///
/// T71：按近似字素簇折行（不截断 emoji ZWJ 序列/组合字符），并应用基础避头尾规则：
/// 句读等不出现在行首、开引号/括号不单独留在行尾；中英混排按各自估算宽度混排折行。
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
        let clusters = approx_graphemes(para);
        let mut idx = 0usize;
        while idx < clusters.len() {
            let mut line: Vec<&str> = Vec::new();
            let mut line_w = 0.0f32;
            while idx < clusters.len() {
                let cluster = clusters[idx];
                let cw = cluster_width(cluster, font_size);
                if !line.is_empty() && line_w + cw > max_w {
                    let first = cluster.chars().next().unwrap_or(' ');
                    if no_line_start(first) {
                        // 避头点：标点挂在上一行末尾（允许略超宽），避免下一行以标点开头。
                        line.push(cluster);
                        idx += 1;
                    }
                    break;
                }
                line.push(cluster);
                line_w += cw;
                idx += 1;
            }
            // 避尾点：行尾是开括号/开引号且后面还有内容时，把它移到下一行行首。
            if idx < clusters.len() && line.len() > 1 {
                if let Some(last) = line.last().copied() {
                    if no_line_end(last.chars().next().unwrap_or(' ')) {
                        line.pop();
                        idx -= 1;
                    }
                }
            }
            lines.push(line.concat());
        }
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

    /// T71：标点折行（避头尾）、中英混排、emoji/组合字符不被截断。
    #[test]
    fn t71_标点折行中英混排与emoji不截断() {
        // 避头：宽度只能容纳约 2 个汉字时，逗号/句号不得出现在行首，且拼接内容不变。
        let text = "你好，世界。这是测试。";
        let lines = wrap_text_approx(text, 10.0, Some(22.0));
        assert!(lines.len() >= 3, "{lines:?}");
        assert_eq!(lines.concat(), text, "折行不得丢字或改字");
        for line in &lines {
            let first = line.chars().next().unwrap_or(' ');
            assert!(
                !matches!(first, '，' | '。'),
                "标点不得出现在行首：{lines:?}"
            );
        }
        // 避尾：开括号不单独留在行尾（后面还有内容时应移到下一行）。
        let bracket = "甲乙（丙丁）戊";
        let lines = wrap_text_approx(bracket, 10.0, Some(24.0));
        assert_eq!(lines.concat(), bracket);
        for line in &lines {
            let last = line.chars().last().unwrap_or(' ');
            assert_ne!(last, '（', "开括号不得留在行尾：{lines:?}");
        }
        // 中英混排：ASCII 较窄，按估算宽度在同一行混排且不拆英文单词（按字符簇仅估算）。
        let mixed = "使用 Rust 写报告 2026 中文混排";
        let lines = wrap_text_approx(mixed, 12.0, Some(90.0));
        assert_eq!(lines.concat(), mixed);
        assert!(lines.len() >= 2, "混排长文本应折行：{lines:?}");
        // emoji ZWJ 家庭序列与肤色修饰符不可在折行处被拆开。
        let family = "👨‍👩‍👧‍👦";
        let skin = "👍🏽";
        assert_eq!(approx_graphemes(family).len(), 1, "ZWJ 家庭应为单个字素簇");
        assert_eq!(approx_graphemes(skin).len(), 1, "肤色修饰符应附着在基字符");
        let regional = "🇨🇳🇯🇵";
        let regions = approx_graphemes(regional);
        assert_eq!(regions, vec!["🇨🇳", "🇯🇵"], "区域指示符两两成簇");
        let emoji_text = format!("开始{family}中间{skin}结束");
        let lines = wrap_text_approx(&emoji_text, 10.0, Some(16.0));
        assert_eq!(lines.concat(), emoji_text);
        for cluster in [family, skin] {
            assert!(
                lines.iter().any(|line| line.contains(cluster)),
                "emoji 序列被折行截断：{lines:?}"
            );
        }
    }

    /// T71：字体回退链——首选 + 一款回退中文字体置前，默认字体（含 emoji）保留在后；
    /// 无候选字体时回退到默认字体族；粗体失败时复用比例族回退链。
    #[test]
    fn t71_字体回退链保留默认与emoji字体() {
        let mut fonts = FontDefinitions::default();
        let default_prop = fonts.families[&FontFamily::Proportional].clone();
        assert!(
            default_prop.iter().any(|name| name == "NotoEmoji-Regular"),
            "egui 默认应自带 emoji 回退字体：{default_prop:?}"
        );
        let read = |path: &str| match path {
            "/fake/primary.ttf" => Some(vec![1]),
            "/fake/fallback.ttf" => Some(vec![2]),
            "/fake/third.ttf" => Some(vec![3]),
            "/fake/bold.ttf" => Some(vec![4]),
            _ => None,
        };
        let (loaded, bold) = apply_cjk_fonts(
            &mut fonts,
            &[
                "/fake/missing.ttf",
                "/fake/primary.ttf",
                "/fake/fallback.ttf",
                "/fake/third.ttf",
            ],
            &["/fake/missing-bold.ttf", "/fake/bold.ttf"],
            &read,
        );
        assert_eq!(loaded.as_deref(), Some("/fake/primary.ttf"));
        assert!(bold);
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let list = &fonts.families[&family];
            assert_eq!(list[0], "cjk", "{family:?} 首选中文字体应在最前");
            assert_eq!(list[1], "cjk-fallback", "{family:?} 回退中文字体应紧随其后");
            assert!(
                !list.iter().any(|name| name == "cjk-third"),
                "只加载一款回退中文字体以控制内存"
            );
            // 默认拉丁与 emoji 字体仍保留在后续回退位置
            for name in &default_prop {
                assert!(
                    list.contains(name),
                    "默认字体 {name} 应保留在回退链中：{list:?}"
                );
            }
        }
        let bold_family = FontFamily::Name(Arc::from(BOLD_FAMILY));
        let bold_list = &fonts.families[&bold_family];
        assert_eq!(bold_list[0], "cjk-bold");
        assert!(bold_list.iter().any(|name| name == "cjk"));
        assert!(bold_list.iter().any(|name| name == "cjk-fallback"));

        // 没有可用中文字体：不改动默认字体族；粗体族回退为比例族。
        let mut empty = FontDefinitions::default();
        let before = empty.families.clone();
        let (loaded, bold) = apply_cjk_fonts(
            &mut empty,
            &["/fake/none.ttf"],
            &["/fake/none.ttf"],
            &|_| None,
        );
        assert!(loaded.is_none());
        assert!(!bold);
        assert_eq!(
            empty.families[&FontFamily::Proportional],
            before[&FontFamily::Proportional]
        );
        assert_eq!(
            empty.families[&FontFamily::Name(Arc::from(BOLD_FAMILY))],
            before[&FontFamily::Proportional]
        );
    }
}
