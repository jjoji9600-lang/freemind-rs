//! 导出功能：OPML、Markdown、SVG、PNG、离线 HTML。
//!
//! - OPML / Markdown 只依赖数据模型，适合导入其他大纲工具；
//! - SVG 依据布局坐标直接生成矢量图，不依赖窗口大小；
//! - 离线 HTML 是单个自包含文件（静态大纲 + 交互导图），实现见 `offline_html` 模块；
//! - PNG 由 egui 截图得到（见 `save_color_image`）。

use crate::layout::{Layout, LayoutStyle, Side};
use crate::model::{MindMap, Node};
use crate::theme;
use anyhow::{anyhow, Result};
use egui::ColorImage;
use std::path::Path;

// ---------------------------------------------------------------------------
// OPML
// ---------------------------------------------------------------------------

/// 导出为 OPML 2.0（可被 XMind / 幕布 / Workflowy 等导入）。
pub fn to_opml(map: &MindMap) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<opml version=\"2.0\">\n");
    out.push_str(&format!(
        "  <head><title>{}</title></head>\n",
        esc_xml(&map.root.text)
    ));
    out.push_str("  <body>\n");
    write_outline(&mut out, &map.root, 2);
    out.push_str("  </body>\n");
    out.push_str("</opml>\n");
    out
}

fn write_outline(out: &mut String, n: &Node, depth: usize) {
    let indent = "  ".repeat(depth);
    out.push_str(&format!("{}<outline text=\"{}\"", indent, esc_xml(&n.text)));
    if let Some(note) = &n.note {
        if !note.trim().is_empty() {
            out.push_str(&format!(" _note=\"{}\"", esc_xml(note)));
        }
    }
    if let Some(link) = &n.link {
        out.push_str(&format!(" url=\"{}\"", esc_xml(link)));
    }
    if n.children.is_empty() {
        out.push_str("/>\n");
        return;
    }
    out.push_str(">\n");
    for c in &n.children {
        write_outline(out, c, depth + 1);
    }
    out.push_str(&format!("{}</outline>\n", indent));
}

// ---------------------------------------------------------------------------
// Markdown
// ---------------------------------------------------------------------------

/// 导出为 Markdown 大纲。
pub fn to_markdown(map: &MindMap) -> String {
    let mut out = String::new();
    write_md(&mut out, &map.root, 0);
    out
}

fn write_md(out: &mut String, n: &Node, depth: usize) {
    let title = if n.text.trim().is_empty() {
        "（空节点）"
    } else {
        n.text.trim()
    };
    // 二级标题前保证有空行，避免和上一个列表粘连
    if depth == 1 && !out.ends_with("\n\n") {
        out.push('\n');
    }
    match depth {
        0 => out.push_str(&format!("# {title}\n\n")),
        1 => out.push_str(&format!("## {title}\n\n")),
        d => out.push_str(&format!("{}- {title}\n", "  ".repeat(d - 2))),
    }
    if let Some(note) = &n.note {
        for line in note.lines() {
            if line.trim().is_empty() {
                out.push('\n');
            } else {
                out.push_str(&format!("  > {line}\n"));
            }
        }
        if depth >= 2 {
            out.push('\n');
        }
    }
    for c in &n.children {
        write_md(out, c, depth + 1);
    }
}

// ---------------------------------------------------------------------------
// 离线 HTML（T58）
// ---------------------------------------------------------------------------

/// 导出为单文件离线 HTML（静态大纲 + 交互导图），不依赖窗口与任何外部资源。
///
/// 具体实现与安全转义见 `crate::offline_html::to_offline_html`；这里提供与
/// `to_opml` / `to_markdown` 一致的导出入口，供界面导出菜单与命令行复用。
pub fn to_html(map: &MindMap) -> String {
    crate::offline_html::to_offline_html(map)
}

// ---------------------------------------------------------------------------
// SVG
// ---------------------------------------------------------------------------

/// 依据布局结果生成完整 SVG 图，并传入 .mm 所在目录以便内嵌富文本中的相对路径图片。
pub fn to_svg_with_base(
    map: &MindMap,
    layout: &Layout,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
) -> String {
    const PAD: f32 = 40.0;
    let b = layout.bounds;
    if !b.is_finite() || b.width() <= 0.0 {
        return String::from("<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
    }
    let width = b.width() + PAD * 2.0;
    let height = b.height() + PAD * 2.0;
    let ox = PAD - b.left();
    let oy = PAD - b.top();

    let mut edges = String::new();
    let mut arrows = String::new();
    let mut nodes = String::new();
    draw_edges(map, layout, &map.root, ox, oy, &mut edges);
    draw_arrowlinks(map, layout, ox, oy, &mut arrows);
    map.for_each(|n| {
        if let Some(nb) = layout.boxes.get(&n.id) {
            draw_svg_node(n, nb, style, ox, oy, base_dir, &mut nodes);
        }
    });

    let mut svg = String::with_capacity(8192);
    svg.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.0}\" height=\"{:.0}\" viewBox=\"0 0 {:.0} {:.0}\">\n",
        width.ceil(),
        height.ceil(),
        width.ceil(),
        height.ceil()
    ));
    svg.push_str("<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n");
    svg.push_str("<g font-family=\"DengXian, Microsoft YaHei, PingFang SC, SimHei, Segoe UI, sans-serif\">\n");
    svg.push_str(&edges);
    svg.push_str(&nodes);
    svg.push_str(&arrows);
    svg.push_str("</g>\n</svg>\n");
    svg
}

