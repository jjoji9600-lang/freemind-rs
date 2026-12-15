//! FreeMind / Freeplane `.mm` 文件的读取与写出。
//!
//! 支持的结构（与原文件一一对应）：
//! - `<map version="...">` + `<node TEXT="...">` 递归树
//! - 节点属性：`ID` `TEXT` `POSITION` `FOLDED` `COLOR` `BACKGROUND_COLOR` `LINK` `STYLE`
//! - 子元素：`<font>` `<icon>` `<cloud>` `<edge>` `<richcontent TYPE="NOTE">`
//!   `<attribute>` `<arrowlink>`
//!
//! 编码：优先 UTF-8（自动去掉 BOM），失败时回退 GB18030，兼容国内用户用 GBK 保存的老文件。
//! 序列化统一输出 UTF-8，并保留 `map` 的版本号，尽量让 FreeMind/Freeplane 直接打开。

use crate::export::esc_xml;
use crate::model::{ArrowLink, EdgeStyle, MindMap, Node, NodeFont, NodeId};
use anyhow::{bail, Context, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::{HashMap, HashSet};

/// 默认写出的 FreeMind 版本号
pub const DEFAULT_VERSION: &str = "1.0.1";

/// 节点属性的已知键（已映射到 `Node` 结构体字段）；
/// 其余属性（如 VSHIFT、ENCRYPTED_CONTENT、CREATED、MODIFIED 等）原样保留在 `extra_attrs` 中。
const KNOWN_NODE_ATTRS: &[&str] = &[
    "ID",
    "TEXT",
    "POSITION",
    "FOLDED",
    "COLOR",
    "BACKGROUND_COLOR",
    "LINK",
    "STYLE",
];

// ---------------------------------------------------------------------------
// 解析
// ---------------------------------------------------------------------------

/// 从字节流解析出思维导图。
pub fn parse(bytes: &[u8]) -> Result<MindMap> {
    let text = decode(bytes);
    let mut reader = Reader::from_str(&text);
    reader.config_mut().trim_text(false);

    let mut counter: NodeId = 1;
    let mut version: Option<String> = None;
    let mut root: Option<Node> = None;
    let mut in_map = false;

    loop {
        let ev = reader
            .read_event()
            .context("XML 解析失败，文件可能已损坏")?;
        match ev {
            Event::Start(e) => {
                let name = local_name(e.name().as_ref());
                match name.as_str() {
                    "map" => {
                        in_map = true;
                        if let Some(v) = attr_of(&e, "VERSION") {
                            version = Some(v);
                        }
                    }
                    "node" if in_map => {
                        let node = parse_node_inner(&mut reader, &mut counter, 0, Some(e))?;
                        if root.is_none() {
                            root = Some(node);
                        }
                    }
                    _ => skip_element(&mut reader)?,
                }
            }
            Event::Empty(e) => {
                let name = local_name(e.name().as_ref());
                match name.as_str() {
                    "map" => {
                        in_map = true;
                        if let Some(v) = attr_of(&e, "VERSION") {
                            version = Some(v);
                        }
                    }
                    "node" if in_map && root.is_none() => {
                        // 兼容自闭合单节点根：<map><node TEXT="根"/></map>
                        let raw = raw_attrs(&e);
                        let id = counter;
                        counter += 1;
                        root = Some(node_from_attrs(&raw, id));
                    }
                    _ => {}
                }
            }
            Event::Text(_)
            | Event::CData(_)
            | Event::Comment(_)
            | Event::Decl(_)
            | Event::DocType(_)
            | Event::PI(_) => {}
            Event::Eof => break,
            _ => {}
        }
    }

    let root = match root {
        Some(r) => r,
        None => bail!("不是有效的 FreeMind 文件：没有找到 <node> 根节点"),
    };

    let mut map = MindMap::from_root(root, version.unwrap_or_else(|| DEFAULT_VERSION.to_string()));
    map.resolve_arrowlinks();
    map.serialize_ids = map_has_arrowlinks(&map);
    Ok(map)
}

/// 解码文件字节：UTF-8（含 BOM）优先，失败回退 GB18030。
fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            // 中文 Windows 用户的老文件常见 GBK/GB18030 编码
            let (cow, _, _) = encoding_rs::GB18030.decode(bytes);
            cow.into_owned()
        }
    }
}

