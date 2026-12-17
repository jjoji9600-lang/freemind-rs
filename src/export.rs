//! 导出功能：OPML、Markdown、SVG、PNG、离线 HTML。
//!
//! - OPML / Markdown 只依赖数据模型，适合导入其他大纲工具；
//! - SVG 依据布局坐标直接生成矢量图，不依赖窗口大小；
//! - 离线 HTML 是单个自包含文件（静态大纲 + 交互导图），实现见 `offline_html` 模块；
//! - PNG 由 egui 截图得到（见 `save_color_image`）。

use crate::layout::{Layout, LayoutStyle, Side};
use crate::model::{MindMap, Node, NodeId};
use crate::theme;
use anyhow::{anyhow, Result};
use egui::{pos2, vec2, Color32, ColorImage, Rect};
use std::collections::{HashMap, HashSet};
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
// T55 统一导出范围
// ---------------------------------------------------------------------------

/// 导出范围：整张导图或某个选中分支（以该节点为根的新图）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportScope {
    Whole,
    Branch(NodeId),
}

/// 折叠处理方式（T55）。
///
/// - `Preserve`：保留文档原样（旧 CLI 与 `export_headless` 的兼容语义）。不裁剪隐藏后代、
///   不清折叠标记：SVG/位图布局按折叠状态隐藏后代并显示折叠标记；OPML/Markdown 列出全部节点；
///   HTML 保留全部节点与初始折叠状态。与旧版各格式导出输出一致。
/// - `Current`：保持当前折叠，折叠节点的后代不导出（全部格式一致，随后清除折叠标记）。
/// - `Expanded`：忽略折叠全部展开（导出全部后代并清除折叠标记）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFold {
    Preserve,
    Current,
    Expanded,
}

impl Default for ExportFold {
    /// 默认全部展开，保证导出不丢失折叠隐藏的内容（与旧版 OPML/Markdown 导出行为一致）。
    fn default() -> Self {
        Self::Expanded
    }
}

/// 统一导出选项（T55）：范围、折叠与备注。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportOptions {
    /// 全图或选中分支
    pub scope: ExportScope,
    /// 当前折叠或全部展开
    pub fold: ExportFold,
    /// 是否包含备注（备注徽标与备注附录/大纲备注随此开关）
    pub include_notes: bool,
    /// SVG/位图是否渲染备注附录（与 `include_notes` 同时为 true 才追加；GUI 默认开启，
    /// 旧版 CLI/`export_headless` 默认关闭以保持原有 SVG 输出）
    pub notes_appendix: bool,
}

impl Default for ExportOptions {
    /// GUI/新导出 API 的默认：全图、全部展开、含备注并追加备注附录。
    fn default() -> Self {
        Self {
            scope: ExportScope::Whole,
            fold: ExportFold::default(),
            include_notes: true,
            notes_appendix: true,
        }
    }
}

impl ExportOptions {
    /// 兼容旧版 CLI/`export_headless` 的默认：全图、保持折叠原样、含备注但不追加备注附录。
    ///
    /// 这样未使用新选项的 `--export svg|opml|md|html` 输出与旧版语义一致（尤其 SVG 不会无提示多出备注附录）。
    pub fn legacy() -> Self {
        Self {
            scope: ExportScope::Whole,
            fold: ExportFold::Preserve,
            include_notes: true,
            notes_appendix: false,
        }
    }
}

/// 生成导出用的派生地图副本（T55），始终不修改原文档：
/// - `Scope::Branch(id)`：以该节点子树为根的新图；指向分支外的箭头链接被移除（独立文件内已无目标），
///   分支根节点的 `POSITION` 清空，整图级未知属性不复制；
/// - `Fold::Current`：折叠节点的后代不导出（随后清除折叠标记）；`Fold::Expanded`：清除全部折叠标记；
/// - `include_notes == false`：清空全部节点备注（含富文本备注原文），备注徽标/附录随之消失。
pub fn derive_export_map(map: &MindMap, options: &ExportOptions) -> Result<MindMap> {
    let mut derived = match options.scope {
        ExportScope::Whole => map.clone(),
        ExportScope::Branch(id) => branch_map(map, id)?,
    };
    // T23：条件过滤只是当前视图；导出派生副本不得继承隐藏标记，
    // 否则 SVG/位图布局与嵌入导出会漏掉被过滤隐藏的节点。
    let _ = derived.clear_filter_visibility();
    match options.fold {
        ExportFold::Expanded => clear_folded(&mut derived.root),
        ExportFold::Current => prune_folded(&mut derived.root),
        ExportFold::Preserve => {}
    }
    if !options.include_notes {
        clear_notes(&mut derived.root);
    }
    Ok(derived)
}

/// 取出某个分支作为独立地图（保留全部后代、折叠状态、备注与分支内部箭头链接）。
///
/// 用于“分支另存 .mm”：不应用导出折叠裁剪，避免隐藏内容在另存时丢失。
/// 选中根节点时返回整图副本；节点不存在时返回错误。
pub fn branch_map(map: &MindMap, id: NodeId) -> Result<MindMap> {
    let node = map
        .find(id)
        .ok_or_else(|| anyhow!("分支不存在（节点 id={id}）"))?;
    if id == map.root.id {
        return Ok(map.clone());
    }
    let mut root = node.clone();
    let mut ids: HashSet<NodeId> = HashSet::new();
    fn collect(n: &Node, ids: &mut HashSet<NodeId>) {
        ids.insert(n.id);
        for c in &n.children {
            collect(c, ids);
        }
    }
    collect(&root, &mut ids);
    fn retain_internal(n: &mut Node, ids: &HashSet<NodeId>) {
        n.arrowlinks
            .retain(|a| a.target.map(|t| ids.contains(&t)).unwrap_or(false));
        for c in &mut n.children {
            retain_internal(c, ids);
        }
    }
    retain_internal(&mut root, &ids);
    // 分支根成为新图的根，方位属性不再有意义
    root.position = None;
    // N-02：分支复制不继承 FreeMind 克隆 hook（其 CLONE_IDS 指向分支外节点，保留会伪造关系）。
    crate::clone_persist::strip_clone_hooks_from_tree(&mut root);
    Ok(MindMap::from_root(root, map.version.clone()))
}

/// 分支另存 .mm 的文本内容（不修改原文档）。
pub fn branch_to_mm(map: &MindMap, id: NodeId) -> Result<String> {
    let branch = branch_map(map, id)?;
    crate::mm::to_xml(&branch)
}

fn clear_folded(n: &mut Node) {
    n.folded = false;
    for c in &mut n.children {
        clear_folded(c);
    }
}

/// 当前折叠导出：折叠节点保留自身，但其后代全部不导出；随后清除折叠标记。
fn prune_folded(n: &mut Node) {
    if n.folded {
        n.children.clear();
    }
    n.folded = false;
    for c in &mut n.children {
        prune_folded(c);
    }
}

fn clear_notes(n: &mut Node) {
    n.note = None;
    n.note_html = None;
    for c in &mut n.children {
        clear_notes(c);
    }
}

/// 带统一选项的 OPML 导出。
pub fn to_opml_with_options(map: &MindMap, options: &ExportOptions) -> Result<String> {
    let derived = derive_export_map(map, options)?;
    Ok(to_opml(&derived))
}

/// 带统一选项的 Markdown 导出。
pub fn to_markdown_with_options(map: &MindMap, options: &ExportOptions) -> Result<String> {
    let derived = derive_export_map(map, options)?;
    Ok(to_markdown(&derived))
}

/// 带统一选项的离线 HTML 导出。
pub fn to_html_with_options(map: &MindMap, options: &ExportOptions) -> Result<String> {
    let derived = derive_export_map(map, options)?;
    Ok(to_html(&derived))
}

/// 备注附录条目（节点路径, 备注文本），按文档顺序且仅包含给定布局中可见的节点。
pub fn note_entries(map: &MindMap, layout: &Layout) -> Vec<(String, String)> {
    fn walk(n: &Node, layout: &Layout, path: &mut Vec<String>, out: &mut Vec<(String, String)>) {
        if !layout.boxes.contains_key(&n.id) {
            return;
        }
        let title = match n.text.trim() {
            "" => "（空节点）",
            t => t,
        };
        path.push(title.to_string());
        if let Some(note) = n.note.as_deref() {
            if !note.trim().is_empty() {
                out.push((path.join(" / "), note.to_string()));
            }
        }
        for c in &n.children {
            walk(c, layout, path, out);
        }
        path.pop();
    }
    let mut out = Vec::new();
    let mut path = Vec::new();
    walk(&map.root, layout, &mut path, &mut out);
    out
}

// ---------------------------------------------------------------------------
// SVG
// ---------------------------------------------------------------------------

/// 依据布局结果生成完整 SVG 图，并传入 .mm 所在目录以便内嵌富文本中的相对路径图片。
///
/// 为保持既有调用方与测试的输出不变，这里不追加备注附录；需要备注附录请用
/// [`to_svg_with_notes`] 或 [`export_svg_with_options`]。
#[allow(dead_code)] // 保留旧入口：界面与 CLI 已改用 export_svg_with_options，测试仍用于对照
pub fn to_svg_with_base(
    map: &MindMap,
    layout: &Layout,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
) -> String {
    to_svg_document(map, layout, style, base_dir, false)
}

/// 生成 SVG：`include_notes` 为 true 时在地图下方追加备注附录（仅布局中可见的节点）。
pub fn to_svg_with_notes(
    map: &MindMap,
    layout: &Layout,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    include_notes: bool,
) -> String {
    to_svg_document(map, layout, style, base_dir, include_notes)
}

/// 按统一导出选项生成 SVG：内部创建离屏 egui 上下文测量并布局，不依赖窗口大小。
pub fn export_svg_with_options(
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    options: &ExportOptions,
) -> Result<String> {
    let derived = derive_export_map(map, options)?;
    let ctx = export_measure_ctx();
    let lay = layout_for_export(&ctx, &derived, style, base_dir);
    Ok(to_svg_with_notes(
        &derived,
        &lay,
        style,
        base_dir,
        options.include_notes && options.notes_appendix,
    ))
}

/// T57：按统一导出选项生成矢量 PDF 字节（不修改原地图）。
///
/// 与 SVG 一样在离屏上下文中测量并布局，不依赖窗口大小或当前视图；范围/折叠/备注
/// 语义与 `export_svg_with_options` 相同（`notes_appendix` 控制是否追加备注附录）。
pub fn export_pdf_with_options(
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    options: &ExportOptions,
) -> Result<Vec<u8>> {
    let derived = derive_export_map(map, options)?;
    let ctx = export_measure_ctx();
    let lay = layout_for_export(&ctx, &derived, style, base_dir);
    crate::export_pdf::export_pdf_bytes(
        &derived,
        &lay,
        style,
        base_dir,
        options.include_notes && options.notes_appendix,
    )
}

fn to_svg_document(
    map: &MindMap,
    layout: &Layout,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    include_notes: bool,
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
    // T34：导出配色跟随导图主题（经典主题保持旧版白底输出）。
    let pal = style.map_palette();
    draw_edges(map, layout, &map.root, ox, oy, &pal, &mut edges);
    draw_arrowlinks(map, layout, ox, oy, &mut arrows);
    map.for_each(|n| {
        if let Some(nb) = layout.boxes.get(&n.id) {
            draw_svg_node(
                n,
                nb,
                style,
                &map.attribute_registry,
                ox,
                oy,
                base_dir,
                &mut nodes,
            );
        }
    });

    let (appendix, appendix_h) = if include_notes {
        let entries = note_entries(map, layout);
        notes_appendix_svg(&entries, width, height)
    } else {
        (String::new(), 0.0)
    };
    let total_h = (height + appendix_h).ceil();

    let mut svg = String::with_capacity(8192 + appendix.len());
    svg.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.0}\" height=\"{:.0}\" viewBox=\"0 0 {:.0} {:.0}\">\n",
        width.ceil(),
        total_h,
        width.ceil(),
        total_h
    ));
    let background = if style.map_theme == theme::MapTheme::Classic {
        "#ffffff".to_string()
    } else {
        theme::to_hex(pal.canvas_bg)
    };
    svg.push_str(&format!(
        "<rect width=\"100%\" height=\"100%\" fill=\"{background}\"/>\n"
    ));
    svg.push_str("<g font-family=\"DengXian, Microsoft YaHei, PingFang SC, SimHei, Segoe UI, sans-serif\">\n");
    svg.push_str(&edges);
    svg.push_str(&nodes);
    svg.push_str(&arrows);
    svg.push_str("</g>\n");
    svg.push_str(&appendix);
    svg.push_str("</svg>\n");
    svg
}

// 备注附录的排版常量与行模型：SVG 与离屏位图共用同一套折行与高度，保证两种导出观感一致。
pub(crate) const NOTES_PAD: f32 = 18.0;
pub(crate) const NOTES_TITLE_H: f32 = 28.0;
pub(crate) const NOTES_PATH_FS: f32 = 12.0;
pub(crate) const NOTES_NOTE_FS: f32 = 12.5;
pub(crate) const NOTES_PATH_LH: f32 = 17.0;
pub(crate) const NOTES_NOTE_LH: f32 = 18.0;
pub(crate) const NOTES_GAP: f32 = 8.0;

/// 备注附录的一行：节点路径（灰色小字）、备注正文或条目间空行。
#[derive(Clone)]
pub(crate) enum NoteRow {
    Path(String),
    Note(String),
    Blank,
}

/// 按近似字宽把备注条目折成行（与 SVG 行文本导出共用）。
pub(crate) fn build_note_rows(entries: &[(String, String)], wrap_w: f32) -> Vec<NoteRow> {
    let mut rows = Vec::new();
    for (path, note) in entries {
        for line in crate::text::wrap_text_approx(path, NOTES_PATH_FS, Some(wrap_w)) {
            rows.push(NoteRow::Path(line));
        }
        for line in crate::text::wrap_text_approx(note, NOTES_NOTE_FS, Some(wrap_w)) {
            if line.trim().is_empty() {
                rows.push(NoteRow::Blank);
            } else {
                rows.push(NoteRow::Note(line));
            }
        }
        rows.push(NoteRow::Blank);
    }
    rows
}

/// 备注附录占用的总高度（含标题与底部留白）。
pub(crate) fn note_rows_added_height(rows: &[NoteRow]) -> f32 {
    let mut content_h = NOTES_TITLE_H;
    for row in rows {
        content_h += match row {
            NoteRow::Path(_) => NOTES_PATH_LH,
            NoteRow::Note(_) => NOTES_NOTE_LH,
            NoteRow::Blank => NOTES_GAP,
        };
    }
    content_h + NOTES_PAD
}

/// 生成 SVG 备注附录：标题“备注”，每条先给节点路径再给备注正文（按近似字宽折行）。
/// 返回 (SVG 片段, 追加高度)。`top` 是地图区域高度（逻辑坐标）。
fn notes_appendix_svg(entries: &[(String, String)], width: f32, top: f32) -> (String, f32) {
    if entries.is_empty() {
        return (String::new(), 0.0);
    }
    let wrap_w = (width - NOTES_PAD * 2.0).max(160.0);
    let rows = build_note_rows(entries, wrap_w);
    let added_h = note_rows_added_height(&rows);
    let mut out = String::new();
    out.push_str("<g class=\"notes-appendix\" font-family=\"DengXian, Microsoft YaHei, PingFang SC, SimHei, Segoe UI, sans-serif\">\n");
    out.push_str(&format!(
        "<line x1=\"{NOTES_PAD:.1}\" y1=\"{top:.1}\" x2=\"{:.1}\" y2=\"{top:.1}\" stroke=\"#cbd5e1\" stroke-width=\"1\"/>\n",
        width - NOTES_PAD
    ));
    out.push_str(&format!(
        "<text x=\"{NOTES_PAD:.1}\" y=\"{:.1}\" font-size=\"14\" font-weight=\"bold\" fill=\"#334155\">备注</text>\n",
        top + 4.0 + 16.0
    ));
    let mut y = top + 4.0 + NOTES_TITLE_H;
    for row in &rows {
        match row {
            NoteRow::Path(text) => {
                y += NOTES_PATH_LH;
                out.push_str(&format!(
                    "<text x=\"{NOTES_PAD:.1}\" y=\"{:.1}\" font-size=\"{NOTES_PATH_FS:.1}\" fill=\"#64748b\">{}</text>\n",
                    y - 4.0,
                    esc_xml(text)
                ));
            }
            NoteRow::Note(text) => {
                y += NOTES_NOTE_LH;
                out.push_str(&format!(
                    "<text x=\"{NOTES_PAD:.1}\" y=\"{:.1}\" font-size=\"{NOTES_NOTE_FS:.1}\" fill=\"#1f2937\">{}</text>\n",
                    y - 4.0,
                    esc_xml(text)
                ));
            }
            NoteRow::Blank => y += NOTES_GAP,
        }
    }
    out.push_str("</g>\n");
    (out, added_h)
}

/// SVG 线型属性片段（T35）：实线或未知线型返回空串，虚线/点线输出 `stroke-dasharray`。
fn svg_dash_attr(kind: theme::DashKind) -> String {
    let pattern = kind.pattern();
    if pattern.is_empty() {
        return String::new();
    }
    let values: Vec<String> = pattern.iter().map(|v| format!("{v}")).collect();
    format!(" stroke-dasharray=\"{}\"", values.join(" "))
}

/// 云框 SVG 片段（T35）：与画布使用同一颜色透明度、描边宽度与星形顶点算法。
fn cloud_svg(r: Rect, color: Color32, shape: theme::CloudShape) -> String {
    let hex = theme::to_hex(color);
    let opacity = theme::CLOUD_FILL_OPACITY;
    let sw = theme::CLOUD_STROKE_WIDTH;
    if shape == theme::CloudShape::Star {
        let pts = theme::star_points(r.center(), r.width() / 2.0, r.height() / 2.0, 10);
        let points: Vec<String> = pts
            .iter()
            .map(|p| format!("{:.1},{:.1}", p.x, p.y))
            .collect();
        return format!(
            "<polygon points=\"{}\" fill=\"{hex}\" fill-opacity=\"{opacity}\" stroke=\"{hex}\" stroke-width=\"{sw:.1}\"/>\n",
            points.join(" ")
        );
    }
    let rx = match shape {
        theme::CloudShape::Arc | theme::CloudShape::Unknown => 14.0,
        theme::CloudShape::RoundRect => 8.0,
        theme::CloudShape::Rect => 2.0,
        theme::CloudShape::Star => unreachable!(),
    };
    format!(
        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{rx:.1}\" fill=\"{hex}\" fill-opacity=\"{opacity}\" stroke=\"{hex}\" stroke-width=\"{sw:.1}\"/>\n",
        r.left(),
        r.top(),
        r.width(),
        r.height()
    )
}

