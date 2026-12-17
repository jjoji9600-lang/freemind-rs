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
use crate::model::{
    ArrowLink, AttributeLayout, AttributeRegistry, AttributeRegistryEntry, EdgeStyle, ExtraXml,
    MindMap, Node, NodeFont, NodeId,
};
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
    "CREATED",
    "MODIFIED",
    // T32 外观与宽度（Freeplane 兼容属性 + 本项目的折行开关）
    "MAX_WIDTH",
    "MAX_WIDTH_QUANTITY",
    "FMR_WRAP",
    "SHAPE_HORIZONTAL_MARGIN",
    "SHAPE_HORIZONTAL_MARGIN_QUANTITY",
    "SHAPE_VERTICAL_MARGIN",
    "SHAPE_VERTICAL_MARGIN_QUANTITY",
    "BORDER_COLOR",
    "BORDER_WIDTH",
    "BORDER_DASH",
];

/// 已知子元素上已映射到模型字段的属性；其余属性会记入保存风险。
const KNOWN_FONT_ATTRS: &[&str] = &["NAME", "SIZE", "BOLD", "ITALIC"];
const KNOWN_ICON_ATTRS: &[&str] = &["BUILTIN"];
const KNOWN_CLOUD_ATTRS: &[&str] = &["COLOR", "SHAPE"];
const KNOWN_EDGE_ATTRS: &[&str] = &["COLOR", "STYLE", "WIDTH", "DASH"];
const KNOWN_ATTRIBUTE_ATTRS: &[&str] = &["NAME", "VALUE"];
const KNOWN_RICHCONTENT_ATTRS: &[&str] = &["TYPE"];

/// 解析 Freeplane Quantity 文本（如 `600.0 px`、`2.0 pt`）或旧式纯数字（如 `2`）。
fn parse_quantity(s: &str) -> Option<f32> {
    let mut parts = s.split_whitespace();
    let first = parts.next()?;
    let value: f32 = first.parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    match parts.next() {
        None => Some(value),
        Some(unit)
            if matches!(
                unit.to_ascii_lowercase().as_str(),
                "px" | "pt" | "mm" | "cm" | "in"
            ) =>
        {
            Some(value)
        }
        _ => None,
    }
}