fn draw_edges(map: &MindMap, layout: &Layout, node: &Node, ox: f32, oy: f32, out: &mut String) {
    let _ = map;
    let nb = match layout.boxes.get(&node.id) {
        Some(b) => b,
        None => return,
    };
    for c in &node.children {
        let cb = match layout.boxes.get(&c.id) {
            Some(b) => b,
            None => continue,
        };
        let (x1, y1, x2, y2) = if cb.side == Side::Left {
            (
                nb.rect.left() + ox,
                nb.rect.center().y + oy,
                cb.rect.right() + ox,
                cb.rect.center().y + oy,
            )
        } else {
            (
                nb.rect.right() + ox,
                nb.rect.center().y + oy,
                cb.rect.left() + ox,
                cb.rect.center().y + oy,
            )
        };
        let color = theme::edge_color_for(c, cb.branch);
        let width = theme::edge_width_for(c);
        if theme::edge_is_linear(c) {
            out.push_str(&format!(
                "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"{}\" stroke-width=\"{width:.1}\" stroke-linecap=\"round\"/>\n",
                theme::to_hex(color)
            ));
        } else {
            let cx = (x1 + x2) / 2.0;
            out.push_str(&format!(
                "<path d=\"M {x1:.1},{y1:.1} C {cx:.1},{y1:.1} {cx:.1},{y2:.1} {x2:.1},{y2:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.1}\" stroke-linecap=\"round\"/>\n",
                theme::to_hex(color)
            ));
        }
    }
    for c in &node.children {
        if layout.boxes.contains_key(&c.id) {
            draw_edges(map, layout, c, ox, oy, out);
        }
    }
}

/// 绘制可见节点之间的箭头链接（`<arrowlink>`）。
fn draw_arrowlinks(map: &MindMap, layout: &Layout, ox: f32, oy: f32, out: &mut String) {
    map.for_each(|n| {
        let Some(src) = layout.boxes.get(&n.id) else {
            return;
        };
        for a in &n.arrowlinks {
            let Some(dst) = a.target.and_then(|t| layout.boxes.get(&t)) else {
                continue;
            };
            let x1 = src.rect.center().x + ox;
            let y1 = src.rect.center().y + oy;
            let x2 = dst.rect.center().x + ox;
            let y2 = dst.rect.center().y + oy;
            let dx = x2 - x1;
            let dy = y2 - y1;
            let len = (dx * dx + dy * dy).sqrt().max(1.0);
            // 弧线垂直方向微弯，避免与节点直线完全重合
            let bend = (len * 0.18).clamp(24.0, 90.0);
            let qx = (x1 + x2) * 0.5 - (dy / len) * bend;
            let qy = (y1 + y2) * 0.5 + (dx / len) * bend;
            let color = a
                .color
                .as_deref()
                .and_then(theme::parse_hex)
                .unwrap_or(theme::DEFAULT_ARROW);
            let hex = theme::to_hex(color);
            out.push_str(&format!(
                "<path d=\"M {x1:.1},{y1:.1} Q {qx:.1},{qy:.1} {x2:.1},{y2:.1}\" fill=\"none\" stroke=\"{hex}\" stroke-width=\"1.5\" stroke-dasharray=\"5,3\"/>\n"
            ));
            // 终点箭头
            let tx = x2 - qx;
            let ty = y2 - qy;
            let tlen = (tx * tx + ty * ty).sqrt().max(1.0);
            let ux = tx / tlen;
            let uy = ty / tlen;
            let head = 8.0;
            let wing = 4.5;
            let p1x = x2 - ux * head - uy * wing;
            let p1y = y2 - uy * head + ux * wing;
            let p2x = x2 - ux * head + uy * wing;
            let p2y = y2 - uy * head - ux * wing;
            out.push_str(&format!(
                "<polygon points=\"{x2:.1},{y2:.1} {p1x:.1},{p1y:.1} {p2x:.1},{p2y:.1}\" fill=\"{hex}\"/>\n"
            ));
        }
    });
}