fn draw_edges(
    map: &MindMap,
    layout: &Layout,
    node: &Node,
    ox: f32,
    oy: f32,
    pal: &theme::MapPalette,
    out: &mut String,
) {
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
        let shape = theme::edge_shape(c);
        if shape != theme::EdgeShape::Hidden {
            let color = theme::to_hex(theme::edge_color_for_palette(c, cb.branch, pal));
            let width = theme::edge_width_for(c);
            let dash = svg_dash_attr(theme::edge_dash(c));
            match shape {
                theme::EdgeShape::Straight => {
                    out.push_str(&format!(
                        "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"{color}\" stroke-width=\"{width:.1}\" stroke-linecap=\"round\"{dash}/>\n"
                    ));
                }
                theme::EdgeShape::Elbow => {
                    // 折线：父节点先水平伸出，再垂直转折，最后水平连到子节点
                    let mx = (x1 + x2) / 2.0;
                    out.push_str(&format!(
                        "<path d=\"M {x1:.1},{y1:.1} L {mx:.1},{y1:.1} L {mx:.1},{y2:.1} L {x2:.1},{y2:.1}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width:.1}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash}/>\n"
                    ));
                }
                _ => {
                    // 曲线、未知样式（保留原值并按曲线显示/导出）与 summary 均按贝塞尔曲线
                    let cx = (x1 + x2) / 2.0;
                    out.push_str(&format!(
                        "<path d=\"M {x1:.1},{y1:.1} C {cx:.1},{y1:.1} {cx:.1},{y2:.1} {x2:.1},{y2:.1}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width:.1}\" stroke-linecap=\"round\"{dash}/>\n"
                    ));
                }
            }
        }
    }
    for c in &node.children {
        if layout.boxes.contains_key(&c.id) {
            draw_edges(map, layout, c, ox, oy, pal, out);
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
            // T39：与画布共用曲线计算，支持形状、控制点倾斜与起止箭头。
            let c = crate::model::arrow_curve_points(a, (x1, y1), (x2, y2), 1.0);
            let color = a
                .color
                .as_deref()
                .and_then(theme::parse_hex)
                .unwrap_or(theme::DEFAULT_ARROW);
            let hex = theme::to_hex(color);
            if c.cubic {
                out.push_str(&format!(
                    "<path d=\"M {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"none\" stroke=\"{hex}\" stroke-width=\"1.5\" stroke-dasharray=\"5,3\"/>\n",
                    c.p0.0, c.p0.1, c.c1.0, c.c1.1, c.c2.0, c.c2.1, c.p3.0, c.p3.1
                ));
            } else {
                out.push_str(&format!(
                    "<path d=\"M {:.1},{:.1} L {:.1},{:.1}\" fill=\"none\" stroke=\"{hex}\" stroke-width=\"1.5\" stroke-dasharray=\"5,3\"/>\n",
                    c.p0.0, c.p0.1, c.p3.0, c.p3.1
                ));
            }
            let (end_dir, start_dir) = if c.cubic {
                (
                    (c.p3.0 - c.c2.0, c.p3.1 - c.c2.1),
                    (c.p0.0 - c.c1.0, c.p0.1 - c.c1.1),
                )
            } else {
                (
                    (c.p3.0 - c.p0.0, c.p3.1 - c.p0.1),
                    (c.p0.0 - c.p3.0, c.p0.1 - c.p3.1),
                )
            };
            if a.end_arrow_visible() {
                push_svg_arrowhead(out, c.p3, end_dir, &hex);
            }
            if a.start_arrow_visible() {
                push_svg_arrowhead(out, c.p0, start_dir, &hex);
            }
        }
    });
}

/// SVG 实心三角箭头（T39）：`tip` 为尖端，`dir` 为箭头指向；零长度回退右向。
fn push_svg_arrowhead(out: &mut String, tip: (f32, f32), dir: (f32, f32), hex: &str) {
    let len = (dir.0 * dir.0 + dir.1 * dir.1).sqrt();
    let (ux, uy) = if len.is_finite() && len > 1e-4 {
        (dir.0 / len, dir.1 / len)
    } else {
        (1.0, 0.0)
    };
    let head = 8.0;
    let wing = 4.5;
    let bx = tip.0 - ux * head;
    let by = tip.1 - uy * head;
    let p1x = bx - uy * wing;
    let p1y = by + ux * wing;
    let p2x = bx + uy * wing;
    let p2y = by - ux * wing;
    out.push_str(&format!(
        "<polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{hex}\"/>\n",
        tip.0, tip.1, p1x, p1y, p2x, p2y
    ));
}

#[allow(clippy::too_many_arguments)]
fn draw_svg_node(
    node: &Node,
    nb: &crate::layout::NodeBox,
    style: &LayoutStyle,
    registry: &crate::model::AttributeRegistry,
    ox: f32,
    oy: f32,
    base_dir: Option<&Path>,
    out: &mut String,
) {
    // T34：SVG 节点配色跟随导图主题。
    let pal = style.map_palette();
    let vis = theme::node_visual_with_palette(node, nb.branch, nb.depth, &pal);
    let r = nb.rect;
    let (x, y, w, h) = (r.left() + ox, r.top() + oy, r.width(), r.height());

    // 云框画在节点主体之下，避免半透明遮盖节点背景色（T35：填充色与形状）
    if let Some(cloud) = &node.cloud {
        let c = theme::cloud_color(cloud);
        let shape = theme::cloud_shape(node);
        let cloud_rect = Rect::from_min_size(pos2(x - 6.0, y - 6.0), vec2(w + 12.0, h + 12.0));
        out.push_str(&cloud_svg(cloud_rect, c, shape));
    }

    // 节点主体（T32：默认圆角 / 气泡胶囊 / 叉形下划线；边框颜色、宽度与线型）
    let radius = theme::node_corner_radius(vis.shape, h);
    let border_dash = svg_dash_attr(vis.border_dash);
    match vis.shape {
        theme::NodeShape::Fork => {
            // 叉形：不填充节点矩形，只画底部下划线
            let by = y + h - 0.5;
            out.push_str(&format!(
                "<line x1=\"{:.1}\" y1=\"{by:.1}\" x2=\"{:.1}\" y2=\"{by:.1}\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"{border_dash}/>\n",
                x + 2.0,
                x + w - 2.0,
                theme::to_hex(vis.border.color),
                vis.border.width
            ));
        }
        _ => {
            out.push_str(&format!(
                "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"{radius:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.1}\"{border_dash}/>\n",
                theme::to_hex(vis.fill),
                theme::to_hex(vis.border.color),
                vis.border.width
            ));
        }
    }

    let font_size = style.node_font_size(node, nb.depth);
    let (pad_x, _pad_y) = style.node_pad(node);
    let wrap_w = style.node_wrap_width(node);
    let icon_gap = if node.icons.is_empty() { 0.0 } else { 3.0 };
    let icons_w = style.icons_width(node.icons.len()) + icon_gap;
    // 图标统一位于节点左侧
    for (i, icon) in node.icons.iter().enumerate() {
        let cx = r.left() + ox + pad_x + i as f32 * style.icon_w + 7.0;
        let cy = r.center().y + oy;
        // T37：自定义图标内嵌 data URI；缺失时回退通用矢量图形。
        out.push_str(&crate::icons::svg_node_icon(icon, cx, cy, 14.0, base_dir));
    }
    // 统一在图标右侧起始绘制文字，避免左侧分支出现图标与文字重叠
    let tx = r.left() + ox + pad_x + icons_w;
    if let Some(html) = node.rich_html.as_deref() {
        // 富文本：混合样式 / 图片由 rich 模块生成 SVG 片段
        let doc = crate::rich::parse_html(html);
        out.push_str(&crate::rich::to_svg_doc(
            &doc,
            tx,
            r.center().y + oy,
            font_size,
            wrap_w,
            vis.text,
            base_dir,
        ));
    } else {
        let lines = crate::text::wrap_text_approx(&node.text, font_size, wrap_w);
        let line_h = font_size * 1.25;
        let total_h = line_h * lines.len() as f32;
        let mut ty = r.center().y + oy - total_h / 2.0 + line_h / 2.0 + font_size * 0.35;
        let weight = if crate::text::node_is_bold(node, nb.depth) {
            "bold"
        } else {
            "normal"
        };
        let font_style = if node.font.as_ref().map(|f| f.italic).unwrap_or(false) {
            "italic"
        } else {
            "normal"
        };
        // 字体族（T32）：界面按字体名选用比例/等宽族，SVG 写入原名称 + 通用族回退
        let font_family =
            crate::text::css_font_family(node.font.as_ref().and_then(|f| f.name.as_deref()))
                .map(|f| format!(" font-family=\"{}\"", esc_xml(&f)))
                .unwrap_or_default();
        for line in &lines {
            out.push_str(&format!(
                "<text x=\"{tx:.1}\" y=\"{ty:.1}\" font-size=\"{font_size:.1}\" font-weight=\"{weight}\" font-style=\"{font_style}\" fill=\"{}\"{font_family} text-anchor=\"start\">{}</text>\n",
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
    let mut badge_right = r.right() + ox - pad_x - 5.0;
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
            theme::to_hex(pal.branch_color(nb.branch))
        ));
        out.push_str(&format!(
            "<text x=\"{cx:.1}\" y=\"{:.1}\" font-size=\"9\" fill=\"{}\" text-anchor=\"middle\">{}</text>\n",
            cy + 3.2,
            theme::to_hex(pal.branch_color(nb.branch)),
            nb.hidden_children
        ));
    }

    // N-03：节点下方属性表（与画布/位图/PDF 共用同一显示规则与尺寸）
    if let Some(attr_rect) = nb.attr_rect {
        draw_svg_attribute_table(node, attr_rect, registry, ox, oy, &pal, out);
    }
}

/// 生成节点属性表的 SVG 片段（N-03）。
#[allow(clippy::too_many_arguments)]
fn draw_svg_attribute_table(
    node: &Node,
    attr_rect: Rect,
    registry: &crate::model::AttributeRegistry,
    ox: f32,
    oy: f32,
    pal: &theme::MapPalette,
    out: &mut String,
) {
    let Some(metrics) = crate::attributes::table_metrics(node, registry) else {
        return;
    };
    let rows = crate::attributes::visible_attributes(node, registry);
    let colors = crate::attributes::table_colors(pal);
    let x = attr_rect.left() + ox;
    let y = attr_rect.top() + oy;
    let w = attr_rect.width();
    let h = attr_rect.height();
    let col0 = metrics.col_widths[0];
    let row_h = metrics.row_height;
    let border_hex = theme::to_hex(colors.border);
    let text_hex = theme::to_hex(colors.text);
    for (i, (name, value)) in rows.iter().enumerate() {
        let top = y + i as f32 * row_h;
        let bg = theme::to_hex(if i % 2 == 0 {
            colors.cell
        } else {
            colors.cell_alt
        });
        out.push_str(&format!(
            "<rect x=\"{x:.1}\" y=\"{top:.1}\" width=\"{w:.1}\" height=\"{row_h:.1}\" fill=\"{bg}\"/>\n"
        ));
        out.push_str(&format!(
            "<line x1=\"{:.1}\" y1=\"{top:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{border_hex}\" stroke-width=\"1\"/>\n",
            x + col0,
            x + col0,
            top + row_h
        ));
        out.push_str(&format!(
            "<line x1=\"{x:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{border_hex}\" stroke-width=\"1\"/>\n",
            top + row_h,
            x + w,
            top + row_h
        ));
        let baseline = top + row_h / 2.0 + metrics.font_size * 0.35;
        for (ci, cell) in [(0usize, *name), (1usize, *value)] {
            let cell_x = if ci == 0 { x } else { x + col0 };
            let fitted =
                crate::attributes::fit_cell_text(cell, metrics.font_size, metrics.col_widths[ci]);
            if fitted.is_empty() {
                continue;
            }
            out.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{baseline:.1}\" font-size=\"{:.1}\" fill=\"{text_hex}\" text-anchor=\"start\">{}</text>\n",
                cell_x + crate::attributes::ATTR_CELL_PAD_X,
                metrics.font_size,
                esc_xml(&fitted)
            ));
        }
    }
    out.push_str(&format!(
        "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"none\" stroke=\"{border_hex}\" stroke-width=\"1\"/>\n"
    ));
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

// ---------------------------------------------------------------------------
// T56 高清位图：离屏整图 PNG / JPEG
// ---------------------------------------------------------------------------

/// 位图文件格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitmapFormat {
    Png,
    Jpeg,
}

/// 位图输出尺寸控制：倍率，或指定输出宽度/高度（另一维按比例取整）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BitmapSize {
    /// 倍率：1.0 表示一个逻辑点对应 1 像素
    Scale(f32),
    /// 指定输出宽度（像素）
    Width(u32),
    /// 指定输出高度（像素）
    Height(u32),
}

/// 位图导出选项（T56）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BitmapOptions {
    pub size: BitmapSize,
    /// 透明背景（仅 PNG 生效；JPEG 不支持透明，导出时按白色合成）
    pub transparent: bool,
}

impl Default for BitmapOptions {
    fn default() -> Self {
        Self {
            size: BitmapSize::Scale(2.0),
            transparent: false,
        }
    }
}

/// 位图单边最大像素数。
pub const BITMAP_MAX_SIDE: u32 = 16_384;
/// 位图总像素上限（对应约 128 MB 的 RGBA 缓冲）。
pub const BITMAP_MAX_PIXELS: u64 = 32_000_000;
/// 位图倍率上限（避免字体图集与内存失控；egui 字体要求 ppp < 100）。
pub const BITMAP_MAX_SCALE: f32 = 16.0;

/// 离屏渲染结果：RGBA8（非预乘、行优先）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderedBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// 位图导出与打印预览用的逻辑尺寸与几何参数。
#[derive(Clone)]
struct SceneGeometry {
    map_w: f32,
    map_h: f32,
    total_w: f32,
    total_h: f32,
    ox: f32,
    oy: f32,
    /// 备注附录相对场景原点的平移（普通导出为 0；T59 分页预览时随页平移）。
    appendix_ox: f32,
    appendix_oy: f32,
    notes_rows: Vec<NoteRow>,
}

fn scene_geometry(map: &MindMap, layout: &Layout, include_notes: bool) -> SceneGeometry {
    const PAD: f32 = 40.0;
    let b = layout.bounds;
    let map_w = (b.width() + PAD * 2.0).max(1.0);
    let map_h = (b.height() + PAD * 2.0).max(1.0);
    let ox = PAD - b.left();
    let oy = PAD - b.top();
    let entries = if include_notes {
        note_entries(map, layout)
    } else {
        Vec::new()
    };
    let notes_rows = if entries.is_empty() {
        Vec::new()
    } else {
        let wrap_w = (map_w - NOTES_PAD * 2.0).max(160.0);
        build_note_rows(&entries, wrap_w)
    };
    let added = if notes_rows.is_empty() {
        0.0
    } else {
        note_rows_added_height(&notes_rows)
    };
    SceneGeometry {
        map_w,
        map_h,
        total_w: map_w,
        total_h: map_h + added,
        ox,
        oy,
        appendix_ox: 0.0,
        appendix_oy: 0.0,
        notes_rows,
    }
}

/// 构造离屏 egui 的输入：固定逻辑屏幕矩形与像素倍率（不读取窗口尺寸）。
fn export_raw_input(screen: egui::Rect, pixels_per_point: f32) -> egui::RawInput {
    let mut input = egui::RawInput {
        screen_rect: Some(screen),
        // 字体图集允许的最大边长（高倍率导出时容纳更多字形）
        max_texture_side: Some(8192),
        ..Default::default()
    };
    if let Some(vp) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
        vp.native_pixels_per_point = Some(pixels_per_point);
    }
    input
}