/// 取元素名（去掉命名空间前缀）。
fn local_name(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw).into_owned();
    match s.rsplit(':').next() {
        Some(v) => v.to_string(),
        None => s,
    }
}

/// 读取元素全部属性（保留原始属性名大小写和顺序，值做 XML 反转义）。
fn raw_attrs(e: &BytesStart) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for a in e.attributes().flatten() {
        let key = String::from_utf8_lossy(a.key.as_ref()).into_owned();
        let val = a
            .unescape_value()
            .map(|v| v.into_owned())
            .unwrap_or_default();
        out.push((key, val));
    }
    out
}

/// 读取元素全部属性到 HashMap（键转大写，值做 XML 反转义）。
fn attr_map(e: &BytesStart) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for (k, v) in raw_attrs(e) {
        m.insert(k.to_uppercase(), v);
    }
    m
}

/// 判断 XML 属性名是否合法（防止异常字符破坏写出 XML）。
fn is_valid_xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let valid_start = first.is_ascii_alphabetic() || first == '_' || first == ':';
    valid_start && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

/// 读取单个属性。
fn attr_of(e: &BytesStart, key: &str) -> Option<String> {
    for a in e.attributes().flatten() {
        let k = String::from_utf8_lossy(a.key.as_ref()).to_uppercase();
        if k == key {
            return a.unescape_value().map(|v| v.into_owned()).ok();
        }
    }
    None
}

/// 跳过当前元素的整个子树（调用前 Start 事件已被消费）。
fn skip_element(reader: &mut Reader<&[u8]>) -> Result<()> {
    let mut depth = 1usize;
    loop {
        match reader.read_event().context("跳过元素时 XML 解析失败")? {
            Event::Start(_) => depth += 1,
            Event::End(_) => {
                depth -= 1;
                if depth == 0 {
                    return Ok(());
                }
            }
            Event::Eof => bail!("XML 结构不完整：元素未闭合"),
            _ => {}
        }
    }
}

/// 读取 `<richcontent>` 内的原始 XML/HTML（用于 TYPE="NODE" 富文本节点）。
///
/// 用 Writer 原样重放事件，保留标签、属性、样式与 `<img>`，不做降级。
fn read_richcontent_raw(reader: &mut Reader<&[u8]>) -> Result<String> {
    let mut writer = quick_xml::Writer::new(Vec::new());
    let mut depth = 1usize;
    loop {
        match reader.read_event().context("解析富文本内容失败")? {
            Event::Start(e) => {
                depth += 1;
                writer
                    .write_event(Event::Start(e))
                    .context("写回富文本标签失败")?;
            }
            Event::End(e) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                writer
                    .write_event(Event::End(e))
                    .context("写回富文本结束标签失败")?;
            }
            Event::Empty(e) => {
                writer
                    .write_event(Event::Empty(e))
                    .context("写回富文本空标签失败")?;
            }
            Event::Text(t) => {
                writer.write_event(Event::Text(t))?;
            }
            Event::CData(t) => {
                writer.write_event(Event::CData(t))?;
            }
            Event::Comment(t) => {
                writer.write_event(Event::Comment(t))?;
            }
            Event::PI(t) => {
                writer.write_event(Event::PI(t))?;
            }
            Event::Eof => bail!("富文本内容未正确闭合"),
            _ => {}
        }
    }
    String::from_utf8(writer.into_inner()).context("富文本内容不是合法 UTF-8")
}