fn draw_svg_node(
    node: &Node,
    nb: &crate::layout::NodeBox,
    style: &LayoutStyle,
    ox: f32,
    oy: f32,
    base_dir: Option<&Path>,
    out: &mut String,
) {
    let vis = theme::node_visual(node, nb.branch, nb.depth);
    let r = nb.rect;
    let (x, y, w, h) = (r.left() + ox, r.top() + oy, r.width(), r.height());

    // 云框画在节点主体之下，避免半透明遮盖节点背景色
    if let Some(cloud) = &node.cloud {
        let c = theme::cloud_color(cloud);
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"14\" fill=\"{}\" fill-opacity=\"0.18\" stroke=\"{}\" stroke-width=\"1.5\"/>\n",
            x - 6.0,
            y - 6.0,
            w + 12.0,
            h + 12.0,
            theme::to_hex(c),
            theme::to_hex(c)
        ));
    }

    out.push_str(&format!(
        "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"6\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"/>\n",
        theme::to_hex(vis.fill),
        theme::to_hex(vis.border.color)
    ));

    let font_size = style.node_font_size(node, nb.depth);
    let icon_gap = if node.icons.is_empty() { 0.0 } else { 3.0 };
    let icons_w = style.icons_width(node.icons.len()) + icon_gap;
    // 图标统一位于节点左侧
    for (i, icon) in node.icons.iter().enumerate() {
        let cx = r.left() + ox + style.pad_x + i as f32 * style.icon_w + 7.0;
        let cy = r.center().y + oy;
        out.push_str(&crate::icons::svg(icon, cx, cy, 14.0));
    }
    // 统一在图标右侧起始绘制文字，避免左侧分支出现图标与文字重叠
    let tx = r.left() + ox + style.pad_x + icons_w;
    if let Some(html) = node.rich_html.as_deref() {
        // 富文本：混合样式 / 图片由 rich 模块生成 SVG 片段
        let doc = crate::rich::parse_html(html);
        out.push_str(&crate::rich::to_svg_doc(
            &doc,
            tx,
            r.center().y + oy,
            font_size,
            style.max_text_w,
            vis.text,
            base_dir,
        ));
    } else {
        let lines = crate::text::wrap_text_approx(&node.text, font_size, style.max_text_w);
        let line_h = font_size * 1.25;
        let total_h = line_h * lines.len() as f32;
        let mut ty = r.center().y + oy - total_h / 2.0 + line_h / 2.0 + font_size * 0.35;
        let weight = if node.font.as_ref().map(|f| f.bold).unwrap_or(false) || nb.depth <= 1 {
            "bold"
        } else {
            "normal"
        };
        let font_style = if node.font.as_ref().map(|f| f.italic).unwrap_or(false) {
            "italic"
        } else {
            "normal"
        };
        for line in &lines {
            out.push_str(&format!(
                "<text x=\"{tx:.1}\" y=\"{ty:.1}\" font-size=\"{font_size:.1}\" font-weight=\"{weight}\" font-style=\"{font_style}\" fill=\"{}\" text-anchor=\"start\">{}</text>\n",
                theme::to_hex(vis.text),
                esc_xml(line)
            ));
            ty += line_h;
        }
    }

    // 右侧备注 / 链接小徽标
    let has_note = node
        .note
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let has_link = node
        .link
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let mut badge_right = r.right() + ox - style.pad_x - 5.0;
    let cy = r.center().y + oy;
    if has_link {
        out.push_str(&format!(
            "<circle cx=\"{badge_right:.1}\" cy=\"{cy:.1}\" r=\"5\" fill=\"{}\"/>\n",
            theme::to_hex(theme::LINK_BADGE)
        ));
        out.push_str(&format!(
            "<text x=\"{badge_right:.1}\" y=\"{:.1}\" font-size=\"7.5\" fill=\"#ffffff\" text-anchor=\"middle\">L</text>\n",
            cy + 2.6
        ));
        badge_right -= 13.0;
    }
    if has_note {
        out.push_str(&format!(
            "<circle cx=\"{badge_right:.1}\" cy=\"{cy:.1}\" r=\"5\" fill=\"{}\"/>\n",
            theme::to_hex(theme::NOTE_BADGE)
        ));
        out.push_str(&format!(
            "<text x=\"{badge_right:.1}\" y=\"{:.1}\" font-size=\"7.5\" fill=\"#ffffff\" text-anchor=\"middle\">N</text>\n",
            cy + 2.6
        ));
    }

    // 折叠标记
    if nb.hidden_children > 0 {
        let cx = if nb.side == Side::Left {
            r.left() + ox - 9.0
        } else {
            r.right() + ox + 9.0
        };
        let cy = r.center().y + oy;
        out.push_str(&format!(
            "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"7\" fill=\"#ffffff\" stroke=\"{}\" stroke-width=\"1.2\"/>\n",
            theme::to_hex(theme::branch_color(nb.branch))
        ));
        out.push_str(&format!(
            "<text x=\"{cx:.1}\" y=\"{:.1}\" font-size=\"9\" fill=\"{}\" text-anchor=\"middle\">{}</text>\n",
            cy + 3.2,
            theme::to_hex(theme::branch_color(nb.branch)),
            nb.hidden_children
        ));
    }
}

// ---------------------------------------------------------------------------
// PNG
// ---------------------------------------------------------------------------

/// 把 egui 截图（RGBA）保存为 PNG 文件，可选裁剪为逻辑像素区域（用于仅导出画布）。
pub fn save_color_image(
    img: &ColorImage,
    crop_logical: Option<(egui::Rect, f32)>,
    path: &Path,
) -> Result<()> {
    let cropped;
    let target = if let Some((rect, ppp)) = crop_logical {
        if rect.is_finite() && rect.width() >= 1.0 && rect.height() >= 1.0 && ppp > 0.0 {
            cropped = img.region(&rect, Some(ppp));
            &cropped
        } else {
            img
        }
    } else {
        img
    };
    let [w, h] = target.size;
    let raw = target.as_raw().to_vec();
    let buffer = image::RgbaImage::from_raw(w as u32, h as u32, raw)
        .ok_or_else(|| anyhow!("截图尺寸与像素数据不匹配（{w}x{h}）"))?;
    buffer
        .save(path)
        .map_err(|e| anyhow!("写入 PNG 失败：{e}"))?;
    Ok(())
}