/// 把缓冲区中的预乘像素与顶点色/纹理色按 sRGB 空间做一次 over 混合。
fn blend_pixel(buffer: &mut [u8], i: usize, src: [f32; 4]) {
    let sa = src[3].clamp(0.0, 1.0);
    if sa <= 0.0 {
        return;
    }
    let inv = 1.0 - sa;
    for k in 0..4 {
        let dst = buffer[i + k] as f32 / 255.0;
        buffer[i + k] = ((src[k] + dst * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

/// 把预乘 RGBA 缓冲原地还原为非预乘 RGBA（PNG/JPEG 编码使用）。
fn unpremultiply_rgba(buffer: &mut [u8]) {
    for px in buffer.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            let inv = 255.0 / a as f32;
            for channel in px.iter_mut().take(3) {
                *channel = (*channel as f32 * inv).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// 预乘 sRGBA 纹理（行优先）。
struct TexImage {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
}

impl TexImage {
    fn from_font_image(image: &egui::FontImage) -> Self {
        let [width, height] = image.size;
        let mut pixels = Vec::with_capacity(width * height);
        for c in image.srgba_pixels(None) {
            pixels.push(c.to_array());
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    /// 双线性采样（UV 为 0..1 归一化坐标），返回预乘 RGBA（0..1）。
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        if self.width == 0 || self.height == 0 {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let x = (u * self.width as f32 - 0.5).clamp(0.0, (self.width - 1) as f32);
        let y = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let p00 = self.pixels[y0 * self.width + x0];
        let p10 = self.pixels[y0 * self.width + x1];
        let p01 = self.pixels[y1 * self.width + x0];
        let p11 = self.pixels[y1 * self.width + x1];
        let mut out = [0.0f32; 4];
        for (k, out_k) in out.iter_mut().enumerate() {
            let top = p00[k] as f32 * (1.0 - fx) + p10[k] as f32 * fx;
            let bottom = p01[k] as f32 * (1.0 - fx) + p11[k] as f32 * fx;
            *out_k = (top * (1.0 - fy) + bottom * fy) / 255.0;
        }
        out
    }
}

fn apply_texture_delta(
    textures: &mut HashMap<egui::TextureId, TexImage>,
    id: egui::TextureId,
    image: &egui::ColorImage,
    pos: Option<[usize; 2]>,
) {
    let [w, h] = image.size;
    match pos {
        None => {
            let pixels = image.pixels.iter().map(|c| c.to_array()).collect();
            textures.insert(
                id,
                TexImage {
                    width: w,
                    height: h,
                    pixels,
                },
            );
        }
        Some([px, py]) => {
            if let Some(tex) = textures.get_mut(&id) {
                if px + w <= tex.width && py + h <= tex.height {
                    for row in 0..h {
                        for col in 0..w {
                            tex.pixels[(py + row) * tex.width + (px + col)] =
                                image.pixels[row * w + col].to_array();
                        }
                    }
                }
            }
        }
    }
}

/// 边的隐式方程：正值表示 p 位于有向边 a→b 的“内侧”。
fn edge_fn(a: egui::Pos2, b: egui::Pos2, p: egui::Pos2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

/// 像素中心恰好落在三角形边上时的“左上边”规则：只由一个三角形绘制共享边，避免重复混合。
fn is_top_left(a: egui::Pos2, b: egui::Pos2) -> bool {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    dy < 0.0 || (dy == 0.0 && dx > 0.0)
}

/// 用软件光栅化绘制一个 egui 网格（三角形），不依赖 GPU 或窗口。
#[allow(clippy::too_many_arguments)]
fn rasterize_mesh(
    mesh: &egui::epaint::Mesh,
    clip_rect: egui::Rect,
    ppp: f32,
    tex: Option<&TexImage>,
    buffer: &mut [u8],
    width: usize,
    height: usize,
) {
    let clip_x0 = (clip_rect.min.x * ppp).floor().max(0.0) as i64;
    let clip_y0 = (clip_rect.min.y * ppp).floor().max(0.0) as i64;
    let clip_x1 = (clip_rect.max.x * ppp).ceil().min(width as f32) as i64;
    let clip_y1 = (clip_rect.max.y * ppp).ceil().min(height as f32) as i64;
    if clip_x1 <= clip_x0 || clip_y1 <= clip_y0 {
        return;
    }
    let vertices = &mesh.vertices;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= vertices.len() || i1 >= vertices.len() || i2 >= vertices.len() {
            continue;
        }
        let mut p = [
            egui::pos2(vertices[i0].pos.x * ppp, vertices[i0].pos.y * ppp),
            egui::pos2(vertices[i1].pos.x * ppp, vertices[i1].pos.y * ppp),
            egui::pos2(vertices[i2].pos.x * ppp, vertices[i2].pos.y * ppp),
        ];
        let mut col = [
            vertices[i0].color.to_array(),
            vertices[i1].color.to_array(),
            vertices[i2].color.to_array(),
        ];
        let mut uv = [vertices[i0].uv, vertices[i1].uv, vertices[i2].uv];
        let mut area = edge_fn(p[0], p[1], p[2]);
        if !area.is_finite() || area.abs() < 1e-9 {
            continue;
        }
        if area < 0.0 {
            p.swap(1, 2);
            col.swap(1, 2);
            uv.swap(1, 2);
            area = -area;
        }
        let min_x = (p[0].x.min(p[1].x).min(p[2].x).floor() as i64).max(clip_x0);
        let max_x = (p[0].x.max(p[1].x).max(p[2].x).ceil() as i64).min(clip_x1);
        let min_y = (p[0].y.min(p[1].y).min(p[2].y).floor() as i64).max(clip_y0);
        let max_y = (p[0].y.max(p[1].y).max(p[2].y).ceil() as i64).min(clip_y1);
        if min_x >= max_x || min_y >= max_y {
            continue;
        }
        let tl = [
            is_top_left(p[0], p[1]),
            is_top_left(p[1], p[2]),
            is_top_left(p[2], p[0]),
        ];
        for py in min_y..max_y {
            let fy = py as f32 + 0.5;
            for px in min_x..max_x {
                let q = egui::pos2(px as f32 + 0.5, fy);
                let e0 = edge_fn(p[0], p[1], q);
                let e1 = edge_fn(p[1], p[2], q);
                let e2 = edge_fn(p[2], p[0], q);
                if e0 < 0.0 || (e0 == 0.0 && !tl[0]) {
                    continue;
                }
                if e1 < 0.0 || (e1 == 0.0 && !tl[1]) {
                    continue;
                }
                if e2 < 0.0 || (e2 == 0.0 && !tl[2]) {
                    continue;
                }
                let l0 = e1 / area;
                let l1 = e2 / area;
                let l2 = e0 / area;
                let mut src = [0.0f32; 4];
                for k in 0..4 {
                    src[k] =
                        (col[0][k] as f32 * l0 + col[1][k] as f32 * l1 + col[2][k] as f32 * l2)
                            / 255.0;
                }
                if let Some(t) = tex {
                    let u = uv[0].x * l0 + uv[1].x * l1 + uv[2].x * l2;
                    let v = uv[0].y * l0 + uv[1].y * l1 + uv[2].y * l2;
                    let s = t.sample(u, v);
                    for k in 0..4 {
                        src[k] *= s[k];
                    }
                }
                blend_pixel(buffer, (py as usize * width + px as usize) * 4, src);
            }
        }
    }
}

/// 把 egui 的裁剪图元整体光栅化到 RGBA8 缓冲（初始内容为白色或透明，见调用方）。
fn rasterize_primitives(
    primitives: &[egui::ClippedPrimitive],
    ppp: f32,
    textures: &HashMap<egui::TextureId, TexImage>,
    buffer: &mut [u8],
    width: usize,
    height: usize,
) {
    for cp in primitives {
        match &cp.primitive {
            egui::epaint::Primitive::Mesh(mesh) => {
                rasterize_mesh(
                    mesh,
                    cp.clip_rect,
                    ppp,
                    textures.get(&mesh.texture_id),
                    buffer,
                    width,
                    height,
                );
            }
            // 离屏导出不使用自定义绘制回调（3D/外部渲染器），忽略即可
            egui::epaint::Primitive::Callback(_) => {}
        }
    }
}

/// 三次贝塞尔虚线（T39 箭头曲线；与画布同样的 24 段间隔虚线节拍）。
fn paint_export_cubic_dashed(
    painter: &egui::Painter,
    p0: egui::Pos2,
    c1: egui::Pos2,
    c2: egui::Pos2,
    p3: egui::Pos2,
    stroke: egui::Stroke,
) {
    const N: usize = 24;
    let mut prev = p0;
    for i in 1..=N {
        let t = i as f32 / N as f32;
        let u = 1.0 - t;
        let cur = egui::pos2(
            u * u * u * p0.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * p3.x,
            u * u * u * p0.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * p3.y,
        );
        if i % 2 == 1 {
            painter.line_segment([prev, cur], stroke);
        }
        prev = cur;
    }
}

/// 直线虚线（T39 `SHAPE="LINE"` 的位图导出版本）。
fn paint_export_line_dashed(
    painter: &egui::Painter,
    p0: egui::Pos2,
    p3: egui::Pos2,
    stroke: egui::Stroke,
) {
    const N: usize = 24;
    for i in (0..N).step_by(2) {
        let t0 = i as f32 / N as f32;
        let t1 = (i + 1) as f32 / N as f32;
        painter.line_segment(
            [
                egui::pos2(p0.x + (p3.x - p0.x) * t0, p0.y + (p3.y - p0.y) * t0),
                egui::pos2(p0.x + (p3.x - p0.x) * t1, p0.y + (p3.y - p0.y) * t1),
            ],
            stroke,
        );
    }
}

/// 位图导出的实心三角箭头（T39；起点/终点共用）。
fn paint_export_arrowhead(
    painter: &egui::Painter,
    tip: egui::Pos2,
    dir: egui::Vec2,
    color: egui::Color32,
) {
    let len = dir.length();
    let tangent = if len.is_finite() && len > 1e-4 {
        dir / len
    } else {
        egui::vec2(1.0, 0.0)
    };
    let head = 8.0;
    let wing = 4.5;
    let perp = egui::vec2(-tangent.y, tangent.x);
    let back = tip - tangent * head;
    let a1 = back + perp * wing;
    let a2 = back - perp * wing;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, a1, a2],
        color,
        egui::Stroke::NONE,
    ));
}

fn paint_export_badge(
    painter: &egui::Painter,
    center: egui::Pos2,
    r: f32,
    bg: egui::Color32,
    label: &str,
) {
    painter.circle_filled(center, r, bg);
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional((r * 1.4).max(6.0)),
        egui::Color32::WHITE,
    );
}

/// 采样三次贝塞尔曲线为折线（T35 虚线切段用；逻辑坐标）。
fn export_cubic_points(
    p0: egui::Pos2,
    c1: egui::Pos2,
    c2: egui::Pos2,
    p3: egui::Pos2,
    n: usize,
) -> Vec<egui::Pos2> {
    let n = n.max(1);
    let mut pts = Vec::with_capacity(n + 1);
    pts.push(p0);
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        pts.push(egui::pos2(
            u * u * u * p0.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * p3.x,
            u * u * u * p0.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * p3.y,
        ));
    }
    pts
}

/// 按虚线/点线节拍绘制折线（T35；与画布 `dashed_polyline` 同一节拍算法）。
fn paint_export_dashed(
    painter: &egui::Painter,
    points: &[egui::Pos2],
    pattern: &[f32],
    stroke: egui::Stroke,
) {
    for seg in theme::dash_segments(points, pattern) {
        painter.line_segment(seg, stroke);
    }
}

/// 离屏位图云框（T35）：形状/填色/描边与 SVG 导出、画布一致。
fn paint_export_cloud(
    painter: &egui::Painter,
    rect: egui::Rect,
    color: Color32,
    shape: theme::CloudShape,
) {
    let fill = theme::cloud_fill_color(color);
    let stroke = egui::Stroke::new(theme::CLOUD_STROKE_WIDTH, theme::cloud_stroke_color(color));
    match shape {
        theme::CloudShape::Star => {
            let pts =
                theme::star_points(rect.center(), rect.width() / 2.0, rect.height() / 2.0, 10);
            // 星形为非凸多边形：填充拆成以中心为顶点的凸三角形，描边单独闭合绘制
            for i in 0..pts.len() {
                let a = pts[i];
                let b = pts[(i + 1) % pts.len()];
                painter.add(egui::Shape::convex_polygon(
                    vec![rect.center(), a, b],
                    fill,
                    egui::Stroke::NONE,
                ));
            }
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        other => {
            let radius = match other {
                theme::CloudShape::RoundRect => 8.0,
                theme::CloudShape::Rect => 2.0,
                _ => 14.0,
            };
            painter.rect_filled(rect, radius, fill);
            painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
        }
    }
}

/// 画树边（T35/T34：与 SVG 导出/画布相同的端点、形状、虚线、线宽与隐藏规则，配色跟随导图主题）。
fn paint_export_edges(
    painter: &egui::Painter,
    map: &MindMap,
    layout: &Layout,
    style: &LayoutStyle,
    ox: f32,
    oy: f32,
) {
    fn walk(
        painter: &egui::Painter,
        node: &Node,
        layout: &Layout,
        pal: &theme::MapPalette,
        ox: f32,
        oy: f32,
    ) {
        let Some(nb) = layout.boxes.get(&node.id) else {
            return;
        };
        for c in &node.children {
            let Some(cb) = layout.boxes.get(&c.id) else {
                continue;
            };
            let shape = theme::edge_shape(c);
            if shape == theme::EdgeShape::Hidden {
                continue;
            }
            let (p1, p2) = if cb.side == Side::Left {
                (
                    egui::pos2(nb.rect.left() + ox, nb.rect.center().y + oy),
                    egui::pos2(cb.rect.right() + ox, cb.rect.center().y + oy),
                )
            } else {
                (
                    egui::pos2(nb.rect.right() + ox, nb.rect.center().y + oy),
                    egui::pos2(cb.rect.left() + ox, cb.rect.center().y + oy),
                )
            };
            let width = theme::edge_width_for(c);
            let stroke = egui::Stroke::new(width, theme::edge_color_for_palette(c, cb.branch, pal));
            let pattern = theme::edge_dash(c).pattern();
            let mid = (p2.x - p1.x).abs() * 0.5;
            let s = if cb.side == Side::Left { -1.0 } else { 1.0 };
            let c1 = egui::pos2(p1.x + s * mid, p1.y);
            let c2 = egui::pos2(p2.x - s * mid, p2.y);
            if pattern.is_empty() {
                match shape {
                    theme::EdgeShape::Straight => {
                        painter.line_segment([p1, p2], stroke);
                    }
                    theme::EdgeShape::Elbow => {
                        let mx = (p1.x + p2.x) / 2.0;
                        painter.add(egui::Shape::line(
                            vec![p1, egui::pos2(mx, p1.y), egui::pos2(mx, p2.y), p2],
                            stroke,
                        ));
                    }
                    _ => {
                        painter.add(egui::Shape::CubicBezier(
                            egui::epaint::CubicBezierShape::from_points_stroke(
                                [p1, c1, c2, p2],
                                false,
                                egui::Color32::TRANSPARENT,
                                stroke,
                            ),
                        ));
                    }
                }
            } else {
                let pts: Vec<egui::Pos2> = match shape {
                    theme::EdgeShape::Straight => vec![p1, p2],
                    theme::EdgeShape::Elbow => {
                        let mx = (p1.x + p2.x) / 2.0;
                        vec![p1, egui::pos2(mx, p1.y), egui::pos2(mx, p2.y), p2]
                    }
                    _ => export_cubic_points(p1, c1, c2, p2, 48),
                };
                paint_export_dashed(painter, &pts, pattern, stroke);
            }
        }
        for c in &node.children {
            if layout.boxes.contains_key(&c.id) {
                walk(painter, c, layout, pal, ox, oy);
            }
        }
    }
    walk(painter, &map.root, layout, &style.map_palette(), ox, oy);
}

/// 画箭头链接（`<arrowlink>`）。
fn paint_export_arrowlinks(
    painter: &egui::Painter,
    map: &MindMap,
    layout: &Layout,
    ox: f32,
    oy: f32,
) {
    map.for_each(|node| {
        if node.arrowlinks.is_empty() {
            return;
        }
        let Some(src) = layout.boxes.get(&node.id) else {
            return;
        };
        for a in &node.arrowlinks {
            let Some(dst) = a.target.and_then(|t| layout.boxes.get(&t)) else {
                continue;
            };
            let p1 = egui::pos2(src.rect.center().x + ox, src.rect.center().y + oy);
            let p2 = egui::pos2(dst.rect.center().x + ox, dst.rect.center().y + oy);
            // T39：与画布/SVG 共用曲线计算，保持形状、方向、控制点与倾斜外观一致。
            let c = crate::model::arrow_curve_points(a, (p1.x, p1.y), (p2.x, p2.y), 1.0);
            let c1 = egui::pos2(c.c1.0, c.c1.1);
            let c2 = egui::pos2(c.c2.0, c.c2.1);
            let p0 = egui::pos2(c.p0.0, c.p0.1);
            let p3 = egui::pos2(c.p3.0, c.p3.1);
            let color = a
                .color
                .as_deref()
                .and_then(theme::parse_hex)
                .unwrap_or(theme::DEFAULT_ARROW);
            let stroke = egui::Stroke::new(1.5_f32, theme::with_alpha(color, 210));
            if c.cubic {
                paint_export_cubic_dashed(painter, p0, c1, c2, p3, stroke);
            } else {
                paint_export_line_dashed(painter, p0, p3, stroke);
            }
            let (end_dir, start_dir) = if c.cubic {
                (p3 - c2, p0 - c1)
            } else {
                (p3 - p0, p0 - p3)
            };
            if a.end_arrow_visible() {
                paint_export_arrowhead(painter, p3, end_dir, color);
            }
            if a.start_arrow_visible() {
                paint_export_arrowhead(painter, p0, start_dir, color);
            }
        }
    });
}

/// 画单个节点（与画布/ SVG 一致的浅色外观：云框、主体、图标、文字/富文本、徽标、折叠标记）。
#[allow(clippy::too_many_arguments)]
fn paint_export_node(
    ctx: &egui::Context,
    painter: &egui::Painter,
    node: &Node,
    nb: &crate::layout::NodeBox,
    style: &LayoutStyle,
    registry: &crate::model::AttributeRegistry,
    base_dir: Option<&Path>,
    ox: f32,
    oy: f32,
) {
    let r = nb.rect;
    let rect = egui::Rect::from_min_max(
        egui::pos2(r.left() + ox, r.top() + oy),
        egui::pos2(r.right() + ox, r.bottom() + oy),
    );
    // T34：位图导出配色跟随导图主题。
    let pal = style.map_palette();
    let vis = theme::node_visual_with_palette(node, nb.branch, nb.depth, &pal);
    let (pad_x, _pad_y) = style.node_pad(node);
    let wrap_w = style.node_wrap_width(node);

    // 云框（T35：形状/填色/描边与 SVG、画布一致，在节点下层）
    if let Some(cloud_raw) = node.cloud.as_deref() {
        paint_export_cloud(
            painter,
            rect.expand(6.0),
            theme::cloud_color(cloud_raw),
            theme::cloud_shape(node),
        );
    }

    // 节点主体（T32：默认圆角 / 气泡胶囊 / 叉形下划线；T35：边框颜色、宽度、线型）
    let border_stroke = egui::Stroke::new(vis.border.width, vis.border.color);
    let border_pattern = vis.border_dash.pattern();
    match vis.shape {
        theme::NodeShape::Fork => {
            let by = rect.bottom() - 0.5;
            let p1 = egui::pos2(rect.left() + 2.0, by);
            let p2 = egui::pos2(rect.right() - 2.0, by);
            if border_pattern.is_empty() {
                painter.line_segment([p1, p2], border_stroke);
            } else {
                paint_export_dashed(painter, &[p1, p2], border_pattern, border_stroke);
            }
        }
        _ => {
            let radius = match vis.shape {
                theme::NodeShape::Bubble => (rect.height() * 0.5).max(2.0),
                _ => 6.0,
            };
            painter.rect_filled(rect, radius, vis.fill);
            if border_pattern.is_empty() {
                painter.rect_stroke(rect, radius, border_stroke, egui::StrokeKind::Inside);
            } else {
                let pts = theme::rounded_rect_points(rect, radius, 4);
                paint_export_dashed(painter, &pts, border_pattern, border_stroke);
            }
        }
    }

    // 图标（统一位于节点左侧，使用节点内边距）
    for (i, icon) in node.icons.iter().enumerate() {
        let cx = rect.left() + pad_x + i as f32 * style.icon_w + 7.0;
        crate::icons::paint_node_icon(
            ctx,
            painter,
            egui::pos2(cx, rect.center().y),
            14.0,
            icon,
            base_dir,
        );
    }

    // 文字：按节点折行宽度与字体族/粗体规则绘制；统一位于图标右侧
    let font_size = style.node_font_size(node, nb.depth);
    let icon_gap = if node.icons.is_empty() { 0.0 } else { 3.0 };
    let icons_w = style.icons_width(node.icons.len()) + icon_gap;
    let left = rect.left() + pad_x + icons_w;
    if let Some(html) = node.rich_html.as_deref() {
        if !html.trim().is_empty() {
            let doc = crate::rich::parse_html(html);
            let wrap_width = wrap_w;
            let h = crate::rich::measure_doc(ctx, &doc, font_size, wrap_width, base_dir, 1.0).y;
            let top = rect.center().y - h / 2.0;
            crate::rich::paint_doc(
                ctx,
                painter,
                &doc,
                egui::pos2(left, top),
                font_size,
                wrap_width,
                vis.text,
                base_dir,
                1.0,
            );
        }
    } else {
        let font =
            crate::text::node_font_id(font_size, node, crate::text::node_is_bold(node, nb.depth));
        let wrap = wrap_w.unwrap_or(f32::INFINITY);
        let galley = painter.layout(node.text.clone(), font, vis.text, wrap);
        let pos = egui::pos2(left, rect.center().y - galley.size().y / 2.0);
        painter.galley(pos, galley, vis.text);
    }

    // 右侧备注 / 链接状态徽标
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
    let mut bx = rect.right() - (pad_x + 5.0);
    if has_link {
        paint_export_badge(
            painter,
            egui::pos2(bx, rect.center().y),
            5.0,
            theme::LINK_BADGE,
            "L",
        );
        bx -= 13.0;
    }
    if has_note {
        paint_export_badge(
            painter,
            egui::pos2(bx, rect.center().y),
            5.0,
            theme::NOTE_BADGE,
            "N",
        );
    }

    // 折叠标记（统一选项导出会把折叠标记清除，这里保留以兼容直接传入含折叠布局的调用）
    if nb.hidden_children > 0 {
        let c = if nb.side == Side::Left {
            egui::pos2(rect.left() - 9.0, rect.center().y)
        } else {
            egui::pos2(rect.right() + 9.0, rect.center().y)
        };
        painter.circle_filled(c, 8.0, egui::Color32::WHITE);
        painter.circle_stroke(
            c,
            8.0,
            egui::Stroke::new(1.2_f32, pal.branch_color(nb.branch)),
        );
        painter.text(
            c,
            egui::Align2::CENTER_CENTER,
            nb.hidden_children.to_string(),
            egui::FontId::proportional(9.0),
            pal.branch_color(nb.branch),
        );
    }

    // N-03：节点下方属性表（与画布/SVG/PDF 共用排版与配色）
    if let Some(attr_rect) = nb.attr_rect {
        paint_export_attribute_table(painter, node, attr_rect, registry, ox, oy, &pal);
    }
}

/// 在离屏 Painter 上绘制节点属性表（N-03 位图导出，与画布/SVG/PDF 一致）。
#[allow(clippy::too_many_arguments)]
fn paint_export_attribute_table(
    painter: &egui::Painter,
    node: &Node,
    attr_rect: Rect,
    registry: &crate::model::AttributeRegistry,
    ox: f32,
    oy: f32,
    pal: &theme::MapPalette,
) {
    let Some(metrics) = crate::attributes::table_metrics(node, registry) else {
        return;
    };
    let rows = crate::attributes::visible_attributes(node, registry);
    let colors = crate::attributes::table_colors(pal);
    let rect = Rect::from_min_max(
        egui::pos2(attr_rect.left() + ox, attr_rect.top() + oy),
        egui::pos2(attr_rect.right() + ox, attr_rect.bottom() + oy),
    );
    let row_h = metrics.row_height;
    let col0 = metrics.col_widths[0];
    let border = egui::Stroke::new(1.0_f32, colors.border);
    for (i, (name, value)) in rows.iter().enumerate() {
        let top = rect.top() + i as f32 * row_h;
        let row_rect = egui::Rect::from_min_max(
            egui::pos2(rect.left(), top),
            egui::pos2(rect.right(), top + row_h),
        );
        painter.rect_filled(
            row_rect,
            0.0,
            if i % 2 == 0 {
                colors.cell
            } else {
                colors.cell_alt
            },
        );
        let x_sep = rect.left() + col0;
        painter.line_segment(
            [egui::pos2(x_sep, top), egui::pos2(x_sep, row_rect.bottom())],
            border,
        );
        painter.line_segment(
            [
                egui::pos2(rect.left(), row_rect.bottom()),
                egui::pos2(rect.right(), row_rect.bottom()),
            ],
            border,
        );
        for (ci, text) in [(0usize, *name), (1usize, *value)] {
            let cell_left = if ci == 0 { rect.left() } else { x_sep };
            let cell_rect = egui::Rect::from_min_max(
                egui::pos2(cell_left, top),
                egui::pos2(cell_left + metrics.col_widths[ci], row_rect.bottom()),
            );
            let fitted =
                crate::attributes::fit_cell_text(text, metrics.font_size, metrics.col_widths[ci]);
            if fitted.is_empty() {
                continue;
            }
            let galley = painter.layout_no_wrap(
                fitted,
                egui::FontId::proportional(metrics.font_size),
                colors.text,
            );
            let pos = egui::pos2(
                cell_left + crate::attributes::ATTR_CELL_PAD_X,
                row_rect.center().y - galley.size().y / 2.0,
            );
            painter
                .with_clip_rect(cell_rect.shrink(1.0))
                .galley(pos, galley, colors.text);
        }
    }
    painter.rect_stroke(rect, 0.0, border, egui::StrokeKind::Inside);
}

/// 画备注附录（标题、分隔线与全部条目；行模型与 SVG 附录共用）。
///
/// `ox`/`oy` 为附录相对场景原点的平移：普通导出为 0，T59 分页预览按页源矩形原点平移。
fn paint_export_notes_appendix(
    painter: &egui::Painter,
    rows: &[NoteRow],
    map_w: f32,
    top: f32,
    ox: f32,
    oy: f32,
) {
    let sep = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0xcb, 0xd5, 0xe1));
    painter.line_segment(
        [
            egui::pos2(NOTES_PAD + ox, top + oy),
            egui::pos2((map_w - NOTES_PAD).max(NOTES_PAD) + ox, top + oy),
        ],
        sep,
    );
    painter.text(
        egui::pos2(NOTES_PAD + ox, top + 4.0 + oy),
        egui::Align2::LEFT_TOP,
        "备注",
        egui::FontId::proportional(14.0),
        egui::Color32::from_rgb(0x33, 0x41, 0x55),
    );
    let mut y = top + 4.0 + NOTES_TITLE_H + oy;
    for row in rows {
        match row {
            NoteRow::Path(text) => {
                painter.text(
                    egui::pos2(NOTES_PAD + ox, y),
                    egui::Align2::LEFT_TOP,
                    text.as_str(),
                    egui::FontId::proportional(NOTES_PATH_FS),
                    egui::Color32::from_rgb(0x64, 0x74, 0x8b),
                );
                y += NOTES_PATH_LH;
            }
            NoteRow::Note(text) => {
                painter.text(
                    egui::pos2(NOTES_PAD + ox, y),
                    egui::Align2::LEFT_TOP,
                    text.as_str(),
                    egui::FontId::proportional(NOTES_NOTE_FS),
                    egui::Color32::from_rgb(0x1f, 0x29, 0x37),
                );
                y += NOTES_NOTE_LH;
            }
            NoteRow::Blank => y += NOTES_GAP,
        }
    }
}

/// 在离屏 Painter 上绘制整张导图（树边 → 节点 → 箭头链接 → 备注附录）。
#[allow(clippy::too_many_arguments)]
fn paint_export_scene(
    ctx: &egui::Context,
    painter: &egui::Painter,
    map: &MindMap,
    layout: &Layout,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    geo: &SceneGeometry,
) {
    paint_export_edges(painter, map, layout, style, geo.ox, geo.oy);
    map.for_each(|node| {
        if let Some(nb) = layout.boxes.get(&node.id) {
            paint_export_node(
                ctx,
                painter,
                node,
                nb,
                style,
                &map.attribute_registry,
                base_dir,
                geo.ox,
                geo.oy,
            );
        }
    });
    paint_export_arrowlinks(painter, map, layout, geo.ox, geo.oy);
    if !geo.notes_rows.is_empty() {
        paint_export_notes_appendix(
            painter,
            &geo.notes_rows,
            geo.map_w,
            geo.map_h,
            geo.appendix_ox,
            geo.appendix_oy,
        );
    }
}

/// 尺寸超限时的错误：按当前内容比例给出可行的像素尺寸与倍率上限。
fn bitmap_size_error(geo: &SceneGeometry, requested_scale: f32) -> anyhow::Error {
    let lw = geo.total_w.max(1.0) as f64;
    let lh = geo.total_h.max(1.0) as f64;
    let max_scale = (BITMAP_MAX_SCALE as f64)
        .min(BITMAP_MAX_SIDE as f64 / lw)
        .min(BITMAP_MAX_SIDE as f64 / lh)
        .min(((BITMAP_MAX_PIXELS as f64) / (lw * lh)).sqrt());
    let feasible_w = ((lw * max_scale).floor() as u32).max(1);
    let feasible_h = ((lh * max_scale).floor() as u32).max(1);
    let requested_w = (lw * requested_scale as f64).round().max(1.0) as u64;
    let requested_h = (lh * requested_scale as f64).round().max(1.0) as u64;
    anyhow!(
        "导出尺寸过大：请求约 {requested_w}×{requested_h} 像素（倍率 {requested_scale:.3}），上限为单边 {BITMAP_MAX_SIDE} 像素、总计 {} 万像素、倍率 {BITMAP_MAX_SCALE}；当前内容比例下的可行尺寸约 {feasible_w}×{feasible_h} 像素（倍率不超过 {max_scale:.3}）",
        BITMAP_MAX_PIXELS / 10_000
    )
}

/// 按导出范围选项离屏渲染整张位图（不依赖窗口大小与当前视图），返回 RGBA8 像素。
///
/// - 画布只由地图/布局决定：使用固定尺寸的离屏 egui 上下文按目标倍率测量与绘制，与窗口尺寸无关；
/// - 超出 [`BITMAP_MAX_SIDE`] / [`BITMAP_MAX_PIXELS`] / [`BITMAP_MAX_SCALE`] 时返回错误，
///   错误信息给出当前内容比例下的可行像素尺寸与倍率上限；
/// - `transparent` 为 true 时背景透明（RGBA 保留 alpha；JPEG 编码时按白色合成）。
pub fn render_export_bitmap(
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    options: &ExportOptions,
    bitmap: &BitmapOptions,
) -> Result<RenderedBitmap> {
    match bitmap.size {
        BitmapSize::Scale(s) if !s.is_finite() || s <= 0.0 => {
            anyhow::bail!("导出倍率必须是大于 0 的有限数值");
        }
        BitmapSize::Width(0) => anyhow::bail!("导出像素宽度必须大于 0"),
        BitmapSize::Height(0) => anyhow::bail!("导出像素高度必须大于 0"),
        _ => {}
    }
    let derived = derive_export_map(map, options)?;
    let tiny = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1.0, 1.0));
    let ctx = egui::Context::default();
    ctx.set_visuals(egui::Visuals::light());
    crate::text::install_fonts(&ctx);

    // 在指定倍率下端一帧并测量布局（字体按该倍率栅格化，文字与节点框一致）
    let run_and_layout = |ppp: f32| -> Result<(Layout, SceneGeometry)> {
        let _ = ctx.run(export_raw_input(tiny, ppp), |_| {});
        let lay = layout_for_export(&ctx, &derived, style, base_dir);
        if !lay.bounds.is_finite() || lay.bounds.width() <= 0.0 {
            anyhow::bail!("没有可导出的内容");
        }
        let geo = scene_geometry(
            &derived,
            &lay,
            options.include_notes && options.notes_appendix,
        );
        Ok((lay, geo))
    };

    // 先以倍率 1 估计逻辑尺寸
    let mut lay;
    let mut geo;
    {
        let (l, g) = run_and_layout(1.0)?;
        lay = l;
        geo = g;
    }
    let mut target = match bitmap.size {
        BitmapSize::Scale(s) => s,
        BitmapSize::Width(w) => w as f32 / geo.total_w.max(1.0),
        BitmapSize::Height(h) => h as f32 / geo.total_h.max(1.0),
    };
    if !target.is_finite() || target <= 0.0 {
        anyhow::bail!("无法计算导出尺寸：地图尺寸异常");
    }
    // 宽度/高度模式迭代到“目标像素 = 该倍率下逻辑尺寸 × 倍率”，通常 2 次内收敛
    let mut used = 1.0f32;
    for _ in 0..6 {
        if target > BITMAP_MAX_SCALE * 1.001 {
            return Err(bitmap_size_error(&geo, target));
        }
        used = target;
        let (l, g) = run_and_layout(used)?;
        lay = l;
        geo = g;
        if matches!(bitmap.size, BitmapSize::Scale(_)) {
            break;
        }
        let next = match bitmap.size {
            BitmapSize::Width(w) => w as f32 / geo.total_w.max(1.0),
            BitmapSize::Height(h) => h as f32 / geo.total_h.max(1.0),
            BitmapSize::Scale(_) => used,
        };
        if (next - used).abs() <= used.abs().max(1.0) * 0.0005 {
            break;
        }
        target = next;
    }
    let effective_scale = match bitmap.size {
        BitmapSize::Scale(s) => s,
        BitmapSize::Width(w) => w as f32 / geo.total_w.max(1.0),
        BitmapSize::Height(h) => h as f32 / geo.total_h.max(1.0),
    };
    if effective_scale > BITMAP_MAX_SCALE * 1.001 {
        return Err(bitmap_size_error(&geo, effective_scale));
    }
    let out_w_f = match bitmap.size {
        BitmapSize::Width(w) => w as f64,
        _ => geo.total_w as f64 * used as f64,
    };
    let out_h_f = match bitmap.size {
        BitmapSize::Height(h) => h as f64,
        _ => geo.total_h as f64 * used as f64,
    };
    let out_w = out_w_f.round().max(1.0).min(u32::MAX as f64) as u32;
    let out_h = out_h_f.round().max(1.0).min(u32::MAX as f64) as u32;
    if out_w > BITMAP_MAX_SIDE
        || out_h > BITMAP_MAX_SIDE
        || out_w as u64 * out_h as u64 > BITMAP_MAX_PIXELS
    {
        return Err(bitmap_size_error(&geo, effective_scale));
    }

    // 离屏绘制一帧（逻辑坐标 = 输出像素 / 倍率），再自行光栅化
    let screen_w = out_w as f32 / used;
    let screen_h = out_h as f32 / used;
    let input = export_raw_input(
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(screen_w, screen_h)),
        used,
    );
    let output = ctx.run(input, |ctx| {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::new("freemind-export-bitmap"),
        ));
        paint_export_scene(ctx, &painter, &derived, &lay, style, base_dir, &geo);
    });
    let ppp_out = output.pixels_per_point;
    let shapes = output.shapes;
    let textures_delta = output.textures_delta;
    let primitives = ctx.tessellate(shapes, ppp_out);
    // 字体图集使用完整图像（不依赖增量 delta），覆盖默认字体纹理
    let font_image = ctx.fonts(|f| f.image());

    let mut textures: HashMap<egui::TextureId, TexImage> = HashMap::new();
    for (id, delta) in textures_delta.set.into_iter() {
        if let egui::epaint::ImageData::Color(image) = delta.image {
            apply_texture_delta(&mut textures, id, image.as_ref(), delta.pos);
        }
    }
    textures.insert(
        egui::TextureId::default(),
        TexImage::from_font_image(&font_image),
    );

    let (w, h) = (out_w as usize, out_h as usize);
    let mut buffer = vec![0u8; w * h * 4];
    if !bitmap.transparent {
        // 不透明背景：经典主题保持旧版白底；其它导图主题使用主题画布背景。
        let bg = if style.map_theme == theme::MapTheme::Classic {
            egui::Color32::WHITE
        } else {
            style.map_palette().canvas_bg
        };
        if bg == egui::Color32::WHITE {
            buffer.fill(255);
        } else {
            for px in buffer.as_chunks_mut::<4>().0 {
                px[0] = bg.r();
                px[1] = bg.g();
                px[2] = bg.b();
                px[3] = 255;
            }
        }
    }
    rasterize_primitives(&primitives, ppp_out, &textures, &mut buffer, w, h);
    unpremultiply_rgba(&mut buffer);
    Ok(RenderedBitmap {
        width: out_w,
        height: out_h,
        rgba: buffer,
    })
}