/// 读取 `<richcontent>` 内的文本（NOTE 备注），保留段落换行，跳过 `<head>`/`<style>`。
fn read_richcontent(reader: &mut Reader<&[u8]>) -> Result<String> {
    let mut depth = 1usize;
    let mut skip_head_depth: Option<usize> = None;
    let mut lines: Vec<String> = Vec::new();
    let mut cur_block: Option<String> = None;
    let mut loose = String::new();

    let flush_loose = |loose: &mut String, lines: &mut Vec<String>| {
        let t = loose.trim();
        if !t.is_empty() {
            lines.push(t.to_string());
        }
        loose.clear();
    };

    loop {
        match reader.read_event().context("解析富文本内容失败")? {
            Event::Start(e) => {
                depth += 1;
                if skip_head_depth.is_some() {
                    continue;
                }
                let name = local_name(e.name().as_ref()).to_ascii_lowercase();
                if matches!(name.as_str(), "head" | "style" | "script") {
                    skip_head_depth = Some(depth - 1);
                    continue;
                }
                if matches!(
                    name.as_str(),
                    "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                ) {
                    flush_loose(&mut loose, &mut lines);
                    let mut b = String::new();
                    if name == "li" {
                        b.push_str("• ");
                    }
                    cur_block = Some(b);
                }
            }
            Event::Empty(e) => {
                if skip_head_depth.is_some() {
                    continue;
                }
                let name = local_name(e.name().as_ref()).to_ascii_lowercase();
                if name == "br" {
                    if let Some(b) = cur_block.as_mut() {
                        lines.push(b.trim().to_string());
                        b.clear();
                    } else {
                        flush_loose(&mut loose, &mut lines);
                        lines.push(String::new());
                    }
                } else if matches!(name.as_str(), "p" | "div") {
                    flush_loose(&mut loose, &mut lines);
                    lines.push(String::new());
                }
            }
            Event::End(e) => {
                depth -= 1;
                if let Some(d) = skip_head_depth {
                    if depth == d {
                        skip_head_depth = None;
                    }
                    if depth == 0 {
                        break;
                    }
                    continue;
                }
                if depth == 0 {
                    break;
                }
                let name = local_name(e.name().as_ref()).to_ascii_lowercase();
                if matches!(
                    name.as_str(),
                    "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                ) {
                    if let Some(b) = cur_block.take() {
                        lines.push(b.trim().to_string());
                    }
                }
            }
            Event::Text(t) => {
                if skip_head_depth.is_some() {
                    continue;
                }
                let s = t.unescape().unwrap_or_default();
                if let Some(b) = cur_block.as_mut() {
                    b.push_str(&s);
                } else {
                    loose.push_str(&s);
                }
            }
            Event::CData(t) => {
                if skip_head_depth.is_some() {
                    continue;
                }
                let s = String::from_utf8_lossy(&t);
                if let Some(b) = cur_block.as_mut() {
                    b.push_str(&s);
                } else {
                    loose.push_str(&s);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if depth > 500 {
            bail!("备注内容嵌套过深");
        }
    }
    if let Some(b) = cur_block.take() {
        lines.push(b.trim().to_string());
    }
    flush_loose(&mut loose, &mut lines);

    // 去掉首尾空行，保留段落内部空行（兼容 <p></p>）
    while lines.first().map(|s| s.is_empty()).unwrap_or(false) {
        lines.remove(0);
    }
    while lines.last().map(|s| s.is_empty()).unwrap_or(false) {
        lines.pop();
    }
    Ok(lines.join("\n"))
}

/// 根据原始属性列表构造节点（`<node>` 的开始标签与自闭合标签共用）。
fn node_from_attrs(raw: &[(String, String)], id: NodeId) -> Node {
    let mut upper: HashMap<String, String> = HashMap::with_capacity(raw.len());
    for (k, v) in raw {
        upper.insert(k.to_uppercase(), v.clone());
    }
    let mut node = Node::new(
        id,
        upper
            .get("TEXT")
            .cloned()
            .or_else(|| upper.get("LOCALIZED_TEXT").cloned())
            .unwrap_or_default(),
    );
    node.file_id = upper.get("ID").cloned();
    node.position = upper.get("POSITION").map(|s| s.to_lowercase());
    node.folded = upper.get("FOLDED").map(|v| v == "true").unwrap_or(false);
    node.color = upper.get("COLOR").cloned();
    node.background = upper.get("BACKGROUND_COLOR").cloned();
    node.link = upper.get("LINK").cloned();
    node.style = upper.get("STYLE").cloned();
    for (k, v) in raw {
        let ku = k.to_uppercase();
        if !KNOWN_NODE_ATTRS.contains(&ku.as_str()) {
            node.extra_attrs.push((k.clone(), v.clone()));
        }
    }
    node
}

/// 真正解析节点的函数。`start` 为已读取的 `<node>` 开始标签（若为 None 则再取一个）。
fn parse_node_inner(
    reader: &mut Reader<&[u8]>,
    counter: &mut NodeId,
    depth: usize,
    start: Option<BytesStart>,
) -> Result<Node> {
    if depth > 200 {
        bail!("节点嵌套过深（超过 200 层），文件可能异常");
    }
    let start = match start {
        Some(s) => s,
        None => match reader.read_event().context("读取节点失败")? {
            Event::Start(s) | Event::Empty(s) => s,
            _ => bail!("XML 结构异常：期望 <node>"),
        },
    };

    let attrs = raw_attrs(&start);
    let id = *counter;
    *counter += 1;
    let mut node = node_from_attrs(&attrs, id);

    loop {
        let ev = reader.read_event().context("读取节点子元素失败")?;
        match ev {
            Event::Start(e) => {
                let name = local_name(e.name().as_ref());
                match name.as_str() {
                    "node" => {
                        let child = parse_node_inner(reader, counter, depth + 1, Some(e))?;
                        node.children.push(child);
                    }
                    "font" => {
                        apply_font(&mut node, &attr_map(&e));
                        skip_element(reader)?;
                    }
                    "icon" => {
                        if let Some(b) = attr_of(&e, "BUILTIN") {
                            node.icons.push(b);
                        }
                        skip_element(reader)?;
                    }
                    "cloud" => {
                        // 无 COLOR 属性的 <cloud/> 也需保留（空字符串代表默认云框颜色）
                        node.cloud = Some(attr_of(&e, "COLOR").unwrap_or_default());
                        skip_element(reader)?;
                    }
                    "edge" => {
                        node.edge = Some(parse_edge(&attr_map(&e)));
                        skip_element(reader)?;
                    }
                    "attribute" => {
                        if let (Some(n), Some(v)) = (attr_of(&e, "NAME"), attr_of(&e, "VALUE")) {
                            node.attributes.push((n, v));
                        }
                        skip_element(reader)?;
                    }
                    "arrowlink" => {
                        if let Some(a) = parse_arrowlink(&attr_map(&e)) {
                            node.arrowlinks.push(a);
                        }
                        skip_element(reader)?;
                    }
                    "richcontent" => {
                        let ty = attr_of(&e, "TYPE").unwrap_or_default().to_uppercase();
                        if ty == "NODE" {
                            // 富文本节点：保留原始 HTML（含样式与图片），同时维护纯文本回退
                            let html = read_richcontent_raw(reader)?;
                            if !html.trim().is_empty() {
                                node.rich_html = Some(html.clone());
                                if node.text.trim().is_empty() {
                                    node.text = crate::rich::html_to_plain(&html);
                                }
                            }
                        } else {
                            let content = read_richcontent(reader)?;
                            if !content.trim().is_empty() && ty == "NOTE" {
                                node.note = Some(content);
                            }
                        }
                    }
                    _ => skip_element(reader)?,
                }
            }
            Event::Empty(e) => {
                let name = local_name(e.name().as_ref());
                match name.as_str() {
                    "node" => {
                        // 自闭合子节点：<node TEXT="..."/>
                        let child_attrs = raw_attrs(&e);
                        let child = node_from_attrs(&child_attrs, *counter);
                        *counter += 1;
                        node.children.push(child);
                    }
                    "font" => apply_font(&mut node, &attr_map(&e)),
                    "icon" => {
                        if let Some(b) = attr_of(&e, "BUILTIN") {
                            node.icons.push(b);
                        }
                    }
                    "cloud" => node.cloud = Some(attr_of(&e, "COLOR").unwrap_or_default()),
                    "edge" => node.edge = Some(parse_edge(&attr_map(&e))),
                    "attribute" => {
                        if let (Some(n), Some(v)) = (attr_of(&e, "NAME"), attr_of(&e, "VALUE")) {
                            node.attributes.push((n, v));
                        }
                    }
                    "arrowlink" => {
                        if let Some(a) = parse_arrowlink(&attr_map(&e)) {
                            node.arrowlinks.push(a);
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => {
                if local_name(e.name().as_ref()) == "node" {
                    return Ok(node);
                }
            }
            Event::Eof => bail!("节点未正确闭合"),
            _ => {}
        }
    }
}

fn apply_font(node: &mut Node, a: &HashMap<String, String>) {
    let font = node.font.get_or_insert_with(NodeFont::default);
    if let Some(v) = a.get("NAME") {
        font.name = Some(v.clone());
    }
    if let Some(v) = a.get("SIZE") {
        if let Ok(n) = v.parse::<f32>() {
            font.size = Some(n);
        }
    }
    if let Some(v) = a.get("BOLD") {
        font.bold = v == "true";
    }
    if let Some(v) = a.get("ITALIC") {
        font.italic = v == "true";
    }
}

fn parse_edge(a: &HashMap<String, String>) -> EdgeStyle {
    EdgeStyle {
        color: a.get("COLOR").cloned(),
        style: a.get("STYLE").cloned(),
        width: a.get("WIDTH").and_then(|v| v.parse::<f32>().ok()),
    }
}

fn parse_arrowlink(a: &HashMap<String, String>) -> Option<ArrowLink> {
    let destination = a.get("DESTINATION")?.clone();
    Some(ArrowLink {
        destination,
        target: None,
        start_arrow: a.get("STARTARROW").cloned(),
        end_arrow: a.get("ENDARROW").cloned(),
        color: a.get("COLOR").cloned(),
    })
}

/// 地图中是否存在箭头链接（决定是否需要写出节点 ID）。
fn map_has_arrowlinks(map: &MindMap) -> bool {
    let mut found = false;
    map.for_each(|n| {
        if !n.arrowlinks.is_empty() {
            found = true;
        }
    });
    found
}

// ---------------------------------------------------------------------------
// 序列化
// ---------------------------------------------------------------------------

/// 把思维导图序列化为 FreeMind `.mm` 文本。
pub fn to_xml(map: &MindMap) -> Result<String> {
    // 收集"运行期 id → 文件内 ID"的映射（只在需要时生成，避免污染普通文件）
    let mut ids: HashMap<NodeId, String> = HashMap::new();
    if map.serialize_ids || map_has_arrowlinks(map) {
        let mut used: HashSet<String> = HashSet::new();
        map.for_each(|n| {
            let base = n.file_id.clone().unwrap_or_else(|| format!("ID_{}", n.id));
            let mut candidate = base.clone();
            let mut i = 1;
            while !used.insert(candidate.clone()) {
                candidate = format!("{base}_{i}");
                i += 1;
            }
            ids.insert(n.id, candidate);
        });
    }

    let mut out = String::with_capacity(4096);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<!-- 由 freemind-rs 生成，兼容 FreeMind 0.9+ / Freeplane -->\n");
    let version = if map.version.trim().is_empty() {
        DEFAULT_VERSION
    } else {
        map.version.trim()
    };
    out.push_str(&format!("<map version=\"{}\">\n", esc_xml(version)));
    write_node(&mut out, &map.root, 1, &ids, true)?;
    out.push_str("</map>\n");
    Ok(out)
}

/// 递归写出节点。
fn write_node(
    out: &mut String,
    n: &Node,
    depth: usize,
    ids: &HashMap<NodeId, String>,
    is_root: bool,
) -> Result<()> {
    let indent = "  ".repeat(depth);
    let mut attrs = String::new();

    if let Some(fid) = ids.get(&n.id) {
        attrs.push_str(&format!(" ID=\"{}\"", esc_xml(fid)));
    }
    attrs.push_str(&format!(" TEXT=\"{}\"", esc_xml(&n.text)));
    // 根节点的 POSITION 无意义，跳过
    if !is_root {
        if let Some(p) = &n.position {
            if p == "left" || p == "right" {
                attrs.push_str(&format!(" POSITION=\"{}\"", esc_xml(p)));
            }
        }
    }
    if n.folded {
        attrs.push_str(" FOLDED=\"true\"");
    }
    if let Some(c) = &n.color {
        attrs.push_str(&format!(" COLOR=\"{}\"", esc_xml(c)));
    }
    if let Some(c) = &n.background {
        attrs.push_str(&format!(" BACKGROUND_COLOR=\"{}\"", esc_xml(c)));
    }
    if let Some(l) = &n.link {
        attrs.push_str(&format!(" LINK=\"{}\"", esc_xml(l)));
    }
    if let Some(s) = &n.style {
        attrs.push_str(&format!(" STYLE=\"{}\"", esc_xml(s)));
    }
    for (k, v) in &n.extra_attrs {
        if is_valid_xml_name(k) {
            attrs.push_str(&format!(" {}=\"{}\"", k, esc_xml(v)));
        }
    }

    out.push_str(&indent);
    out.push_str("<node");
    out.push_str(&attrs);
    out.push_str(">\n");

    // 字体
    if let Some(f) = &n.font {
        let mut s = String::from(&indent);
        s.push_str("  <font");
        if let Some(name) = &f.name {
            s.push_str(&format!(" NAME=\"{}\"", esc_xml(name)));
        }
        if let Some(size) = f.size {
            s.push_str(&format!(" SIZE=\"{}\"", num(size)));
        }
        if f.bold {
            s.push_str(" BOLD=\"true\"");
        }
        if f.italic {
            s.push_str(" ITALIC=\"true\"");
        }
        s.push_str("/>\n");
        out.push_str(&s);
    }

    // 图标
    for icon in &n.icons {
        out.push_str(&format!(
            "{}  <icon BUILTIN=\"{}\"/>\n",
            indent,
            esc_xml(icon)
        ));
    }

    // 云框
    if let Some(c) = &n.cloud {
        if c.trim().is_empty() {
            out.push_str(&format!("{}  <cloud/>\n", indent));
        } else {
            out.push_str(&format!("{}  <cloud COLOR=\"{}\"/>\n", indent, esc_xml(c)));
        }
    }

    // 连线
    if let Some(e) = &n.edge {
        let mut s = String::from(&indent);
        s.push_str("  <edge");
        if let Some(c) = &e.color {
            s.push_str(&format!(" COLOR=\"{}\"", esc_xml(c)));
        }
        if let Some(st) = &e.style {
            s.push_str(&format!(" STYLE=\"{}\"", esc_xml(st)));
        }
        if let Some(w) = e.width {
            s.push_str(&format!(" WIDTH=\"{}\"", num(w)));
        }
        s.push_str("/>\n");
        out.push_str(&s);
    }

    // 箭头链接（只写目标仍存在的）
    for a in &n.arrowlinks {
        let dest = match a.target.and_then(|t| ids.get(&t)) {
            Some(d) => d.clone(),
            None => continue,
        };
        let mut s = String::from(&indent);
        s.push_str(&format!("  <arrowlink DESTINATION=\"{}\"", esc_xml(&dest)));
        if let Some(v) = &a.start_arrow {
            s.push_str(&format!(" STARTARROW=\"{}\"", esc_xml(v)));
        }
        if let Some(v) = &a.end_arrow {
            s.push_str(&format!(" ENDARROW=\"{}\"", esc_xml(v)));
        }
        if let Some(v) = &a.color {
            s.push_str(&format!(" COLOR=\"{}\"", esc_xml(v)));
        }
        s.push_str("/>\n");
        out.push_str(&s);
    }

    // 自定义属性
    for (k, v) in &n.attributes {
        out.push_str(&format!(
            "{}  <attribute NAME=\"{}\" VALUE=\"{}\"/>\n",
            indent,
            esc_xml(k),
            esc_xml(v)
        ));
    }

    // 备注
    if let Some(note) = &n.note {
        if !note.trim().is_empty() {
            let mut html = String::new();
            html.push_str("<html><head></head><body>");
            for line in note.lines() {
                if line.trim().is_empty() {
                    html.push_str("<p></p>");
                } else {
                    html.push_str(&format!("<p>{}</p>", esc_html(line)));
                }
            }
            html.push_str("</body></html>");
            out.push_str(&format!(
                "{}  <richcontent TYPE=\"NOTE\">{}</richcontent>\n",
                indent, html
            ));
        }
    }

    // 富文本节点（FreeMind <richcontent TYPE="NODE">）
    if let Some(html) = &n.rich_html {
        if !html.trim().is_empty() {
            out.push_str(&format!(
                "{}  <richcontent TYPE=\"NODE\">{}</richcontent>\n",
                indent, html
            ));
        }
    }

    // 子节点
    for c in &n.children {
        write_node(out, c, depth + 1, ids, false)?;
    }

    out.push_str(&indent);
    out.push_str("</node>\n");
    Ok(())
}

/// 备注里的 HTML 文本转义（不转义引号，保持可读）。
fn esc_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// 数字格式化：整数不带小数点（FreeMind 习惯写 `SIZE="12"` 而不是 `12.0`）。
fn num(v: f32) -> String {
    if (v - v.round()).abs() < f32::EPSILON {
        format!("{}", v.round() as i64)
    } else {
        format!("{v}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<map version="1.0.1">
  <!-- 测试文件 -->
  <node TEXT="根节点" FOLDED="false" COLOR="#0000ff" ID="ID_root">
    <font NAME="SansSerif" SIZE="16" BOLD="true"/>
    <node TEXT="子节点A" POSITION="left" LINK="https://example.com">
      <cloud COLOR="#ff0000"/>
      <node TEXT="孙节点A1"><richcontent TYPE="NOTE"><html><head></head><body>
        <p>这是备注第一行</p>
        <p>第二行 &amp; 特殊字符 &lt;tag&gt;</p>
      </body></html></richcontent></node>
    </node>
    <node TEXT="子节点B" POSITION="right" FOLDED="true">
      <icon BUILTIN="idea"/>
      <edge COLOR="#00ff00" STYLE="bezier" WIDTH="2"/>
      <node TEXT="隐藏的孙节点B1"/>
      <arrowlink DESTINATION="ID_root" STARTARROW="Default" ENDARROW="Default"/>
    </node>
    <node TEXT="子节点C">
      <attribute NAME="优先级" VALUE="高"/>
    </node>
  </node>
</map>
"##;

    #[test]
    fn 解析示例文件() {
        let map = parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(map.version, "1.0.1");
        assert_eq!(map.root.text, "根节点");
        assert_eq!(map.root.background, None);
        assert_eq!(map.root.font.as_ref().unwrap().size, Some(16.0));
        assert!(map.root.font.as_ref().unwrap().bold);
        assert_eq!(map.total_nodes(), 6);

        let a = &map.root.children[0];
        assert_eq!(a.text, "子节点A");
        assert_eq!(a.position.as_deref(), Some("left"));
        assert_eq!(a.link.as_deref(), Some("https://example.com"));
        assert_eq!(a.cloud.as_deref(), Some("#ff0000"));
        assert_eq!(
            a.children[0].note.as_deref(),
            Some("这是备注第一行\n第二行 & 特殊字符 <tag>")
        );

        let b = &map.root.children[1];
        assert!(b.folded);
        assert_eq!(b.icons, vec!["idea"]);
        assert_eq!(b.edge.as_ref().unwrap().width, Some(2.0));
        assert_eq!(b.edge.as_ref().unwrap().style.as_deref(), Some("bezier"));
        // 自闭合子节点也要正确读取 TEXT
        assert_eq!(b.children[0].text, "隐藏的孙节点B1");
        // arrowlink 目标解析
        assert_eq!(b.arrowlinks.len(), 1);
        assert_eq!(b.arrowlinks[0].target, Some(map.root.id));

        let c = &map.root.children[2];
        assert_eq!(c.attributes, vec![("优先级".into(), "高".into())]);
    }

    #[test]
    fn 往返序列化不丢信息() {
        let map = parse(SAMPLE.as_bytes()).unwrap();
        let xml = to_xml(&map).unwrap();
        let again = parse(xml.as_bytes()).unwrap();
        assert_eq!(again.root.text, map.root.text);
        assert_eq!(again.total_nodes(), map.total_nodes());
        assert_eq!(again.version, map.version);
        assert_eq!(again.root.children[0].cloud.as_deref(), Some("#ff0000"));
        assert_eq!(
            again.root.children[1].arrowlinks[0].target,
            Some(again.root.id)
        );
        assert_eq!(
            again.root.children[2].attributes,
            vec![("优先级".into(), "高".into())]
        );
        // 输出应为合法 UTF-8 且带声明
        assert!(xml.starts_with("<?xml"));
        assert!(xml.contains("TEXT=\"根节点\""));
        assert!(!xml.contains("POSITION=\"\""));
    }

    #[test]
    fn 解析空节点与转义() {
        let xml = r#"<map version="0.9.0"><node TEXT="a &amp; b &lt;c&gt; &quot;d&quot;"><node TEXT=""/></node></map>"#;
        let map = parse(xml.as_bytes()).unwrap();
        assert_eq!(map.root.text, "a & b <c> \"d\"");
        assert_eq!(map.root.children.len(), 1);
        assert_eq!(map.root.children[0].text, "");
        let out = to_xml(&map).unwrap();
        assert!(out.contains("TEXT=\"a &amp; b &lt;c&gt; &quot;d&quot;\""));
    }

    #[test]
    fn 兼容_gbk_编码() {
        // "根节点" 的 GBK 编码
        let gbk: &[u8] = &[
            0xB8, 0xF9, 0xBD, 0xDA, 0xB5, 0xE3, // 根节点
        ];
        let mut xml = Vec::new();
        xml.extend_from_slice(b"<map version=\"0.8.0\"><node TEXT=\"");
        xml.extend_from_slice(gbk);
        xml.extend_from_slice(b"\"></node></map>");
        let map = parse(&xml).unwrap();
        assert_eq!(map.root.text, "根节点");
    }

    #[test]
    fn 非导图文件报错() {
        let err = parse(b"<html><body>hi</body></html>").unwrap_err();
        assert!(err.to_string().contains("没有找到"));
    }

    #[test]
    fn 自闭合根节点与无色云框保留() {
        let single = r#"<map version="1.0.1"><node TEXT="孤根"/></map>"#;
        let map = parse(single.as_bytes()).unwrap();
        assert_eq!(map.root.text, "孤根");
        assert_eq!(map.total_nodes(), 1);

        let cloud_xml = r#"<map version="1.0.1"><node TEXT="根"><cloud/></node></map>"#;
        let cmap = parse(cloud_xml.as_bytes()).unwrap();
        assert_eq!(cmap.root.cloud.as_deref(), Some(""));
        let out = to_xml(&cmap).unwrap();
        assert!(out.contains("<cloud/>"));
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(again.root.cloud.as_deref(), Some(""));
    }

    #[test]
    fn 富文本节点保留原始html与纯文本回退() {
        let xml = r#"<map version="1.0.1">
          <node>
            <richcontent TYPE="NODE"><html><head><style>p { margin: 0; }</style></head><body>
              <p>富文本<b>第一行</b></p>
              <p>第二行</p>
            </body></html></richcontent>
          </node>
        </map>"#;
        let map = parse(xml.as_bytes()).unwrap();
        assert_eq!(map.root.text, "富文本第一行\n第二行");
        let html = map.root.rich_html.as_deref().unwrap();
        assert!(html.contains("<b>第一行</b>"));
        assert!(html.contains("<style>p { margin: 0; }</style>"));

        // 写回后再解析，富文本内容仍保留
        let out = to_xml(&map).unwrap();
        assert!(out.contains("<richcontent TYPE=\"NODE\">"));
        let again = parse(out.as_bytes()).unwrap();
        assert!(again
            .root
            .rich_html
            .as_deref()
            .unwrap()
            .contains("<b>第一行</b>"));
    }

    #[test]
    fn 保留加密与大小写扩展属性() {
        let xml = r#"<map version="1.0.1">
          <node TEXT="密文" ENCRYPTED_CONTENT="abc123==" VSHIFT="12" customProp="Hello"/>
        </map>"#;
        let map = parse(xml.as_bytes()).unwrap();
        let out = to_xml(&map).unwrap();
        assert!(out.contains("ENCRYPTED_CONTENT=\"abc123==\""));
        assert!(out.contains("VSHIFT=\"12\""));
        assert!(out.contains("customProp=\"Hello\""));
    }

    #[test]
    fn 多行备注往返幂等() {
        let mut map = MindMap::with_root_text("根");
        map.root.note = Some("第一段\n\n第二段\n第三行".into());
        let xml1 = to_xml(&map).unwrap();
        let map1 = parse(xml1.as_bytes()).unwrap();
        assert_eq!(map1.root.note.as_deref(), Some("第一段\n\n第二段\n第三行"));
        let xml2 = to_xml(&map1).unwrap();
        let map2 = parse(xml2.as_bytes()).unwrap();
        assert_eq!(map2.root.note, map1.root.note);
    }
}
