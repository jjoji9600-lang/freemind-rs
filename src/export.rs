//! 导出功能：OPML、Markdown、SVG、PNG。
//!
//! - OPML / Markdown 只依赖数据模型，适合导入其他大纲工具；
//! - SVG 依据布局坐标直接生成矢量图，不依赖窗口大小；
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
        other => anyhow::bail!("不支持的导出格式：{other}（可选 svg / opml / md）"),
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
}