/// 编码位图（PNG / JPEG）。JPEG 不支持透明，统一以白色为底合成，质量 90。
pub fn encode_bitmap(bitmap: RenderedBitmap, format: BitmapFormat) -> Result<Vec<u8>> {
    let RenderedBitmap {
        width,
        height,
        rgba,
    } = bitmap;
    if width == 0 || height == 0 {
        anyhow::bail!("位图尺寸不能为 0");
    }
    let mut out = Vec::new();
    match format {
        BitmapFormat::Png => {
            let img = image::RgbaImage::from_raw(width, height, rgba)
                .ok_or_else(|| anyhow!("位图尺寸与像素数据不匹配（{width}×{height}）"))?;
            let mut cursor = std::io::Cursor::new(&mut out);
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut cursor, image::ImageFormat::Png)
                .map_err(|e| anyhow!("编码 PNG 失败：{e}"))?;
        }
        BitmapFormat::Jpeg => {
            let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
            for px in rgba.as_chunks::<4>().0 {
                let a = px[3] as f32 / 255.0;
                for channel in px.iter().take(3) {
                    let v = *channel as f32 * a + 255.0 * (1.0 - a);
                    rgb.push(v.round().clamp(0.0, 255.0) as u8);
                }
            }
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
            encoder
                .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
                .map_err(|e| anyhow!("编码 JPEG 失败：{e}"))?;
        }
    }
    Ok(out)
}