/// 无窗口导出（命令行使用）：临时创建 egui 上下文来测量文字，
/// 让 SVG 的节点尺寸与 GUI 中的布局一致。
pub fn export_headless(input: &Path, kind: &str, output: &Path) -> Result<()> {
    let bytes = std::fs::read(input).map_err(|e| anyhow!("读取 {} 失败：{e}", input.display()))?;
    let map = crate::mm::parse(&bytes)?;
    let style = LayoutStyle::default();
    let content = match kind {
        "opml" => to_opml(&map),
        "md" | "markdown" => to_markdown(&map),
        "html" => to_html(&map),
        "svg" => {
            let ctx = egui::Context::default();
            ctx.set_visuals(egui::Visuals::light());
            crate::text::install_fonts(&ctx);
            // egui 的字体系统要跑过一帧后才可用
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            // 富文本/图片测量需要字体与图片缓存，沿用与 GUI 相同的测量函数
            let base_dir = input.parent();
            let lay = crate::layout::layout(&map, &style, |n, font| {
                if n.rich_html.is_some() {
                    let m = crate::rich::measure_node(&ctx, n, font, style.max_text_w, base_dir);
                    if m.y > 0.0 {
                        m
                    } else {
                        crate::text::measure_text(&ctx, &n.text, font, style.max_text_w)
                    }
                } else {
                    crate::text::measure_text(&ctx, &n.text, font, style.max_text_w)
                }
            });
            to_svg_with_base(&map, &lay, &style, base_dir)
        }
        other => anyhow::bail!("不支持的导出格式：{other}（可选 svg / opml / md / html）"),
    };
    std::fs::write(output, content).map_err(|e| anyhow!("写入 {} 失败：{e}", output.display()))?;
    Ok(())
}