/// 解析布尔属性：仅接受 `true` / `false`（大小写不敏感）。
fn parse_bool(s: &str) -> Option<bool> {
    let t = s.trim();
    if t.eq_ignore_ascii_case("true") {
        Some(true)
    } else if t.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// 转义 XML 属性值（T05）。
///
/// XML 解析器会把属性中未转义的换行、回车和制表符规范化为空格；
/// 使用字符引用才能在 FreeMind 标题换行往返后仍保持原来的换行符。
fn esc_xml_attr(s: &str) -> String {
    esc_xml(s)
        .replace('\n', "&#10;")
        .replace('\r', "&#13;")
        .replace('\t', "&#9;")
}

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
    let mut map_extra_attrs: Vec<(String, String)> = Vec::new();
    let mut map_extra_before: Vec<String> = Vec::new();
    let mut map_extra_after: Vec<String> = Vec::new();
    let mut attribute_registry = AttributeRegistry::default();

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
                        for (k, v) in raw_attrs(&e) {
                            if k.eq_ignore_ascii_case("version") {
                                version = Some(v);
                            } else {
                                map_extra_attrs.push((k, v));
                            }
                        }
                    }
                    "node" if in_map => {
                        if root.is_none() {
                            let node = parse_node_inner(&mut reader, &mut counter, 0, Some(e))?;
                            root = Some(node);
                        } else {
                            // 根节点之外出现的额外 node：作为 map 级未知元素原样保留
                            let raw = read_element_raw(&mut reader, e)?;
                            map_extra_after.push(raw);
                        }
                    }
                    "attribute_registry" if in_map => {
                        let reg = parse_attribute_registry(&mut reader, e)?;
                        merge_attribute_registry(&mut attribute_registry, reg);
                    }
                    _ if in_map => {
                        // map 级未知元素（含 Freeplane 扩展）：原样保留，不执行
                        let raw = read_element_raw(&mut reader, e)?;
                        if root.is_none() {
                            map_extra_before.push(raw);
                        } else {
                            map_extra_after.push(raw);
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
                        for (k, v) in raw_attrs(&e) {
                            if k.eq_ignore_ascii_case("version") {
                                version = Some(v);
                            } else {
                                map_extra_attrs.push((k, v));
                            }
                        }
                    }
                    "node" if in_map && root.is_none() => {
                        // 兼容自闭合单节点根：<map><node TEXT="根"/></map>
                        let raw = raw_attrs(&e);
                        let id = counter;
                        counter += 1;
                        root = Some(node_from_attrs(&raw, id));
                    }
                    "attribute_registry" if in_map => {
                        let reg = parse_attribute_registry_attrs(&raw_attrs(&e));
                        merge_attribute_registry(&mut attribute_registry, reg);
                    }
                    _ if in_map => {
                        let raw = raw_empty(e)?;
                        if root.is_none() {
                            map_extra_before.push(raw);
                        } else {
                            map_extra_after.push(raw);
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => {
                if local_name(e.name().as_ref()) == "map" {
                    in_map = false;
                }
            }
            Event::Text(_)
            | Event::CData(_)
            | Event::Comment(_)
            | Event::Decl(_)
            | Event::DocType(_)
            | Event::PI(_) => {}
            Event::Eof => break,
        }
    }

    let root = match root {
        Some(r) => r,
        None => bail!("不是有效的 FreeMind 文件：没有找到 <node> 根节点"),
    };

    let mut map = MindMap::from_root(root, version.unwrap_or_else(|| DEFAULT_VERSION.to_string()));
    map.extra_attrs = map_extra_attrs;
    map.extra_xml_before = map_extra_before;
    map.extra_xml_after = map_extra_after;
    map.attribute_registry = attribute_registry;
    map.resolve_arrowlinks();
    // N-02：解析 FreeMind 克隆 hook：完整克隆恢复运行期同步，children-only/嵌套等保留原样并保护。
    map.restore_freemind_clone_hooks();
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

/// 从 NOTE 的原始 HTML 片段重新计算纯文本显示（复用旧版段落/列表提取规则）。
/// T28：常驻备注面板编辑后也用它同步 `note`，保证保存时原样写回富文本。
pub(crate) fn note_plain_from_raw(raw: &str) -> String {
    let wrapped = format!("<richcontent>{raw}</richcontent>");
    let mut reader = Reader::from_str(&wrapped);
    reader.config_mut().trim_text(false);
    if reader.read_event().is_err() {
        return String::new();
    }
    read_richcontent(&mut reader).unwrap_or_default()
}

/// 读取一个未知元素（含开始标签与完整子树）的原始 XML。
fn read_element_raw(reader: &mut Reader<&[u8]>, start: BytesStart<'_>) -> Result<String> {
    let mut writer = quick_xml::Writer::new(Vec::new());
    writer
        .write_event(Event::Start(start))
        .context("写回未知元素开始标签失败")?;
    let mut depth = 1usize;
    loop {
        match reader.read_event().context("读取未知元素失败")? {
            Event::Start(e) => {
                depth += 1;
                writer.write_event(Event::Start(e))?;
            }
            Event::End(e) => {
                depth -= 1;
                writer.write_event(Event::End(e))?;
                if depth == 0 {
                    break;
                }
            }
            Event::Empty(e) => {
                writer.write_event(Event::Empty(e))?;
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
            Event::Decl(t) => {
                writer.write_event(Event::Decl(t))?;
            }
            Event::DocType(t) => {
                writer.write_event(Event::DocType(t))?;
            }
            Event::Eof => bail!("未知元素未正确闭合"),
        }
    }
    String::from_utf8(writer.into_inner()).context("未知元素不是合法 UTF-8")
}

/// 写回一个未知的自闭合元素。
fn raw_empty(start: BytesStart<'_>) -> Result<String> {
    let mut writer = quick_xml::Writer::new(Vec::new());
    writer.write_event(Event::Empty(start))?;
    String::from_utf8(writer.into_inner()).context("未知元素不是合法 UTF-8")
}

/// 记录已知子元素上未映射的属性，供 T04 保存风险提示。
fn record_unknown_child_attrs(
    node: &mut Node,
    element: &str,
    attrs: &[(String, String)],
    known: &[&str],
) {
    for (k, _) in attrs {
        if !known.iter().any(|x| x.eq_ignore_ascii_case(k)) {
            node.add_save_risk(format!("{element} 的未知属性 {k}"), 1);
        }
    }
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
    // T41：创建/修改时间单独保存原始字符串，兼容旧文件中的秒级或其它数值。
    node.created = upper.get("CREATED").cloned();
    node.modified = upper.get("MODIFIED").cloned();
    node.max_width = upper
        .get("MAX_WIDTH")
        .or_else(|| upper.get("MAX_WIDTH_QUANTITY"))
        .and_then(|v| parse_quantity(v));
    node.wrap = upper.get("FMR_WRAP").and_then(|v| parse_bool(v));
    node.padding_x = upper
        .get("SHAPE_HORIZONTAL_MARGIN")
        .or_else(|| upper.get("SHAPE_HORIZONTAL_MARGIN_QUANTITY"))
        .and_then(|v| parse_quantity(v));
    node.padding_y = upper
        .get("SHAPE_VERTICAL_MARGIN")
        .or_else(|| upper.get("SHAPE_VERTICAL_MARGIN_QUANTITY"))
        .and_then(|v| parse_quantity(v));
    node.border_color = upper.get("BORDER_COLOR").cloned();
    node.border_width = upper.get("BORDER_WIDTH").and_then(|v| parse_quantity(v));
    node.border_dash = upper.get("BORDER_DASH").cloned();
    for (k, v) in raw {
        let ku = k.to_uppercase();
        // 已知数值/布尔属性若取值非法，则按未知属性原样保留，避免保存时静默丢弃。
        let keep_extra = if matches!(
            ku.as_str(),
            "MAX_WIDTH"
                | "MAX_WIDTH_QUANTITY"
                | "SHAPE_HORIZONTAL_MARGIN"
                | "SHAPE_HORIZONTAL_MARGIN_QUANTITY"
                | "SHAPE_VERTICAL_MARGIN"
                | "SHAPE_VERTICAL_MARGIN_QUANTITY"
                | "BORDER_WIDTH"
        ) {
            parse_quantity(v).is_none()
        } else if ku == "FMR_WRAP" {
            parse_bool(v).is_none()
        } else {
            !KNOWN_NODE_ATTRS.contains(&ku.as_str())
        };
        if keep_extra {
            node.extra_attrs.push((k.clone(), v.clone()));
        }
    }
    node
}

// ---------------------------------------------------------------------------
// 属性注册表 / 属性表布局（N-03/N-04）
// ---------------------------------------------------------------------------

/// 解析 `<attribute_registry>` 的已知/未知属性（不读取子元素）。
fn parse_attribute_registry_attrs(attrs: &[(String, String)]) -> AttributeRegistry {
    let mut reg = AttributeRegistry::default();
    for (k, v) in attrs {
        match k.to_ascii_uppercase().as_str() {
            "RESTRICTED" => reg.restricted = parse_flag_value(v),
            "SHOW_ATTRIBUTES" => {
                if !v.trim().is_empty() {
                    reg.show_attributes = v.clone();
                } else {
                    reg.extra_attrs.push((k.clone(), v.clone()));
                }
            }
            "FONT_SIZE" => match v.trim().parse::<i32>() {
                Ok(n) if n > 0 => reg.font_size = n,
                // 非法字号保留为未知属性，避免改写时静默丢失原值
                _ => reg.extra_attrs.push((k.clone(), v.clone())),
            },
            _ => reg.extra_attrs.push((k.clone(), v.clone())),
        }
    }
    reg
}

/// 解析 `<attribute_registry>` 开始标签及其子元素。
fn parse_attribute_registry(
    reader: &mut Reader<&[u8]>,
    start: BytesStart<'_>,
) -> Result<AttributeRegistry> {
    let mut reg = parse_attribute_registry_attrs(&raw_attrs(&start));
    loop {
        match reader.read_event().context("解析属性注册表失败")? {
            Event::Start(e) => match local_name(e.name().as_ref()).as_str() {
                "attribute_name" => match parse_attribute_registry_entry(reader, e, true)? {
                    RegistryParsed::Entry(entry) => reg.entries.push(entry),
                    RegistryParsed::Raw(raw) => reg.extra_xml.push(raw),
                },
                _ => {
                    let raw = read_element_raw(reader, e)?;
                    reg.extra_xml.push(raw);
                }
            },
            Event::Empty(e) => match local_name(e.name().as_ref()).as_str() {
                "attribute_name" => match parse_attribute_registry_entry(reader, e, false)? {
                    RegistryParsed::Entry(entry) => reg.entries.push(entry),
                    RegistryParsed::Raw(raw) => reg.extra_xml.push(raw),
                },
                _ => reg.extra_xml.push(raw_empty(e)?),
            },
            Event::End(e) => {
                if local_name(e.name().as_ref()) == "attribute_registry" {
                    break;
                }
            }
            Event::Eof => bail!("属性注册表未正确闭合"),
            _ => {}
        }
    }
    Ok(reg)
}

/// 多个 `<attribute_registry>` 时的合并（保留首个显示设置与未知属性，合并条目）。
fn merge_attribute_registry(dst: &mut AttributeRegistry, src: AttributeRegistry) {
    if dst.is_default() {
        // 首次遇到：直接采用解析结果（含 RESTRICTED/SHOW_ATTRIBUTES/FONT_SIZE）。
        *dst = src;
        return;
    }
    if src.restricted {
        dst.restricted = true;
    }
    if src.show_attributes != AttributeRegistry::SHOW_ALL {
        dst.show_attributes = src.show_attributes;
    }
    if src.font_size != AttributeRegistry::DEFAULT_FONT_SIZE {
        dst.font_size = src.font_size;
    }
    for entry in src.entries {
        if let Some(existing) = dst.entry_mut(&entry.name) {
            existing.visible |= entry.visible;
            existing.restricted |= entry.restricted;
            for value in entry.values {
                if !existing.values.contains(&value) {
                    existing.values.push(value);
                }
            }
            existing.extra_attrs.extend(entry.extra_attrs);
            existing.extra_xml.extend(entry.extra_xml);
        } else {
            dst.entries.push(entry);
        }
    }
    dst.extra_attrs.extend(src.extra_attrs);
    dst.extra_xml.extend(src.extra_xml);
}

/// 注册表条目解析结果：正常条目或缺少 NAME 的原样 XML。
enum RegistryParsed {
    Entry(AttributeRegistryEntry),
    Raw(String),
}

/// 属性标志解析：FreeMind 以属性“存在”表示 true；显式 `false` 视为关闭。
fn parse_flag_value(raw: &str) -> bool {
    parse_bool(raw).unwrap_or(true)
}

fn parse_attribute_registry_entry(
    reader: &mut Reader<&[u8]>,
    start: BytesStart<'_>,
    has_children: bool,
) -> Result<RegistryParsed> {
    let attrs = raw_attrs(&start);
    let name = attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("NAME"))
        .map(|(_, v)| v.clone());
    let Some(name) = name.filter(|n| !n.is_empty()) else {
        // 缺少 NAME：整段原样保留，避免丢失无法映射的扩展信息
        let raw = if has_children {
            read_element_raw(reader, start)?
        } else {
            raw_empty(start)?
        };
        return Ok(RegistryParsed::Raw(raw));
    };
    let mut entry = AttributeRegistryEntry {
        name,
        ..Default::default()
    };
    for (k, v) in &attrs {
        match k.to_ascii_uppercase().as_str() {
            "NAME" => {}
            "VISIBLE" => entry.visible = parse_flag_value(v),
            "RESTRICTED" => entry.restricted = parse_flag_value(v),
            _ => entry.extra_attrs.push((k.clone(), v.clone())),
        }
    }
    if !has_children {
        return Ok(RegistryParsed::Entry(entry));
    }
    loop {
        match reader.read_event().context("解析属性注册表条目失败")? {
            Event::Start(e) => match local_name(e.name().as_ref()).as_str() {
                "attribute_value" => {
                    // 非自闭合的 attribute_value 不是标准结构：整段原样保留
                    let raw = read_element_raw(reader, e)?;
                    entry.extra_xml.push(raw);
                }
                _ => {
                    let raw = read_element_raw(reader, e)?;
                    entry.extra_xml.push(raw);
                }
            },
            Event::Empty(e) => match local_name(e.name().as_ref()).as_str() {
                "attribute_value" => {
                    let attrs = raw_attrs(&e);
                    let mut value = None;
                    let mut has_unknown = false;
                    for (k, v) in &attrs {
                        if k.eq_ignore_ascii_case("VALUE") {
                            value = Some(v.clone());
                        } else {
                            has_unknown = true;
                        }
                    }
                    match value {
                        Some(v) if !has_unknown => {
                            if !entry.values.contains(&v) {
                                entry.values.push(v);
                            }
                        }
                        _ => entry.extra_xml.push(raw_empty(e)?),
                    }
                }
                _ => entry.extra_xml.push(raw_empty(e)?),
            },
            Event::End(e) => {
                if local_name(e.name().as_ref()) == "attribute_name" {
                    break;
                }
            }
            Event::Eof => bail!("属性注册表条目未正确闭合"),
            _ => {}
        }
    }
    Ok(RegistryParsed::Entry(entry))
}

/// 解析 `<attribute_layout>` 的已知/未知属性。
fn parse_attribute_layout_attrs(attrs: &[(String, String)]) -> AttributeLayout {
    let mut layout = AttributeLayout::default();
    for (k, v) in attrs {
        match k.to_ascii_uppercase().as_str() {
            "NAME_WIDTH" => match v.trim().parse::<i32>() {
                Ok(w) => layout.name_width = w,
                Err(_) => layout.extra_attrs.push((k.clone(), v.clone())),
            },
            "VALUE_WIDTH" => match v.trim().parse::<i32>() {
                Ok(w) => layout.value_width = w,
                Err(_) => layout.extra_attrs.push((k.clone(), v.clone())),
            },
            _ => layout.extra_attrs.push((k.clone(), v.clone())),
        }
    }
    layout
}

/// 解析 `<attribute_layout>` 开始标签及其子元素（正常为空元素；未知子元素原样保留）。
fn parse_attribute_layout(
    reader: &mut Reader<&[u8]>,
    start: BytesStart<'_>,
) -> Result<AttributeLayout> {
    let mut layout = parse_attribute_layout_attrs(&raw_attrs(&start));
    loop {
        match reader.read_event().context("解析属性表布局失败")? {
            Event::Start(e) => layout.extra_xml.push(read_element_raw(reader, e)?),
            Event::Empty(e) => layout.extra_xml.push(raw_empty(e)?),
            Event::End(e) => {
                if local_name(e.name().as_ref()) == "attribute_layout" {
                    break;
                }
            }
            Event::Eof => bail!("属性表布局未正确闭合"),
            _ => {}
        }
    }
    Ok(layout)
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
                        let attrs = raw_attrs(&e);
                        record_unknown_child_attrs(&mut node, "font", &attrs, KNOWN_FONT_ATTRS);
                        apply_font(&mut node, &attr_map(&e));
                        skip_element(reader)?;
                    }
                    "icon" => {
                        let attrs = raw_attrs(&e);
                        record_unknown_child_attrs(&mut node, "icon", &attrs, KNOWN_ICON_ATTRS);
                        if let Some(b) = attr_of(&e, "BUILTIN") {
                            node.icons.push(b);
                        } else {
                            node.add_save_risk("icon 缺少 BUILTIN（未保留）", 1);
                        }
                        skip_element(reader)?;
                    }
                    "cloud" => {
                        let attrs = raw_attrs(&e);
                        record_unknown_child_attrs(&mut node, "cloud", &attrs, KNOWN_CLOUD_ATTRS);
                        if node.cloud.is_some() {
                            node.add_save_risk("重复的 cloud 元素（仅保留最后一个）", 1);
                        }
                        // 无 COLOR 属性的 <cloud/> 也需保留（空字符串代表默认云框颜色）
                        node.cloud = Some(attr_of(&e, "COLOR").unwrap_or_default());
                        node.cloud_shape = attr_of(&e, "SHAPE").filter(|s| !s.trim().is_empty());
                        skip_element(reader)?;
                    }
                    "edge" => {
                        let attrs = raw_attrs(&e);
                        record_unknown_child_attrs(&mut node, "edge", &attrs, KNOWN_EDGE_ATTRS);
                        if node.edge.is_some() {
                            node.add_save_risk("重复的 edge 元素（仅保留最后一个）", 1);
                        }
                        node.edge = Some(parse_edge(&attr_map(&e)));
                        skip_element(reader)?;
                    }
                    "attribute" => {
                        let attrs = raw_attrs(&e);
                        record_unknown_child_attrs(
                            &mut node,
                            "attribute",
                            &attrs,
                            KNOWN_ATTRIBUTE_ATTRS,
                        );
                        if let (Some(n), Some(v)) = (attr_of(&e, "NAME"), attr_of(&e, "VALUE")) {
                            node.attributes.push((n, v));
                        } else {
                            node.add_save_risk("缺少 NAME 或 VALUE 的 attribute（未保留）", 1);
                        }
                        skip_element(reader)?;
                    }
                    "attribute_layout" => {
                        node.attribute_layout = parse_attribute_layout(reader, e)?;
                    }
                    "arrowlink" => {
                        let attrs = raw_attrs(&e);
                        if let Some(a) = parse_arrowlink(&attrs) {
                            node.arrowlinks.push(a);
                        } else {
                            node.add_save_risk("缺少 DESTINATION 的 arrowlink（未保留）", 1);
                        }
                        skip_element(reader)?;
                    }
                    "freemind-rs-links" => {
                        // T38 多链接扩展：先完整读取原文，再尝试按已知结构解析；
                        // 结构不符时按未知元素原样保留（不静默丢失）。
                        let raw = read_element_raw(reader, e)?;
                        match parse_extra_links_from_raw(&raw) {
                            Some(links) => node.extra_links.extend(links),
                            None => node.extra_xml.push(ExtraXml {
                                after_children: node.children.len(),
                                raw,
                            }),
                        }
                    }
                    "richcontent" => {
                        let ty = attr_of(&e, "TYPE").unwrap_or_default().to_uppercase();
                        if ty != "NODE" && ty != "NOTE" {
                            // 未知或缺失 TYPE 的 richcontent：作为扩展元素原样保留
                            let raw = read_element_raw(reader, e)?;
                            node.extra_xml.push(ExtraXml {
                                after_children: node.children.len(),
                                raw,
                            });
                        } else {
                            let attrs = raw_attrs(&e);
                            record_unknown_child_attrs(
                                &mut node,
                                "richcontent",
                                &attrs,
                                KNOWN_RICHCONTENT_ATTRS,
                            );
                            let raw = read_richcontent_raw(reader)?;
                            if ty == "NODE" {
                                if !raw.trim().is_empty() {
                                    if node.rich_html.is_some() {
                                        node.add_save_risk(
                                            "重复的富文本 NODE 内容（仅保留最后一个）",
                                            1,
                                        );
                                    }
                                    node.rich_html = Some(raw.clone());
                                    if node.text.trim().is_empty() {
                                        node.text = crate::rich::html_to_plain(&raw);
                                    }
                                }
                            } else if !raw.trim().is_empty() {
                                if node.note_html.is_some() || node.note.is_some() {
                                    node.add_save_risk("重复的 NOTE 备注（仅保留最后一个）", 1);
                                }
                                let plain = note_plain_from_raw(&raw);
                                node.note_html = Some(raw);
                                node.note = if plain.trim().is_empty() {
                                    None
                                } else {
                                    Some(plain)
                                };
                            }
                        }
                    }
                    _ => {
                        let raw = read_element_raw(reader, e)?;
                        node.extra_xml.push(ExtraXml {
                            after_children: node.children.len(),
                            raw,
                        });
                    }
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
                    "font" => {
                        let attrs = raw_attrs(&e);
                        record_unknown_child_attrs(&mut node, "font", &attrs, KNOWN_FONT_ATTRS);
                        apply_font(&mut node, &attr_map(&e));
                    }
                    "icon" => {
                        let attrs = raw_attrs(&e);
                        record_unknown_child_attrs(&mut node, "icon", &attrs, KNOWN_ICON_ATTRS);
                        if let Some(b) = attr_of(&e, "BUILTIN") {
                            node.icons.push(b);
                        } else {
                            node.add_save_risk("icon 缺少 BUILTIN（未保留）", 1);
                        }
                    }
                    "cloud" => {
                        let attrs = raw_attrs(&e);
                        record_unknown_child_attrs(&mut node, "cloud", &attrs, KNOWN_CLOUD_ATTRS);
                        if node.cloud.is_some() {
                            node.add_save_risk("重复的 cloud 元素（仅保留最后一个）", 1);
                        }
                        node.cloud = Some(attr_of(&e, "COLOR").unwrap_or_default());
                        node.cloud_shape = attr_of(&e, "SHAPE").filter(|s| !s.trim().is_empty());
                    }
                    "edge" => {
                        let attrs = raw_attrs(&e);
                        record_unknown_child_attrs(&mut node, "edge", &attrs, KNOWN_EDGE_ATTRS);
                        if node.edge.is_some() {
                            node.add_save_risk("重复的 edge 元素（仅保留最后一个）", 1);
                        }
                        node.edge = Some(parse_edge(&attr_map(&e)));
                    }
                    "attribute" => {
                        let attrs = raw_attrs(&e);
                        record_unknown_child_attrs(
                            &mut node,
                            "attribute",
                            &attrs,
                            KNOWN_ATTRIBUTE_ATTRS,
                        );
                        if let (Some(n), Some(v)) = (attr_of(&e, "NAME"), attr_of(&e, "VALUE")) {
                            node.attributes.push((n, v));
                        } else {
                            node.add_save_risk("缺少 NAME 或 VALUE 的 attribute（未保留）", 1);
                        }
                    }
                    "attribute_layout" => {
                        let attrs = raw_attrs(&e);
                        node.attribute_layout = parse_attribute_layout_attrs(&attrs);
                    }
                    "arrowlink" => {
                        let attrs = raw_attrs(&e);
                        if let Some(a) = parse_arrowlink(&attrs) {
                            node.arrowlinks.push(a);
                        } else {
                            node.add_save_risk("缺少 DESTINATION 的 arrowlink（未保留）", 1);
                        }
                    }
                    "freemind-rs-links" => {
                        // 空扩展元素不含额外链接；原样保留以便无损往返。
                        let raw = raw_empty(e)?;
                        node.extra_xml.push(ExtraXml {
                            after_children: node.children.len(),
                            raw,
                        });
                    }
                    "richcontent" => {
                        let ty = attr_of(&e, "TYPE").unwrap_or_default().to_uppercase();
                        if ty != "NODE" && ty != "NOTE" {
                            let raw = raw_empty(e)?;
                            node.extra_xml.push(ExtraXml {
                                after_children: node.children.len(),
                                raw,
                            });
                        }
                    }
                    _ => {
                        let raw = raw_empty(e)?;
                        node.extra_xml.push(ExtraXml {
                            after_children: node.children.len(),
                            raw,
                        });
                    }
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

/// 解析 freemind-rs 多链接扩展元素原文（T38）。
///
/// 仅当结构完全符合 `<freemind-rs-links><link VALUE="..."/>...</freemind-rs-links>` 时
/// 返回 `Some`；根/子元素属性、未知子元素或非空白文本都会返回 `None`，由调用方按
/// 未知元素原样保留，避免静默丢弃扩展数据。
fn parse_extra_links_from_raw(raw: &str) -> Option<Vec<String>> {
    let mut reader = Reader::from_str(raw);
    reader.config_mut().trim_text(true);
    let mut links = Vec::new();
    // 0 = 根元素之外，1 = 根元素内、link 之外，>=2 不允许
    let mut depth = 0usize;
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) => {
                let name = local_name(e.name().as_ref());
                if depth == 0 {
                    if name != "freemind-rs-links" || e.attributes().count() != 0 {
                        return None;
                    }
                } else if depth == 1 {
                    if name != "link" {
                        return None;
                    }
                    let attrs = raw_attrs(&e);
                    if attrs.len() != 1 || !attrs[0].0.eq_ignore_ascii_case("VALUE") {
                        return None;
                    }
                    links.push(attrs[0].1.clone());
                } else {
                    return None;
                }
                depth += 1;
            }
            Event::Empty(e) => {
                let name = local_name(e.name().as_ref());
                if depth != 1 || name != "link" {
                    return None;
                }
                let attrs = raw_attrs(&e);
                if attrs.len() != 1 || !attrs[0].0.eq_ignore_ascii_case("VALUE") {
                    return None;
                }
                links.push(attrs[0].1.clone());
            }
            Event::End(_) => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            Event::Text(t) => {
                // 仅允许空白文本（缩进/换行）。
                if t.iter().any(|b| !b.is_ascii_whitespace()) {
                    return None;
                }
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
            Event::CData(_) | Event::DocType(_) => return None,
            Event::Eof => break,
        }
    }
    if depth != 0 {
        return None;
    }
    Some(links)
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
        dash: a.get("DASH").cloned(),
    }
}