/// 离屏渲染并编码位图（PNG / JPEG），返回文件字节。
pub fn export_bitmap_bytes(
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    options: &ExportOptions,
    bitmap: &BitmapOptions,
    format: BitmapFormat,
) -> Result<Vec<u8>> {
    let rendered = render_export_bitmap(map, style, base_dir, options, bitmap)?;
    encode_bitmap(rendered, format)
}

/// 创建离屏 egui 上下文（安装系统字体并跑过一帧，使字体系统可用），用于无窗口测量/布局。
fn export_measure_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_visuals(egui::Visuals::light());
    crate::text::install_fonts(&ctx);
    // egui 的字体系统要跑过一帧后才可用
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    ctx
}

/// 使用离屏上下文按与界面相同的方式测量文本/富文本并完成布局。
fn layout_for_export(
    ctx: &egui::Context,
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
) -> Layout {
    crate::layout::layout(map, style, |n, font| {
        // T32/T35：节点级折行宽度与字体族/粗体需与界面、SVG 导出保持一致。
        let wrap_w = style.node_wrap_width(n);
        if n.rich_html.is_some() {
            let m = crate::rich::measure_node(ctx, n, font, wrap_w, base_dir);
            if m.y > 0.0 {
                m
            } else {
                crate::text::measure_node_text(ctx, n, font, wrap_w)
            }
        } else {
            crate::text::measure_node_text(ctx, n, font, wrap_w)
        }
    })
}

/// 按导出选项与位图选项，把已解析的地图导出到文件（CLI 与测试使用）。
///
/// `kind` 支持 svg / pdf / opml / md / markdown / html / png / jpeg / jpg；
/// `base_dir` 用于解析富文本中的相对图片路径。只读取 `map`，不修改它。
pub fn export_map_to_file(
    map: &MindMap,
    kind: &str,
    output: &Path,
    base_dir: Option<&Path>,
    options: &ExportOptions,
    bitmap: &BitmapOptions,
) -> Result<()> {
    match kind {
        "opml" => write_text_file(output, &to_opml_with_options(map, options)?),
        "md" | "markdown" => write_text_file(output, &to_markdown_with_options(map, options)?),
        "html" => write_text_file(output, &to_html_with_options(map, options)?),
        "svg" => {
            let style = LayoutStyle::default();
            let content = export_svg_with_options(map, &style, base_dir, options)?;
            write_text_file(output, &content)
        }
        "pdf" => {
            let style = LayoutStyle::default();
            let bytes = export_pdf_with_options(map, &style, base_dir, options)?;
            std::fs::write(output, bytes)
                .map_err(|e| anyhow!("写入 {} 失败：{e}", output.display()))?;
            Ok(())
        }
        "png" | "jpeg" | "jpg" => {
            let style = LayoutStyle::default();
            let format = if kind == "png" {
                BitmapFormat::Png
            } else {
                BitmapFormat::Jpeg
            };
            let bytes = export_bitmap_bytes(map, &style, base_dir, options, bitmap, format)?;
            std::fs::write(output, bytes)
                .map_err(|e| anyhow!("写入 {} 失败：{e}", output.display()))?;
            Ok(())
        }
        other => {
            anyhow::bail!(
                "不支持的导出格式：{other}（可选 svg / pdf / opml / md / html / png / jpeg）"
            )
        }
    }
}

fn write_text_file(output: &Path, content: &str) -> Result<()> {
    std::fs::write(output, content).map_err(|e| anyhow!("写入 {} 失败：{e}", output.display()))?;
    Ok(())
}

/// 解析命令行 `--branch <标识>`：1 开始的先序序号、文件内 ID（如 `ID_123`）或唯一节点标题。
pub fn resolve_branch_spec(map: &MindMap, spec: &str) -> Result<NodeId> {
    let spec = spec.trim();
    if spec.is_empty() {
        anyhow::bail!("分支标识不能为空");
    }
    if let Ok(index) = spec.parse::<usize>() {
        if index >= 1 {
            let mut nth = 0usize;
            let mut found: Option<NodeId> = None;
            map.for_each(|n| {
                nth += 1;
                if nth == index {
                    found = Some(n.id);
                }
            });
            if let Some(id) = found {
                return Ok(id);
            }
            anyhow::bail!(
                "分支序号 {index} 超出范围（共 {} 个节点）",
                map.total_nodes()
            );
        }
    }
    let mut by_file_id = None;
    map.for_each(|n| {
        if n.file_id.as_deref() == Some(spec) {
            by_file_id = Some(n.id);
        }
    });
    if let Some(id) = by_file_id {
        return Ok(id);
    }
    let mut matches = Vec::new();
    map.for_each(|n| {
        if n.text == spec {
            matches.push(n.id);
        }
    });
    match matches.as_slice() {
        [id] => Ok(*id),
        [] => {
            anyhow::bail!("找不到分支：{spec}（可用从 1 开始的先序序号、文件内 ID 或唯一节点标题）")
        }
        _ => anyhow::bail!("标题“{spec}”匹配到多个节点，请改用先序序号或文件内 ID"),
    }
}

