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

use crate::model::{ArrowLink, EdgeStyle, MindMap, Node, NodeFont, NodeId};
use anyhow::{bail, Context, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::{HashMap, HashSet};

/// 默认写出的 FreeMind 版本号
pub const DEFAULT_VERSION: &str = "1.0.1";

/// 节点属性的已知键；其余属性会原样保留在 `extra_attrs` 中
const KNOWN_NODE_ATTRS: &[&str] = &[
    "ID",
    "TEXT",
    "POSITION",
    "FOLDED",
    "COLOR",
    "BACKGROUND_COLOR",
    "LINK",
    "STYLE",
    "VSHIFT",
    "ENCRYPTED_CONTENT",
    "LOCALIZED_TEXT",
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
                if name == "map" {
                    in_map = true;
                    if let Some(v) = attr_of(&e, "VERSION") {
                        version = Some(v);
                    }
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

/// 读取元素全部属性到 HashMap（键转大写，值做 XML 反转义）。
fn attr_map(e: &BytesStart) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for a in e.attributes().flatten() {
        let key = String::from_utf8_lossy(a.key.as_ref()).to_uppercase();
        let val = a
            .unescape_value()
            .map(|v| v.into_owned())
            .unwrap_or_default();
        m.insert(key, val);
    }
    m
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

/// 读取 `<richcontent>` 内的文本（NOTE 备注），保留段落换行。
fn read_richcontent(reader: &mut Reader<&[u8]>) -> Result<String> {
    let mut depth = 1usize;
    let mut buf = String::new();
    loop {
        match reader.read_event().context("解析备注内容失败")? {
            Event::Start(e) => {
                depth += 1;
                let name = local_name(e.name().as_ref());
                if name == "li" {
                    buf.push('\n');
                    buf.push('•');
                    buf.push(' ');
                }
            }
            Event::Empty(e) => {
                if local_name(e.name().as_ref()) == "br" {
                    buf.push('\n');
                }
            }
            Event::End(e) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                let name = local_name(e.name().as_ref());
                if name == "p" || name == "div" || name == "li" || name == "tr" {
                    buf.push('\n');
                }
            }
            Event::Text(t) => {
                buf.push_str(&t.unescape().unwrap_or_default());
            }
            Event::CData(t) => {
                buf.push_str(&String::from_utf8_lossy(&t));
            }
            Event::Eof => break,
            _ => {}
        }
        if depth > 500 {
            bail!("备注内容嵌套过深");
        }
    }
    Ok(clean_note(&buf))
}

/// 清理备注文本：去掉 HTML 缩进空白、压缩连续空行。
fn clean_note(raw: &str) -> String {
    let mut out = String::new();
    let mut blank = 0usize;
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
            if blank > 0 {
                out.push('\n');
            }
        }
        out.push_str(t);
        blank = 0;
    }
    out.trim().to_string()
}

/// 根据属性构造节点（`<node>` 的开始标签与自闭合标签共用）。
fn node_from_attrs(attrs: &HashMap<String, String>, id: NodeId) -> Node {
    let mut node = Node::new(
        id,
        attrs
            .get("TEXT")
            .cloned()
            .or_else(|| attrs.get("LOCALIZED_TEXT").cloned())
            .unwrap_or_default(),
    );
    node.file_id = attrs.get("ID").cloned();
    node.position = attrs.get("POSITION").map(|s| s.to_lowercase());
    node.folded = attrs.get("FOLDED").map(|v| v == "true").unwrap_or(false);
    node.color = attrs.get("COLOR").cloned();
    node.background = attrs.get("BACKGROUND_COLOR").cloned();
    node.link = attrs.get("LINK").cloned();
    node.style = attrs.get("STYLE").cloned();
    for (k, v) in attrs {
        if !KNOWN_NODE_ATTRS.contains(&k.as_str()) {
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

    let attrs = attr_map(&start);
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
                        node.cloud = attr_of(&e, "COLOR");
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
                        let content = read_richcontent(reader)?;
                        if ty == "NOTE" && !content.trim().is_empty() {
                            node.note = Some(content);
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
                        let child_attrs = attr_map(&e);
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
                    "cloud" => node.cloud = attr_of(&e, "COLOR"),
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
    out.push_str(&format!("<map version=\"{}\">\n", esc(version)));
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
        attrs.push_str(&format!(" ID=\"{}\"", esc(fid)));
    }
    attrs.push_str(&format!(" TEXT=\"{}\"", esc(&n.text)));
    // 根节点的 POSITION 无意义，跳过
    if !is_root {
        if let Some(p) = &n.position {
            if p == "left" || p == "right" {
                attrs.push_str(&format!(" POSITION=\"{}\"", esc(p)));
            }
        }
    }
    if n.folded {
        attrs.push_str(" FOLDED=\"true\"");
    }
    if let Some(c) = &n.color {
        attrs.push_str(&format!(" COLOR=\"{}\"", esc(c)));
    }
    if let Some(c) = &n.background {
        attrs.push_str(&format!(" BACKGROUND_COLOR=\"{}\"", esc(c)));
    }
    if let Some(l) = &n.link {
        attrs.push_str(&format!(" LINK=\"{}\"", esc(l)));
    }
    if let Some(s) = &n.style {
        attrs.push_str(&format!(" STYLE=\"{}\"", esc(s)));
    }
    for (k, v) in &n.extra_attrs {
        attrs.push_str(&format!(" {}=\"{}\"", k, esc(v)));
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
            s.push_str(&format!(" NAME=\"{}\"", esc(name)));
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
        out.push_str(&format!("{}  <icon BUILTIN=\"{}\"/>\n", indent, esc(icon)));
    }

    // 云框
    if let Some(c) = &n.cloud {
        out.push_str(&format!("{}  <cloud COLOR=\"{}\"/>\n", indent, esc(c)));
    }

    // 连线
    if let Some(e) = &n.edge {
        let mut s = String::from(&indent);
        s.push_str("  <edge");
        if let Some(c) = &e.color {
            s.push_str(&format!(" COLOR=\"{}\"", esc(c)));
        }
        if let Some(st) = &e.style {
            s.push_str(&format!(" STYLE=\"{}\"", esc(st)));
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
        s.push_str(&format!("  <arrowlink DESTINATION=\"{}\"", esc(&dest)));
        if let Some(v) = &a.start_arrow {
            s.push_str(&format!(" STARTARROW=\"{}\"", esc(v)));
        }
        if let Some(v) = &a.end_arrow {
            s.push_str(&format!(" ENDARROW=\"{}\"", esc(v)));
        }
        if let Some(v) = &a.color {
            s.push_str(&format!(" COLOR=\"{}\"", esc(v)));
        }
        s.push_str("/>\n");
        out.push_str(&s);
    }

    // 自定义属性
    for (k, v) in &n.attributes {
        out.push_str(&format!(
            "{}  <attribute NAME=\"{}\" VALUE=\"{}\"/>\n",
            indent,
            esc(k),
            esc(v)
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

    // 子节点
    for c in &n.children {
        write_node(out, c, depth + 1, ids, false)?;
    }

    out.push_str(&indent);
    out.push_str("</node>\n");
    Ok(())
}

/// XML 属性/文本转义。
fn esc(s: &str) -> String {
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
            Some("这是备注第一行\n\n第二行 & 特殊字符 <tag>")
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
}
