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

/// 依据布局结果生成完整 SVG 图。
pub fn to_svg(map: &MindMap, layout: &Layout, style: &LayoutStyle) -> String {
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
    let mut nodes = String::new();
    draw_edges(map, layout, &map.root, ox, oy, &mut edges);
    map.for_each(|n| {
        if let Some(nb) = layout.boxes.get(&n.id) {
            draw_svg_node(n, nb, style, ox, oy, &mut nodes);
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
        let cx = (x1 + x2) / 2.0;
        let color = theme::edge_color(cb.branch);
        out.push_str(&format!(
            "<path d=\"M {x1:.1},{y1:.1} C {cx:.1},{y1:.1} {cx:.1},{y2:.1} {x2:.1},{y2:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\" stroke-linecap=\"round\"/>\n",
            theme::to_hex(color)
        ));
    }
    for c in &node.children {
        if layout.boxes.contains_key(&c.id) {
            draw_edges(map, layout, c, ox, oy, out);
        }
    }
}

fn draw_svg_node(
    node: &Node,
    nb: &crate::layout::NodeBox,
    style: &LayoutStyle,
    ox: f32,
    oy: f32,
    out: &mut String,
) {
    let vis = theme::node_visual(node, nb.branch, nb.depth);
    let r = nb.rect;
    let (x, y, w, h) = (r.left() + ox, r.top() + oy, r.width(), r.height());
    out.push_str(&format!(
        "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"6\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"/>\n",
        theme::to_hex(vis.fill),
        theme::to_hex(vis.border.color)
    ));

    // 云框（FreeMind 的 <cloud>）
    if let Some(cloud) = &node.cloud {
        if let Some(c) = theme::parse_hex(cloud) {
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
    }

    let font_size = style.font_size(nb.depth);
    let icon_gap = if node.icons.is_empty() { 0.0 } else { 3.0 };
    let icons_w = style.icons_width(node.icons.len()) + icon_gap;
    // 图标
    for (i, icon) in node.icons.iter().enumerate() {
        let (bg, glyph) = theme::icon_style(icon);
        let cx = r.left() + ox + style.pad_x + i as f32 * style.icon_w + 5.5;
        let cy = r.center().y + oy;
        out.push_str(&format!(
            "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"5.5\" fill=\"{}\"/>\n",
            theme::to_hex(bg)
        ));
        out.push_str(&format!(
            "<text x=\"{cx:.1}\" y=\"{:.1}\" font-size=\"8\" fill=\"#ffffff\" text-anchor=\"middle\">{}</text>\n",
            cy + 2.8,
            esc_xml(glyph)
        ));
    }
    let lines: Vec<&str> = if node.text.is_empty() {
        vec![""]
    } else {
        node.text.split('\n').collect()
    };
    let line_h = font_size * 1.25;
    let total_h = line_h * lines.len() as f32;
    let mut ty = r.center().y + oy - total_h / 2.0 + line_h / 2.0 + font_size * 0.35;
    let anchor = if nb.side == Side::Left {
        "end"
    } else {
        "start"
    };
    let tx = if nb.side == Side::Left {
        r.right() + ox - style.pad_x - icons_w
    } else {
        r.left() + ox + style.pad_x + icons_w
    };
    let weight = if node.font.as_ref().map(|f| f.bold).unwrap_or(false) || nb.depth <= 1 {
        "bold"
    } else {
        "normal"
    };
    for line in &lines {
        out.push_str(&format!(
            "<text x=\"{tx:.1}\" y=\"{ty:.1}\" font-size=\"{font_size:.1}\" font-weight=\"{weight}\" fill=\"{}\" text-anchor=\"{anchor}\">{}</text>\n",
            theme::to_hex(vis.text),
            esc_xml(line)
        ));
        ty += line_h;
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

/// 把 egui 截图（RGBA）保存为 PNG 文件。
pub fn save_color_image(img: &ColorImage, path: &Path) -> Result<()> {
    let [w, h] = img.size;
    let raw = img.as_raw().to_vec();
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
            let lay = crate::layout::layout(&map, &style, |n, font| {
                crate::text::measure_text(&ctx, &n.text, font)
            });
            to_svg(&map, &lay, &style)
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
        let s = to_svg(&m, &lay, &style);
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
}