/// 解析 arrowlink；未知属性保存到 `extra_attrs`，保证 FreeMind 的箭头 ID
/// 与倾斜控制点等扩展属性不丢失。
fn parse_arrowlink(attrs: &[(String, String)]) -> Option<ArrowLink> {
    let mut destination = None;
    let mut start_arrow = None;
    let mut end_arrow = None;
    let mut color = None;
    let mut extra_attrs = Vec::new();
    for (k, v) in attrs {
        match k.to_ascii_uppercase().as_str() {
            "DESTINATION" => destination = Some(v.clone()),
            "STARTARROW" => start_arrow = Some(v.clone()),
            "ENDARROW" => end_arrow = Some(v.clone()),
            "COLOR" => color = Some(v.clone()),
            _ => extra_attrs.push((k.clone(), v.clone())),
        }
    }
    Some(ArrowLink {
        destination: destination?,
        target: None,
        start_arrow,
        end_arrow,
        color,
        extra_attrs,
    })
}

// ---------------------------------------------------------------------------
// 序列化
// ---------------------------------------------------------------------------

/// 把思维导图序列化为 FreeMind `.mm` 文本。
pub fn to_xml(map: &MindMap) -> Result<String> {
    to_xml_with_ids(map, false)
}

/// 把思维导图序列化为内部历史快照：为**所有**节点写出 `ID`（T14）。
///
/// 普通保存仍使用 [`to_xml`]，只给已有 ID 或被 arrowlink 引用的节点补 ID（T01）。
pub fn to_xml_with_all_ids(map: &MindMap) -> Result<String> {
    to_xml_with_ids(map, true)
}

fn to_xml_with_ids(map: &MindMap, all_ids: bool) -> Result<String> {
    let groups = map.persistable_clone_groups();
    let ids = emitted_ids_with_groups(map, all_ids, &groups);
    let clone_hooks = clone_hooks_for_groups(&groups, &ids);

    let mut out = String::with_capacity(4096);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<!-- 由 freemind-rs 生成，兼容 FreeMind 0.9+ / Freeplane -->\n");
    let version = if map.version.trim().is_empty() {
        DEFAULT_VERSION
    } else {
        map.version.trim()
    };
    out.push_str(&format!("<map version=\"{}\"", esc_xml_attr(version)));
    for (k, v) in &map.extra_attrs {
        if is_valid_xml_name(k) && !k.eq_ignore_ascii_case("version") {
            out.push_str(&format!(" {}=\"{}\"", k, esc_xml_attr(v)));
        }
    }
    out.push_str(">\n");
    write_attribute_registry(&mut out, &map.attribute_registry);
    for raw in &map.extra_xml_before {
        push_raw_xml(&mut out, raw, "  ");
    }
    write_node(&mut out, &map.root, 1, &ids, true, &clone_hooks)?;
    for raw in &map.extra_xml_after {
        push_raw_xml(&mut out, raw, "  ");
    }
    out.push_str("</map>\n");
    Ok(out)
}

/// 计算本次写出的“运行期 id → 文件内 ID”映射。
///
/// 只给已有 `ID` 的节点，以及被 arrowlink 引用的目标节点分配 ID；
/// 不会为无 ID 且未被引用的节点批量补 ID（T01）。`all_ids` 为真时用于
/// T14 历史快照，会按遍历顺序为所有节点分配稳定 ID。
fn emitted_ids(map: &MindMap, all_ids: bool) -> HashMap<NodeId, String> {
    let groups = map.persistable_clone_groups();
    emitted_ids_with_groups(map, all_ids, &groups)
}

/// 同 [`emitted_ids`]，复用已计算的完整克隆组（N-02：克隆成员必须有文件内 ID 才能被
/// FreeMind hook 的 `CLONE_IDS` 引用）。
fn emitted_ids_with_groups(
    map: &MindMap,
    all_ids: bool,
    groups: &[crate::model::PersistableCloneGroup],
) -> HashMap<NodeId, String> {
    let mut referenced: HashSet<NodeId> = HashSet::new();
    map.for_each(|n| {
        for a in &n.arrowlinks {
            if let Some(t) = a.target {
                referenced.insert(t);
            }
        }
    });
    let clone_members: HashSet<NodeId> = groups
        .iter()
        .flat_map(|g| g.members.iter().copied())
        .collect();
    let mut used: HashSet<String> = HashSet::new();
    let mut ids: HashMap<NodeId, String> = HashMap::new();
    map.for_each(|n| {
        let needs = all_ids
            || n.file_id.is_some()
            || referenced.contains(&n.id)
            || clone_members.contains(&n.id);
        if !needs {
            return;
        }
        let base = n
            .file_id
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("ID_{}", n.id));
        let mut candidate = base.clone();
        let mut i = 1;
        while !used.insert(candidate.clone()) {
            candidate = format!("{base}_{i}");
            i += 1;
        }
        ids.insert(n.id, candidate);
    });
    ids
}