/// 无窗口导出（命令行使用）：按默认导出选项（全图、全部展开、含备注）导出。
///
/// 文字测量使用临时创建的离屏 egui 上下文，节点尺寸与 GUI 中的布局一致，不依赖窗口大小。
#[allow(dead_code)] // 保留旧入口：CLI 已改用 export_map_to_file 以支持选项，测试仍覆盖此入口
pub fn export_headless(input: &Path, kind: &str, output: &Path) -> Result<()> {
    let bytes = std::fs::read(input).map_err(|e| anyhow!("读取 {} 失败：{e}", input.display()))?;
    let map = crate::mm::parse(&bytes)?;
    export_map_to_file(
        &map,
        kind,
        output,
        input.parent(),
        &ExportOptions::legacy(),
        &BitmapOptions::default(),
    )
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

// ---------------------------------------------------------------------------
// T59 打印：分页计划、多页 PDF 与真实页预览
// ---------------------------------------------------------------------------

/// 打印场景准备结果：与 T57 相同的离屏布局 + 分页计划（预览与 PDF 共用）。
struct PrintScene {
    ctx: egui::Context,
    derived: MindMap,
    layout: Layout,
    geo: SceneGeometry,
    plan: crate::print::PrintPlan,
}

/// 准备打印场景：按“全图、全部展开、按选项含备注”派生地图，在离屏上下文中测量并布局，
/// 再用与 T57 单页 PDF 相同的场景尺寸计算分页计划。
///
/// 只读取 `map`/`style`，不修改文档；折叠节点会被展开（打印不丢隐藏后代）。
fn prepare_print_scene(
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    options: &crate::print::PrintOptions,
) -> Result<PrintScene> {
    let export_options = ExportOptions {
        scope: ExportScope::Whole,
        fold: ExportFold::Expanded,
        include_notes: options.include_notes,
        notes_appendix: true,
    };
    let derived = derive_export_map(map, &export_options)?;
    let ctx = export_measure_ctx();
    let layout = layout_for_export(&ctx, &derived, style, base_dir);
    if !layout.bounds.is_finite() || layout.bounds.width() <= 0.0 || layout.bounds.height() <= 0.0 {
        anyhow::bail!("导图为空或布局无效，无法打印");
    }
    let geo = scene_geometry(&derived, &layout, options.include_notes);
    let plan = crate::print::plan_pages(geo.total_w, geo.total_h, options)?;
    Ok(PrintScene {
        ctx,
        derived,
        layout,
        geo,
        plan,
    })
}

/// T59：计算当前文档的打印分页计划（预览页数与输出页数都以此为准）。
///
/// 只读取地图与样式；打印固定为全图、全部展开，备注由 `options.include_notes` 控制。
pub(crate) fn print_plan(
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    options: &crate::print::PrintOptions,
) -> Result<crate::print::PrintPlan> {
    Ok(prepare_print_scene(map, style, base_dir, options)?.plan)
}

/// T59：按分页计划生成多页矢量 PDF（`page_indices` 为 0 起始页下标，来自分页计划）。
///
/// 与预览使用同一份页列表与几何，因此“预览页数 = 全量输出页数”；只读文档也可生成。
pub(crate) fn export_print_pdf(
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    options: &crate::print::PrintOptions,
    page_indices: &[usize],
) -> Result<Vec<u8>> {
    let scene = prepare_print_scene(map, style, base_dir, options)?;
    let count = scene.plan.page_count();
    if let Some(bad) = page_indices.iter().find(|&&i| i >= count) {
        anyhow::bail!("页码超出范围：{}（共 {count} 页）", bad + 1);
    }
    crate::export_pdf::export_print_pages_bytes(
        &scene.derived,
        &scene.layout,
        style,
        base_dir,
        &scene.plan,
        page_indices,
        options.include_notes,
    )
}

/// T59：按分页计划渲染每页的真实预览位图（与 PDF 输出同一页列表、同一裁剪与缩放）。
///
/// 返回分页计划与每页 RGBA 位图（页序一致）；位图只依赖文档与打印设置，与窗口大小无关。
/// `width_px` 为单页缩略图的目标像素宽度（按页宽等比缩放高度）。
pub(crate) fn render_print_preview(
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    options: &crate::print::PrintOptions,
    width_px: f32,
) -> Result<(crate::print::PrintPlan, Vec<RenderedBitmap>)> {
    if !width_px.is_finite() || width_px <= 0.0 {
        anyhow::bail!("预览宽度必须大于 0");
    }
    let scene = prepare_print_scene(map, style, base_dir, options)?;
    // 每 pt 对应的预览像素数；所有页共用同一 zoom，缩略图大小随纸张方向变化。
    let zoom = width_px / scene.plan.page_w_pt;
    // 多页共用同一个离屏上下文，纹理（字体图集、自定义图标等）跨页累积。
    let mut textures: HashMap<egui::TextureId, TexImage> = HashMap::new();
    let mut bitmaps = Vec::with_capacity(scene.plan.page_count());
    for page in &scene.plan.pages {
        bitmaps.push(render_print_page(
            &scene,
            style,
            base_dir,
            page,
            zoom,
            &mut textures,
        )?);
    }
    Ok((scene.plan, bitmaps))
}

/// 渲染分页计划中的一页：场景坐标按页平移/缩放后用与 T56 位图相同的光栅化流程输出。
fn render_print_page(
    scene: &PrintScene,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    page: &crate::print::PageSpec,
    zoom: f32,
    textures: &mut HashMap<egui::TextureId, TexImage>,
) -> Result<RenderedBitmap> {
    let scale = page.scale;
    // 逻辑屏幕单位 = 场景单位：ppp = 场景→pt × pt→像素；输出像素 = 页面 pt × zoom。
    let ppp = scale * zoom;
    if !(scale.is_finite() && scale > 0.0 && ppp.is_finite() && ppp > 0.0) {
        anyhow::bail!("打印预览缩放无效");
    }
    let out_w = ((page.page_w_pt * zoom).round().max(1.0) as u64).min(u32::MAX as u64) as u32;
    let out_h = ((page.page_h_pt * zoom).round().max(1.0) as u64).min(u32::MAX as u64) as u32;
    if out_w == 0 || out_h == 0 {
        anyhow::bail!("打印预览尺寸无效");
    }
    let screen = egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(page.page_w_pt / scale, page.page_h_pt / scale),
    );
    // 场景坐标 → 屏幕逻辑坐标：减去本页源矩形原点，再叠加页面落点（换算回逻辑单位）。
    let shift_x = -page.source_x + page.dest_x_pt / scale;
    let shift_y = -page.source_y + page.dest_y_pt / scale;
    let mut page_geo = scene.geo.clone();
    page_geo.ox = scene.geo.ox + shift_x;
    page_geo.oy = scene.geo.oy + shift_y;
    page_geo.appendix_ox = shift_x;
    page_geo.appendix_oy = shift_y;
    // 内容区裁剪：画布坐标 = 页面 pt / scale（见上方平移/缩放），因此裁剪矩形为
    // [边距, 边距+内容区] / scale；页边距之外不显示，与 PDF 输出的页边距裁剪完全一致。
    let clip = egui::Rect::from_min_size(
        egui::pos2(page.margin_pt / scale, page.margin_pt / scale),
        egui::vec2(page.content_w_pt / scale, page.content_h_pt / scale),
    );
    let input = export_raw_input(screen, ppp);
    let output = scene.ctx.run(input, |ctx| {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::new("freemind-print-preview"),
        ));
        let painter = painter.with_clip_rect(clip);
        paint_export_scene(
            ctx,
            &painter,
            &scene.derived,
            &scene.layout,
            style,
            base_dir,
            &page_geo,
        );
    });
    let ppp_out = output.pixels_per_point;
    let primitives = scene.ctx.tessellate(output.shapes, ppp_out);
    // 字体图集使用完整图像（不依赖增量 delta），跨页纹理累积在 `textures` 中。
    let font_image = scene.ctx.fonts(|f| f.image());
    for (id, delta) in output.textures_delta.set.into_iter() {
        if let egui::epaint::ImageData::Color(image) = delta.image {
            apply_texture_delta(textures, id, image.as_ref(), delta.pos);
        }
    }
    textures.insert(
        egui::TextureId::default(),
        TexImage::from_font_image(&font_image),
    );
    let (w, h) = (out_w as usize, out_h as usize);
    let mut buffer = vec![0u8; w * h * 4];
    let bg = if style.map_theme == theme::MapTheme::Classic {
        egui::Color32::WHITE
    } else {
        style.map_palette().canvas_bg
    };
    if bg == egui::Color32::WHITE {
        buffer.fill(255);
    } else {
        for px in buffer.as_chunks_mut::<4>().0 {
            px[0] = bg.r();
            px[1] = bg.g();
            px[2] = bg.b();
            px[3] = 255;
        }
    }
    rasterize_primitives(&primitives, ppp_out, textures, &mut buffer, w, h);
    unpremultiply_rgba(&mut buffer);
    Ok(RenderedBitmap {
        width: out_w,
        height: out_h,
        rgba: buffer,
    })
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
                ..Default::default()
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

        // 不支持格式：报错、列出可选格式（含 html/pdf）、不写输出
        // T57 起 pdf 已是受支持格式，这里改用未支持的 docx 验证错误路径。
        let bad = dir.join("bad.docx");
        let err = export_headless(&input, "docx", &bad).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("不支持的导出格式"), "{msg}");
        assert!(
            msg.contains("html") && msg.contains("pdf"),
            "错误提示应列出可选格式（含 html/pdf）：{msg}"
        );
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

    // -----------------------------------------------------------------------
    // T55 统一导出范围
    // -----------------------------------------------------------------------

    /// 测试地图：根 → 甲（备注，子节点甲1 带内/外箭头链接）、乙（折叠，子节点乙1）。
    fn t55_sample() -> (MindMap, NodeId, NodeId, NodeId, NodeId) {
        let mut m = MindMap::with_root_text("根");
        let a = m.add_child(1, "甲", None).unwrap();
        let a1 = m.add_child(a, "甲1", None).unwrap();
        let b = m.add_child(1, "乙", None).unwrap();
        let b1 = m.add_child(b, "乙1", None).unwrap();
        {
            let n = m.find_mut(a).unwrap();
            n.note = Some("备注甲 <b>原样文本</b>".into());
        }
        {
            let n = m.find_mut(b).unwrap();
            n.folded = true;
        }
        {
            let n = m.find_mut(a1).unwrap();
            // 指向分支外的链接与分支内的链接各一条
            n.arrowlinks.push(crate::model::ArrowLink {
                destination: "ID_b".into(),
                target: Some(b),
                start_arrow: None,
                end_arrow: None,
                color: None,
                extra_attrs: Vec::new(),
            });
            n.arrowlinks.push(crate::model::ArrowLink {
                destination: "ID_a".into(),
                target: Some(a),
                start_arrow: None,
                end_arrow: None,
                color: None,
                extra_attrs: Vec::new(),
            });
        }
        (m, a, a1, b, b1)
    }

    fn svg_height(svg: &str) -> f32 {
        let marker = "height=\"";
        let start = svg.find(marker).unwrap() + marker.len();
        let end = svg[start..].find('"').unwrap() + start;
        svg[start..end].parse().unwrap()
    }

    /// T55：全图/选中分支、当前折叠/全部展开、是否含备注在各文本格式中的语义，
    /// 并验证导出不修改原文档。
    #[test]
    fn t55_全图分支折叠与备注选项() {
        let (m, a, a1, b, b1) = t55_sample();
        let before = format!(
            "{:?}|{:?}|{}|{}",
            m.root.text,
            m.root.children.len(),
            m.find(b1).unwrap().text,
            m.find(a).unwrap().note.as_deref().unwrap_or("")
        );
        let whole_expanded = ExportOptions::default();
        assert_eq!(whole_expanded.scope, ExportScope::Whole);
        assert_eq!(whole_expanded.fold, ExportFold::Expanded);
        assert!(whole_expanded.include_notes);

        // 默认（全图、全部展开、含备注）：折叠的乙1 仍导出
        let opml = to_opml_with_options(&m, &whole_expanded).unwrap();
        assert!(opml.contains("text=\"乙1\""));
        assert!(opml.contains("_note=\"备注甲 &lt;b&gt;原样文本&lt;/b&gt;\""));
        let md = to_markdown_with_options(&m, &whole_expanded).unwrap();
        assert!(md.contains("- 乙1"));
        assert!(md.contains("  > 备注甲 <b>原样文本</b>"));
        let html = to_html_with_options(&m, &whole_expanded).unwrap();
        assert!(html.contains("<div class=\"o-title\">乙1</div>"));

        // 当前折叠：乙保留，乙1 不导出；甲及其后代保留
        let current = ExportOptions {
            fold: ExportFold::Current,
            ..Default::default()
        };
        let opml_current = to_opml_with_options(&m, &current).unwrap();
        assert!(opml_current.contains("text=\"乙\""));
        assert!(!opml_current.contains("乙1"));
        assert!(!opml_current.contains("\"folded\""));
        assert!(opml_current.contains("text=\"甲1\""));
        let md_current = to_markdown_with_options(&m, &current).unwrap();
        assert!(!md_current.contains("乙1"));
        let html_current = to_html_with_options(&m, &current).unwrap();
        // HTML 静态大纲与交互数据都不包含被折叠隐藏的乙1；也不再有初始折叠标记
        assert!(!html_current.contains("乙1"));
        assert!(!html_current.contains("<span class=\"o-folded\">"));
        let data_current = extract_data_block(&html_current);
        assert!(!data_current.contains("乙1"));

        // 选中分支“甲”：根替换为甲，不再包含根/乙/乙1；标记为 left 的方位属性被清空
        let branch_opts = ExportOptions {
            scope: ExportScope::Branch(a),
            ..Default::default()
        };
        let opml_branch = to_opml_with_options(&m, &branch_opts).unwrap();
        assert!(opml_branch.contains("text=\"甲\""));
        assert!(opml_branch.contains("text=\"甲1\""));
        assert!(!opml_branch.contains("text=\"根\""));
        assert!(!opml_branch.contains("text=\"乙\""));
        assert!(!opml_branch.contains("乙1"));
        let md_branch = to_markdown_with_options(&m, &branch_opts).unwrap();
        assert!(md_branch.starts_with("# 甲\n"));
        let html_branch = to_html_with_options(&m, &branch_opts).unwrap();
        assert!(html_branch.contains("<title>甲 - 离线导图</title>"));
        assert!(!html_branch.contains("乙1"));

        // 不含备注：OPML/Markdown/HTML 都不含备注文本
        let no_notes = ExportOptions {
            include_notes: false,
            ..Default::default()
        };
        let opml_no = to_opml_with_options(&m, &no_notes).unwrap();
        assert!(!opml_no.contains("_note="));
        assert!(!opml_no.contains("备注甲"));
        let md_no = to_markdown_with_options(&m, &no_notes).unwrap();
        assert!(!md_no.contains("备注甲"));
        let html_no = to_html_with_options(&m, &no_notes).unwrap();
        assert!(!html_no.contains("备注甲"));

        // 导出不改当前文档：结构、文本、折叠、备注全部保持
        let after = format!(
            "{:?}|{:?}|{}|{}",
            m.root.text,
            m.root.children.len(),
            m.find(b1).unwrap().text,
            m.find(a).unwrap().note.as_deref().unwrap_or("")
        );
        assert_eq!(before, after);
        assert!(!m.find(a).unwrap().folded);
        assert!(m.find(b).unwrap().folded, "原文档折叠状态应保持");
        assert_eq!(m.find(a1).unwrap().arrowlinks.len(), 2);
        assert_eq!(m.find(a).unwrap().children.len(), 1);

        // 缺省选项下旧函数仍按原行为（传入地图原样）输出全部内容
        assert!(to_markdown(&m).contains("乙1"));
    }

    /// T55：分支另存 .mm 保留全部后代（含折叠隐藏节点）、备注与内部箭头，清理外指箭头；
    /// 再次解析后可以稳定往返。
    #[test]
    fn t55_分支另存mm与内部链接清理() {
        let (mut m, a, a1, _b, _b1) = t55_sample();
        // 让甲成为左分支，验证另存后根节点方位被清空
        m.find_mut(a).unwrap().position = Some("left".into());
        // 内部箭头（甲1 → 甲）保留；外指箭头（甲1 → 乙）移除
        let branch = branch_map(&m, a).unwrap();
        assert_eq!(branch.root.id, a);
        assert_eq!(branch.root.text, "甲");
        assert_eq!(branch.root.position, None);
        assert_eq!(branch.root.note.as_deref(), Some("备注甲 <b>原样文本</b>"));
        assert_eq!(branch.root.children.len(), 1);
        assert_eq!(branch.root.children[0].id, a1);
        let links = &branch.root.children[0].arrowlinks;
        assert_eq!(links.len(), 1, "指向分支外的箭头应被清理");
        assert_eq!(links[0].target, Some(a));

        // 分支另存 .mm：全部后代（含折叠隐藏的乙1）都在
        let (m2, _a2, a1_2, b2, b1_2) = t55_sample();
        let xml = branch_to_mm(&m2, a1_2).unwrap();
        let parsed = crate::mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(parsed.root.text, "甲1");
        assert_eq!(parsed.root.children.len(), 0);
        let xml_b = branch_to_mm(&m2, b2).unwrap();
        let parsed_b = crate::mm::parse(xml_b.as_bytes()).unwrap();
        assert_eq!(parsed_b.root.text, "乙");
        assert_eq!(
            parsed_b.root.children.len(),
            1,
            "另存分支不应丢失折叠隐藏的子节点"
        );
        assert_eq!(parsed_b.root.children[0].text, "乙1");
        assert!(parsed_b.root.folded, "另存分支保留折叠状态");
        // 根节点另存等价于整图副本
        let whole = branch_to_mm(&m2, 1).unwrap();
        let parsed_whole = crate::mm::parse(whole.as_bytes()).unwrap();
        assert_eq!(parsed_whole.root.text, "根");
        assert_eq!(parsed_whole.root.children.len(), 2);
        // 原文档未被修改
        assert_eq!(m2.find(b1_2).unwrap().text, "乙1");
        assert!(m2.find(b2).unwrap().folded);
        // 不存在的分支返回错误
        let err = branch_to_mm(&m2, 999_999).unwrap_err();
        assert!(err.to_string().contains("分支不存在"), "{err}");
        assert!(to_opml_with_options(
            &m2,
            &ExportOptions {
                scope: ExportScope::Branch(999_999),
                ..Default::default()
            }
        )
        .is_err());
    }

    /// T55：SVG 备注附录（含路径、折行与转义）与选项开关；导出不依赖窗口。
    #[test]
    fn t55_svg备注附录与折叠选项() {
        let (m, a, _a1, _b, b1) = t55_sample();
        let style = LayoutStyle::default();
        let ctx = export_measure_ctx();

        // 当前折叠：折叠节点的隐藏后代不进入布局与 SVG
        let derived_current = derive_export_map(
            &m,
            &ExportOptions {
                fold: ExportFold::Current,
                ..Default::default()
            },
        )
        .unwrap();
        let lay_current = layout_for_export(&ctx, &derived_current, &style, None);
        assert!(lay_current.boxes.contains_key(&a));
        assert!(!lay_current.boxes.contains_key(&b1));
        let svg_current = to_svg_with_notes(&derived_current, &lay_current, &style, None, true);
        assert!(!svg_current.contains("乙1"));
        assert!(svg_current.contains("class=\"notes-appendix\""));
        assert!(svg_current.contains(">根 / 甲</text>"));
        assert!(svg_current.contains("备注甲 &lt;b&gt;原样文本&lt;/b&gt;"));

        // 全部展开：乙1 进入布局；含备注附录时高度增加
        let derived_expanded = derive_export_map(&m, &ExportOptions::default()).unwrap();
        let lay_expanded = layout_for_export(&ctx, &derived_expanded, &style, None);
        assert!(lay_expanded.boxes.contains_key(&b1));
        let svg_expanded = to_svg_with_notes(&derived_expanded, &lay_expanded, &style, None, true);
        assert!(svg_expanded.contains(">乙1</text>"));
        let svg_plain = to_svg_with_notes(&derived_expanded, &lay_expanded, &style, None, false);
        assert!(!svg_plain.contains("notes-appendix"));
        assert!(!svg_plain.contains("备注甲"));
        assert!(
            svg_height(&svg_expanded) > svg_height(&svg_plain),
            "含备注附录的 SVG 应更高"
        );
        // 旧入口 to_svg_with_base 保持不追加附录，与新入口关闭附录时完全一致
        assert_eq!(
            to_svg_with_base(&derived_expanded, &lay_expanded, &style, None),
            svg_plain
        );

        // 选项入口：直接按范围/折叠/备注生成，不修改原图
        let svg_branch = export_svg_with_options(
            &m,
            &style,
            None,
            &ExportOptions {
                scope: ExportScope::Branch(a),
                fold: ExportFold::Current,
                include_notes: true,
                notes_appendix: true,
            },
        )
        .unwrap();
        assert!(svg_branch.contains("甲1"));
        assert!(!svg_branch.contains("乙1"));
        assert!(svg_branch.contains(">甲</text>"));
        assert!(!m.find(a).unwrap().folded);
        assert_eq!(m.find(b1).unwrap().text, "乙1");

        // 不含备注：SVG 既无 N 徽标文案也没有备注附录
        let no_notes = export_svg_with_options(
            &m,
            &style,
            None,
            &ExportOptions {
                include_notes: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!no_notes.contains("notes-appendix"));
        assert!(!no_notes.contains("备注甲"));
    }

    /// T55/T56：旧版 CLI/无头导出默认语义（legacy）回归——保持折叠原样、含备注但不追加备注附录。
    #[test]
    fn t55_旧版导出默认语义保持不变() {
        let (m, _a, _a1, b, b1) = t55_sample();
        let style = LayoutStyle::default();
        let legacy = ExportOptions::legacy();
        assert_eq!(legacy.scope, ExportScope::Whole);
        assert_eq!(legacy.fold, ExportFold::Preserve);
        assert!(legacy.include_notes);
        assert!(!legacy.notes_appendix);

        // OPML / Markdown / 离线 HTML：与旧版入口（直接传入原图）输出完全一致
        assert_eq!(
            to_opml_with_options(&m, &legacy).unwrap(),
            to_opml(&m),
            "旧版 OPML 输出应保持不变"
        );
        assert_eq!(
            to_markdown_with_options(&m, &legacy).unwrap(),
            to_markdown(&m),
            "旧版 Markdown 输出应保持不变"
        );
        assert_eq!(
            to_html_with_options(&m, &legacy).unwrap(),
            to_html(&m),
            "旧版离线 HTML 输出应保持不变（保留折叠状态与隐藏后代）"
        );
        let html = to_html_with_options(&m, &legacy).unwrap();
        assert!(html.contains("乙1"));
        assert!(html.contains("\"f\":true"));

        // SVG：与旧版 to_svg_with_base 输出完全一致，不追加备注附录
        let ctx = export_measure_ctx();
        let lay = layout_for_export(&ctx, &m, &style, None);
        let old_svg = to_svg_with_base(&m, &lay, &style, None);
        let legacy_svg = export_svg_with_options(&m, &style, None, &legacy).unwrap();
        assert_eq!(legacy_svg, old_svg);
        assert!(!legacy_svg.contains("notes-appendix"));
        assert!(!legacy_svg.contains("备注甲"));
        assert!(!legacy_svg.contains("乙1"), "旧 SVG 中折叠隐藏的后代不出现");
        assert!(legacy_svg.contains(">乙</text>"));
        // 显式开启备注附录后才追加；显式全部展开后才显示隐藏后代
        let with_appendix = ExportOptions {
            notes_appendix: true,
            ..legacy
        };
        let svg_with = export_svg_with_options(&m, &style, None, &with_appendix).unwrap();
        assert!(svg_with.contains("notes-appendix"));
        assert!(svg_with.contains("备注甲"));
        let expanded = ExportOptions {
            fold: ExportFold::Expanded,
            ..legacy
        };
        let svg_expanded = export_svg_with_options(&m, &style, None, &expanded).unwrap();
        assert!(svg_expanded.contains("乙1"));
        assert!(!svg_expanded.contains("notes-appendix"));

        // 位图：legacy 默认不含备注附录；显式开启后才追加（画布更高）
        let bopt = BitmapOptions {
            size: BitmapSize::Scale(1.0),
            transparent: false,
        };
        let bmp_legacy = render_export_bitmap(&m, &style, None, &legacy, &bopt).unwrap();
        let bmp_appendix = render_export_bitmap(&m, &style, None, &with_appendix, &bopt).unwrap();
        assert!(bmp_appendix.height > bmp_legacy.height);
        // 原图未被修改（折叠状态与备注保持）
        assert!(m.find(b).unwrap().folded);
        assert_eq!(m.find(b1).unwrap().text, "乙1");
        assert_eq!(
            m.find(_a).unwrap().note.as_deref(),
            Some("备注甲 <b>原样文本</b>")
        );

        // 无头导出入口（旧三参数语义）：比较文件输出与旧版各格式函数
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t55-legacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("in.mm");
        std::fs::write(&input, crate::mm::to_xml(&m).unwrap()).unwrap();
        let parsed = crate::mm::parse(&std::fs::read(&input).unwrap()).unwrap();
        let base = input.parent();
        for (kind, expected) in [
            ("opml", to_opml(&parsed)),
            ("md", to_markdown(&parsed)),
            ("html", to_html(&parsed)),
        ] {
            let out = dir.join(format!("out.{kind}"));
            export_headless(&input, kind, &out).unwrap();
            assert_eq!(
                std::fs::read_to_string(&out).unwrap(),
                expected,
                "旧调用 --export {kind} 的输出应保持不变"
            );
        }
        let ctx = export_measure_ctx();
        let lay = layout_for_export(&ctx, &parsed, &style, base);
        let expected_svg = to_svg_with_base(&parsed, &lay, &style, base);
        let out_svg = dir.join("out.svg");
        export_headless(&input, "svg", &out_svg).unwrap();
        let svg = std::fs::read_to_string(&out_svg).unwrap();
        assert_eq!(svg, expected_svg, "旧调用 --export svg 的输出应保持不变");
        assert!(
            !svg.contains("notes-appendix"),
            "旧调用 --export svg 不应无提示追加备注附录"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // -----------------------------------------------------------------------
    // T56 高清位图
    // -----------------------------------------------------------------------

    fn t56_sample() -> MindMap {
        let mut m = MindMap::with_root_text("位图导出根");
        let a = m.add_child(1, "分支甲", None).unwrap();
        m.add_child(a, "子节点 <一>", None);
        let b = m.add_child(1, "分支乙", None).unwrap();
        {
            let n = m.find_mut(b).unwrap();
            n.note = Some("备注：位图附录测试\n第二行 & 符号".into());
            n.link = Some("https://example.com".into());
        }
        m
    }

    /// T56：离屏整图渲染、透明背景、备注附录高度差，以及重复渲染结果一致（不依赖窗口）。
    #[test]
    fn t56_离屏png尺寸内容与透明背景() {
        let m = t56_sample();
        let style = LayoutStyle::default();
        let opts = ExportOptions::default();
        let bmp1 = render_export_bitmap(
            &m,
            &style,
            None,
            &opts,
            &BitmapOptions {
                size: BitmapSize::Scale(1.0),
                transparent: false,
            },
        )
        .unwrap();
        assert!(bmp1.width > 100 && bmp1.height > 60);
        // 不透明背景：四角纯白且 alpha=255
        for (x, y) in [
            (0, 0),
            (bmp1.width - 1, 0),
            (0, bmp1.height - 1),
            (bmp1.width - 1, bmp1.height - 1),
        ] {
            let i = (y as usize * bmp1.width as usize + x as usize) * 4;
            assert_eq!(
                &bmp1.rgba[i..i + 4],
                &[255, 255, 255, 255],
                "不透明导出四角应为白色"
            );
        }
        let ink = bmp1
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] < 240 || p[1] < 240 || p[2] < 240)
            .count();
        assert!(ink > 500, "导图内容应绘制到画布上，非白像素={ink}");
        // 同样参数重复渲染，像素完全一致（离屏固定画布，不读取窗口尺寸）
        let bmp1b = render_export_bitmap(
            &m,
            &style,
            None,
            &opts,
            &BitmapOptions {
                size: BitmapSize::Scale(1.0),
                transparent: false,
            },
        )
        .unwrap();
        assert_eq!(bmp1, bmp1b);

        // 透明背景：四角 alpha=0，内容区域仍有像素；尺寸与不透明导出一致
        let bmp_t = render_export_bitmap(
            &m,
            &style,
            None,
            &opts,
            &BitmapOptions {
                size: BitmapSize::Scale(1.0),
                transparent: true,
            },
        )
        .unwrap();
        assert_eq!((bmp_t.width, bmp_t.height), (bmp1.width, bmp1.height));
        for (x, y) in [
            (0, 0),
            (bmp_t.width - 1, 0),
            (0, bmp_t.height - 1),
            (bmp_t.width - 1, bmp_t.height - 1),
        ] {
            let i = (y as usize * bmp_t.width as usize + x as usize) * 4;
            assert_eq!(bmp_t.rgba[i + 3], 0, "透明导出边角 alpha 应为 0");
        }
        let opaque = bmp_t
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 0)
            .count();
        assert!(opaque > 500);

        // 是否含备注：含备注时（默认选项）画布更高，关闭备注后变矮
        let no_notes = render_export_bitmap(
            &m,
            &style,
            None,
            &ExportOptions {
                include_notes: false,
                ..Default::default()
            },
            &BitmapOptions {
                size: BitmapSize::Scale(1.0),
                transparent: false,
            },
        )
        .unwrap();
        assert!(
            bmp1.height > no_notes.height,
            "含备注附录的位图应更高：{} vs {}",
            bmp1.height,
            no_notes.height
        );
        // 导出不改原图
        assert_eq!(
            m.find(4).unwrap().note.as_deref(),
            Some("备注：位图附录测试\n第二行 & 符号")
        );
    }

    /// T56：PNG 无损失真、JPEG 编码与透明合成白底。
    #[test]
    fn t56_png_jpeg编码() {
        let m = t56_sample();
        let style = LayoutStyle::default();
        let opts = ExportOptions::default();
        let bopt = BitmapOptions {
            size: BitmapSize::Scale(1.0),
            transparent: false,
        };
        let rendered = render_export_bitmap(&m, &style, None, &opts, &bopt).unwrap();
        let (w, h) = (rendered.width, rendered.height);
        let png = export_bitmap_bytes(&m, &style, None, &opts, &bopt, BitmapFormat::Png).unwrap();
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (w, h));
        // PNG 无损：解码后的 RGBA 与离屏渲染缓冲一致
        assert_eq!(decoded.as_raw().as_slice(), rendered.rgba.as_slice());
        let jpg = export_bitmap_bytes(&m, &style, None, &opts, &bopt, BitmapFormat::Jpeg).unwrap();
        assert!(jpg.len() > 1000);
        assert_eq!(&jpg[..3], &[0xFF, 0xD8, 0xFF]);
        let jdec = image::load_from_memory(&jpg).unwrap().to_rgb8();
        assert_eq!(jdec.dimensions(), (w, h));
        let ink = jdec
            .pixels()
            .filter(|p| p[0] < 240 || p[1] < 240 || p[2] < 240)
            .count();
        assert!(ink > 500);
        // 透明位图：PNG 保留 alpha=0；JPEG 不支持透明，透明角落按白色合成
        let tpng = export_bitmap_bytes(
            &m,
            &style,
            None,
            &opts,
            &BitmapOptions {
                size: BitmapSize::Scale(1.0),
                transparent: true,
            },
            BitmapFormat::Png,
        )
        .unwrap();
        let tdec = image::load_from_memory(&tpng).unwrap().to_rgba8();
        assert_eq!(tdec.get_pixel(0, 0)[3], 0, "PNG 应保留透明通道");
        let tjpg = export_bitmap_bytes(
            &m,
            &style,
            None,
            &opts,
            &BitmapOptions {
                size: BitmapSize::Scale(1.0),
                transparent: true,
            },
            BitmapFormat::Jpeg,
        )
        .unwrap();
        let tjdec = image::load_from_memory(&tjpg).unwrap().to_rgb8();
        let corner = tjdec.get_pixel(0, 0);
        assert!(
            corner[0] > 240 && corner[1] > 240 && corner[2] > 240,
            "JPEG 透明区域应合成白色：{corner:?}"
        );
    }

    /// T56：指定像素/倍率导出、非法参数，以及超限错误给出可行尺寸。
    #[test]
    fn t56_指定像素倍率与超限可行尺寸() {
        let m = t56_sample();
        let style = LayoutStyle::default();
        let opts = ExportOptions::default();
        let base = render_export_bitmap(
            &m,
            &style,
            None,
            &opts,
            &BitmapOptions {
                size: BitmapSize::Scale(1.0),
                transparent: false,
            },
        )
        .unwrap();
        // 指定宽度：输出宽度精确，高度按比例（允许 1px 取整与布局微差）
        let wide = render_export_bitmap(
            &m,
            &style,
            None,
            &opts,
            &BitmapOptions {
                size: BitmapSize::Width(600),
                transparent: false,
            },
        )
        .unwrap();
        assert_eq!(wide.width, 600, "指定宽度应精确");
        let expected_h = 600.0 * base.height as f32 / base.width as f32;
        assert!(
            (wide.height as f32 - expected_h).abs() <= 8.0,
            "高度应按比例：{} vs {}",
            wide.height,
            expected_h
        );
        // 指定高度
        let tall = render_export_bitmap(
            &m,
            &style,
            None,
            &opts,
            &BitmapOptions {
                size: BitmapSize::Height(400),
                transparent: false,
            },
        )
        .unwrap();
        assert_eq!(tall.height, 400);
        let expected_w = 400.0 * base.width as f32 / base.height as f32;
        assert!(
            (tall.width as f32 - expected_w).abs() <= 8.0,
            "宽度应按比例：{} vs {}",
            tall.width,
            expected_w
        );
        // 倍率 2.0 约为 1.0 的两倍
        let dbl = render_export_bitmap(
            &m,
            &style,
            None,
            &opts,
            &BitmapOptions {
                size: BitmapSize::Scale(2.0),
                transparent: false,
            },
        )
        .unwrap();
        assert!(dbl.width > (base.width as f32 * 1.9) as u32);
        assert!(dbl.width < (base.width as f32 * 2.1) as u32);
        assert!(dbl.height > (base.height as f32 * 1.9) as u32);
        assert!(dbl.height < (base.height as f32 * 2.1) as u32);

        // 超限：报错并给出可行尺寸（单边 <= 16384、总量 <= 3200 万像素）
        for (size, label) in [
            (BitmapSize::Scale(100.0), "超大倍率"),
            (BitmapSize::Width(100_000), "超大宽度"),
            (BitmapSize::Height(100_000), "超大高度"),
        ] {
            let err = render_export_bitmap(
                &m,
                &style,
                None,
                &opts,
                &BitmapOptions {
                    size,
                    transparent: false,
                },
            )
            .unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains("导出尺寸过大"), "{label}: {msg}");
            assert!(msg.contains("可行尺寸约"), "{label}: {msg}");
            assert!(msg.contains("倍率不超过"), "{label}: {msg}");
            let start = msg.find("可行尺寸约 ").unwrap() + "可行尺寸约 ".len();
            let rest = &msg[start..];
            let (w_s, h_s) = rest.split_once('×').unwrap();
            let h_s = h_s.split(' ').next().unwrap();
            let fw: u32 = w_s.parse().unwrap();
            let fh: u32 = h_s.parse().unwrap();
            assert!(fw >= 1 && fh >= 1);
            assert!(fw <= BITMAP_MAX_SIDE && fh <= BITMAP_MAX_SIDE, "{fw}×{fh}");
            assert!(fw as u64 * fh as u64 <= BITMAP_MAX_PIXELS, "{fw}×{fh}");
        }
        // 非法参数与不存在的分支
        for size in [
            BitmapSize::Scale(0.0),
            BitmapSize::Scale(f32::NAN),
            BitmapSize::Width(0),
            BitmapSize::Height(0),
        ] {
            assert!(render_export_bitmap(
                &m,
                &style,
                None,
                &opts,
                &BitmapOptions {
                    size,
                    transparent: false
                },
            )
            .is_err());
        }
        assert!(render_export_bitmap(
            &m,
            &style,
            None,
            &ExportOptions {
                scope: ExportScope::Branch(999_999),
                ..Default::default()
            },
            &BitmapOptions::default(),
        )
        .is_err());
    }

    /// 用固定近似测量生成 SVG，便于断言样式与尺寸。
    fn svg_for_style_test(map: &MindMap) -> String {
        let style = LayoutStyle::default();
        let lay = crate::layout::layout(map, &style, |n, f| {
            egui::vec2(n.text.chars().count() as f32 * f * 0.6, f * 1.2)
        });
        to_svg_with_base(map, &lay, &style, None)
    }

    #[test]
    fn t32_t35_svg输出气泡叉形边框云框与连线样式() {
        use crate::model::{EdgeStyle, NodeFont};
        let mut m = MindMap::with_root_text("根");
        {
            let n = &mut m.root;
            n.style = Some("bubble".into());
            n.background = Some("#eef2ff".into());
            n.color = Some("#112233".into());
            n.max_width = Some(120.0);
            n.padding_x = Some(20.0);
            n.padding_y = Some(8.0);
            n.border_color = Some("#ff0000".into());
            n.border_width = Some(2.5);
            n.border_dash = Some("DASHES".into());
            n.cloud = Some("#60a5fa".into());
            n.cloud_shape = Some("ROUND_RECT".into());
        }
        let fork = m.add_child(1, "叉形子节点", None).unwrap();
        {
            let n = m.find_mut(fork).unwrap();
            n.style = Some("fork".into());
            n.font = Some(NodeFont {
                name: Some("Microsoft YaHei".into()),
                size: Some(16.0),
                bold: false,
                italic: true,
            });
            n.border_color = Some("#16a34a".into());
            n.border_width = Some(2.0);
            n.border_dash = Some("DISTANT_DOTS".into());
        }
        let dashed = m.add_child(1, "直线虚线", None).unwrap();
        m.find_mut(dashed).unwrap().edge = Some(EdgeStyle {
            color: Some("#ff0000".into()),
            style: Some("linear".into()),
            width: Some(3.0),
            dash: Some("DASHES".into()),
        });
        let elbow = m.add_child(1, "折线点线", None).unwrap();
        m.find_mut(elbow).unwrap().edge = Some(EdgeStyle {
            color: Some("#2e86ab".into()),
            style: Some("horizontal".into()),
            width: Some(2.0),
            dash: Some("DISTANT_DOTS".into()),
        });
        let hidden = m.add_child(1, "隐藏连线", None).unwrap();
        m.find_mut(hidden).unwrap().edge = Some(EdgeStyle {
            color: Some("#123456".into()),
            style: Some("hide_edge".into()),
            width: None,
            dash: None,
        });
        let star_cloud = m.add_child(1, "星形云框", None).unwrap();
        {
            let n = m.find_mut(star_cloud).unwrap();
            n.cloud = Some("#fbbf24".into());
            n.cloud_shape = Some("STAR".into());
        }
        let unknown = m.add_child(1, "未知样式", None).unwrap();
        {
            let n = m.find_mut(unknown).unwrap();
            n.style = Some("flower".into());
            n.edge = Some(EdgeStyle {
                color: Some("#abcdef".into()),
                style: Some("weird_style".into()),
                width: Some(2.0),
                dash: Some("zigzag".into()),
            });
            n.cloud = Some("#a78bfa".into());
            n.cloud_shape = Some("HEXAGON".into());
        }
        let svg = svg_for_style_test(&m);

        // 气泡（半高圆角胶囊）+ 自定义背景/边框颜色/宽度/虚线
        assert!(svg.contains("rx=\"18.8\""), "气泡应为胶囊圆角");
        assert!(svg.contains(
            "fill=\"#eef2ff\" stroke=\"#ff0000\" stroke-width=\"2.5\" stroke-dasharray=\"7 7\"/>"
        ));
        assert!(svg.contains("fill=\"#112233\""), "文字色应输出到 SVG");
        // 自定义内边距参与尺寸：根节点宽 = 10.8 + 2*20 = 50.8，高 = 21.6 + 2*8 = 37.6
        assert!(svg.contains("width=\"50.8\""), "水平内边距应参与节点宽度");
        assert!(svg.contains("height=\"37.6\""), "垂直内边距应参与节点高度");
        // 圆角矩形云框（与画布统一的填充透明度和描边）
        assert!(svg.contains(
            "rx=\"8.0\" fill=\"#60a5fa\" fill-opacity=\"0.18\" stroke=\"#60a5fa\" stroke-width=\"1.5\"/>"
        ));
        // 叉形：底部下划线 + 点线 + 字体族/斜体
        assert!(svg.contains(
            "stroke=\"#16a34a\" stroke-width=\"2.0\" stroke-linecap=\"round\" stroke-dasharray=\"2 7\"/>"
        ));
        assert!(svg.contains("font-family=\"&quot;Microsoft YaHei&quot;, sans-serif\""));
        assert!(svg.contains("font-style=\"italic\""));
        // 直线虚线
        assert!(svg.contains(
            "stroke=\"#ff0000\" stroke-width=\"3.0\" stroke-linecap=\"round\" stroke-dasharray=\"7 7\"/>"
        ));
        // 折线 + 点线
        assert!(svg.contains(" L "), "折线应输出多段直线路径");
        assert!(svg.contains(
            "stroke=\"#2e86ab\" stroke-width=\"2.0\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-dasharray=\"2 7\"/>"
        ));
        // 隐藏连线：颜色不出现
        assert!(!svg.contains("#123456"), "hide_edge 不应绘制连线");
        // 星形云框
        assert!(svg.contains(
            "fill=\"#fbbf24\" fill-opacity=\"0.18\" stroke=\"#fbbf24\" stroke-width=\"1.5\"/>"
        ));
        // 未知节点样式/云框/连线/线型：保留原值不报错，按默认形状/云弧/曲线/实线输出
        assert!(svg.contains("stroke=\"#abcdef\" stroke-width=\"2.0\" stroke-linecap=\"round\"/>"));
        assert!(svg.contains("rx=\"14.0\" fill=\"#a78bfa\" fill-opacity=\"0.18\""));
    }

    #[test]
    fn t32_t35_重开文件后svg导出保持一致() {
        let xml = r##"<map version="1.0.1">
  <node TEXT="根" STYLE="bubble" BACKGROUND_COLOR="#eef2ff" MAX_WIDTH="140" SHAPE_HORIZONTAL_MARGIN="16" SHAPE_VERTICAL_MARGIN="9" BORDER_COLOR="#ff0000" BORDER_WIDTH="2" BORDER_DASH="DASHES">
    <font NAME="SimSun" SIZE="16" BOLD="true"/>
    <cloud COLOR="#60a5fa" SHAPE="RECT"/>
    <node TEXT="叉形分支" STYLE="fork">
      <font NAME="Monospaced" SIZE="12" ITALIC="true"/>
      <edge COLOR="#00aa00" STYLE="horizontal" WIDTH="3" DASH="DOTS_AND_DASHES"/>
      <cloud COLOR="#fbbf24" SHAPE="STAR"/>
    </node>
    <node TEXT="普通分支">
      <edge COLOR="#2e86ab" STYLE="weird_style" WIDTH="2" DASH="zigzag"/>
    </node>
    <node TEXT="直线点线分支">
      <edge STYLE="linear" WIDTH="2" DASH="DISTANT_DOTS"/>
    </node>
  </node>
</map>"##;
        let first = crate::mm::parse(xml.as_bytes()).unwrap();
        let svg_first = svg_for_style_test(&first);
        let written = crate::mm::to_xml(&first).unwrap();
        let reopened = crate::mm::parse(written.as_bytes()).unwrap();
        let svg_reopened = svg_for_style_test(&reopened);
        assert_eq!(svg_first, svg_reopened, "保存重开后 SVG 应逐字节一致");
        assert_eq!(
            crate::mm::to_xml(&reopened).unwrap(),
            written,
            "二次保存应保持幂等"
        );
        // 重开后关键样式仍生效
        assert!(svg_reopened.contains("rx=\"2.0\" fill=\"#60a5fa\" fill-opacity=\"0.18\""));
        assert!(svg_reopened.contains("font-family=\"&quot;SimSun&quot;, sans-serif\""));
        assert!(svg_reopened.contains("font-family=\"monospace\""));
        assert!(svg_reopened.contains("stroke=\"#00aa00\" stroke-width=\"3.0\""));
        assert!(svg_reopened.contains("stroke-dasharray=\"7 7\""));
        assert!(svg_reopened.contains("stroke-dasharray=\"2 7 7 7\""));
        assert!(svg_reopened.contains("stroke=\"#2e86ab\""));
        assert!(reopened.save_risks().is_empty());
    }

    #[test]
    fn t34_导图主题进入svg与位图导出() {
        use crate::theme::{CustomMapTheme, MapTheme};
        let mut m = MindMap::with_root_text("根");
        m.add_child(1, "分支", None).unwrap();
        // 经典主题：保持旧版白底与经典分支色。
        let classic_style = LayoutStyle::default();
        let classic =
            export_svg_with_options(&m, &classic_style, None, &ExportOptions::legacy()).unwrap();
        assert!(classic.contains("<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>"));
        assert!(classic.contains("#2e86ab"), "经典主题应使用既有分支色");

        // 商务主题：SVG 背景与分支色跟随导图主题。
        let mut business_style = LayoutStyle {
            map_theme: MapTheme::Business,
            ..Default::default()
        };
        let business =
            export_svg_with_options(&m, &business_style, None, &ExportOptions::legacy()).unwrap();
        assert!(business.contains("fill=\"#f8fafc\""), "商务背景应进入 SVG");
        assert!(business.contains("#2b6cb0"), "商务分支色应进入 SVG");
        assert!(!business.contains("#2e86ab"), "不应残留经典分支色");

        // 自定义主题：背景/根节点/主色进入 SVG。
        business_style.map_theme = MapTheme::Custom;
        business_style.custom_map_theme = CustomMapTheme {
            background: "#102030".into(),
            root_fill: "#405060".into(),
            accent: "#ff8800".into(),
        };
        let custom =
            export_svg_with_options(&m, &business_style, None, &ExportOptions::legacy()).unwrap();
        assert!(custom.contains("fill=\"#102030\""), "自定义背景应进入 SVG");
        assert!(
            custom.contains("fill=\"#405060\""),
            "自定义根节点填色应进入 SVG"
        );
        assert!(custom.contains("#ff8800"), "自定义主色应进入分支/连线");

        // 位图导出：非透明背景使用导图主题画布色；透明背景保持透明。
        let bitmap = BitmapOptions {
            size: BitmapSize::Width(160),
            transparent: false,
        };
        business_style.map_theme = MapTheme::Business;
        let bytes = export_bitmap_bytes(
            &m,
            &business_style,
            None,
            &ExportOptions::legacy(),
            &bitmap,
            BitmapFormat::Png,
        )
        .unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(
            decoded.get_pixel(0, 0).0,
            [0xF8, 0xFA, 0xFC, 255],
            "商务主题位图背景应为主题画布色"
        );
        let transparent = BitmapOptions {
            size: BitmapSize::Width(160),
            transparent: true,
        };
        let bytes = export_bitmap_bytes(
            &m,
            &business_style,
            None,
            &ExportOptions::legacy(),
            &transparent,
            BitmapFormat::Png,
        )
        .unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(decoded.get_pixel(0, 0).0[3], 0, "透明背景应保持 alpha 0");
    }

    #[test]
    fn t37_自定义图标进入svg且缺失回退不影响导出() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t37-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("icons")).unwrap();
        let img = image::RgbaImage::from_pixel(6, 6, image::Rgba([1, 2, 3, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(dir.join("icons/icon.png"), &png).unwrap();
        let mut m = MindMap::with_root_text("根");
        m.root.icons = vec![
            "user:icon.png".into(),
            "user:missing.png".into(),
            "idea".into(),
        ];
        let style = LayoutStyle::default();
        let svg =
            export_svg_with_options(&m, &style, Some(&dir), &ExportOptions::legacy()).unwrap();
        assert_eq!(
            svg.matches("<image ").count(),
            1,
            "仅存在的自定义图标内嵌为图片"
        );
        assert!(svg.contains("data:image/png;base64,"));
        // 缺失自定义图标回退通用矢量图形，不使导出失败，原图标数量仍保留。
        assert!(svg.contains("<polygon"));
        assert!(!svg.contains("user:missing.png"), "图标代码不写入 SVG 文本");
        // 没有地图目录时，自定义图标也回退通用图形。
        let svg_none = export_svg_with_options(&m, &style, None, &ExportOptions::legacy()).unwrap();
        assert!(!svg_none.contains("<image "));
        assert!(svg_none.contains("<polygon"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 判断位图中是否存在满足条件的像素（RGBA 非预乘）。
    fn bitmap_has_pixel(bmp: &RenderedBitmap, pred: impl Fn(u8, u8, u8, u8) -> bool) -> bool {
        bmp.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| pred(p[0], p[1], p[2], p[3]))
    }

    /// 集成（T55/T56 × T32/T35/T36）：带新样式的地图在 SVG 与离屏 PNG/JPEG 中
    /// 均按范围/折叠/备注选项输出；派生副本清除 T23 过滤隐藏且不修改原文档。
    #[test]
    fn t55_t56_t32_t35_样式在svg与位图导出选项中一致生效() {
        use crate::model::{EdgeStyle, NodeFont};
        let mut m = MindMap::with_root_text("根");
        {
            let n = &mut m.root;
            n.style = Some("bubble".into());
            n.background = Some("#eef2ff".into());
            n.color = Some("#112233".into());
            n.max_width = Some(120.0);
            n.padding_x = Some(16.0);
            n.padding_y = Some(8.0);
            n.border_color = Some("#ff0000".into());
            n.border_width = Some(2.5);
            n.border_dash = Some("DASHES".into());
            n.cloud = Some("#60a5fa".into());
            n.cloud_shape = Some("STAR".into());
            n.font = Some(NodeFont {
                name: Some("Microsoft YaHei".into()),
                size: Some(16.0),
                bold: true,
                italic: false,
            });
        }
        let a = m.add_child(1, "叉形分支", None).unwrap();
        {
            let n = m.find_mut(a).unwrap();
            n.style = Some("fork".into());
            n.note = Some("备注甲".into());
            n.border_color = Some("#16a34a".into());
            n.border_width = Some(2.0);
            n.border_dash = Some("DISTANT_DOTS".into());
            n.cloud = Some("#fbbf24".into());
            n.cloud_shape = Some("ROUND_RECT".into());
            n.edge = Some(EdgeStyle {
                color: Some("#ff0000".into()),
                style: Some("horizontal".into()),
                width: Some(3.0),
                dash: Some("DASHES".into()),
            });
            n.icons = vec!["Mail".into(), "custom-unknown".into()];
        }
        let b = m.add_child(1, "折叠分支", None).unwrap();
        {
            let n = m.find_mut(b).unwrap();
            n.edge = Some(EdgeStyle {
                color: Some("#00aa00".into()),
                style: Some("linear".into()),
                width: Some(2.0),
                dash: Some("DISTANT_DOTS".into()),
            });
        }
        let b1 = m.add_child(b, "隐藏后代", None).unwrap();
        {
            let n = m.find_mut(b1).unwrap();
            n.note = Some("备注乙".into());
            n.background = Some("#fef3c7".into());
        }
        // 添加子节点会自动展开父节点，因此在挂上后代后再设置折叠状态。
        m.find_mut(b).unwrap().folded = true;
        let before = crate::mm::to_xml(&m).unwrap();
        let style = LayoutStyle::default();
        let legacy_bopt = BitmapOptions {
            size: BitmapSize::Scale(1.0),
            transparent: false,
        };

        // SVG（GUI 默认选项：全图、展开、含备注附录）：新样式与备注/折叠选项都生效
        let svg = export_svg_with_options(&m, &style, None, &ExportOptions::default()).unwrap();
        assert!(svg.contains(
            "fill=\"#eef2ff\" stroke=\"#ff0000\" stroke-width=\"2.5\" stroke-dasharray=\"7 7\"/>"
        ));
        assert!(svg.contains(
            "fill=\"#60a5fa\" fill-opacity=\"0.18\" stroke=\"#60a5fa\" stroke-width=\"1.5\"/>"
        ));
        assert!(svg.contains("font-family=\"&quot;Microsoft YaHei&quot;, sans-serif\""));
        assert!(svg.contains(
            "stroke=\"#16a34a\" stroke-width=\"2.0\" stroke-linecap=\"round\" stroke-dasharray=\"2 7\"/>"
        ));
        assert!(svg.contains(
            "stroke=\"#ff0000\" stroke-width=\"3.0\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-dasharray=\"7 7\"/>"
        ));
        assert!(svg.contains("fbbf24"));
        assert!(svg.contains("隐藏后代"));
        assert!(svg.contains("notes-appendix"));
        assert!(svg.contains("备注甲") && svg.contains("备注乙"));

        // 折叠选项：仅当前折叠时隐藏后代与其备注不进入 SVG；展开时恢复
        let current = ExportOptions {
            fold: ExportFold::Current,
            ..Default::default()
        };
        let svg_current = export_svg_with_options(&m, &style, None, &current).unwrap();
        assert!(!svg_current.contains("隐藏后代"));
        assert!(svg_current.contains("折叠分支"));
        assert!(!svg_current.contains("备注乙"));
        assert!(svg_current.contains("备注甲"));
        // 关闭备注：备注与备注附录一并消失，样式仍在
        let no_notes = ExportOptions {
            include_notes: false,
            ..Default::default()
        };
        let svg_no_notes = export_svg_with_options(&m, &style, None, &no_notes).unwrap();
        assert!(!svg_no_notes.contains("notes-appendix"));
        assert!(!svg_no_notes.contains("备注甲"));
        assert!(svg_no_notes.contains("fill=\"#eef2ff\""));

        // 分支范围：以叉形分支为根，云框/叉形/边框/图标仍输出
        let branch_opts = ExportOptions {
            scope: ExportScope::Branch(a),
            ..Default::default()
        };
        let svg_branch = export_svg_with_options(&m, &style, None, &branch_opts).unwrap();
        assert!(svg_branch.contains("叉形分支"));
        assert!(!svg_branch.contains("折叠分支"));
        assert!(svg_branch.contains(
            "fill=\"#fbbf24\" fill-opacity=\"0.18\" stroke=\"#fbbf24\" stroke-width=\"1.5\"/>"
        ));
        assert!(svg_branch.contains("stroke=\"#16a34a\" stroke-width=\"2.0\""));

        // T23：过滤视图中的隐藏节点不进入导出派生副本（默认展开导出全部节点与备注）
        let mut filtered = m.clone();
        filtered.apply_filter_visibility(&[a]);
        assert!(filtered.find(b1).unwrap().filter_hidden);
        let svg_filtered =
            export_svg_with_options(&filtered, &style, None, &ExportOptions::default()).unwrap();
        assert!(svg_filtered.contains("隐藏后代"));
        assert!(svg_filtered.contains("折叠分支"));
        assert!(svg_filtered.contains("备注乙"));
        assert!(svg_filtered.contains("fill=\"#eef2ff\""));
        assert!(
            filtered.find(b1).unwrap().filter_hidden,
            "导出不应清除原图过滤标记"
        );

        // T56 离屏位图（1.0 倍率，无备注附录）：新样式真实绘制到像素
        let expanded_lite = ExportOptions {
            fold: ExportFold::Expanded,
            include_notes: false,
            notes_appendix: false,
            scope: ExportScope::Whole,
        };
        let bmp = render_export_bitmap(&m, &style, None, &expanded_lite, &legacy_bopt).unwrap();
        assert!(bmp.width > 100 && bmp.height > 60);
        // 根节点背景 #eef2ff 存在成片像素
        let bg_count = bmp
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] == 0xee && p[1] == 0xf2 && p[2] == 0xff && p[3] == 255)
            .count();
        assert!(bg_count > 200, "位图应绘制自定义背景色，像素数={bg_count}");
        // 红色边框/连线
        assert!(bitmap_has_pixel(&bmp, |r, g, b, a| a == 255
            && r > 200
            && g < 90
            && b < 90));
        // 星形云框蓝色填充（18% 混白后的蓝色区域）
        assert!(bitmap_has_pixel(&bmp, |r, g, b, a| a == 255
            && (200..=240).contains(&r)
            && (220..=250).contains(&g)
            && b >= 240
            && !(r == 255 && g == 255 && b == 255)));
        // 叉形绿色下划线
        assert!(bitmap_has_pixel(&bmp, |r, g, b, a| a == 255
            && r < 90
            && (120..=200).contains(&g)
            && b < 110));
        // 位图/编码确定性：重复渲染一致；PNG/JPEG 均可编码且尺寸一致
        let bmp2 = render_export_bitmap(&m, &style, None, &expanded_lite, &legacy_bopt).unwrap();
        assert_eq!(bmp, bmp2);
        let png = encode_bitmap(bmp.clone(), BitmapFormat::Png).unwrap();
        let jpg = encode_bitmap(bmp.clone(), BitmapFormat::Jpeg).unwrap();
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&jpg[..3], &[0xFF, 0xD8, 0xFF]);
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!((decoded.width(), decoded.height()), (bmp.width, bmp.height));
        // 无样式地图的位图与带样式位图不同（证明自定义外观/云框/边框参与渲染）
        fn strip_look(n: &mut Node) {
            n.style = None;
            n.background = None;
            n.color = None;
            n.max_width = None;
            n.wrap = None;
            n.padding_x = None;
            n.padding_y = None;
            n.border_color = None;
            n.border_width = None;
            n.border_dash = None;
            n.font = None;
            n.icons.clear();
            n.cloud = None;
            n.cloud_shape = None;
            n.edge = None;
            for c in &mut n.children {
                strip_look(c);
            }
        }
        let mut plain = m.clone();
        strip_look(&mut plain.root);
        let bmp_plain =
            render_export_bitmap(&plain, &style, None, &expanded_lite, &legacy_bopt).unwrap();
        assert_ne!(bmp.rgba, bmp_plain.rgba);

        // T55 折叠选项接入 T56 位图：当前折叠导出的位图比展开导出更小（隐藏后代被裁剪）
        let current_lite = ExportOptions {
            fold: ExportFold::Current,
            ..expanded_lite
        };
        let bmp_current =
            render_export_bitmap(&m, &style, None, &current_lite, &legacy_bopt).unwrap();
        let bmp_expanded =
            render_export_bitmap(&m, &style, None, &expanded_lite, &legacy_bopt).unwrap();
        assert!(
            (bmp_current.width as u64) * (bmp_current.height as u64)
                < (bmp_expanded.width as u64) * (bmp_expanded.height as u64),
            "当前折叠位图应小于展开位图：{}×{} vs {}×{}",
            bmp_current.width,
            bmp_current.height,
            bmp_expanded.width,
            bmp_expanded.height
        );
        // 备注附录选项接入 T56：含备注附录的位图比不含更高，且样式仍渲染
        let with_notes = ExportOptions {
            fold: ExportFold::Expanded,
            include_notes: true,
            notes_appendix: true,
            scope: ExportScope::Whole,
        };
        let bmp_notes = render_export_bitmap(&m, &style, None, &with_notes, &legacy_bopt).unwrap();
        assert!(bmp_notes.height > bmp_expanded.height);
        assert!(bitmap_has_pixel(&bmp_notes, |r, g, b, a| a == 255
            && r == 0xee
            && g == 0xf2
            && b == 0xff));
        // 导出全过程不修改原文档（含折叠状态、备注、时间与样式字段）
        assert_eq!(crate::mm::to_xml(&m).unwrap(), before);
        assert!(m.find(b).unwrap().folded);
        assert_eq!(m.find(b1).unwrap().text, "隐藏后代");
    }

    /// T39：箭头形状/方向/倾斜控制点在 SVG 与 PNG/JPEG 离屏导出中与画布一致生效。
    #[test]
    fn t39_箭头形状方向倾斜在svg与位图导出一致生效() {
        use crate::model::ArrowLink;
        let build = |with_inclinations: bool, with_arrows: bool| -> MindMap {
            let mut m = MindMap::with_root_text("箭头根");
            let a = m.add_child(1, "源", None).unwrap();
            let b = m.add_child(1, "目标", None).unwrap();
            m.find_mut(a).unwrap().file_id = Some("ID_A".into());
            m.find_mut(b).unwrap().file_id = Some("ID_B".into());
            if with_arrows {
                // 直线 + 双向箭头
                m.find_mut(a).unwrap().arrowlinks.push(ArrowLink {
                    destination: "ID_B".into(),
                    target: Some(b),
                    start_arrow: Some("Default".into()),
                    end_arrow: Some("Default".into()),
                    color: Some("#ff0000".into()),
                    extra_attrs: vec![
                        ("ID".into(), "Arrow_ID_svg".into()),
                        ("SHAPE".into(), "LINE".into()),
                    ],
                });
                // 默认曲线 + 仅终点箭头（带/不带倾斜控制点）
                m.find_mut(a).unwrap().arrowlinks.push(ArrowLink {
                    destination: "ID_B".into(),
                    target: Some(b),
                    start_arrow: Some("None".into()),
                    end_arrow: Some("Default".into()),
                    color: Some("#0000ff".into()),
                    extra_attrs: if with_inclinations {
                        vec![
                            ("SHAPE".into(), "CUBIC_CURVE".into()),
                            ("STARTINCLINATION".into(), "-40;30;".into()),
                            ("ENDINCLINATION".into(), "50;-20;".into()),
                        ]
                    } else {
                        vec![("SHAPE".into(), "CUBIC_CURVE".into())]
                    },
                });
            }
            m
        };
        let style = LayoutStyle::default();
        let measure = |n: &crate::model::Node, f: f32| {
            egui::vec2(n.text.chars().count() as f32 * f * 0.6, f * 1.2)
        };
        let m = build(true, true);
        let lay = crate::layout::layout(&m, &style, measure);
        let svg = to_svg_with_base(&m, &lay, &style, None);
        assert!(svg.contains(" L "), "LINE 形状应导出为直线路径");
        assert!(svg.contains(" C "), "默认曲线应导出为三次贝塞尔路径");
        assert!(svg.contains("stroke=\"#ff0000\""), "箭头颜色应保留");
        assert!(svg.contains("stroke=\"#0000ff\""));
        // 双向箭头 2 个 + 单向箭头 1 个 = 至少 3 个箭头多边形
        let polygons = svg.matches("<polygon").count();
        assert!(
            polygons >= 3,
            "应导出起止箭头（双向 2 + 终点 1），实际 polygon={polygons}\n{svg}"
        );
        // 导出只读：未知扩展属性（ID）与倾斜控制点原样保留
        let a = m.find_by_file_id("ID_A").unwrap();
        let arrows = &m.find(a).unwrap().arrowlinks;
        assert_eq!(arrows[0].extra_value("ID"), Some("Arrow_ID_svg"));
        assert_eq!(arrows[1].extra_value("STARTINCLINATION"), Some("-40;30;"));
        // 倾斜控制点改变曲线：与无倾斜版本仅蓝色曲线路径不同
        let m2 = build(false, true);
        let lay2 = crate::layout::layout(&m2, &style, measure);
        let svg2 = to_svg_with_base(&m2, &lay2, &style, None);
        let blue_path = |s: &str| {
            s.lines()
                .find(|l| l.contains("stroke=\"#0000ff\""))
                .unwrap_or("")
                .to_string()
        };
        assert!(!blue_path(&svg).is_empty());
        assert_ne!(
            blue_path(&svg),
            blue_path(&svg2),
            "启停倾斜控制点应改变导出的曲线路径"
        );
        // 位图：带箭头与不带箭头的像素不同，且出现红/蓝箭头颜色
        let bopt = BitmapOptions {
            size: BitmapSize::Scale(1.0),
            transparent: true,
        };
        let opts = ExportOptions::default();
        let bmp = render_export_bitmap(&m, &style, None, &opts, &bopt).unwrap();
        let bmp_no_arrows =
            render_export_bitmap(&build(true, false), &style, None, &opts, &bopt).unwrap();
        assert_ne!(
            bmp.rgba, bmp_no_arrows.rgba,
            "位图导出应绘制箭头（与无箭头输出不同）"
        );
        assert!(
            bmp.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] > 180 && p[1] < 100 && p[2] < 100 && p[3] > 0),
            "位图应出现红色箭头像素"
        );
        assert!(
            bmp.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[2] > 180 && p[0] < 100 && p[1] < 100 && p[3] > 0),
            "位图应出现蓝色箭头像素"
        );
        // PNG / JPEG 编码成功（同样带箭头数据）
        let png = export_bitmap_bytes(&m, &style, None, &opts, &bopt, BitmapFormat::Png).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        let jpg = export_bitmap_bytes(&m, &style, None, &opts, &bopt, BitmapFormat::Jpeg).unwrap();
        assert!(jpg.starts_with(&[0xFF, 0xD8]));
    }

    /// T59：分页计划覆盖全部节点（含边缘节点）；单页适配时全部节点完整落在第 1 页。
    #[test]
    fn t59_打印分页覆盖全部节点与边缘节点() {
        let mut map = MindMap::with_root_text("分页覆盖根");
        for i in 0..80 {
            map.add_child(1, format!("分页节点 {i:02} 较长标题用于覆盖测试"), None)
                .unwrap();
        }
        map.add_child(1, "最右边缘节点ABC", None).unwrap();
        map.add_child(1, "最下边缘节点ABC", None).unwrap();
        let style = LayoutStyle::default();
        let mut opts = crate::print::PrintOptions {
            fit: crate::print::PrintFit::Tile,
            scale: 1.0,
            ..crate::print::PrintOptions::default()
        };
        let scene = prepare_print_scene(&map, &style, None, &opts).unwrap();
        assert!(
            scene.plan.page_count() >= 2,
            "测试导图应拼成多页：{}",
            scene.plan.page_count()
        );
        // 每个节点的中心与四角都至少落在某一页的源矩形内（页缝可能把节点分到两页，但绝不丢）。
        let ox = scene.geo.ox;
        let oy = scene.geo.oy;
        for (id, node_box) in &scene.layout.boxes {
            let r = node_box.rect;
            let points = [
                (r.center().x + ox, r.center().y + oy),
                (r.left() + ox, r.top() + oy),
                (r.right() + ox, r.top() + oy),
                (r.left() + ox, r.bottom() + oy),
                (r.right() + ox, r.bottom() + oy),
            ];
            for (x, y) in points {
                assert!(
                    scene.plan.covers_point(x, y),
                    "节点 {id:?} 的点 ({x:.1},{y:.1}) 未被任何页覆盖"
                );
            }
        }
        // 单页适配：全部节点矩形完整落在唯一的第 1 页源矩形内，不被裁切。
        opts.fit = crate::print::PrintFit::SinglePage;
        let scene = prepare_print_scene(&map, &style, None, &opts).unwrap();
        assert_eq!(scene.plan.page_count(), 1);
        for (id, node_box) in &scene.layout.boxes {
            let r = node_box.rect;
            assert!(
                scene.plan.contains_rect(
                    r.left() + scene.geo.ox,
                    r.top() + scene.geo.oy,
                    r.width(),
                    r.height()
                ),
                "单页适配应完整包含节点 {id:?}"
            );
        }
    }
}