/// XML 文本/属性转义。
pub fn esc_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_map() -> MindMap {
        let mut m = MindMap::with_root_text("项目计划");
        let a = m.add_child(1, "需求", None).unwrap();
        m.add_child(a, "调研 <用户> & 竞品", None);
        m.add_child(1, "开发", None);
        m.find_mut(1).unwrap().children[0].note = Some("第一行\n第二行".into());
        m
    }

    #[test]
    fn opml_结构正确() {
        let m = sample_map();
        let s = to_opml(&m);
        assert!(s.starts_with("<?xml"));
        assert!(s.contains("<outline text=\"项目计划\""));
        assert!(s.contains("<outline text=\"需求\""));
        assert!(s.contains("&lt;用户&gt;"));
        assert!(s.contains("第一行"));
        assert!(s.ends_with("</opml>\n"));
    }

    #[test]
    fn markdown_层级正确() {
        let m = sample_map();
        let s = to_markdown(&m);
        assert!(s.starts_with("# 项目计划\n"));
        assert!(s.contains("## 需求\n"));
        assert!(s.contains("- 调研 <用户> & 竞品"));
        assert!(s.contains("  > 第一行"));
    }

    #[test]
    fn svg_包含节点与连线() {
        let m = sample_map();
        let style = LayoutStyle::default();
        let lay = crate::layout::layout(&m, &style, |n, f| {
            egui::vec2(n.text.chars().count() as f32 * f * 0.6, f * 1.2)
        });
        let s = to_svg_with_base(&m, &lay, &style, None);
        assert!(s.starts_with("<?xml"));
        assert!(s.contains("<svg"));
        assert!(s.contains("<rect"));
        assert!(s.contains("<path"));
        assert!(s.contains("项目计划"));
        assert!(s.contains("&lt;用户&gt;"));
        assert!(s.contains("</svg>"));
        // 所有节点都有文字
        for t in ["项目计划", "需求", "开发"] {
            assert!(s.contains(t));
        }
    }

    #[test]
    fn xml_转义() {
        assert_eq!(esc_xml("a<b>c&d\"e'"), "a&lt;b&gt;c&amp;d&quot;e&apos;");
    }

    #[test]
    fn svg_左侧带图标节点文字不与图标重叠且支持自定义样式() {
        let mut m = MindMap::with_root_text("根");
        let left_id = m.add_child(1, "左侧节点", None).unwrap();
        {
            let n = m.find_mut(left_id).unwrap();
            n.position = Some("left".into());
            n.icons.push("idea".into());
            n.cloud = Some(String::new());
            n.link = Some("https://example.com".into());
            n.note = Some("备注".into());
            n.edge = Some(crate::model::EdgeStyle {
                color: Some("#ff0000".into()),
                style: Some("linear".into()),
                width: Some(3.0),
            });
            n.arrowlinks.push(crate::model::ArrowLink {
                destination: "ID_root".into(),
                target: Some(1),
                start_arrow: None,
                end_arrow: None,
                color: Some("#00aa00".into()),
                extra_attrs: Vec::new(),
            });
        }
        let style = LayoutStyle::default();
        let lay = crate::layout::layout(&m, &style, |n, f| {
            egui::vec2(n.text.chars().count() as f32 * f * 0.6, f * 1.2)
        });
        let svg = to_svg_with_base(&m, &lay, &style, None);
        // 统一使用 start 对齐，图标在左、文字在右，不重叠
        assert!(!svg.contains("text-anchor=\"end\""));
        assert!(svg.contains("<line "));
        assert!(svg.contains("stroke=\"#ff0000\""));
        assert!(svg.contains("stroke-width=\"3.0\""));
        // 无色云框使用默认色渲染
        assert!(svg.contains("fill-opacity=\"0.18\""));
        // 箭头链接与徽标
        assert!(svg.contains("<polygon points="));
        assert!(svg.contains(">L</text>"));
        assert!(svg.contains(">N</text>"));
    }

    /// T78：空标题、引号/尖括号/和号、SVG 空布局等边界不 panic 且保持转义。
    #[test]
    fn t78_空标题与xml转义边界() {
        let mut m = MindMap::with_root_text("");
        let a = m.add_child(1, "", None).unwrap();
        m.add_child(a, "", None).unwrap();
        {
            let node = m.find_mut(a).unwrap();
            node.note = Some("备注 \"引号\" & <标签>\n第二行".into());
            node.link = Some("https://example.com/?a=1&b=\"2\"".into());
        }
        let opml = to_opml(&m);
        assert!(opml.contains("<title></title>"));
        assert!(opml.contains("<outline text=\"\""));
        assert!(opml.contains("_note=\"备注 &quot;引号&quot; &amp; &lt;标签&gt;"));
        assert!(opml.contains("url=\"https://example.com/?a=1&amp;b=&quot;2&quot;\""));
        let md = to_markdown(&m);
        assert!(md.starts_with("# （空节点）\n"));
        assert!(md.contains("## （空节点）\n"));
        assert!(md.contains("- （空节点）\n"));

        let special = MindMap::with_root_text("A<B&\"😀");
        let style = LayoutStyle::default();
        let lay = crate::layout::layout(&special, &style, |n, f| {
            egui::vec2(n.text.chars().count() as f32 * f * 0.6, f * 1.2)
        });
        let svg = to_svg_with_base(&special, &lay, &style, None);
        assert!(svg.contains("A&lt;B&amp;&quot;😀"));
        // 空布局（Rect::NOTHING）应退化为空 SVG，而不是产生 NaN/无效坐标。
        let empty_svg = to_svg_with_base(&special, &Layout::default(), &style, None);
        assert_eq!(empty_svg, "<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
    }

    /// T78：较深的树仍能导出 OPML/Markdown 并完成布局与 SVG（不递归爆栈）。
    #[test]
    fn t78_深树导出与布局可完成() {
        let mut m = MindMap::with_root_text("根");
        let mut parent = 1;
        for i in 0..400 {
            parent = m.add_child(parent, format!("层{i}"), None).unwrap();
        }
        let opml = to_opml(&m);
        assert_eq!(opml.matches("<outline ").count(), 401);
        assert!(opml.contains("text=\"层399\""));
        let md = to_markdown(&m);
        assert!(md.contains("- 层399"));
        let style = LayoutStyle::default();
        let lay = crate::layout::layout(&m, &style, |n, f| {
            egui::vec2(n.text.chars().count() as f32 * f * 0.6, f * 1.2)
        });
        let svg = to_svg_with_base(&m, &lay, &style, None);
        assert!(svg.contains(">层399</text>"));
    }

    /// T78：导出入口的错误路径（不支持格式、输入缺失、输出不可写）与样本库导出冒烟。
    #[test]
    fn t78_导出入口错误与样本冒烟() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t78-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("in.mm");
        std::fs::write(
            &input,
            "<map version=\"1.0.1\"><node TEXT=\"根 &amp; 子\"><node TEXT=\"子\"/></node></map>",
        )
        .unwrap();

        let out = dir.join("out.opml");
        export_headless(&input, "opml", &out).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.starts_with("<?xml"));
        assert!(text.contains("根 &amp; 子"));

        let out_md = dir.join("out.markdown");
        export_headless(&input, "markdown", &out_md).unwrap();
        assert!(std::fs::read_to_string(&out_md)
            .unwrap()
            .starts_with("# 根 & 子\n"));

        let bad = dir.join("bad.xyz");
        let err = export_headless(&input, "docx", &bad).unwrap_err();
        assert!(err.to_string().contains("不支持的导出格式"));
        assert!(!bad.exists());

        let missing = dir.join("missing.mm");
        let missing_out = dir.join("missing.md");
        assert!(export_headless(&missing, "md", &missing_out).is_err());
        assert!(!missing_out.exists());

        let as_dir = dir.join("as-dir");
        std::fs::create_dir_all(&as_dir).unwrap();
        let err = export_headless(&input, "md", &as_dir).unwrap_err();
        assert!(
            err.to_string().contains("写入"),
            "错误应说明写入失败：{err}"
        );

        let samples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("samples");
        let mut sample_count = 0;
        for entry in std::fs::read_dir(&samples)
            .unwrap()
            .filter_map(|entry| entry.ok())
        {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("mm") {
                continue;
            }
            sample_count += 1;
            let stem = path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .replace('.', "_");
            let sample_opml = dir.join(format!("{stem}.opml"));
            export_headless(&path, "opml", &sample_opml).unwrap();
            assert!(std::fs::read_to_string(&sample_opml)
                .unwrap()
                .starts_with("<?xml"));
            let sample_md = dir.join(format!("{stem}.md"));
            export_headless(&path, "md", &sample_md).unwrap();
            assert!(std::fs::read_to_string(&sample_md)
                .unwrap()
                .starts_with("# "));
        }
        assert!(sample_count >= 6, "样本库应至少包含 6 个 .mm 文件");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // -----------------------------------------------------------------------
    // T58 离线 HTML
    // -----------------------------------------------------------------------

    /// T58：离线 HTML 的基本结构、静态大纲、交互导图标记与单文件自包含。
    #[test]
    fn t58_离线html基本结构与离线自包含() {
        let mut m = MindMap::with_root_text("项目 \"计划\" & <根>");
        let a = m.add_child(1, "需求", None).unwrap();
        m.add_child(a, "调研 <用户> & 竞品", None);
        let b = m.add_child(1, "开发", None).unwrap();
        {
            let n = m.find_mut(b).unwrap();
            n.note = Some("第一行\n第二行 <b>不加粗</b>".into());
        }
        // 折叠一个有子节点的分支（“需求”下已有“调研”），静态大纲应给出折叠标记
        {
            let n = m.find_mut(a).unwrap();
            n.folded = true;
        }
        let html = to_html(&m);

        // 文档骨架与元信息
        assert!(html.starts_with("<!DOCTYPE html>\n<html lang=\"zh-CN\">"));
        assert!(html.contains("<meta charset=\"utf-8\">"));
        assert!(html.contains("<title>项目 &quot;计划&quot; &amp; &lt;根&gt; - 离线导图</title>"));
        assert!(html.ends_with("</body>\n</html>\n"));

        // 静态大纲：标题、备注（保留换行）、折叠标记都按转义文本输出
        assert!(html.contains("<ul id=\"outline\" class=\"outline\">"));
        assert!(html.contains("<div class=\"o-title\">调研 &lt;用户&gt; &amp; 竞品</div>"));
        assert!(html.contains("第一行\n第二行 &lt;b&gt;不加粗&lt;/b&gt;"));
        assert!(html.contains("<span class=\"o-folded\">（已折叠）</span>"));
        // 嵌套结构：根 > 需求 > 调研
        let root_pos = html
            .find("<div class=\"o-title\">项目 &quot;计划&quot; &amp; &lt;根&gt;</div>")
            .unwrap();
        let need_pos = html.find("<div class=\"o-title\">需求").unwrap();
        let sub_pos = html
            .find("<div class=\"o-title\">调研 &lt;用户&gt; &amp; 竞品</div>")
            .unwrap();
        assert!(root_pos < need_pos && need_pos < sub_pos);

        // 交互导图标记：查找、缩放/平移、折叠/展开、备注详情
        for marker in [
            "id=\"map-svg\"",
            "id=\"fmm-data\"",
            "id=\"search\"",
            "id=\"prev-match\"",
            "id=\"next-match\"",
            "id=\"zoom-in\"",
            "id=\"zoom-out\"",
            "id=\"zoom-fit\"",
            "id=\"zoom-reset\"",
            "id=\"expand-all\"",
            "id=\"collapse-all\"",
            "id=\"detail-note\"",
            "id=\"detail-link\"",
            "fold-toggle",
            "addEventListener('wheel'",
            "addEventListener('pointerdown'",
        ] {
            assert!(html.contains(marker), "离线 HTML 缺少交互标记：{marker}");
        }

        // 单文件离线：CSS/JS/数据全部内联，没有任何外部资源引用或网络地址
        assert!(!html.contains("<link"));
        assert!(!html.contains("src="));
        assert!(!html.contains("href="));
        assert!(!html.contains("@import"));
        assert!(!html.contains("url(http"));
        assert!(!html.contains("http://"));
        assert!(!html.contains("https://"));
        assert!(!html.contains("fetch("));
        assert!(!html.contains("XMLHttpRequest"));
        assert!(!html.contains("WebSocket"));
        assert!(!html.contains("innerHTML"));
        // 只有模板自带的 JSON 数据与交互脚本两段内联脚本
        assert_eq!(html.matches("<script").count(), 2);
        assert_eq!(html.matches("</script>").count(), 2);

        // 内嵌 JSON 数据与地图一致、为合法 JSON 字符串结构
        let data = extract_data_block(&html);
        assert!(!data.contains('<'), "JSON 数据块内不得出现裸 '<'：{data}");
        assert!(data.contains("\"title\":\"项目 \\\"计划\\\" \\u0026 \\u003c根\\u003e\""));
        assert!(data.contains("\"t\":\"调研 \\u003c用户\\u003e \\u0026 竞品\""));
        assert!(data.contains("\"f\":true"));
        assert!(data.contains("\"n\":\"第一行\\n第二行 \\u003cb\\u003e不加粗\\u003c/b\\u003e\""));
        // 同一份数据在静态大纲与数据块中都存在（不会丢节点）
        assert_eq!(data.matches("\"t\":").count(), 4);
    }

    /// T58：恶意标题/备注/链接按数据展示，不产生可执行脚本、标签或事件属性。
    #[test]
    fn t58_恶意内容严格转义不产生可执行内容() {
        let evil_title = "</script><script>alert(1)</script>";
        let evil_child = "<svg onload=alert(3)> & \"引号\"";
        let evil_note = "note\":\"><img src=x onerror=alert(2)>\n第二行 '单引号'";
        let mut m = MindMap::with_root_text(evil_title);
        let a = m.add_child(1, evil_child, None).unwrap();
        {
            let n = m.find_mut(a).unwrap();
            n.note = Some(evil_note.into());
            n.link = Some("javascript:alert(4)".into());
        }
        let b = m
            .add_child(1, "\u{2028}行分隔\u{2029}段分隔", None)
            .unwrap();
        {
            m.find_mut(b).unwrap().note = Some("</SCRIPT><script>alert(5)</script>".into());
        }
        let html = to_html(&m);

        // 1) 脚本标签数量固定为模板自带的 2 段（数据块 + 交互脚本），恶意内容没有新增标签
        assert_eq!(
            html.matches("<script").count(),
            2,
            "恶意内容不得产生新的 <script 标签"
        );
        assert_eq!(html.matches("</script>").count(), 2);
        assert!(!html.contains("<SCRIPT"));
        // 2) 来自地图的 HTML 标签不会以原始形式出现（`<` 全部转义）
        assert!(!html.contains("<img"));
        assert!(!html.contains("<svg onload"));
        assert!(!html.contains("</script><script>alert"));
        assert!(!html.contains("alert(1)</script>"));
        // 3) 不生成 href/src 等可触发行为或加载的属性；链接只作为文本出现
        //    注意：恶意文本里的 `src=x` 会作为已转义的纯文本出现，因此检查属性写法
        assert!(!html.contains("href=\""));
        assert!(!html.contains("href='"));
        assert!(!html.contains("src=\""));
        assert!(!html.contains("src='"));
        assert!(!html.contains("<a "));
        assert!(html.contains("javascript:alert(4)"));
        // 4) 静态大纲里以转义文本出现
        assert!(html.contains("&lt;/script&gt;&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("&lt;svg onload=alert(3)&gt; &amp; &quot;引号&quot;"));
        assert!(html.contains("note&quot;:&quot;&gt;&lt;img src=x onerror=alert(2)&gt;"));
        assert!(html.contains("第二行 &#39;单引号&#39;"));
        assert!(html.contains("&lt;/SCRIPT&gt;&lt;script&gt;alert(5)&lt;/script&gt;"));
        // U+2028/U+2029 在静态大纲中只是普通文本
        assert!(html.contains("\u{2028}行分隔\u{2029}段分隔"));

        // 5) JSON 数据块内不得出现裸 '<'，所有危险序列都转成 \uXXXX
        let data = extract_data_block(&html);
        assert!(!data.contains('<'), "JSON 数据块内不得出现裸 '<'");
        assert!(
            data.contains("\\u003c/script\\u003e\\u003cscript\\u003ealert(1)\\u003c/script\\u003e")
        );
        assert!(data.contains("\\u003cimg src=x onerror=alert(2)\\u003e"));
        assert!(data.contains("\\u003csvg onload=alert(3)\\u003e \\u0026 \\\"引号\\\""));
        assert!(data.contains("\\u2028") && data.contains("\\u2029"));
        assert!(data.contains("\\n第二行 '单引号'"));
        // 链接在数据中只是字符串值，不含可点击标记
        assert!(data.contains("\"l\":\"javascript:alert(4)\""));
    }

    /// T58：HTML/JSON 转义函数边界（引号、控制字符、脚本闭合序列、行分隔符）。
    #[test]
    fn t58_转义函数边界() {
        assert_eq!(
            crate::offline_html::esc_html("a<b>c&d\"e'"),
            "a&lt;b&gt;c&amp;d&quot;e&#39;"
        );
        assert_eq!(crate::offline_html::json_string("a\"b\\c"), r#""a\"b\\c""#);
        assert_eq!(
            crate::offline_html::json_string("</script>&\u{2028}\u{2029}\n\r\t"),
            r#""\u003c/script\u003e\u0026\u2028\u2029\n\r\t""#
        );
        assert_eq!(
            crate::offline_html::json_string("\u{0001}\u{0008}\u{000c}"),
            r#""\u0001\b\f""#
        );
        // 普通中文、emoji、单引号无需转义，保持原样
        assert_eq!(crate::offline_html::json_string("中文😀'"), "\"中文😀'\"");
    }

    /// T58：空标题与较深树也能生成离线 HTML（不 panic、脚本数量固定）。
    #[test]
    fn t58_空标题与深树离线html() {
        let mut m = MindMap::with_root_text("");
        let mut parent = 1;
        for i in 0..300 {
            parent = m.add_child(parent, format!("层{i}"), None).unwrap();
        }
        m.find_mut(parent).unwrap().note = Some("末尾备注".into());
        let html = to_html(&m);
        assert!(html.contains("<title>（空节点） - 离线导图</title>"));
        assert!(html.contains("<div class=\"o-title\">（空节点）</div>"));
        assert!(html.contains("<div class=\"o-title\">层299</div>"));
        assert!(html.contains("末尾备注"));
        assert_eq!(html.matches("<script").count(), 2);
        assert_eq!(html.matches("</script>").count(), 2);
        let data = extract_data_block(&html);
        assert!(!data.contains('<'));
        assert!(data.contains("\"t\":\"层299\""));
    }

    /// T58：无头导出支持 html；旧格式与错误路径保持兼容。
    #[test]
    fn t58_无头导出html与错误路径() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t58-headless-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("in.mm");
        std::fs::write(
            &input,
            "<map version=\"1.0.1\"><node TEXT=\"根 &amp; 子\"><node TEXT=\"子&lt;/script&gt;&lt;script&gt;alert(1)&lt;/script&gt;\"><richcontent TYPE=\"NOTE\"><html><head></head><body><p>备注 &quot;引号&quot; 换行</p></body></html></richcontent></node></node></map>",
        )
        .unwrap();

        let out = dir.join("out.html");
        export_headless(&input, "html", &out).unwrap();
        let html = std::fs::read_to_string(&out).unwrap();
        assert!(html.starts_with("<!DOCTYPE html>\n<html lang=\"zh-CN\">"));
        assert!(html.contains("<h1 id=\"doc-title\">根 &amp; 子</h1>"));
        assert!(html.contains(
            "<div class=\"o-title\">子&lt;/script&gt;&lt;script&gt;alert(1)&lt;/script&gt;</div>"
        ));
        assert!(html.contains("备注 &quot;引号&quot; 换行"));
        assert_eq!(
            html.matches("<script").count(),
            2,
            "写入的 HTML 不得夹带地图脚本"
        );
        assert_eq!(html.matches("</script>").count(), 2);
        assert!(!html.starts_with('\u{feff}'), "输出不应带 BOM");

        // 旧格式回归
        let out_md = dir.join("out.md");
        export_headless(&input, "md", &out_md).unwrap();
        assert!(std::fs::read_to_string(&out_md)
            .unwrap()
            .starts_with("# 根 & 子\n"));
        let out_opml = dir.join("out.opml");
        export_headless(&input, "opml", &out_opml).unwrap();
        assert!(std::fs::read_to_string(&out_opml)
            .unwrap()
            .starts_with("<?xml"));

        // 不支持格式：报错、列出 html、不写输出
        let bad = dir.join("bad.html");
        let err = export_headless(&input, "pdf", &bad).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("不支持的导出格式"), "{msg}");
        assert!(msg.contains("html"), "错误提示应列出可选格式 html：{msg}");
        assert!(!bad.exists());

        // 输入缺失与输出不可写
        let missing_out = dir.join("missing.html");
        assert!(export_headless(&dir.join("missing.mm"), "html", &missing_out).is_err());
        assert!(!missing_out.exists());
        let as_dir = dir.join("as-dir");
        std::fs::create_dir_all(&as_dir).unwrap();
        let err = export_headless(&input, "html", &as_dir).unwrap_err();
        assert!(
            err.to_string().contains("写入"),
            "错误应说明写入失败：{err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T58：样本库全部 `.mm` 可无头导出离线 HTML，脚本标签数量始终固定。
    #[test]
    fn t58_样本库离线html冒烟() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t58-samples-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let samples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("samples");
        let mut count = 0;
        for entry in std::fs::read_dir(&samples)
            .unwrap()
            .filter_map(|entry| entry.ok())
        {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("mm") {
                continue;
            }
            count += 1;
            let stem = path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .replace('.', "_");
            let out = dir.join(format!("{stem}.html"));
            export_headless(&path, "html", &out).unwrap();
            let html = std::fs::read_to_string(&out).unwrap();
            assert!(
                html.starts_with("<!DOCTYPE html>"),
                "{stem} 不是完整 HTML 文档"
            );
            assert_eq!(
                html.matches("<script").count(),
                2,
                "{stem} 出现额外脚本标签"
            );
            assert_eq!(
                html.matches("</script>").count(),
                2,
                "{stem} 出现额外脚本闭合标签"
            );
            assert!(!html.contains("<link"), "{stem} 引用了外部样式");
            assert!(!html.contains("@import"), "{stem} 引用了外部样式");
            let data = extract_data_block(&html);
            assert!(!data.contains('<'), "{stem} 的 JSON 数据块出现裸 '<'");
        }
        assert!(count >= 6, "样本库应至少包含 6 个 .mm 文件");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 提取 `<script type="application/json" id="fmm-data">` 数据块的正文。
    fn extract_data_block(html: &str) -> &str {
        let marker = "id=\"fmm-data\">";
        let start = html.find(marker).expect("缺少 fmm-data 数据块") + marker.len();
        let end = html[start..].find("</script>").expect("数据块未闭合") + start;
        &html[start..end]
    }
}