/// 为每个完整克隆组成员生成 FreeMind 兼容的克隆 hook（N-02）。
fn clone_hooks_for_groups(
    groups: &[crate::model::PersistableCloneGroup],
    ids: &HashMap<NodeId, String>,
) -> HashMap<NodeId, String> {
    let mut hooks: HashMap<NodeId, String> = HashMap::new();
    for g in groups {
        let mut member_ids: Vec<String> = Vec::new();
        let mut ok = true;
        for m in &g.members {
            match ids.get(m) {
                Some(id) if !id.trim().is_empty() => member_ids.push(id.clone()),
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok || member_ids.len() < 2 {
            continue;
        }
        let hook = crate::clone_persist::format_clone_hook(&g.clone_id, &member_ids);
        for m in &g.members {
            hooks.entry(*m).or_insert_with(|| hook.clone());
        }
    }
    hooks
}

/// 返回所有节点的“运行期 id → 文件内 ID”映射，不修改地图（T14 对比/恢复用）。
pub fn all_ids(map: &MindMap) -> HashMap<NodeId, String> {
    emitted_ids(map, true)
}

/// 原样写出一段未知元素 XML（仅补行首缩进与结尾换行）。
fn push_raw_xml(out: &mut String, raw: &str, indent: &str) {
    out.push_str(indent);
    out.push_str(raw.trim());
    out.push('\n');
}

/// 生成普通备注的 HTML（不带格式）。
fn build_note_html(note: &str) -> String {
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
    html
}

/// 计算备注写回内容：原始备注 HTML 仍对应显示文本时原样保留，否则从纯文本重建。
fn note_output_html(n: &Node) -> Option<String> {
    if let Some(raw) = &n.note_html {
        match &n.note {
            None => return Some(raw.clone()),
            Some(note) => {
                if note_plain_from_raw(raw).as_str() == note.as_str() {
                    return Some(raw.clone());
                }
            }
        }
    }
    let note = n.note.as_deref()?;
    if note.trim().is_empty() {
        None
    } else {
        Some(build_note_html(note))
    }
}

/// 递归写出节点。
fn write_node(
    out: &mut String,
    n: &Node,
    depth: usize,
    ids: &HashMap<NodeId, String>,
    is_root: bool,
    clone_hooks: &HashMap<NodeId, String>,
) -> Result<()> {
    let indent = "  ".repeat(depth);
    let mut attrs = String::new();

    if let Some(fid) = ids.get(&n.id) {
        attrs.push_str(&format!(" ID=\"{}\"", esc_xml_attr(fid)));
    }
    attrs.push_str(&format!(" TEXT=\"{}\"", esc_xml_attr(&n.text)));
    // 根节点的 POSITION 无意义，跳过
    if !is_root {
        if let Some(p) = &n.position {
            if p == "left" || p == "right" {
                attrs.push_str(&format!(" POSITION=\"{}\"", esc_xml_attr(p)));
            }
        }
    }
    if n.folded {
        attrs.push_str(" FOLDED=\"true\"");
    }
    if let Some(c) = &n.color {
        attrs.push_str(&format!(" COLOR=\"{}\"", esc_xml_attr(c)));
    }
    if let Some(c) = &n.background {
        attrs.push_str(&format!(" BACKGROUND_COLOR=\"{}\"", esc_xml_attr(c)));
    }
    if let Some(l) = &n.link {
        attrs.push_str(&format!(" LINK=\"{}\"", esc_xml_attr(l)));
    }
    if let Some(s) = &n.style {
        attrs.push_str(&format!(" STYLE=\"{}\"", esc_xml_attr(s)));
    }
    // T41：时间属性写回原值（读入时原样保留，编辑后由应用写入 UTC 毫秒）。
    if let Some(created) = &n.created {
        attrs.push_str(&format!(" CREATED=\"{}\"", esc_xml_attr(created)));
    }
    if let Some(modified) = &n.modified {
        attrs.push_str(&format!(" MODIFIED=\"{}\"", esc_xml_attr(modified)));
    }
    if let Some(w) = n.max_width {
        attrs.push_str(&format!(" MAX_WIDTH=\"{}\"", num(w)));
    }
    match n.wrap {
        Some(true) => attrs.push_str(" FMR_WRAP=\"true\""),
        Some(false) => attrs.push_str(" FMR_WRAP=\"false\""),
        None => {}
    }
    if let Some(v) = n.padding_x {
        attrs.push_str(&format!(" SHAPE_HORIZONTAL_MARGIN=\"{}\"", num(v)));
    }
    if let Some(v) = n.padding_y {
        attrs.push_str(&format!(" SHAPE_VERTICAL_MARGIN=\"{}\"", num(v)));
    }
    if let Some(c) = &n.border_color {
        attrs.push_str(&format!(" BORDER_COLOR=\"{}\"", esc_xml_attr(c)));
    }
    if let Some(w) = n.border_width {
        attrs.push_str(&format!(" BORDER_WIDTH=\"{}\"", num(w)));
    }
    if let Some(d) = &n.border_dash {
        attrs.push_str(&format!(" BORDER_DASH=\"{}\"", esc_xml_attr(d)));
    }
    for (k, v) in &n.extra_attrs {
        if is_valid_xml_name(k) {
            attrs.push_str(&format!(" {}=\"{}\"", k, esc_xml_attr(v)));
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
            s.push_str(&format!(" NAME=\"{}\"", esc_xml_attr(name)));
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
            esc_xml_attr(icon)
        ));
    }

    // N-02：FreeMind 完整克隆 hook（仅运行期完整克隆组成员；不支持的关系保留在 extra_xml 原样输出）。
    if let Some(hook) = clone_hooks.get(&n.id) {
        push_raw_xml(out, hook, &format!("{indent}  "));
    }

    // 云框
    if let Some(c) = &n.cloud {
        let shape = n
            .cloud_shape
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if c.trim().is_empty() && shape.is_none() {
            out.push_str(&format!("{}  <cloud/>\n", indent));
        } else {
            let mut s = String::from(&indent);
            s.push_str("  <cloud");
            if !c.trim().is_empty() {
                s.push_str(&format!(" COLOR=\"{}\"", esc_xml_attr(c)));
            }
            if let Some(shape) = shape {
                s.push_str(&format!(" SHAPE=\"{}\"", esc_xml_attr(shape)));
            }
            s.push_str("/>\n");
            out.push_str(&s);
        }
    }

    // 连线
    if let Some(e) = &n.edge {
        let mut s = String::from(&indent);
        s.push_str("  <edge");
        if let Some(c) = &e.color {
            s.push_str(&format!(" COLOR=\"{}\"", esc_xml_attr(c)));
        }
        if let Some(st) = &e.style {
            s.push_str(&format!(" STYLE=\"{}\"", esc_xml_attr(st)));
        }
        if let Some(w) = e.width {
            s.push_str(&format!(" WIDTH=\"{}\"", num(w)));
        }
        if let Some(d) = &e.dash {
            s.push_str(&format!(" DASH=\"{}\"", esc_xml_attr(d)));
        }
        s.push_str("/>\n");
        out.push_str(&s);
    }

    // 箭头链接：目标可解析时使用目标当前 ID；无法解析时保留原始 DESTINATION（保存前由 T04 风险提示）
    for a in &n.arrowlinks {
        let dest = match a.target {
            Some(t) => ids.get(&t).cloned(),
            None => None,
        }
        .or_else(|| {
            if a.destination.trim().is_empty() {
                None
            } else {
                Some(a.destination.clone())
            }
        });
        let Some(dest) = dest else {
            continue;
        };
        let mut s = String::from(&indent);
        s.push_str(&format!(
            "  <arrowlink DESTINATION=\"{}\"",
            esc_xml_attr(&dest)
        ));
        if let Some(v) = &a.start_arrow {
            s.push_str(&format!(" STARTARROW=\"{}\"", esc_xml_attr(v)));
        }
        if let Some(v) = &a.end_arrow {
            s.push_str(&format!(" ENDARROW=\"{}\"", esc_xml_attr(v)));
        }
        if let Some(v) = &a.color {
            s.push_str(&format!(" COLOR=\"{}\"", esc_xml_attr(v)));
        }
        for (k, v) in &a.extra_attrs {
            s.push_str(&format!(" {}=\"{}\"", k, esc_xml_attr(v)));
        }
        s.push_str("/>\n");
        out.push_str(&s);
    }

    // T38 额外链接：FreeMind 1.0 的 LINK 只能保存一条，其余链接写入 freemind-rs 扩展，
    // 由本程序读取时恢复为额外链接；原版软件读取时忽略该未知元素（不破坏 XML）。
    if !n.extra_links.is_empty() {
        out.push_str(&format!("{}  <freemind-rs-links>\n", indent));
        for link in &n.extra_links {
            out.push_str(&format!(
                "{}    <link VALUE=\"{}\"/>\n",
                indent,
                esc_xml_attr(link)
            ));
        }
        out.push_str(&format!("{}  </freemind-rs-links>\n", indent));
    }

    // 自定义属性
    write_attribute_layout(out, &n.attribute_layout, &indent);
    for (k, v) in &n.attributes {
        out.push_str(&format!(
            "{}  <attribute NAME=\"{}\" VALUE=\"{}\"/>\n",
            indent,
            esc_xml_attr(k),
            esc_xml_attr(v)
        ));
    }

    // 备注（保留原始富文本；编辑过时按纯文本重建）
    if let Some(html) = note_output_html(n) {
        if !html.trim().is_empty() {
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

    // 未知子元素：按其在原始文件中相对子节点的位置写出（T03）
    let extra_indent = format!("{indent}  ");
    write_extra_xml(out, n, 0, &extra_indent, false);
    // 子节点
    for (i, c) in n.children.iter().enumerate() {
        write_node(out, c, depth + 1, ids, false, clone_hooks)?;
        write_extra_xml(out, n, i + 1, &extra_indent, false);
    }
    // 子节点被删除后可能留下 after_children 索引超出当前数量的未知元素，统一放到末尾
    write_extra_xml(out, n, n.children.len(), &extra_indent, true);

    out.push_str(&indent);
    out.push_str("</node>\n");
    Ok(())
}

/// 写出节点属性表布局（`<attribute_layout>`）；默认列宽且无扩展信息时不写。
fn write_attribute_layout(out: &mut String, layout: &AttributeLayout, indent: &str) {
    if layout.is_default() {
        return;
    }
    let mut attrs = String::new();
    if layout.name_width != AttributeLayout::DEFAULT_COLUMN_WIDTH {
        attrs.push_str(&format!(" NAME_WIDTH=\"{}\"", layout.name_width));
    }
    if layout.value_width != AttributeLayout::DEFAULT_COLUMN_WIDTH {
        attrs.push_str(&format!(" VALUE_WIDTH=\"{}\"", layout.value_width));
    }
    for (k, v) in &layout.extra_attrs {
        if is_valid_xml_name(k)
            && !k.eq_ignore_ascii_case("NAME_WIDTH")
            && !k.eq_ignore_ascii_case("VALUE_WIDTH")
        {
            attrs.push_str(&format!(" {}=\"{}\"", k, esc_xml_attr(v)));
        }
    }
    if layout.extra_xml.is_empty() {
        out.push_str(&format!("{}  <attribute_layout{}/>\n", indent, attrs));
    } else {
        out.push_str(&format!("{}  <attribute_layout{}>\n", indent, attrs));
        let child_indent = format!("{indent}    ");
        for raw in &layout.extra_xml {
            push_raw_xml(out, raw, &child_indent);
        }
        out.push_str(&format!("{}  </attribute_layout>\n", indent));
    }
}

/// 写出属性注册表（`<attribute_registry>`）。
///
/// 与 FreeMind 保存规则一致：条目仅在可见、受限或含未知扩展信息时写出；允许值仅在
/// 受限时写出；默认显示模式（extended）、默认字号（12）与默认关闭的全局限制不写出。
fn write_attribute_registry(out: &mut String, reg: &AttributeRegistry) {
    if reg.is_default() {
        return;
    }
    let saved_entries: Vec<&AttributeRegistryEntry> = reg
        .entries
        .iter()
        .filter(|e| {
            e.restricted || e.visible || !e.extra_attrs.is_empty() || !e.extra_xml.is_empty()
        })
        .collect();
    let mut attrs = String::new();
    if reg.restricted {
        attrs.push_str(" RESTRICTED=\"true\"");
    }
    if reg.show_attributes != AttributeRegistry::SHOW_ALL && !reg.show_attributes.is_empty() {
        attrs.push_str(&format!(
            " SHOW_ATTRIBUTES=\"{}\"",
            esc_xml_attr(&reg.show_attributes)
        ));
    }
    if reg.font_size != AttributeRegistry::DEFAULT_FONT_SIZE && reg.font_size > 0 {
        attrs.push_str(&format!(" FONT_SIZE=\"{}\"", reg.font_size));
    }
    for (k, v) in &reg.extra_attrs {
        if is_valid_xml_name(k)
            && !k.eq_ignore_ascii_case("RESTRICTED")
            && !k.eq_ignore_ascii_case("SHOW_ATTRIBUTES")
            && !k.eq_ignore_ascii_case("FONT_SIZE")
        {
            attrs.push_str(&format!(" {}=\"{}\"", k, esc_xml_attr(v)));
        }
    }
    if saved_entries.is_empty() && reg.extra_xml.is_empty() {
        if attrs.is_empty() {
            // 没有任何可保存内容：与 FreeMind 一样不写出空注册表
            return;
        }
        out.push_str(&format!("  <attribute_registry{}/>\n", attrs));
        return;
    }
    out.push_str(&format!("  <attribute_registry{}>\n", attrs));
    for entry in saved_entries {
        let mut eattrs = format!(" NAME=\"{}\"", esc_xml_attr(&entry.name));
        if entry.visible {
            eattrs.push_str(" VISIBLE=\"true\"");
        }
        if entry.restricted {
            eattrs.push_str(" RESTRICTED=\"true\"");
        }
        for (k, v) in &entry.extra_attrs {
            if is_valid_xml_name(k)
                && !k.eq_ignore_ascii_case("NAME")
                && !k.eq_ignore_ascii_case("VISIBLE")
                && !k.eq_ignore_ascii_case("RESTRICTED")
            {
                eattrs.push_str(&format!(" {}=\"{}\"", k, esc_xml_attr(v)));
            }
        }
        let saved_values: Vec<&String> = if entry.restricted {
            entry.values.iter().collect()
        } else {
            Vec::new()
        };
        if saved_values.is_empty() && entry.extra_xml.is_empty() {
            out.push_str(&format!("    <attribute_name{}/>\n", eattrs));
            continue;
        }
        out.push_str(&format!("    <attribute_name{}>\n", eattrs));
        for value in saved_values {
            out.push_str(&format!(
                "      <attribute_value VALUE=\"{}\"/>\n",
                esc_xml_attr(value)
            ));
        }
        for raw in &entry.extra_xml {
            push_raw_xml(out, raw, "      ");
        }
        out.push_str("    </attribute_name>\n");
    }
    for raw in &reg.extra_xml {
        push_raw_xml(out, raw, "    ");
    }
    out.push_str("  </attribute_registry>\n");
}

/// 写出位于指定子节点数量之后的未知子元素；`rest` 为 true 时写出所有更靠后的元素。
fn write_extra_xml(out: &mut String, n: &Node, after_children: usize, indent: &str, rest: bool) {
    for extra in &n.extra_xml {
        let emit = if rest {
            extra.after_children > after_children
        } else {
            extra.after_children == after_children
        };
        if emit {
            push_raw_xml(out, &extra.raw, indent);
        }
    }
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

    #[test]
    fn t01_已有id不依赖箭头且保存保持内部链接() {
        let xml = r##"<map version="1.0.1"><node TEXT="根"><node ID="ID_A" TEXT="目标"/><node TEXT="引用" LINK="#ID_A"/><node TEXT="旁支"/></node></map>"##;
        let mut map = parse(xml.as_bytes()).unwrap();
        let side = map.root.children[2].id;
        map.find_mut(side).unwrap().text = "旁支2".to_string();
        let out = to_xml(&map).unwrap();
        assert!(out.contains("ID=\"ID_A\""));
        assert_eq!(out.matches(" ID=\"").count(), 1);
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(again.root.children[0].file_id.as_deref(), Some("ID_A"));
        assert_eq!(again.root.children[1].link.as_deref(), Some("#ID_A"));
        assert_eq!(again.root.children[2].text, "旁支2");
        assert!(again.root.children[1].file_id.is_none());
        assert!(again.root.children[2].file_id.is_none());
        // 第二次保存保持稳定
        let out2 = to_xml(&again).unwrap();
        let again2 = parse(out2.as_bytes()).unwrap();
        assert_eq!(again2.root.children[0].file_id.as_deref(), Some("ID_A"));
        assert_eq!(
            out.matches(" ID=\"").count(),
            out2.matches(" ID=\"").count()
        );
    }

    #[test]
    fn t01_箭头目标自动获得id而其他节点不补() {
        let xml = r#"<map version="1.0.1"><node TEXT="根"><node TEXT="目标"/><node TEXT="源"/></node></map>"#;
        let mut map = parse(xml.as_bytes()).unwrap();
        let target = map.root.children[0].id;
        let source = map.root.children[1].id;
        map.find_mut(source).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_placeholder".into(),
            target: Some(target),
            start_arrow: None,
            end_arrow: Some("Default".into()),
            color: None,
            extra_attrs: Vec::new(),
        });
        let out = to_xml(&map).unwrap();
        assert_eq!(out.matches(" ID=\"").count(), 1);
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(
            again.root.children[1].arrowlinks[0].target,
            Some(again.root.children[0].id)
        );
        assert!(again.root.children[0].file_id.is_some());
        assert!(again.root.children[1].file_id.is_none());
        assert!(again.root.file_id.is_none());
    }

    #[test]
    fn t01_复制子树不产生重复id() {
        let xml = r#"<map version="1.0.1"><node TEXT="根"><node ID="ID_A" TEXT="目标"><node ID="ID_B" TEXT="子"/></node></node></map>"#;
        let mut map = parse(xml.as_bytes()).unwrap();
        let copy = map.root.children[0].clone();
        let parent = map.root.id;
        map.insert_subtree(parent, copy, None).unwrap();
        let out = to_xml(&map).unwrap();
        assert_eq!(out.matches("ID=\"ID_A\"").count(), 1);
        assert_eq!(out.matches("ID=\"ID_B\"").count(), 1);
        let again = parse(out.as_bytes()).unwrap();
        assert!(again.root.children[1].file_id.is_none());
        assert!(again.root.children[1].children[0].file_id.is_none());
    }

    #[test]
    fn t02_富文本与备注原文保留且互不覆盖() {
        let xml = r##"<map version="1.0.1"><node TEXT="根">
          <node ID="ID_rich" TEXT="富文本标题">
            <richcontent TYPE="NODE"><html><head><style>p { color: red; }</style></head><body><p><b>加粗</b> <a href="https://example.com/x">链接</a> <img src="pic.png"/></p></body></html></richcontent>
            <richcontent TYPE="NOTE"><html><head></head><body><ul><li><b>列表项</b></li><li><a href="https://example.com/y">备注链接</a></li></ul></body></html></richcontent>
          </node>
          <node TEXT="旁支"/>
        </node></map>"##;
        let mut map = parse(xml.as_bytes()).unwrap();
        let rich_id = map.root.children[0].id;
        let side = map.root.children[1].id;
        let node_html = map.find(rich_id).unwrap().rich_html.clone().unwrap();
        let note_html = map.find(rich_id).unwrap().note_html.clone().unwrap();
        assert!(node_html.contains("<b>加粗</b>"));
        assert!(node_html.contains("<img src=\"pic.png\"/>"));
        assert!(note_html.contains("<ul><li>"));
        assert!(note_html.contains("备注链接"));
        assert!(map
            .find(rich_id)
            .unwrap()
            .note
            .as_deref()
            .unwrap()
            .contains("列表项"));
        // 只改旁支：NODE/NOTE 原始 HTML 都原样保留
        map.find_mut(side).unwrap().text = "旁支2".into();
        let out = to_xml(&map).unwrap();
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(
            again.root.children[0].rich_html.as_deref(),
            Some(node_html.as_str())
        );
        assert_eq!(
            again.root.children[0].note_html.as_deref(),
            Some(note_html.as_str())
        );
        // 只改备注显示文本：标题富文本不变
        let mut note_only = parse(xml.as_bytes()).unwrap();
        let rid = note_only.root.children[0].id;
        note_only.find_mut(rid).unwrap().note = Some("修改后的备注".into());
        let out = to_xml(&note_only).unwrap();
        let again = parse(out.as_bytes()).unwrap();
        assert!(again.root.children[0]
            .rich_html
            .as_deref()
            .unwrap()
            .contains("<b>加粗</b>"));
        assert_eq!(again.root.children[0].note.as_deref(), Some("修改后的备注"));
        // 只改标题富文本：备注原文与列表保留
        let mut rich_only = parse(xml.as_bytes()).unwrap();
        let rid = rich_only.root.children[0].id;
        rich_only.find_mut(rid).unwrap().rich_html =
            Some("<html><head></head><body><p><i>新标题</i></p></body></html>".into());
        let out = to_xml(&rich_only).unwrap();
        let again = parse(out.as_bytes()).unwrap();
        assert!(again.root.children[0]
            .note_html
            .as_deref()
            .unwrap()
            .contains("<li>"));
        assert!(again.root.children[0]
            .note
            .as_deref()
            .unwrap()
            .contains("备注链接"));
        assert!(again.root.children[0]
            .rich_html
            .as_deref()
            .unwrap()
            .contains("<i>新标题</i>"));
    }

    #[test]
    fn t03_未知xml与属性往返且幂等() {
        let xml = r##"<map version="1.0.1" customMap="m1">
          <mapPre/>
          <node TEXT="根" customNode="n1" VSHIFT="12">
            <unknownSelf/>
            <hook NAME="x" FLAGS="1"><nested a="1"><deep/>text</nested></hook>
            <node TEXT="子一" customChild="c1"/>
            <unknownAfter/>
            <icon BUILTIN="idea"/>
            <node TEXT="子二"/>
          </node>
          <mapHook foo="bar"/>
        </map>"##;
        let map = parse(xml.as_bytes()).unwrap();
        assert!(map.extra_attrs.contains(&("customMap".into(), "m1".into())));
        assert_eq!(map.extra_xml_before.len(), 1);
        assert!(map.extra_xml_before[0].contains("<mapPre"));
        assert_eq!(map.extra_xml_after.len(), 1);
        assert!(map.extra_xml_after[0].contains("<mapHook"));
        assert!(map
            .root
            .extra_attrs
            .iter()
            .any(|(k, v)| k == "customNode" && v == "n1"));
        assert!(map.root.extra_attrs.iter().any(|(k, _)| k == "VSHIFT"));
        let out = to_xml(&map).unwrap();
        assert!(out.contains("customMap=\"m1\""));
        assert!(out.contains("customNode=\"n1\""));
        assert!(out.contains("customChild=\"c1\""));
        // 未知元素保持父子关系与相对顺序
        let p_self = out.find("<unknownSelf").unwrap();
        let p_hook = out.find("<hook NAME=\"x\"").unwrap();
        let p_child1 = out.find("TEXT=\"子一\"").unwrap();
        let p_after = out.find("<unknownAfter").unwrap();
        let p_child2 = out.find("TEXT=\"子二\"").unwrap();
        assert!(p_self < p_hook && p_hook < p_child1 && p_child1 < p_after && p_after < p_child2);
        assert!(out.contains("<nested a=\"1\"><deep/>text</nested>"));
        let pre = out.find("<mapPre").unwrap();
        let root_pos = out.find("<node TEXT=\"根\"").unwrap();
        let hook_pos = out.find("<mapHook").unwrap();
        assert!(pre < root_pos && root_pos < hook_pos);
        // 连续保存两次不重复
        let again = parse(out.as_bytes()).unwrap();
        let out2 = to_xml(&again).unwrap();
        let again2 = parse(out2.as_bytes()).unwrap();
        for marker in [
            "<unknownSelf",
            "<hook",
            "<unknownAfter",
            "<mapPre",
            "<mapHook",
            "customMap=",
            "customNode=",
        ] {
            assert_eq!(out2.matches(marker).count(), 1, "marker {marker}");
        }
        assert_eq!(again2.total_nodes(), 3);
    }

    #[test]
    fn t04_保存风险统计与悬空箭头保留() {
        let xml = r##"<map version="1.0.1"><node TEXT="根">
          <font NAME="SansSerif" COLOR="#ff0000"/>
          <node TEXT="子">
            <arrowlink DESTINATION="ID_missing"/>
          </node>
          <node TEXT="无目标箭头"><arrowlink STARTARROW="None"/></node>
          <icon/>
        </node></map>"##;
        let map = parse(xml.as_bytes()).unwrap();
        let risks = map.save_risks();
        let find = |needle: &str| {
            risks
                .iter()
                .find(|r| r.what.contains(needle))
                .map(|r| r.count)
                .unwrap_or(0)
        };
        assert_eq!(find("font 的未知属性 COLOR"), 1);
        assert_eq!(find("icon 缺少 BUILTIN"), 1);
        assert_eq!(find("缺少 DESTINATION 的 arrowlink"), 1);
        assert_eq!(find("无法解析目标的 arrowlink"), 1);
        let out = to_xml(&map).unwrap();
        assert!(out.contains("<arrowlink DESTINATION=\"ID_missing\""));
        // 无风险地图不产生提示
        let clean = parse(r#"<map version="1.0.1"><node TEXT="干净"/></map>"#.as_bytes()).unwrap();
        assert!(clean.save_risks().is_empty());
    }

    #[test]
    fn t05_arrowlink_未知属性往返保留() {
        let xml = r##"<map version="1.0.1"><node TEXT="根" ID="ID_root">
          <node TEXT="源" ID="ID_src">
            <arrowlink DESTINATION="ID_dst" ENDARROW="Default" ENDINCLINATION="677;0;"
              ID="Arrow_ID_1401678800" STARTARROW="None" STARTINCLINATION="677;0;"
              CUSTOM="x"/>
          </node>
          <node TEXT="目标" ID="ID_dst"/>
        </node></map>"##;
        let map = parse(xml.as_bytes()).unwrap();
        let arrow = &map.root.children[0].arrowlinks[0];
        let find = |key: &str| {
            arrow
                .extra_attrs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(find("ID"), Some("Arrow_ID_1401678800"));
        assert_eq!(find("STARTINCLINATION"), Some("677;0;"));
        assert_eq!(find("ENDINCLINATION"), Some("677;0;"));
        assert_eq!(find("CUSTOM"), Some("x"));
        assert!(
            map.save_risks()
                .iter()
                .all(|r| !r.what.contains("arrowlink")),
            "真实箭头属性不应再产生保存风险"
        );
        let out = to_xml(&map).unwrap();
        assert!(out.contains("ID=\"Arrow_ID_1401678800\""));
        assert!(out.contains("STARTINCLINATION=\"677;0;\""));
        assert!(out.contains("ENDINCLINATION=\"677;0;\""));
        assert!(out.contains("CUSTOM=\"x\""));
        let again = parse(out.as_bytes()).unwrap();
        let arrow2 = &again.root.children[0].arrowlinks[0];
        assert_eq!(arrow2.extra_attrs, arrow.extra_attrs);
        assert_eq!(arrow2.target, Some(again.root.children[1].id));
    }

    #[test]
    fn t05_换行标题经属性字符引用保持() {
        let xml = r##"<map version="1.0.1"><node TEXT="根" ID="ID_root">
          <node TEXT="第一行&#10;第二行" ID="ID_n"/>
        </node></map>"##;
        let map = parse(xml.as_bytes()).unwrap();
        assert_eq!(map.root.children[0].text, "第一行\n第二行");
        let out = to_xml(&map).unwrap();
        assert!(
            out.contains("TEXT=\"第一行&#10;第二行\""),
            "属性中的换行必须写成字符引用：{out}"
        );
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(again.root.children[0].text, "第一行\n第二行");
    }

    #[test]
    fn 样本库全部可解析并往返稳定() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("samples");
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("mm"))
            .collect();
        files.sort();
        assert!(files.len() >= 6, "样本库应至少包含 6 个 .mm 文件");
        for file in files {
            let bytes = std::fs::read(&file).unwrap();
            let map =
                parse(&bytes).unwrap_or_else(|e| panic!("解析样本失败 {}：{e}", file.display()));
            let out = to_xml(&map).unwrap();
            let again = parse(out.as_bytes())
                .unwrap_or_else(|e| panic!("样本写回后再解析失败 {}：{e}", file.display()));
            assert_eq!(
                again.total_nodes(),
                map.total_nodes(),
                "节点数量变化：{}",
                file.display()
            );
            assert_eq!(again.version, map.version, "版本号变化：{}", file.display());
            let out2 = to_xml(&again).unwrap();
            let again2 = parse(out2.as_bytes())
                .unwrap_or_else(|e| panic!("样本第二次写回解析失败 {}：{e}", file.display()));
            assert_eq!(
                again2.total_nodes(),
                map.total_nodes(),
                "二次往返节点数量变化：{}",
                file.display()
            );
            assert!(
                again2.save_risks().is_empty(),
                "样本 {} 被检测出风险 {:?}",
                file.display(),
                again2.save_risks()
            );
        }
    }

    #[test]
    fn t14_全量id历史快照不改普通保存规则() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(map.root.id, "A", None).unwrap();
        let _a1 = map.add_child(a, "A1", None).unwrap();
        let _b = map.add_child(map.root.id, "B", None).unwrap();
        let normal = to_xml(&map).unwrap();
        assert_eq!(normal.matches(" ID=\"").count(), 0, "普通保存不应批量补 ID");
        let snapshot = to_xml_with_all_ids(&map).unwrap();
        assert_eq!(snapshot.matches(" ID=\"").count(), 4);
        let parsed = parse(snapshot.as_bytes()).unwrap();
        assert_eq!(parsed.total_nodes(), 4);
        let mut count = 0;
        parsed.for_each(|n| {
            assert!(n.file_id.is_some(), "快照解析后每个节点都应有 ID");
            count += 1;
        });
        assert_eq!(count, 4);
        assert_eq!(all_ids(&parsed).len(), 4);
        assert_eq!(to_xml_with_all_ids(&parsed).unwrap(), snapshot);
        // 已有 ID 仍由普通保存保留；无 ID 且未被引用的节点仍不补 ID
        map.find_mut(a).unwrap().file_id = Some("ID_KEEP".into());
        let normal2 = to_xml(&map).unwrap();
        assert_eq!(normal2.matches(" ID=\"").count(), 1);
        assert!(normal2.contains("ID=\"ID_KEEP\""));
    }

    /// T78：UTF-8 BOM 应被剥离；非法 UTF-8 回退 GB18030 时，四字节字符也可解码。
    #[test]
    fn t78_utf8_bom与gb18030四字节() {
        let mut bom_xml = Vec::new();
        bom_xml.extend_from_slice(b"\xEF\xBB\xBF");
        bom_xml.extend_from_slice(
            "<map version=\"1.0.1\"><node TEXT=\"BOM 根\"><node TEXT=\"子\"/></node></map>"
                .as_bytes(),
        );
        let bom_map = parse(&bom_xml).expect("带 BOM 的 UTF-8 应可解析");
        assert_eq!(bom_map.root.text, "BOM 根");
        assert_eq!(bom_map.root.children[0].text, "子");

        let xml = "<map version=\"1.0.1\"><node TEXT=\"根𠀀\"><node TEXT=\"子 😀\"/></node></map>";
        let (encoded, _, had_errors) = encoding_rs::GB18030.encode(xml);
        assert!(!had_errors, "GB18030 应能编码四字节字符测试样例");
        let map = parse(&encoded).expect("GB18030 编码应回退解析");
        assert_eq!(map.root.text, "根𠀀");
        assert_eq!(map.root.children[0].text, "子 😀");
    }

    /// T40：旧文件中的重复属性键按原顺序完整保留，写回重开一致。
    #[test]
    fn t40_重复属性键顺序保留与往返() {
        let xml = r##"<map version="1.0.1"><node TEXT="根"><node TEXT="A"><attribute NAME="优先级" VALUE="高"/><attribute NAME="标签" VALUE="x"/><attribute NAME="优先级" VALUE="低"/><attribute NAME="空值" VALUE=""/></node><node TEXT="B"/></node></map>"##;
        let map = parse(xml.as_bytes()).unwrap();
        let a = &map.root.children[0];
        assert_eq!(
            a.attributes,
            vec![
                ("优先级".to_string(), "高".to_string()),
                ("标签".to_string(), "x".to_string()),
                ("优先级".to_string(), "低".to_string()),
                ("空值".to_string(), String::new()),
            ],
            "同名重复键与顺序都应保留（T40）"
        );
        assert!(map.root.children[1].attributes.is_empty());
        // 写回后再次解析，键值、重复次数与顺序保持一致
        let out = to_xml(&map).unwrap();
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(again.root.children[0].attributes, a.attributes);
        // 单纯读取/写回不新增或丢弃属性节点
        assert_eq!(out.matches("<attribute ").count(), 4);
        assert!(out.contains("NAME=\"空值\" VALUE=\"\""));
    }

    /// T41：CREATED/MODIFIED 读写保留原值；兼容旧秒级/无法解析值；无时间戳不凭空写入。
    #[test]
    fn t41_读写保留时间戳与旧秒级() {
        let xml = r##"<map version="1.0.1"><node TEXT="根" CREATED="1700000000000" MODIFIED="1700000001000"><node TEXT="旧秒级" CREATED="1700000000" MODIFIED="1700000005"/><node TEXT="非法值" CREATED="abc" MODIFIED=""/><node TEXT="无时间"/></node></map>"##;
        let map = parse(xml.as_bytes()).unwrap();
        let root = &map.root;
        assert_eq!(root.created.as_deref(), Some("1700000000000"));
        assert_eq!(root.modified.as_deref(), Some("1700000001000"));
        assert_eq!(root.created_millis(), Some(1_700_000_000_000));
        assert_eq!(root.modified_millis(), Some(1_700_000_001_000));
        // 已映射到专用字段，不再重复留在 extra_attrs
        assert!(!root
            .extra_attrs
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("CREATED") || k.eq_ignore_ascii_case("MODIFIED")));

        let old_sec = &root.children[0];
        assert_eq!(old_sec.created.as_deref(), Some("1700000000"));
        assert_eq!(old_sec.modified.as_deref(), Some("1700000005"));
        assert_eq!(old_sec.created_millis(), Some(1_700_000_000_000));
        assert_eq!(old_sec.modified_millis(), Some(1_700_000_005_000));

        let invalid = &root.children[1];
        assert_eq!(invalid.created.as_deref(), Some("abc"));
        assert_eq!(invalid.modified.as_deref(), Some(""));
        assert_eq!(invalid.created_millis(), None);
        assert_eq!(invalid.modified_millis(), None);

        let plain = &root.children[2];
        assert!(plain.created.is_none() && plain.modified.is_none());

        // 写回保留原始字符串（秒级不擅自改成毫秒；非法值原样保留不丢）
        let out = to_xml(&map).unwrap();
        assert!(out.contains("CREATED=\"1700000000000\""));
        assert!(out.contains("MODIFIED=\"1700000001000\""));
        assert!(out.contains("CREATED=\"1700000000\""));
        assert!(out.contains("CREATED=\"abc\""));
        assert!(out.contains("MODIFIED=\"\""));
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(again.root.created, root.created);
        assert_eq!(again.root.modified, root.modified);
        assert_eq!(
            again
                .root
                .children
                .iter()
                .map(|n| (n.created.clone(), n.modified.clone()))
                .collect::<Vec<_>>(),
            root.children
                .iter()
                .map(|n| (n.created.clone(), n.modified.clone()))
                .collect::<Vec<_>>()
        );
        // 无时间戳的节点不会凭空写入 CREATED/MODIFIED
        let clean = to_xml(&MindMap::with_root_text("干净")).unwrap();
        assert!(!clean.contains("CREATED="));
        assert!(!clean.contains("MODIFIED="));
    }

    /// T32/T35/T36：外观、连线、云框与图标属性完整往返；未知样式/图标保留原值。
    #[test]
    fn t32_t35_t36_外观连线云框与图标往返保留未知() {
        let xml = r##"<map version="1.0.1">
  <node TEXT="根" ID="ID_root" STYLE="bubble" COLOR="#112233" BACKGROUND_COLOR="#eef2ff" MAX_WIDTH="600.0 px" FMR_WRAP="false" SHAPE_HORIZONTAL_MARGIN="18.0 px" SHAPE_VERTICAL_MARGIN="9.0 px" BORDER_COLOR="#ff0000" BORDER_WIDTH="2.5" BORDER_DASH="DASHES">
    <font NAME="Microsoft YaHei" SIZE="16" BOLD="true" ITALIC="true"/>
    <icon BUILTIN="idea"/>
    <icon BUILTIN="unknown-icon-x"/>
    <icon BUILTIN="Mail"/>
    <cloud COLOR="#60a5fa" SHAPE="STAR"/>
    <edge COLOR="#00aa00" STYLE="horizontal" WIDTH="3" DASH="DOTS_AND_DASHES"/>
    <node TEXT="未知样式子节点" STYLE="flower" BORDER_COLOR="#112233" BORDER_DASH="some_unknown_dash" MAX_WIDTH="not-a-number" FMR_WRAP="maybe">
      <cloud COLOR="#ff0000" SHAPE="HEXAGON"/>
      <edge STYLE="weird_style" DASH="zigzag"/>
    </node>
  </node>
</map>"##;
        let map = parse(xml.as_bytes()).unwrap();
        let root = &map.root;
        assert_eq!(root.style.as_deref(), Some("bubble"));
        assert_eq!(root.max_width, Some(600.0));
        assert_eq!(root.wrap, Some(false));
        assert_eq!(root.padding_x, Some(18.0));
        assert_eq!(root.padding_y, Some(9.0));
        assert_eq!(root.border_color.as_deref(), Some("#ff0000"));
        assert_eq!(root.border_width, Some(2.5));
        assert_eq!(root.border_dash.as_deref(), Some("DASHES"));
        let font = root.font.as_ref().unwrap();
        assert_eq!(font.name.as_deref(), Some("Microsoft YaHei"));
        assert_eq!(font.size, Some(16.0));
        assert!(font.bold && font.italic);
        assert_eq!(
            root.icons,
            vec![
                "idea".to_string(),
                "unknown-icon-x".to_string(),
                "Mail".to_string()
            ]
        );
        assert_eq!(root.cloud.as_deref(), Some("#60a5fa"));
        assert_eq!(root.cloud_shape.as_deref(), Some("STAR"));
        let edge = root.edge.as_ref().unwrap();
        assert_eq!(edge.color.as_deref(), Some("#00aa00"));
        assert_eq!(edge.style.as_deref(), Some("horizontal"));
        assert_eq!(edge.width, Some(3.0));
        assert_eq!(edge.dash.as_deref(), Some("DOTS_AND_DASHES"));

        let child = &root.children[0];
        assert_eq!(
            child.style.as_deref(),
            Some("flower"),
            "未知 STYLE 保留原值"
        );
        assert_eq!(child.border_color.as_deref(), Some("#112233"));
        assert_eq!(child.border_dash.as_deref(), Some("some_unknown_dash"));
        assert_eq!(child.cloud_shape.as_deref(), Some("HEXAGON"));
        assert_eq!(
            child.edge.as_ref().and_then(|e| e.style.as_deref()),
            Some("weird_style")
        );
        assert_eq!(
            child.edge.as_ref().and_then(|e| e.dash.as_deref()),
            Some("zigzag")
        );
        // 无法解析的已知数值/布尔属性不丢弃，进入扩展属性原样写回
        assert_eq!(child.max_width, None);
        assert_eq!(child.wrap, None);

        let out = to_xml(&map).unwrap();
        assert!(out.contains("MAX_WIDTH=\"600\""));
        assert!(out.contains("FMR_WRAP=\"false\""));
        assert!(out.contains("SHAPE_HORIZONTAL_MARGIN=\"18\""));
        assert!(out.contains("SHAPE_VERTICAL_MARGIN=\"9\""));
        assert!(out.contains("BORDER_COLOR=\"#ff0000\""));
        assert!(out.contains("BORDER_WIDTH=\"2.5\""));
        assert!(out.contains("BORDER_DASH=\"DASHES\""));
        assert!(out.contains(
            "<font NAME=\"Microsoft YaHei\" SIZE=\"16\" BOLD=\"true\" ITALIC=\"true\"/>"
        ));
        assert!(out.contains("<cloud COLOR=\"#60a5fa\" SHAPE=\"STAR\"/>"));
        assert!(out.contains("STYLE=\"horizontal\" WIDTH=\"3\" DASH=\"DOTS_AND_DASHES\""));
        assert!(out.contains("STYLE=\"flower\""));
        assert!(out.contains("<cloud COLOR=\"#ff0000\" SHAPE=\"HEXAGON\"/>"));
        assert!(out.contains("STYLE=\"weird_style\" DASH=\"zigzag\""));
        assert!(out.contains("MAX_WIDTH=\"not-a-number\""));
        assert!(out.contains("FMR_WRAP=\"maybe\""));
        // 未知图标名称与相对顺序原样保留
        let icon_pos = |name: &str| out.find(&format!("<icon BUILTIN=\"{name}\"/>")).unwrap();
        assert!(icon_pos("idea") < icon_pos("unknown-icon-x"));
        assert!(icon_pos("unknown-icon-x") < icon_pos("Mail"));

        // 二次解析与再次写回幂等（重开可复现）
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(to_xml(&again).unwrap(), out);
        assert!(
            again.save_risks().is_empty(),
            "合法外观属性不应产生保存风险"
        );
        assert_eq!(again.root.max_width, Some(600.0));
        assert_eq!(again.root.wrap, Some(false));
        assert_eq!(again.root.icons, root.icons);
        assert_eq!(again.root.children[0].style.as_deref(), Some("flower"));
        assert_eq!(
            again.root.children[0].cloud_shape.as_deref(),
            Some("HEXAGON")
        );
    }

    #[test]
    fn t32_兼容freeplane数量后缀与未知节点属性() {
        let xml = r##"<map version="freeplane 1.9.0"><node TEXT="量" ID="ID_1" MAX_WIDTH_QUANTITY="300.0 px" SHAPE_HORIZONTAL_MARGIN_QUANTITY="5 px" SHAPE_VERTICAL_MARGIN_QUANTITY="3 pt" BORDER_WIDTH="4.0 px" FUTURE_ATTR="keep-me"/></map>"##;
        let map = parse(xml.as_bytes()).unwrap();
        assert_eq!(map.root.max_width, Some(300.0));
        assert_eq!(map.root.padding_x, Some(5.0));
        assert_eq!(map.root.padding_y, Some(3.0));
        assert_eq!(map.root.border_width, Some(4.0));
        assert!(map
            .root
            .extra_attrs
            .iter()
            .any(|(k, v)| k == "FUTURE_ATTR" && v == "keep-me"));
        let out = to_xml(&map).unwrap();
        assert!(out.contains("MAX_WIDTH=\"300\""));
        assert!(out.contains("SHAPE_HORIZONTAL_MARGIN=\"5\""));
        assert!(out.contains("SHAPE_VERTICAL_MARGIN=\"3\""));
        assert!(out.contains("BORDER_WIDTH=\"4\""));
        assert!(out.contains("FUTURE_ATTR=\"keep-me\""));
        // 旧式纯数字与带空格单位均可解析；非法数量按未知属性保留
        let map2 = parse(b"<map version=\"1.0.1\"><node TEXT=\"x\" MAX_WIDTH=\"abc px\" BORDER_WIDTH=\"2 px\"/></map>").unwrap();
        assert_eq!(map2.root.max_width, None);
        assert_eq!(map2.root.border_width, Some(2.0));
        assert!(to_xml(&map2).unwrap().contains("MAX_WIDTH=\"abc px\""));
    }

    /// 集成（T05/T40/T41 + T32/T35/T36）：时间、重复自定义属性、未知箭头扩展属性
    /// 与新外观/云框/连线/图标字段在同一节点上共同往返，顺序与未知值不丢失。
    #[test]
    fn t05_t40_t41_t32_外观与属性时间箭头扩展属性共存往返() {
        let xml = r##"<map version="1.0.1">
  <node TEXT="根" ID="ID_root" CREATED="1700000000000" MODIFIED="1700000001000" STYLE="bubble" BACKGROUND_COLOR="#eef2ff" MAX_WIDTH="320.0 px" FMR_WRAP="true" SHAPE_HORIZONTAL_MARGIN="14" SHAPE_VERTICAL_MARGIN="6" BORDER_COLOR="#ff0000" BORDER_WIDTH="2.5" BORDER_DASH="DASHES">
    <font NAME="Microsoft YaHei" SIZE="16" BOLD="true"/>
    <icon BUILTIN="idea"/>
    <icon BUILTIN="custom-unknown"/>
    <icon BUILTIN="Mail"/>
    <cloud COLOR="#60a5fa" SHAPE="STAR"/>
    <attribute NAME="优先级" VALUE="高"/>
    <attribute NAME="标签" VALUE="x"/>
    <attribute NAME="优先级" VALUE="低"/>
    <arrowlink DESTINATION="ID_root" STARTARROW="None" ENDARROW="Default" COLOR="#00aa00" ID="ID_arrow_1" STARTINCLINATION="10;20;" ENDINCLINATION="30;40;"/>
    <node TEXT="子" ID="ID_child" POSITION="right" STYLE="fork" CREATED="1700000000000" MODIFIED="1700000002000" BORDER_COLOR="#16a34a" BORDER_DASH="DISTANT_DOTS" MAX_WIDTH="120">
      <cloud COLOR="#fbbf24" SHAPE="ROUND_RECT"/>
      <edge COLOR="#ff0000" STYLE="horizontal" WIDTH="3" DASH="DOTS_AND_DASHES"/>
      <arrowlink DESTINATION="ID_root" ID="ID_arrow_2" STARTINCLINATION="a;b;"/>
    </node>
  </node>
</map>"##;
        let map = parse(xml.as_bytes()).unwrap();
        let root = &map.root;
        assert_eq!(root.created.as_deref(), Some("1700000000000"));
        assert_eq!(root.modified.as_deref(), Some("1700000001000"));
        assert_eq!(
            root.attributes,
            vec![
                ("优先级".to_string(), "高".to_string()),
                ("标签".to_string(), "x".to_string()),
                ("优先级".to_string(), "低".to_string()),
            ],
            "T40 重复属性键与顺序应保留"
        );
        assert_eq!(root.arrowlinks.len(), 1);
        assert_eq!(root.arrowlinks[0].color.as_deref(), Some("#00aa00"));
        assert_eq!(
            root.arrowlinks[0].extra_attrs,
            vec![
                ("ID".to_string(), "ID_arrow_1".to_string()),
                ("STARTINCLINATION".to_string(), "10;20;".to_string()),
                ("ENDINCLINATION".to_string(), "30;40;".to_string()),
            ],
            "T05 未知 arrowlink 属性应保留"
        );
        assert_eq!(root.max_width, Some(320.0));
        assert_eq!(root.wrap, Some(true));
        assert_eq!(root.padding_x, Some(14.0));
        assert_eq!(root.padding_y, Some(6.0));
        assert_eq!(root.border_color.as_deref(), Some("#ff0000"));
        assert_eq!(root.border_width, Some(2.5));
        assert_eq!(root.border_dash.as_deref(), Some("DASHES"));
        assert_eq!(root.cloud_shape.as_deref(), Some("STAR"));
        assert_eq!(
            root.icons,
            vec![
                "idea".to_string(),
                "custom-unknown".to_string(),
                "Mail".to_string()
            ]
        );
        let child = &root.children[0];
        assert_eq!(child.created.as_deref(), Some("1700000000000"));
        assert_eq!(child.modified.as_deref(), Some("1700000002000"));
        assert_eq!(child.style.as_deref(), Some("fork"));
        let edge = child.edge.as_ref().unwrap();
        assert_eq!(edge.style.as_deref(), Some("horizontal"));
        assert_eq!(edge.dash.as_deref(), Some("DOTS_AND_DASHES"));
        assert_eq!(edge.width, Some(3.0));
        assert_eq!(child.cloud_shape.as_deref(), Some("ROUND_RECT"));
        assert_eq!(
            child.arrowlinks[0].extra_attrs,
            vec![
                ("ID".to_string(), "ID_arrow_2".to_string()),
                ("STARTINCLINATION".to_string(), "a;b;".to_string()),
            ]
        );

        // 写回：属性/重复键顺序、图标顺序、箭头扩展属性、时间与新外观字段都在
        let out = to_xml(&map).unwrap();
        for needle in [
            "CREATED=\"1700000000000\"",
            "MODIFIED=\"1700000001000\"",
            "MODIFIED=\"1700000002000\"",
            "ID=\"ID_arrow_1\" STARTINCLINATION=\"10;20;\" ENDINCLINATION=\"30;40;\"",
            "ID=\"ID_arrow_2\" STARTINCLINATION=\"a;b;\"",
            "MAX_WIDTH=\"320\"",
            "FMR_WRAP=\"true\"",
            "BORDER_COLOR=\"#ff0000\"",
            "BORDER_WIDTH=\"2.5\"",
            "BORDER_DASH=\"DASHES\"",
            "<cloud COLOR=\"#60a5fa\" SHAPE=\"STAR\"/>",
            "STYLE=\"horizontal\" WIDTH=\"3\" DASH=\"DOTS_AND_DASHES\"",
        ] {
            assert!(out.contains(needle), "写回缺少：{needle}\n{out}");
        }
        let p1 = out
            .find("<attribute NAME=\"优先级\" VALUE=\"高\"/>")
            .unwrap();
        let p2 = out.find("<attribute NAME=\"标签\" VALUE=\"x\"/>").unwrap();
        let p3 = out
            .find("<attribute NAME=\"优先级\" VALUE=\"低\"/>")
            .unwrap();
        assert!(p1 < p2 && p2 < p3, "重复属性顺序应保持");
        let i1 = out.find("<icon BUILTIN=\"idea\"/>").unwrap();
        let i2 = out.find("<icon BUILTIN=\"custom-unknown\"/>").unwrap();
        let i3 = out.find("<icon BUILTIN=\"Mail\"/>").unwrap();
        assert!(i1 < i2 && i2 < i3, "图标名称与顺序应保持");

        // 二次解析：字段等价且再次写回幂等
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(to_xml(&again).unwrap(), out);
        assert!(again.save_risks().is_empty());
        assert_eq!(again.root.attributes, root.attributes);
        assert_eq!(
            again.root.arrowlinks[0].extra_attrs,
            root.arrowlinks[0].extra_attrs
        );
        assert_eq!(again.root.created, root.created);
        assert_eq!(again.root.modified, root.modified);
        assert_eq!(again.root.icons, root.icons);
        assert_eq!(again.root.children[0].edge, child.edge);
    }

    #[test]
    fn t38_多链接扩展往返与异常保留() {
        let mut map = MindMap::with_root_text("根");
        let root = map.root.id;
        let id = map.add_child(root, "多链接", None).unwrap();
        {
            let node = map.find_mut(id).unwrap();
            node.link = Some("https://example.com".into());
            node.extra_links = vec!["#ID_other".into(), "docs/说明.md".into()];
        }
        let out = to_xml(&map).unwrap();
        assert!(out.contains("LINK=\"https://example.com\""));
        assert!(out.contains("<freemind-rs-links>"));
        assert!(out.contains("<link VALUE=\"#ID_other\"/>"));
        assert!(out.contains("<link VALUE=\"docs/说明.md\"/>"));
        let again = parse(out.as_bytes()).unwrap();
        let n = again
            .root
            .children
            .iter()
            .find(|n| n.text == "多链接")
            .unwrap();
        assert_eq!(n.link.as_deref(), Some("https://example.com"));
        assert_eq!(
            n.extra_links,
            vec!["#ID_other".to_string(), "docs/说明.md".to_string()]
        );
        assert_eq!(
            n.all_links(),
            vec!["https://example.com", "#ID_other", "docs/说明.md"]
        );
        // 已知多链接扩展不记为保存风险；二次写出稳定
        assert!(again.save_risks().is_empty(), "{:?}", again.save_risks());
        let out2 = to_xml(&again).unwrap();
        assert_eq!(out, out2, "多链接扩展应幂等往返");
        // 自由文本/特殊字符转义后仍可完整回读
        let mut map2 = MindMap::with_root_text("根");
        let root2 = map2.root.id;
        let id2 = map2.add_child(root2, "转义", None).unwrap();
        map2.find_mut(id2).unwrap().link = Some("https://example.com/?a=1&b=\"2\"".into());
        map2.find_mut(id2).unwrap().extra_links =
            vec!["<weird> & \"quoted\"".into(), "路径/带 空格.mm#ID_x".into()];
        let out = to_xml(&map2).unwrap();
        let back = parse(out.as_bytes()).unwrap();
        let n2 = back
            .root
            .children
            .iter()
            .find(|n| n.text == "转义")
            .unwrap();
        assert_eq!(n2.link.as_deref(), Some("https://example.com/?a=1&b=\"2\""));
        assert_eq!(
            n2.extra_links,
            vec![
                "<weird> & \"quoted\"".to_string(),
                "路径/带 空格.mm#ID_x".to_string()
            ]
        );
        assert_eq!(to_xml(&back).unwrap(), out);

        // 结构异常的扩展元素按未知元素原样保留（不解析、不静默丢弃）
        let weird = r##"<map version="1.0.1"><node TEXT="根"><node TEXT="异常" LINK="#ID_a">
          <freemind-rs-links extra="1"><link VALUE="x"/></freemind-rs-links>
        </node></node></map>"##;
        let m = parse(weird.as_bytes()).unwrap();
        let n = &m.root.children[0];
        assert!(n.extra_links.is_empty());
        assert!(n
            .extra_xml
            .iter()
            .any(|x| x.raw.contains("freemind-rs-links") && x.raw.contains("extra=\"1\"")));
        let out = to_xml(&m).unwrap();
        assert!(out.contains("freemind-rs-links"));
        assert!(out.contains("extra=\"1\""));
        // 缺少 VALUE 的 link 子元素同样按未知元素保留
        let bad = r##"<map version="1.0.1"><node TEXT="根"><node TEXT="缺值">
          <freemind-rs-links><link/></freemind-rs-links>
        </node></node></map>"##;
        let m = parse(bad.as_bytes()).unwrap();
        assert!(m.root.children[0].extra_links.is_empty());
        assert!(m.root.children[0]
            .extra_xml
            .iter()
            .any(|x| x.raw.contains("<link/>")));
        // 空扩展元素原样保留
        let empty = r##"<map version="1.0.1"><node TEXT="根"><node TEXT="空扩展"><freemind-rs-links/></node></node></map>"##;
        let m = parse(empty.as_bytes()).unwrap();
        assert!(m.root.children[0]
            .extra_xml
            .iter()
            .any(|x| x.raw.contains("freemind-rs-links")));
        // 未知属性/子元素不因多链接解析而消失
        let xml = r##"<map version="1.0.1"><node TEXT="根"><node TEXT="n" custom="v"><freemind-rs-links><link VALUE="#ID_1"/><link VALUE="https://b"/></freemind-rs-links><unknown a="b"/></node></node></map>"##;
        let m = parse(xml.as_bytes()).unwrap();
        let n = &m.root.children[0];
        assert_eq!(
            n.extra_links,
            vec!["#ID_1".to_string(), "https://b".to_string()]
        );
        assert!(n.extra_attrs.iter().any(|(k, v)| k == "custom" && v == "v"));
        assert!(n.extra_xml.iter().any(|x| x.raw.contains("<unknown")));
        let out = to_xml(&m).unwrap();
        let back = parse(out.as_bytes()).unwrap();
        let n = &back.root.children[0];
        // 已知扩展按已知位置写出，未知元素仍原样保留
        assert_eq!(n.extra_links.len(), 2);
        assert!(n.extra_attrs.iter().any(|(k, v)| k == "custom" && v == "v"));
        assert!(n.extra_xml.iter().any(|x| x.raw.contains("<unknown")));
    }

    #[test]
    fn t39_箭头形状控制点与未知属性往返() {
        let xml = r##"<map version="1.0.1"><node TEXT="根" ID="ID_root">
          <node TEXT="源" ID="ID_src">
            <arrowlink DESTINATION="ID_dst" STARTARROW="Default" ENDARROW="None" COLOR="#112233"
              SHAPE="FLOW" STARTINCLINATION="-120;45;" ENDINCLINATION="240;-15.5;"
              ID="Arrow_ID_9" CUSTOM="保留"/>
          </node>
          <node TEXT="目标" ID="ID_dst"/>
        </node></map>"##;
        let mut map = parse(xml.as_bytes()).unwrap();
        let src_id = map.root.children[0].id;
        let target_id = map.root.children[1].id;
        {
            let a = &map.root.children[0].arrowlinks[0];
            assert_eq!(a.target, Some(target_id));
            assert_eq!(a.destination, "ID_dst");
            assert_eq!(a.start_arrow.as_deref(), Some("Default"));
            assert_eq!(a.end_arrow.as_deref(), Some("None"));
            assert_eq!(a.color.as_deref(), Some("#112233"));
            assert_eq!(a.shape(), Some("FLOW"));
            assert_eq!(a.start_inclination(), Some((-120.0, 45.0)));
            assert_eq!(a.end_inclination(), Some((240.0, -15.5)));
            assert_eq!(a.extra_value("ID"), Some("Arrow_ID_9"));
            assert_eq!(a.extra_value("CUSTOM"), Some("保留"));
        }
        // 写回保留全部属性，二次往返稳定，且无保存风险
        let out = to_xml(&map).unwrap();
        for needle in [
            "SHAPE=\"FLOW\"",
            "STARTINCLINATION=\"-120;45;\"",
            "ENDINCLINATION=\"240;-15.5;\"",
            "ID=\"Arrow_ID_9\"",
            "CUSTOM=\"保留\"",
        ] {
            assert!(out.contains(needle), "缺少 {needle}：{out}");
        }
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(to_xml(&again).unwrap(), out);
        assert!(again.save_risks().is_empty(), "{:?}", again.save_risks());
        // 编辑颜色/形状/控制点后，未知属性与 DESTINATION/目标保持
        let edit = crate::model::ArrowLinkEdit {
            start_arrow: Some("None".into()),
            end_arrow: Some("Default".into()),
            color: Some("#aabbcc".into()),
            shape: Some("LINE".into()),
            start_inclination: Some("-10;-20;".into()),
            end_inclination: Some("30;40;".into()),
        };
        let arrow = map.find_mut(src_id).unwrap().arrowlinks.get_mut(0).unwrap();
        assert!(edit.apply(arrow));
        assert_eq!(arrow.extra_value("ID"), Some("Arrow_ID_9"));
        assert_eq!(arrow.extra_value("CUSTOM"), Some("保留"));
        assert_eq!(arrow.target, Some(target_id));
        let out = to_xml(&map).unwrap();
        assert!(out.contains("SHAPE=\"LINE\""));
        assert!(out.contains("ID=\"Arrow_ID_9\""));
        assert!(out.contains("CUSTOM=\"保留\""));
        assert!(out.contains("STARTARROW=\"None\""));
        let back = parse(out.as_bytes()).unwrap();
        let a = &back.root.children[0].arrowlinks[0];
        assert_eq!(a.shape(), Some("LINE"));
        assert_eq!(a.start_inclination(), Some((-10.0, -20.0)));
        assert_eq!(a.end_inclination(), Some((30.0, 40.0)));
        assert_eq!(a.extra_value("ID"), Some("Arrow_ID_9"));
        assert_eq!(a.target, Some(back.root.children[1].id));
        assert!(back.save_risks().is_empty());
    }

    /// N-04：解析/保存 FreeMind `attribute_registry` 与节点 `attribute_layout`，未知属性/子元素不丢失。
    #[test]
    fn 属性注册表与布局往返保留受限值及未知扩展() {
        let xml = r##"<map version="1.0.1">
  <attribute_registry RESTRICTED="true" SHOW_ATTRIBUTES="selected" FONT_SIZE="16" customReg="r">
    <attribute_name NAME="优先级" VISIBLE="true" RESTRICTED="true" custom="x">
      <attribute_value VALUE="高"/>
      <attribute_value VALUE="低"/>
      <unknownReg/>
    </attribute_name>
    <attribute_name NAME="负责人" VISIBLE="true"/>
    <unknownRegistryChild a="b"/>
  </attribute_registry>
  <node TEXT="根" ID="ID_1">
    <attribute_layout NAME_WIDTH="120" VALUE_WIDTH="90" extra="y">
      <unknownLayout/>
    </attribute_layout>
    <attribute NAME="优先级" VALUE="高"/>
    <attribute NAME="负责人" VALUE="甲"/>
  </node>
</map>"##;
        let map = parse(xml.as_bytes()).unwrap();
        let reg = &map.attribute_registry;
        assert!(reg.restricted);
        assert_eq!(reg.show_attributes, "selected");
        assert_eq!(reg.font_size, 16);
        assert_eq!(reg.extra_attrs, vec![("customReg".into(), "r".into())]);
        assert!(reg
            .extra_xml
            .iter()
            .any(|x| x.contains("<unknownRegistryChild")));
        assert_eq!(reg.entries.len(), 2);
        let pri = reg.entry("优先级").unwrap();
        assert!(pri.visible && pri.restricted);
        assert_eq!(pri.values, vec!["高".to_string(), "低".to_string()]);
        assert_eq!(pri.extra_attrs, vec![("custom".into(), "x".into())]);
        assert!(pri.extra_xml.iter().any(|x| x.contains("<unknownReg")));
        let owner = reg.entry("负责人").unwrap();
        assert!(owner.visible && !owner.restricted && owner.values.is_empty());

        let root = &map.root;
        assert_eq!(root.attribute_layout.name_width, 120);
        assert_eq!(root.attribute_layout.value_width, 90);
        assert_eq!(
            root.attribute_layout.extra_attrs,
            vec![("extra".into(), "y".into())]
        );
        assert!(root
            .attribute_layout
            .extra_xml
            .iter()
            .any(|x| x.contains("<unknownLayout")));
        assert_eq!(
            root.attributes,
            vec![
                ("优先级".to_string(), "高".to_string()),
                ("负责人".to_string(), "甲".to_string())
            ]
        );

        let out = to_xml(&map).unwrap();
        assert!(out.contains("RESTRICTED=\"true\""));
        assert!(out.contains("SHOW_ATTRIBUTES=\"selected\""));
        assert!(out.contains("FONT_SIZE=\"16\""));
        assert!(out.contains("customReg=\"r\""));
        assert!(out.contains("<unknownRegistryChild a=\"b\"/>"));
        assert!(out.contains("<attribute_value VALUE=\"高\"/>"));
        assert!(out.contains("<attribute_value VALUE=\"低\"/>"));
        assert!(out.contains("<unknownReg/>"));
        assert!(out.contains("NAME_WIDTH=\"120\""));
        assert!(out.contains("VALUE_WIDTH=\"90\""));
        assert!(out.contains("<unknownLayout/>"));
        // 注册表写在根节点之前，符合 FreeMind 保存顺序
        assert!(out.find("<attribute_registry").unwrap() < out.find("<node").unwrap());

        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(again.attribute_registry, map.attribute_registry);
        assert_eq!(again.root.attribute_layout, map.root.attribute_layout);
        assert_eq!(again.root.attributes, map.root.attributes);
        assert_eq!(to_xml(&again).unwrap(), out);
        assert!(again.save_risks().is_empty());
    }

    /// N-04：仓库样本中的 FreeMind/Freeplane 注册表与列宽可解释并原样往返。
    #[test]
    fn 样本属性注册表与布局可识别() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("samples")
            .join("freeplane-1.9.0-extras.mm");
        let map = parse(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(map.attribute_registry.show_attributes, "selected");
        assert!(map.attribute_registry.entries.is_empty());
        assert_eq!(map.root.attribute_layout.name_width, 120);
        assert_eq!(map.root.attribute_layout.value_width, 75);
        let out = to_xml(&map).unwrap();
        assert!(out.contains("<attribute_registry SHOW_ATTRIBUTES=\"selected\"/>"));
        assert!(out.contains("<attribute_layout NAME_WIDTH=\"120\"/>"));
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(again.attribute_registry, map.attribute_registry);
        assert_eq!(again.root.attribute_layout, map.root.attribute_layout);
    }

    /// N-04：旧文件没有注册表/布局时保存不新增空元素；默认值也不写出。
    #[test]
    fn 旧文件无注册表保存不新增元素() {
        let xml = r##"<map version="1.0.1"><node TEXT="根"><node TEXT="子"/></node></map>"##;
        let mut map = parse(xml.as_bytes()).unwrap();
        let out = to_xml(&map).unwrap();
        assert!(!out.contains("attribute_registry"));
        assert!(!out.contains("attribute_layout"));
        assert!(map.attribute_registry.is_default());
        // 默认字号与全显模式同样不写注册表；显式进入“仅可见”才写出
        map.attribute_registry.font_size = 12;
        map.attribute_registry.show_attributes = "extended".into();
        assert!(map.attribute_registry.is_default());
        let out = to_xml(&map).unwrap();
        assert!(!out.contains("attribute_registry"));
        map.attribute_registry.show_attributes = "hide".into();
        let out = to_xml(&map).unwrap();
        assert!(out.contains("<attribute_registry SHOW_ATTRIBUTES=\"hide\"/>"));
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(again.attribute_registry.show_attributes, "hide");
    }

    /// N-02：FreeMind 完整克隆 hook 解析/保存往返稳定；children-only 原样保留并提示风险。
    #[test]
    fn n02_freemind克隆hook往返解析与保护() {
        let complete = r##"<?xml version="1.0" encoding="UTF-8"?>
<map version="1.0.1">
  <node TEXT="根" ID="ID_ROOT">
    <node TEXT="节点" ID="ID_A">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_1" CLONE_IDS="ID_A,ID_B," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="子" ID="ID_A1"/>
    </node>
    <node TEXT="节点" ID="ID_B">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_1" CLONE_IDS="ID_A,ID_B," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="子" ID="ID_B1"/>
    </node>
  </node>
</map>
"##;
        let map = parse(complete.as_bytes()).unwrap();
        assert_eq!(map.clone_group_count(), 1);
        assert!(map.save_risks().is_empty());
        let out = to_xml(&map).unwrap();
        assert_eq!(
            out.matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
                .count(),
            2
        );
        assert!(out.contains("CLONE_ID=\"CLONE_1\""));
        assert!(out.contains("CLONE_IDS=\"ID_A,ID_B,\""));
        assert_eq!(out.matches("CLONE_ITSELF=\"true\"").count(), 2);
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(again.clone_group_count(), 1);
        assert_eq!(to_xml(&again).unwrap(), out, "克隆 hook 写出应稳定可往返");

        let children_only = r##"<?xml version="1.0" encoding="UTF-8"?>
<map version="1.0.1">
  <node TEXT="根" ID="ID_ROOT">
    <node TEXT="甲" ID="ID_CHILD_A">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_CH" CLONE_IDS="ID_CHILD_A,ID_CHILD_B," CLONE_ITSELF="false"/>
      </hook>
    </node>
    <node TEXT="乙" ID="ID_CHILD_B">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_CH" CLONE_IDS="ID_CHILD_A,ID_CHILD_B," CLONE_ITSELF="false"/>
      </hook>
    </node>
  </node>
</map>
"##;
        let map = parse(children_only.as_bytes()).unwrap();
        assert_eq!(map.clone_group_count(), 0);
        assert!(map.has_unsupported_clone_hooks());
        assert!(map.clone_compat_warning().is_some());
        assert!(
            map.save_risks().iter().any(|r| r.what.contains("FreeMind")),
            "{:?}",
            map.save_risks()
        );
        let out = to_xml(&map).unwrap();
        assert_eq!(out.matches("ClonePlugin.properties").count(), 2);
        assert_eq!(out.matches("CLONE_ITSELF=\"false\"").count(), 2);
        let again = parse(out.as_bytes()).unwrap();
        assert_eq!(again.clone_group_count(), 0);
        assert!(again.has_unsupported_clone_hooks());
        assert_eq!(to_xml(&again).unwrap(), out, "不支持的 hook 应原样往返");
    }
}
