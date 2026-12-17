//! N-01：FreeMind 1.0.1 物理样式/格式模式（Physical Style / `patterns.xml`）。
//!
//! 与 T33 格式刷的职责区分：
//! - **格式刷**（T33）只复制当前节点的外观快照，临时生效、不持久化、不改文字；
//! - **样式模式**（本模块）是命名的、持久化的定义集合，可含 FreeMind 1.0.1
//!   `patterns.xml` 的全部属性（节点颜色/背景/样式/文字/字体/字号/粗斜体/图标、
//!   连线颜色/样式/宽度、子样式模式与脚本字段），并通过菜单/快捷键应用到节点。
//!
//! FreeMind 1.0.1 的 `patterns.xml` 采用 `<patterns><pattern name="...">` 结构，
//! 每个属性元素为 `<pattern_node_color value="#..."/>` 等；元素存在但缺少 `value`
//! 表示清除该属性（恢复默认），元素不存在表示不触碰该属性。旧版 0.x 的
//! `<pattern><node ...><font .../><edge .../></pattern>` 结构也可读入（写出统一为 1.0.1）。
//! FreeMind 1.0.1 的模式 schema 不包含云框/边框/内边距字段，这些仍由 T32/T33 管理。
//!
//! 存储位置：
//! - 本应用：与 `prefs.txt` 同目录的 `patterns.xml`（遵循 `config_path_override`，便于测试/便携）；
//! - 首次加载时若本应用文件不存在，只读回退 FreeMind 用户目录 `~/.freemind/patterns.xml`；
//!   保存始终写入本应用文件，不改写 FreeMind 用户文件；
//! - 文件缺失使用内置默认模式；文件存在但损坏/非法时回退内置默认并保留明确错误提示，
//!   不修改原文件；保存前校验失败不写入，避免破坏已有样式文件。
//! - 脚本字段只解析/保留/写出，不执行（安全边界）；子样式模式仅按名称递归到直接孩子，
//!   折叠节点不递归（与 FreeMind `childrenUnfolded` 行为一致）。

use crate::app::AppPrefs;
use crate::i18n::trc;
use crate::model::{Node, NodeId};
use crate::theme;
use eframe::egui::{self, Context, Ui};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// `patterns.xml` 读取大小上限（防止异常大文件耗尽内存）。
pub const MAX_PATTERNS_FILE_BYTES: usize = 4 * 1024 * 1024;
const MAX_PATTERN_XML_DEPTH: usize = 64;
const MAX_PATTERN_XML_NODES: usize = 20_000;
/// 可应用样式模式的最大子模式递归深度（树本身有限，此上限仅防异常深树栈溢出）。
const MAX_PATTERN_RECURSION: usize = 4096;

/// 一个可清除/可设置的属性字段：
/// - `None`：XML 中不存在该元素 → 不修改节点；
/// - `Some(None)`：元素存在但无 `value` → 清除/恢复默认；
/// - `Some(Some(v))`：元素存在且有值 → 设置为 `v`。
pub(crate) type PatternField = Option<Option<String>>;

/// 一个命名样式模式（对应 FreeMind `patterns.xml` 的 `<pattern>`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StylePattern {
    pub name: String,
    pub node_background_color: PatternField,
    pub node_color: PatternField,
    pub node_style: PatternField,
    pub node_text: PatternField,
    pub node_font_name: PatternField,
    pub node_font_bold: PatternField,
    pub node_font_italic: PatternField,
    pub node_font_size: PatternField,
    pub icon: PatternField,
    pub edge_color: PatternField,
    pub edge_style: PatternField,
    pub edge_width: PatternField,
    pub child: PatternField,
    pub script: PatternField,
}

impl StylePattern {
    pub(crate) fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// 是否有任意属性被声明（避免保存/应用完全空的模式时误导）。
    #[allow(dead_code)] // 供后续模式管理/批量界面统计使用
    pub(crate) fn setter_count(&self) -> usize {
        [
            &self.node_background_color,
            &self.node_color,
            &self.node_style,
            &self.node_text,
            &self.node_font_name,
            &self.node_font_bold,
            &self.node_font_italic,
            &self.node_font_size,
            &self.icon,
            &self.edge_color,
            &self.edge_style,
            &self.edge_width,
            &self.child,
            &self.script,
        ]
        .iter()
        .filter(|f| f.is_some())
        .count()
    }

    /// 校验字段格式（颜色 `#RRGGBB`、字号正整数、连线宽度 `thin`/非负整数、布尔 `true`/`false`）。
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(trc("样式模式名称不能为空").to_string());
        }
        check_color(trc("背景色"), &self.node_background_color)?;
        check_color(trc("文字色"), &self.node_color)?;
        check_color(trc("连线颜色"), &self.edge_color)?;
        check_bool(trc("粗体"), &self.node_font_bold)?;
        check_bool(trc("斜体"), &self.node_font_italic)?;
        if let Some(Some(v)) = &self.node_font_size {
            let ok = v.trim().parse::<u32>().map(|n| n > 0).unwrap_or(false);
            if !ok {
                return Err(crate::ui_fmt!("字号必须为正整数：{}", v));
            }
        }
        if let Some(Some(v)) = &self.edge_width {
            let text = v.trim();
            let ok = text == "thin" || text.parse::<u32>().map(|_| true).unwrap_or(false);
            if !ok {
                return Err(crate::ui_fmt!("连线宽度必须为 thin 或非负整数：{}", v));
            }
        }
        Ok(())
    }
}

fn check_color(label: &str, field: &PatternField) -> Result<(), String> {
    if let Some(Some(v)) = field {
        let text = v.trim();
        let bytes = text.as_bytes();
        let ok = bytes.len() == 7
            && bytes[0] == b'#'
            && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
            && theme::parse_hex(text).is_some();
        if !ok {
            return Err(crate::ui_fmt!("{}颜色无效：{}（应为 #RRGGBB）", label, v));
        }
    }
    Ok(())
}

fn check_bool(label: &str, field: &PatternField) -> Result<(), String> {
    if let Some(Some(v)) = field {
        if v != "true" && v != "false" {
            return Err(crate::ui_fmt!("{}必须为 true 或 false：{}", label, v));
        }
    }
    Ok(())
}

/// 命名样式模式集合（对应 `<patterns>`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PatternLibrary {
    pub patterns: Vec<StylePattern>,
}

impl PatternLibrary {
    pub(crate) fn find(&self, name: &str) -> Option<&StylePattern> {
        self.patterns.iter().find(|p| p.name == name)
    }

    /// 校验全部模式（名称非空且唯一、属性值合法）。
    pub(crate) fn validate(&self) -> Result<(), String> {
        let mut seen: HashSet<&str> = HashSet::new();
        for (i, p) in self.patterns.iter().enumerate() {
            p.validate().map_err(|e| {
                crate::ui_fmt!("样式模式 #{}「{}」：{}", &(i + 1).to_string(), &p.name, &e)
            })?;
            if !seen.insert(p.name.as_str()) {
                return Err(crate::ui_fmt!("样式模式名称重复：{}", &p.name));
            }
        }
        Ok(())
    }
}

/// 无 patterns.xml 时的内置默认（自建示例，不复制 FreeMind GPL 文件内容）。
pub(crate) fn default_library() -> PatternLibrary {
    fn color(name: &str, hex: &str) -> StylePattern {
        let mut p = StylePattern::new(name);
        p.node_color = Some(Some(hex.to_string()));
        p
    }
    let mut detail = color("Detail", "#999999");
    detail.node_font_size = Some(Some("10".to_string()));
    PatternLibrary {
        patterns: vec![
            color("Normal", "#000000"),
            color("OK", "#338800"),
            color("Needs action", "#990000"),
            color("Hot", "#ff0000"),
            detail,
            color("Folder", "#006699"),
            color("Topic", "#669900"),
            color("Question", "#999900"),
        ],
    }
}

// ---------------------------------------------------------------------------
// XML 解析（支持 1.0.1 patterns.xml 与 0.x 旧结构）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct XmlElem {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<XmlElem>,
}

impl XmlElem {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

fn xml_err(err: impl std::fmt::Display) -> String {
    crate::ui_fmt!("样式模式文件 XML 结构无效：{}", &err.to_string())
}

fn elem_from_start(e: &BytesStart<'_>) -> Result<XmlElem, String> {
    let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
    let mut attrs: Vec<(String, String)> = Vec::new();
    for a in e.attributes() {
        let a = a.map_err(xml_err)?;
        let key = String::from_utf8_lossy(a.key.as_ref()).to_ascii_lowercase();
        let value = a.unescape_value().map_err(xml_err)?.into_owned();
        if attrs.iter().any(|(k, _)| k == &key) {
            return Err(crate::ui_fmt!("样式模式文件属性重复：{}", &key));
        }
        attrs.push((key, value));
    }
    Ok(XmlElem {
        name,
        attrs,
        children: Vec::new(),
    })
}

fn attach_elem(
    stack: &mut [XmlElem],
    root: &mut Option<XmlElem>,
    el: XmlElem,
) -> Result<(), String> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(el);
        Ok(())
    } else if root.is_none() {
        *root = Some(el);
        Ok(())
    } else {
        Err(trc("样式模式文件有多个根元素").to_string())
    }
}

fn parse_xml_tree(xml: &str) -> Result<XmlElem, String> {
    let text = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    if text.len() > MAX_PATTERNS_FILE_BYTES {
        return Err(trc("样式模式文件过大（上限 4 MB）").to_string());
    }
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<XmlElem> = Vec::new();
    let mut root: Option<XmlElem> = None;
    let mut nodes = 0usize;
    loop {
        let ev = reader.read_event().map_err(xml_err)?;
        match ev {
            Event::Start(e) => {
                nodes += 1;
                if nodes > MAX_PATTERN_XML_NODES {
                    return Err(trc("样式模式文件元素过多").to_string());
                }
                if stack.len() >= MAX_PATTERN_XML_DEPTH {
                    return Err(trc("样式模式文件嵌套过深").to_string());
                }
                stack.push(elem_from_start(&e)?);
            }
            Event::Empty(e) => {
                nodes += 1;
                if nodes > MAX_PATTERN_XML_NODES {
                    return Err(trc("样式模式文件元素过多").to_string());
                }
                let el = elem_from_start(&e)?;
                attach_elem(&mut stack, &mut root, el)?;
            }
            Event::End(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                let Some(el) = stack.pop() else {
                    return Err(crate::ui_fmt!("样式模式文件元素未闭合：{}", &name));
                };
                if el.name != name {
                    return Err(crate::ui_fmt!("样式模式文件元素未闭合：{}", &el.name));
                }
                attach_elem(&mut stack, &mut root, el)?;
            }
            Event::Text(t) => {
                let s = t.unescape().map_err(xml_err)?;
                if !s.trim().is_empty() {
                    return Err(trc("样式模式文件包含不支持的文本内容").to_string());
                }
            }
            Event::CData(t) => {
                if !String::from_utf8_lossy(t.as_ref()).trim().is_empty() {
                    return Err(trc("样式模式文件包含不支持的文本内容").to_string());
                }
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) => {}
            Event::Eof => break,
        }
    }
    if let Some(el) = stack.last() {
        return Err(crate::ui_fmt!("样式模式文件元素未闭合：{}", &el.name));
    }
    root.ok_or_else(|| trc("样式模式文件没有根元素").to_string())
}

fn clearable_value(el: &XmlElem) -> PatternField {
    match el.attr("value") {
        Some(v) if !v.is_empty() => Some(Some(v.to_string())),
        _ => Some(None),
    }
}

fn parse_bool_elem(el: &XmlElem) -> Result<Option<Option<String>>, String> {
    match el.attr("value") {
        None => Ok(Some(Some("false".to_string()))),
        Some("") => Ok(Some(Some("false".to_string()))),
        Some("true") => Ok(Some(Some("true".to_string()))),
        Some("false") => Ok(Some(Some("false".to_string()))),
        Some(other) => Err(crate::ui_fmt!("布尔值必须为 true 或 false：{}", other)),
    }
}

fn legacy_bool(v: &str) -> Result<String, String> {
    match v {
        "true" | "false" => Ok(v.to_string()),
        other => Err(crate::ui_fmt!("布尔值必须为 true 或 false：{}", other)),
    }
}

fn legacy_field(value: Option<&str>) -> PatternField {
    match value {
        None => None,
        Some("") => Some(None),
        Some(v) => Some(Some(v.to_string())),
    }
}

fn parse_legacy_node(node: &XmlElem, p: &mut StylePattern) -> Result<(), String> {
    for (k, v) in &node.attrs {
        match k.as_str() {
            "color" => p.node_color = legacy_field(Some(v)),
            "background_color" | "backgroundcolor" => {
                p.node_background_color = legacy_field(Some(v))
            }
            "style" => p.node_style = legacy_field(Some(v)),
            "text" => p.node_text = legacy_field(Some(v)),
            "icon" => p.icon = legacy_field(Some(v)),
            other => return Err(crate::ui_fmt!("不支持的样式模式元素：<node {}>", other)),
        }
    }
    for child in &node.children {
        match child.name.as_str() {
            "font" => parse_legacy_font(child, p)?,
            "edge" => parse_legacy_edge(child, p)?,
            other => return Err(crate::ui_fmt!("不支持的样式模式元素：<{}>", other)),
        }
    }
    Ok(())
}

fn parse_legacy_font(font: &XmlElem, p: &mut StylePattern) -> Result<(), String> {
    for (k, v) in &font.attrs {
        match k.as_str() {
            "name" => p.node_font_name = legacy_field(Some(v)),
            "bold" => p.node_font_bold = Some(Some(legacy_bool(v)?)),
            "italic" => p.node_font_italic = Some(Some(legacy_bool(v)?)),
            "size" => p.node_font_size = legacy_field(Some(v)),
            other => return Err(crate::ui_fmt!("不支持的样式模式元素：<font {}>", other)),
        }
    }
    Ok(())
}

fn parse_legacy_edge(edge: &XmlElem, p: &mut StylePattern) -> Result<(), String> {
    for (k, v) in &edge.attrs {
        match k.as_str() {
            "color" => p.edge_color = legacy_field(Some(v)),
            "style" => p.edge_style = legacy_field(Some(v)),
            "width" => p.edge_width = legacy_field(Some(v)),
            other => return Err(crate::ui_fmt!("不支持的样式模式元素：<edge {}>", other)),
        }
    }
    Ok(())
}

fn parse_pattern_element(name: &str, elem: &XmlElem) -> Result<StylePattern, String> {
    let mut p = StylePattern::new(name);
    for child in &elem.children {
        match child.name.as_str() {
            "pattern_node_background_color" => p.node_background_color = clearable_value(child),
            "pattern_node_color" => p.node_color = clearable_value(child),
            "pattern_node_style" => p.node_style = clearable_value(child),
            "pattern_node_text" => p.node_text = clearable_value(child),
            "pattern_node_font_name" => p.node_font_name = clearable_value(child),
            "pattern_node_font_bold" => p.node_font_bold = parse_bool_elem(child)?,
            "pattern_node_font_italic" => p.node_font_italic = parse_bool_elem(child)?,
            "pattern_node_font_size" => p.node_font_size = clearable_value(child),
            "pattern_icon" => p.icon = clearable_value(child),
            "pattern_edge_color" => p.edge_color = clearable_value(child),
            "pattern_edge_style" => p.edge_style = clearable_value(child),
            "pattern_edge_width" => p.edge_width = clearable_value(child),
            "pattern_child" => p.child = clearable_value(child),
            "pattern_script" => p.script = clearable_value(child),
            "node" => parse_legacy_node(child, &mut p)?,
            "font" => parse_legacy_font(child, &mut p)?,
            "edge" => parse_legacy_edge(child, &mut p)?,
            other => return Err(crate::ui_fmt!("不支持的样式模式元素：<{}>", other)),
        }
    }
    Ok(p)
}

/// 解析 `patterns.xml` 文本（1.0.1 与旧版结构均支持）。
pub(crate) fn parse_patterns(xml: &str) -> Result<PatternLibrary, String> {
    let root = parse_xml_tree(xml)?;
    if root.name != "patterns" {
        return Err(crate::ui_fmt!(
            "样式模式文件根元素应为 <patterns>，实际为 <{}>",
            &root.name
        ));
    }
    let mut lib = PatternLibrary::default();
    for child in &root.children {
        if child.name != "pattern" {
            return Err(crate::ui_fmt!("不支持的样式模式元素：<{}>", &child.name));
        }
        let Some(name) = child.attr("name") else {
            return Err(trc("样式模式缺少 name 属性").to_string());
        };
        if lib.find(name).is_some() {
            return Err(crate::ui_fmt!("样式模式名称重复：{}", name));
        }
        let pattern = parse_pattern_element(name, child)?;
        lib.patterns.push(pattern);
    }
    lib.validate()?;
    Ok(lib)
}

// ---------------------------------------------------------------------------
// XML 生成（FreeMind 1.0.1 兼容）
// ---------------------------------------------------------------------------

fn esc_xml_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            other => out.push(other),
        }
    }
    out
}

fn push_pattern_prop(out: &mut String, tag: &str, field: &PatternField) {
    match field {
        None => {}
        Some(None) => out.push_str(&format!("\t\t<{tag}/>\n")),
        Some(Some(v)) => {
            out.push_str(&format!("\t\t<{tag} value=\"{}\"/>\n", esc_xml_attr(v)));
        }
    }
}

/// 生成 FreeMind 1.0.1 兼容的 `patterns.xml` 文本。
pub(crate) fn to_patterns_xml(library: &PatternLibrary) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<patterns>\n");
    for p in &library.patterns {
        out.push_str(&format!("\t<pattern name=\"{}\">\n", esc_xml_attr(&p.name)));
        push_pattern_prop(
            &mut out,
            "pattern_node_background_color",
            &p.node_background_color,
        );
        push_pattern_prop(&mut out, "pattern_node_color", &p.node_color);
        push_pattern_prop(&mut out, "pattern_node_style", &p.node_style);
        push_pattern_prop(&mut out, "pattern_node_text", &p.node_text);
        push_pattern_prop(&mut out, "pattern_node_font_name", &p.node_font_name);
        push_pattern_prop(&mut out, "pattern_node_font_bold", &p.node_font_bold);
        push_pattern_prop(&mut out, "pattern_node_font_italic", &p.node_font_italic);
        push_pattern_prop(&mut out, "pattern_node_font_size", &p.node_font_size);
        push_pattern_prop(&mut out, "pattern_icon", &p.icon);
        push_pattern_prop(&mut out, "pattern_edge_color", &p.edge_color);
        push_pattern_prop(&mut out, "pattern_edge_style", &p.edge_style);
        push_pattern_prop(&mut out, "pattern_edge_width", &p.edge_width);
        push_pattern_prop(&mut out, "pattern_child", &p.child);
        push_pattern_prop(&mut out, "pattern_script", &p.script);
        out.push_str("\t</pattern>\n");
    }
    out.push_str("</patterns>\n");
    out
}

/// 从文件读取并解析 `patterns.xml`（严格校验；失败返回可读错误，不修改任何状态）。
pub(crate) fn load_library_file(path: &Path) -> Result<PatternLibrary, String> {
    let meta = std::fs::metadata(path).map_err(|e| {
        crate::ui_fmt!(
            "无法读取样式模式文件 {}：{}",
            &path.display().to_string(),
            &e.to_string()
        )
    })?;
    if !meta.is_file() {
        return Err(crate::ui_fmt!(
            "无法读取样式模式文件 {}：不是普通文件",
            &path.display().to_string()
        ));
    }
    if meta.len() > MAX_PATTERNS_FILE_BYTES as u64 {
        return Err(trc("样式模式文件过大（上限 4 MB）").to_string());
    }
    let bytes = std::fs::read(path).map_err(|e| {
        crate::ui_fmt!(
            "无法读取样式模式文件 {}：{}",
            &path.display().to_string(),
            &e.to_string()
        )
    })?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|e| crate::ui_fmt!("样式模式文件不是有效 UTF-8：{}", &e.to_string()))?;
    parse_patterns(text)
}

/// 校验后原子写入 `patterns.xml`（先写同目录临时文件再替换；校验/写入失败不改原文件）。
pub(crate) fn write_library_file(path: &Path, library: &PatternLibrary) -> Result<(), String> {
    library.validate()?;
    let xml = to_patterns_xml(library);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| {
            crate::ui_fmt!(
                "无法写入样式模式文件 {}：{}",
                &path.display().to_string(),
                &e.to_string()
            )
        })?;
    }
    crate::app::write_file_atomic(path, xml.as_bytes()).map_err(|e| {
        crate::ui_fmt!(
            "无法写入样式模式文件 {}：{}",
            &path.display().to_string(),
            &e.to_string()
        )
    })
}

/// 解析 `patterns.xml` 的存储路径：与 prefs 同目录；缺省为本应用配置目录。
pub(crate) fn store_path(config_path_override: Option<&Path>) -> PathBuf {
    if let Some(prefs_path) = config_path_override {
        return prefs_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .join("patterns.xml");
    }
    AppPrefs::config_dir()
        .map(|d| d.join("patterns.xml"))
        .unwrap_or_else(|| PathBuf::from("patterns.xml"))
}

/// FreeMind 用户目录下的只读回退文件：`~/.freemind/patterns.xml`。
fn freemind_patterns_path() -> Option<PathBuf> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".freemind").join("patterns.xml"))
}

fn same_path(a: &Path, b: &Path) -> bool {
    crate::media::normalize_path(a) == crate::media::normalize_path(b)
}

/// 样式模式来源（供管理窗口显示路径与回退状态）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PatternSource {
    /// 未找到文件，使用内置默认
    Builtin,
    /// 本应用 `patterns.xml`
    File(PathBuf),
    /// 本应用文件缺失时只读回退到 FreeMind 用户目录
    FreemindFallback(PathBuf),
}

impl PatternSource {
    pub(crate) fn description(&self) -> String {
        match self {
            PatternSource::Builtin => trc("内置默认（尚未保存到本应用 patterns.xml）").to_string(),
            PatternSource::File(p) => {
                crate::ui_fmt!("来自文件：{}", &p.display().to_string())
            }
            PatternSource::FreemindFallback(p) => crate::ui_fmt!(
                "当前显示来自 FreeMind 用户目录：{}（保存将写入本应用文件）",
                &p.display().to_string()
            ),
        }
    }
}

/// 已加载的样式模式快照（库 + 读取错误 + 来源）。
#[derive(Clone, Debug)]
pub(crate) struct StoreSnapshot {
    pub(crate) library: PatternLibrary,
    pub(crate) error: Option<String>,
    pub(crate) source: PatternSource,
}

impl Default for StoreSnapshot {
    fn default() -> Self {
        Self {
            library: default_library(),
            error: None,
            source: PatternSource::Builtin,
        }
    }
}

fn load_snapshot_from_disk(path: &Path) -> StoreSnapshot {
    let default_path = store_path(None);
    // 仅当使用默认应用路径（非测试/便携覆盖）且本应用文件缺失时，只读回退 FreeMind 用户文件。
    let fallback = if same_path(path, &default_path) {
        freemind_patterns_path()
    } else {
        None
    };
    load_snapshot_with_fallback(path, fallback.as_deref())
}

fn load_snapshot_with_fallback(path: &Path, freemind_fallback: Option<&Path>) -> StoreSnapshot {
    if path.exists() {
        return match load_library_file(path) {
            Ok(library) => StoreSnapshot {
                library,
                error: None,
                source: PatternSource::File(path.to_path_buf()),
            },
            Err(e) => StoreSnapshot {
                library: default_library(),
                error: Some(crate::ui_fmt!(
                    "样式模式文件无效：{}（已回退内置默认；原文件未改动）",
                    &e
                )),
                source: PatternSource::Builtin,
            },
        };
    }
    if let Some(fb) = freemind_fallback.filter(|fb| fb.exists()) {
        return match load_library_file(fb) {
            Ok(library) => StoreSnapshot {
                library,
                error: None,
                source: PatternSource::FreemindFallback(fb.to_path_buf()),
            },
            Err(e) => StoreSnapshot {
                library: default_library(),
                error: Some(crate::ui_fmt!(
                    "FreeMind 样式模式文件无效：{}（已回退内置默认；原文件未改动）",
                    &e
                )),
                source: PatternSource::Builtin,
            },
        };
    }
    StoreSnapshot {
        library: default_library(),
        error: None,
        source: PatternSource::Builtin,
    }
}

fn cache_id(path: &Path) -> egui::Id {
    egui::Id::new(("fm_patterns_store", path.to_string_lossy().to_string()))
}

/// 读取（并按路径缓存）当前样式模式快照；失败时返回内置默认 + 明确错误，不修改原文件。
pub(crate) fn store_snapshot(ctx: &Context, path: &Path) -> StoreSnapshot {
    let id = cache_id(path);
    if let Some(snap) = ctx.data_mut(|d| d.get_temp::<StoreSnapshot>(id)) {
        return snap;
    }
    let snap = load_snapshot_from_disk(path);
    ctx.data_mut(|d| d.insert_temp(id, snap.clone()));
    snap
}

/// 保存样式模式库到存储文件；成功后才刷新缓存并清除错误，失败不改变现有库/文件。
pub(crate) fn save_store(
    ctx: &Context,
    path: &Path,
    library: &PatternLibrary,
) -> Result<(), String> {
    write_library_file(path, library)?;
    let snap = StoreSnapshot {
        library: library.clone(),
        error: None,
        source: PatternSource::File(path.to_path_buf()),
    };
    ctx.data_mut(|d| d.insert_temp(cache_id(path), snap));
    Ok(())
}

// ---------------------------------------------------------------------------
// 应用模式到节点
// ---------------------------------------------------------------------------

/// 应用结果摘要（字段变化数 + 未执行/跳过的警告）。
#[derive(Clone, Debug, Default)]
pub(crate) struct PatternApplyReport {
    /// 实际发生变化的属性字段数
    pub changed: usize,
    /// 警告（子模式缺失、折叠跳过、脚本不执行）
    pub warnings: Vec<String>,
}

fn set_field_changed<T: PartialEq>(dest: &mut T, next: T) -> bool {
    if *dest != next {
        *dest = next;
        true
    } else {
        false
    }
}

fn apply_string_target(field: &PatternField, dest: &mut Option<String>) -> bool {
    match field {
        None => false,
        Some(None) => set_field_changed(dest, None),
        Some(Some(v)) => set_field_changed(dest, Some(v.clone())),
    }
}

fn apply_color_target(field: &PatternField, dest: &mut Option<String>) -> bool {
    match field {
        None => false,
        Some(None) => set_field_changed(dest, None),
        Some(Some(v)) => {
            if theme::parse_hex(v.trim()).is_none() {
                return false;
            }
            set_field_changed(dest, Some(v.trim().to_string()))
        }
    }
}

/// 把单个节点（及按 `child` 递归的直接孩子）应用一个样式模式。
///
/// - 不触碰链接、备注/富文本、属性、箭头、折叠状态；
/// - 节点文字仅在 `pattern_node_text` 显式存在时改变（与 FreeMind 一致）；
/// - 图标：`Some(None)` 清空全部图标；`Some(Some(name))` 在缺失时追加（不替换已有）；
/// - `script` 仅记录“不执行”警告，绝不执行；
/// - 折叠节点不递归应用子样式模式（对应 FreeMind `childrenUnfolded`）。
pub(crate) fn apply_pattern_to_node(
    node: &mut Node,
    pattern: &StylePattern,
    library: &PatternLibrary,
    depth: usize,
    report: &mut PatternApplyReport,
) {
    let mut changed = 0usize;
    if apply_color_target(&pattern.node_background_color, &mut node.background) {
        changed += 1;
    }
    if apply_color_target(&pattern.node_color, &mut node.color) {
        changed += 1;
    }
    if apply_string_target(&pattern.node_style, &mut node.style) {
        changed += 1;
    }
    if let Some(field) = &pattern.node_text {
        let next = match field {
            None => Some(String::new()),
            Some(text) => Some(text.clone()),
        };
        // FreeMind setNodeText("") 清空文字；我们的节点文字为 String（空串等价）。
        let next = next.unwrap_or_default();
        if set_field_changed(&mut node.text, next) {
            changed += 1;
        }
    }
    // 字体：先合并到一个 NodeFont，再整体归一（全空则移除 <font>）。
    let font_touched = pattern.node_font_name.is_some()
        || pattern.node_font_size.is_some()
        || pattern.node_font_bold.is_some()
        || pattern.node_font_italic.is_some();
    let mut font = node.font.clone().unwrap_or_default();
    if let Some(field) = &pattern.node_font_name {
        let next = field.clone();
        if set_field_changed(&mut font.name, next) {
            changed += 1;
        }
    }
    if let Some(field) = &pattern.node_font_size {
        let next = match field {
            None => Some(None),
            Some(v) => v
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|size| size.is_finite() && *size > 0.0)
                .map(Some),
        };
        // 非法字号（仅可能来自未校验的直接 API 调用）忽略该字段，不误清空字号。
        if let Some(next) = next {
            if set_field_changed(&mut font.size, next) {
                changed += 1;
            }
        }
    }
    if let Some(field) = &pattern.node_font_bold {
        let next = matches!(field, Some(v) if v == "true");
        if set_field_changed(&mut font.bold, next) {
            changed += 1;
        }
    }
    if let Some(field) = &pattern.node_font_italic {
        let next = matches!(field, Some(v) if v == "true");
        if set_field_changed(&mut font.italic, next) {
            changed += 1;
        }
    }
    if font_touched {
        let next = if font.name.is_none() && font.size.is_none() && !font.bold && !font.italic {
            None
        } else {
            Some(font)
        };
        if set_field_changed(&mut node.font, next) {
            changed += 1;
        }
    }
    if let Some(field) = &pattern.icon {
        match field {
            None => {
                if !node.icons.is_empty() {
                    node.icons.clear();
                    changed += 1;
                }
            }
            Some(icon) => {
                if !node.icons.iter().any(|i| i == icon) {
                    node.icons.push(icon.clone());
                    changed += 1;
                }
            }
        }
    }
    // 连线样式：合并后归一为空则移除 <edge>。
    let edge_touched = pattern.edge_color.is_some()
        || pattern.edge_style.is_some()
        || pattern.edge_width.is_some();
    let mut edge = node.edge.clone().unwrap_or_default();
    if apply_color_target(&pattern.edge_color, &mut edge.color) {
        changed += 1;
    }
    if let Some(field) = &pattern.edge_style {
        let next = field.clone();
        if set_field_changed(&mut edge.style, next) {
            changed += 1;
        }
    }
    if let Some(field) = &pattern.edge_width {
        let next = match field {
            None => None,
            Some(v) => {
                let text = v.trim();
                if text == "thin" {
                    Some(0.0_f32)
                } else {
                    text.parse::<f32>()
                        .ok()
                        .filter(|w| w.is_finite() && *w >= 0.0)
                }
            }
        };
        if set_field_changed(&mut edge.width, next) {
            changed += 1;
        }
    }
    if edge_touched {
        let next = if edge.color.is_none()
            && edge.style.is_none()
            && edge.width.is_none()
            && edge.dash.is_none()
        {
            None
        } else {
            Some(edge)
        };
        if set_field_changed(&mut node.edge, next) {
            changed += 1;
        }
    }
    report.changed += changed;

    if let Some(field) = &pattern.script {
        if field.is_some() {
            report
                .warnings
                .push(trc("脚本字段仅保留，不执行").to_string());
        }
    }
    // 子样式模式：仅作用于直接孩子（递归由子模式自身的 child 继续）；折叠节点不递归。
    if let Some(Some(child_name)) = &pattern.child {
        if depth >= MAX_PATTERN_RECURSION {
            report
                .warnings
                .push(trc("样式模式嵌套超过上限，已停止递归").to_string());
            return;
        }
        match library.find(child_name) {
            Some(child_pattern) => {
                if node.folded {
                    report
                        .warnings
                        .push(trc("节点已折叠，未递归应用子样式模式").to_string());
                } else {
                    let mut sub_report = PatternApplyReport::default();
                    for child in &mut node.children {
                        apply_pattern_to_node(
                            child,
                            child_pattern,
                            library,
                            depth + 1,
                            &mut sub_report,
                        );
                    }
                    report.changed += sub_report.changed;
                    report.warnings.extend(sub_report.warnings);
                }
            }
            None => report
                .warnings
                .push(crate::ui_fmt!("子样式模式不存在：{}，已跳过", child_name)),
        }
    }
}

// ---------------------------------------------------------------------------
// 持久化缓存与窗口
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct ManagerState {
    open: bool,
    path: PathBuf,
    draft: PatternLibrary,
    selected: usize,
    message: String,
    error: bool,
}

fn manager_id() -> egui::Id {
    egui::Id::new("fm_patterns_manager")
}

/// 管理窗口是否打开（打开时屏蔽全局快捷键，避免输入名称时触发画布命令）。
pub(crate) fn manager_is_open(ctx: &Context) -> bool {
    ctx.data_mut(|d| d.get_temp::<ManagerState>(manager_id()))
        .map(|s| s.open)
        .unwrap_or(false)
}

/// 打开/刷新模式管理窗口（草稿来自当前存储快照；未保存修改不会被自动写盘）。
pub(crate) fn open_manager(ctx: &Context, path: &Path) {
    if let Some(st) = ctx.data_mut(|d| d.get_temp::<ManagerState>(manager_id())) {
        if st.open && same_path(&st.path, path) {
            return;
        }
    }
    let snap = store_snapshot(ctx, path);
    let has_error = snap.error.is_some();
    let st = ManagerState {
        open: true,
        path: path.to_path_buf(),
        draft: snap.library,
        selected: 0,
        message: snap.error.unwrap_or_default(),
        error: has_error,
    };
    ctx.data_mut(|d| d.insert_temp(manager_id(), st));
}

fn unique_pattern_name(library: &PatternLibrary, base: &str) -> String {
    if library.find(base).is_none() {
        return base.to_string();
    }
    for n in 2..=9999 {
        let candidate = format!("{base} {n}");
        if library.find(&candidate).is_none() {
            return candidate;
        }
    }
    format!("{base} {}", std::process::id())
}

fn edit_field(
    ui: &mut Ui,
    id: &str,
    label: &str,
    field: &mut PatternField,
    default_value: &str,
    hint: &str,
) {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut mode = match field {
            None => 0u8,
            Some(None) => 1u8,
            Some(Some(_)) => 2u8,
        };
        egui::ComboBox::from_id_salt(format!("fm_pat_{id}_mode"))
            .selected_text(match mode {
                0 => trc("不修改"),
                1 => trc("清除"),
                _ => trc("设置"),
            })
            .width(92.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut mode, 0, trc("不修改"));
                ui.selectable_value(&mut mode, 1, trc("清除"));
                ui.selectable_value(&mut mode, 2, trc("设置"));
            });
        match mode {
            0 => *field = None,
            1 => *field = Some(None),
            _ => {
                if !matches!(field.as_ref(), Some(Some(_))) {
                    *field = Some(Some(default_value.to_string()));
                }
                if let Some(Some(v)) = field.as_mut() {
                    ui.add(
                        egui::TextEdit::singleline(v)
                            .desired_width(170.0)
                            .hint_text(hint),
                    );
                }
            }
        }
    });
}

fn edit_bool_field(ui: &mut Ui, id: &str, label: &str, field: &mut PatternField) {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut mode: u8 = match field {
            None => 0,
            Some(Some(v)) if v == "true" => 1,
            _ => 2,
        };
        egui::ComboBox::from_id_salt(format!("fm_pat_{id}_mode"))
            .selected_text(match mode {
                0 => trc("不修改"),
                1 => "true",
                _ => "false",
            })
            .width(92.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut mode, 0, trc("不修改"));
                ui.selectable_value(&mut mode, 1, "true");
                ui.selectable_value(&mut mode, 2, "false");
            });
        *field = match mode {
            0 => None,
            1 => Some(Some("true".to_string())),
            _ => Some(Some("false".to_string())),
        };
    });
}

/// 样式模式管理窗口（新建/复制/删除/重命名与属性编辑、保存/重载、导入/导出、
/// 恢复内置默认；文件损坏时显示错误并保留原文件）。窗口关闭不会自动保存。
pub(crate) fn patterns_window(path: &Path, ctx: &Context) {
    let Some(mut st) = ctx.data_mut(|d| d.get_temp::<ManagerState>(manager_id())) else {
        return;
    };
    if !st.open {
        return;
    }
    if !same_path(&st.path, path) {
        let snap = store_snapshot(ctx, path);
        let has_error = snap.error.is_some();
        st.path = path.to_path_buf();
        st.draft = snap.library;
        st.selected = 0;
        st.message = snap.error.unwrap_or_default();
        st.error = has_error;
    }
    let snap = store_snapshot(ctx, path);
    let source_label = snap.source.description();
    let dirty = st.draft != snap.library;
    let mut open = true;
    #[derive(Default)]
    struct Acts {
        save: bool,
        reload: bool,
        import: bool,
        export: bool,
        reset: bool,
        new: bool,
        duplicate: bool,
        delete: bool,
    }
    let mut acts = Acts::default();
    egui::Window::new(trc("样式模式管理（patterns.xml）"))
        .open(&mut open)
        .default_size([840.0, 560.0])
        .resizable(true)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(crate::ui_fmt!("文件：{}", &path.display().to_string()));
            ui.label(
                egui::RichText::new(&source_label)
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
            if dirty {
                ui.label(
                    egui::RichText::new(trc("有未保存修改"))
                        .small()
                        .color(theme::SEARCH_MATCH),
                );
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(trc("保存")).clicked() {
                    acts.save = true;
                }
                if ui.button(trc("重新加载")).clicked() {
                    acts.reload = true;
                }
                if ui.button(trc("导入 patterns.xml…")).clicked() {
                    acts.import = true;
                }
                if ui.button(trc("导出 patterns.xml…")).clicked() {
                    acts.export = true;
                }
                if ui.button(trc("恢复内置默认")).clicked() {
                    acts.reset = true;
                }
            });
            if !st.message.is_empty() {
                let color = if st.error {
                    egui::Color32::from_rgb(0xC0, 0x39, 0x2B)
                } else {
                    theme::SELECTION
                };
                ui.colored_label(color, egui::RichText::new(&st.message).small());
            }
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    ui.strong(trc("样式模式"));
                    let mut clicked: Option<usize> = None;
                    egui::ScrollArea::vertical()
                        .id_salt("fm_pattern_list")
                        .max_height(360.0)
                        .show(ui, |ui| {
                            if st.draft.patterns.is_empty() {
                                ui.label(
                                    egui::RichText::new(trc("暂无样式模式"))
                                        .small()
                                        .color(ui.visuals().weak_text_color()),
                                );
                            }
                            for (i, p) in st.draft.patterns.iter().enumerate() {
                                if ui.selectable_label(st.selected == i, &p.name).clicked() {
                                    clicked = Some(i);
                                }
                            }
                        });
                    if let Some(i) = clicked {
                        st.selected = i;
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(trc("新建")).clicked() {
                            acts.new = true;
                        }
                        if ui
                            .add_enabled(
                                !st.draft.patterns.is_empty(),
                                egui::Button::new(trc("复制")),
                            )
                            .clicked()
                        {
                            acts.duplicate = true;
                        }
                        if ui
                            .add_enabled(
                                !st.draft.patterns.is_empty(),
                                egui::Button::new(trc("删除")),
                            )
                            .clicked()
                        {
                            acts.delete = true;
                        }
                    });
                });
                ui.separator();
                ui.vertical(|ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("fm_pattern_editor")
                        .max_height(400.0)
                        .show(ui, |ui| {
                            if st.selected >= st.draft.patterns.len() {
                                st.selected = st.draft.patterns.len().saturating_sub(1);
                            }
                            let Some(p) = st.draft.patterns.get_mut(st.selected) else {
                                ui.label(trc("暂无样式模式"));
                                return;
                            };
                            ui.horizontal(|ui| {
                                ui.label(trc("名称"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut p.name).desired_width(220.0),
                                );
                            });
                            ui.label(
                                egui::RichText::new(trc(
                                    "不修改 = 保持节点原值；清除 = 恢复默认；设置 = 写入指定值",
                                ))
                                .small()
                                .color(ui.visuals().weak_text_color()),
                            );
                            edit_field(
                                ui,
                                "bg",
                                trc("背景色"),
                                &mut p.node_background_color,
                                "#ffffff",
                                "#RRGGBB",
                            );
                            edit_field(
                                ui,
                                "color",
                                trc("文字色"),
                                &mut p.node_color,
                                "#000000",
                                "#RRGGBB",
                            );
                            edit_field(
                                ui,
                                "style",
                                trc("节点样式"),
                                &mut p.node_style,
                                "bubble",
                                "bubble / fork",
                            );
                            edit_field(ui, "text", trc("节点文字"), &mut p.node_text, "", "");
                            edit_field(
                                ui,
                                "font_name",
                                trc("字体名称"),
                                &mut p.node_font_name,
                                "SansSerif",
                                "SansSerif",
                            );
                            edit_bool_field(ui, "bold", trc("粗体"), &mut p.node_font_bold);
                            edit_bool_field(ui, "italic", trc("斜体"), &mut p.node_font_italic);
                            edit_field(
                                ui,
                                "font_size",
                                trc("字号"),
                                &mut p.node_font_size,
                                "12",
                                "12",
                            );
                            edit_field(ui, "icon", trc("图标"), &mut p.icon, "idea", "idea");
                            edit_field(
                                ui,
                                "edge_color",
                                trc("连线颜色"),
                                &mut p.edge_color,
                                "#2e86ab",
                                "#RRGGBB",
                            );
                            edit_field(
                                ui,
                                "edge_style",
                                trc("连线样式"),
                                &mut p.edge_style,
                                "bezier",
                                "bezier / linear",
                            );
                            edit_field(
                                ui,
                                "edge_width",
                                trc("连线宽度"),
                                &mut p.edge_width,
                                "2",
                                "thin / 2",
                            );
                            edit_field(
                                ui,
                                "child",
                                trc("子样式模式"),
                                &mut p.child,
                                "",
                                "child pattern name",
                            );
                            edit_field(
                                ui,
                                "script",
                                trc("脚本（仅保留，不执行）"),
                                &mut p.script,
                                "",
                                "script",
                            );
                        });
                });
            });
        });

    if !open {
        st.open = false;
    }
    let mut msg: Option<(String, bool)> = None;
    if acts.new {
        let name = unique_pattern_name(&st.draft, trc("新样式"));
        st.draft.patterns.push(StylePattern::new(name));
        st.selected = st.draft.patterns.len().saturating_sub(1);
        msg = Some((trc("已新建样式模式（保存后生效）").to_string(), false));
    }
    if acts.duplicate {
        if let Some(orig) = st.draft.patterns.get(st.selected).cloned() {
            let base = crate::ui_fmt!("{} 副本", &orig.name);
            let name = unique_pattern_name(&st.draft, &base);
            let mut copy = orig;
            copy.name = name.clone();
            let idx = (st.selected + 1).min(st.draft.patterns.len());
            st.draft.patterns.insert(idx, copy);
            st.selected = idx;
            msg = Some((
                crate::ui_fmt!("已复制样式模式：{}（保存后生效）", &name),
                false,
            ));
        }
    }
    if acts.delete && st.selected < st.draft.patterns.len() {
        st.draft.patterns.remove(st.selected);
        if st.selected >= st.draft.patterns.len() {
            st.selected = st.draft.patterns.len().saturating_sub(1);
        }
        msg = Some((trc("已删除样式模式（保存后生效）").to_string(), false));
    }
    if acts.reset {
        st.draft = default_library();
        st.selected = 0;
        msg = Some((
            trc("已载入内置默认样式模式（保存后生效）").to_string(),
            false,
        ));
    }
    if acts.save {
        match save_store(ctx, path, &st.draft) {
            Ok(()) => {
                msg = Some((
                    crate::ui_fmt!("已保存样式模式：{}", &path.display().to_string()),
                    false,
                ))
            }
            Err(e) => msg = Some((crate::ui_fmt!("保存样式模式失败：{}", &e), true)),
        }
    }
    if acts.reload {
        ctx.data_mut(|d| d.remove_temp::<StoreSnapshot>(cache_id(path)));
        let snap = store_snapshot(ctx, path);
        st.draft = snap.library.clone();
        st.selected = 0;
        if let Some(err) = snap.error {
            msg = Some((err, true));
        } else {
            msg = Some((
                crate::ui_fmt!("已重新加载样式模式：{}", &path.display().to_string()),
                false,
            ));
        }
    }
    if acts.import {
        if let Some(p) = crate::platform::pick_file(trc("样式模式文件 patterns.xml"), &["xml"])
        {
            match load_library_file(&p) {
                Ok(lib) => {
                    let n = lib.patterns.len();
                    st.draft = lib;
                    st.selected = 0;
                    msg = Some((
                        crate::ui_fmt!(
                            "已导入样式模式：{}（{} 个；保存后生效）",
                            &p.display().to_string(),
                            &n.to_string()
                        ),
                        false,
                    ));
                }
                Err(e) => msg = Some((crate::ui_fmt!("导入样式模式失败：{}", &e), true)),
            }
        }
    }
    if acts.export {
        if let Some(p) = crate::platform::save_file(
            trc("导出样式模式 patterns.xml"),
            &["xml"],
            "patterns.xml",
            path.parent(),
        ) {
            match write_library_file(&p, &st.draft) {
                Ok(()) => {
                    msg = Some((
                        crate::ui_fmt!("已导出样式模式：{}", &p.display().to_string()),
                        false,
                    ))
                }
                Err(e) => msg = Some((crate::ui_fmt!("导出样式模式失败：{}", &e), true)),
            }
        }
    }
    if let Some((m, e)) = msg {
        st.message = m;
        st.error = e;
    }
    ctx.data_mut(|d| d.insert_temp(manager_id(), st));
}

/// 槽位（0..=17）→ 命令 ID；未覆盖第 19 个及之后的模式（FreeMind 默认 18 槽）。
pub(crate) fn slot_command(slot: usize) -> Option<crate::commands::CommandId> {
    if slot < 18 {
        Some(crate::commands::CommandId::ApplyPattern(slot as u8 + 1))
    } else {
        None
    }
}

/// 命令 ID → 样式模式槽位（0..=17）。
pub(crate) fn command_slot(id: crate::commands::CommandId) -> Option<usize> {
    match id {
        crate::commands::CommandId::ApplyPattern(n) if (1..=18).contains(&n) => {
            Some((n - 1) as usize)
        }
        _ => None,
    }
}

/// 供应用层状态栏显示模式库条目数。
#[allow(dead_code)] // 供 UI/测试调用
pub(crate) fn pattern_count(library: &PatternLibrary) -> usize {
    library.patterns.len()
}

// ---------------------------------------------------------------------------
// 应用层集中入口（待 E-01 统一批量语义时复用）
// ---------------------------------------------------------------------------

impl crate::app::FreemindApp {
    /// 当前应用 `patterns.xml` 路径（随 `prefs.config_path_override` 变化，测试/便携隔离）。
    pub(crate) fn pattern_store_path(&self) -> PathBuf {
        store_path(self.prefs.config_path_override.as_deref())
    }

    /// 应用一个已加载的模式到若干明确目标（集中入口；当前菜单/快捷键只传入主选节点）。
    ///
    /// - 只读模式拒绝（`ensure_writable`）；
    /// - 预览所有目标，无真实变化不写撤销/不更新时间戳/不标脏；
    /// - 一次操作最多一条撤销记录；所有目标应用完成后统一 `touch()` 刷新时间戳、
    ///   过滤视图与搜索；
    /// - 不改文字（除非模式显式含 `pattern_node_text`）、链接、备注、属性、箭头。
    pub(crate) fn apply_pattern_to_targets(
        &mut self,
        targets: &[NodeId],
        pattern: &StylePattern,
        library: &PatternLibrary,
        ctx: &Context,
    ) -> usize {
        if !self.ensure_writable(ctx, trc("应用样式模式")) {
            return 0;
        }
        if pattern.name.trim().is_empty() {
            self.set_status(ctx, trc("样式模式名称不能为空"));
            return 0;
        }
        let mut unique: Vec<NodeId> = Vec::new();
        for id in targets {
            if self.map.find(*id).is_some() && !unique.contains(id) {
                unique.push(*id);
            }
        }
        if unique.is_empty() {
            self.set_status(ctx, trc("请先选择要应用样式的节点"));
            return 0;
        }
        let mut changed_targets: Vec<NodeId> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();
        for id in &unique {
            let Some(orig) = self.map.find(*id).cloned() else {
                continue;
            };
            let mut preview = orig;
            let mut report = PatternApplyReport::default();
            apply_pattern_to_node(&mut preview, pattern, library, 0, &mut report);
            if report.changed > 0 {
                changed_targets.push(*id);
                for w in report.warnings {
                    if !warnings.contains(&w) {
                        warnings.push(w);
                    }
                }
            }
        }
        if changed_targets.is_empty() {
            self.set_status(ctx, trc("应用样式模式未产生变化（属性已与节点一致）"));
            return 0;
        }
        self.push_undo();
        for id in &changed_targets {
            if let Some(node) = self.map.find_mut(*id) {
                let mut report = PatternApplyReport::default();
                apply_pattern_to_node(node, pattern, library, 0, &mut report);
            }
        }
        self.touch();
        let n = changed_targets.len();
        let mut msg = crate::ui_fmt!(
            "已应用样式模式：{}（{} 个节点，可撤销）",
            &pattern.name,
            &n.to_string()
        );
        if !warnings.is_empty() {
            msg.push('；');
            msg.push_str(&warnings.join("；"));
        }
        self.set_status(ctx, msg);
        n
    }

    /// 把模式应用到当前主选节点（菜单/快捷键入口；多选批量语义留给 E-01 统一迁移）。
    pub(crate) fn apply_pattern_to_selected(
        &mut self,
        pattern: &StylePattern,
        library: &PatternLibrary,
        ctx: &Context,
    ) -> usize {
        let Some(id) = self.selected else {
            if self.ensure_writable(ctx, trc("应用样式模式")) {
                self.set_status(ctx, trc("请先选择要应用样式的节点"));
            }
            return 0;
        };
        self.apply_pattern_to_targets(&[id], pattern, library, ctx)
    }

    /// 通过槽位（0..=17）应用当前 `patterns.xml` 中的模式（快捷键/菜单共用）。
    ///
    /// 存储文件损坏/非法时不应用内置回退（避免误用默认样式），状态栏给出错误提示；
    /// 可在管理窗口修复/恢复内置默认并保存，或在菜单查看管理窗口。
    pub(crate) fn apply_pattern_slot(&mut self, slot: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, trc("应用样式模式")) {
            return false;
        }
        if self.selected.is_none() {
            self.set_status(ctx, trc("请先选择要应用样式的节点"));
            return false;
        }
        let path = self.pattern_store_path();
        let snap = store_snapshot(ctx, &path);
        if let Some(err) = snap.error {
            self.set_status(ctx, err);
            return false;
        }
        let count = snap.library.patterns.len();
        let Some(pattern) = snap.library.patterns.get(slot).cloned() else {
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "未定义第 {} 个样式模式（当前共 {} 个）",
                    &(slot + 1).to_string(),
                    &count.to_string()
                ),
            );
            return false;
        };
        self.apply_pattern_to_selected(&pattern, &snap.library, ctx) > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MindMap;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("patterns-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_library() -> PatternLibrary {
        let mut alert = StylePattern::new("Alert");
        alert.node_color = Some(Some("#112233".into()));
        alert.node_background_color = Some(Some("#eef2ff".into()));
        alert.node_style = Some(Some("bubble".into()));
        alert.node_text = Some(Some("新文字 <&>".into()));
        alert.node_font_name = Some(Some("SansSerif".into()));
        alert.node_font_bold = Some(Some("true".into()));
        alert.node_font_italic = Some(Some("false".into()));
        alert.node_font_size = Some(Some("16".into()));
        alert.icon = Some(Some("idea".into()));
        alert.edge_color = Some(Some("#ff0000".into()));
        alert.edge_style = Some(Some("bezier".into()));
        alert.edge_width = Some(Some("3".into()));
        alert.child = Some(Some("Child".into()));
        alert.script = Some(Some("println('x')".into()));
        let mut child = StylePattern::new("Child");
        child.node_background_color = Some(Some("#d1fae5".into()));
        child.node_color = Some(None);
        child.icon = Some(None);
        PatternLibrary {
            patterns: vec![alert, child],
        }
    }

    #[test]
    fn patterns_解析生成freemind101格式与往返() {
        let lib = sample_library();
        let xml = to_patterns_xml(&lib);
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(xml.contains("<patterns>"));
        assert!(xml.contains("<pattern name=\"Alert\">"));
        assert!(xml.contains("<pattern_node_color value=\"#112233\"/>"));
        assert!(xml.contains("<pattern_node_text value=\"新文字 &lt;&amp;&gt;\"/>"));
        assert!(xml.contains("<pattern_icon value=\"idea\"/>"));
        assert!(xml.contains("<pattern_child value=\"Child\"/>"));
        assert!(xml.contains("<pattern_edge_width value=\"3\"/>"));
        assert!(!xml.contains("<node"));
        let back = parse_patterns(&xml).unwrap();
        assert_eq!(back, lib, "写出后重新解析应逐字段往返一致");
        // 清除语义：无 value 的元素解析为 Some(None)
        let cleared = parse_patterns(
            r#"<patterns><pattern name="C"><pattern_node_color/><pattern_icon/><pattern_node_font_bold/><pattern_node_text/></pattern></patterns>"#,
        )
        .unwrap();
        let c = &cleared.patterns[0];
        assert_eq!(c.node_color, Some(None));
        assert_eq!(c.icon, Some(None));
        assert_eq!(c.node_font_bold, Some(Some("false".into())));
        assert_eq!(c.node_text, Some(None));
        // 不存在的属性为 None（不触碰节点）
        assert_eq!(c.node_background_color, None);
    }

    #[test]
    fn patterns_解析旧版_freemind_0_8_格式() {
        let xml = r##"<?xml version="1.0" encoding="UTF-8"?>
<patterns>
  <pattern name="Default">
    <node><font/></node>
    <edge/>
  </pattern>
  <pattern name="OK">
    <node color="#338800" background_color="#ffffff" style="bubble" text="done">
      <font NAME="SansSerif" BOLD="true" ITALIC="false" size="14"/>
      <edge color="#00ff00" style="linear" width="2"/>
    </node>
  </pattern>
</patterns>"##;
        let lib = parse_patterns(xml).unwrap();
        assert_eq!(lib.patterns.len(), 2);
        let d = &lib.patterns[0];
        assert_eq!(d.setter_count(), 0, "旧版空 font/edge 不产生属性覆盖");
        let ok = &lib.patterns[1];
        assert_eq!(ok.node_color, Some(Some("#338800".to_string())));
        assert_eq!(ok.node_background_color, Some(Some("#ffffff".to_string())));
        assert_eq!(ok.node_style, Some(Some("bubble".to_string())));
        assert_eq!(ok.node_text, Some(Some("done".to_string())));
        assert_eq!(ok.node_font_name, Some(Some("SansSerif".to_string())));
        assert_eq!(ok.node_font_bold, Some(Some("true".to_string())));
        assert_eq!(ok.node_font_italic, Some(Some("false".to_string())));
        assert_eq!(ok.node_font_size, Some(Some("14".to_string())));
        assert_eq!(ok.edge_color, Some(Some("#00ff00".to_string())));
        assert_eq!(ok.edge_style, Some(Some("linear".to_string())));
        assert_eq!(ok.edge_width, Some(Some("2".to_string())));
        // 旧格式读入后统一写出为 1.0.1 结构并可重解析
        let out = to_patterns_xml(&lib);
        assert!(out.contains("<pattern_node_color value=\"#338800\"/>"));
        assert_eq!(parse_patterns(&out).unwrap(), lib);
    }

    #[test]
    fn patterns_异常文件报错且不破坏现有文件与库() {
        for bad in [
            "<patterns><pattern name=\"A\"><pattern_node_color value=\"#12345\"/></pattern></patterns>",
            "<patterns><pattern name=\"A\"></pattern><pattern name=\"A\"></pattern></patterns>",
            "<patterns><pattern name=\"\"></pattern></patterns>",
            "<patterns><pattern name=\"A\"><pattern_unknown value=\"1\"/></pattern></patterns>",
            "<patterns><pattern name=\"A\"><pattern_node_font_size value=\"0\"/></pattern></patterns>",
            "<patterns><pattern name=\"A\"><pattern_edge_width value=\"fat\"/></pattern></patterns>",
            "<patterns><pattern name=\"A\"><pattern_node_font_bold value=\"yes\"/></pattern></patterns>",
            "<other/>",
        ] {
            assert!(parse_patterns(bad).is_err(), "应拒绝非法模式文件：{bad}");
        }
        assert!(parse_patterns("<patterns><pattern name=\"A\">").is_err());
        // 保存校验失败不写文件（原有效文件保持不变）
        let dir = temp_dir("invalid");
        let path = dir.join("patterns.xml");
        let good = sample_library();
        write_library_file(&path, &good).unwrap();
        let before = std::fs::read(&path).unwrap();
        let mut bad = good.clone();
        bad.patterns[0].node_color = Some(Some("red".into()));
        assert!(write_library_file(&path, &bad).is_err());
        assert_eq!(
            std::fs::read(&path).unwrap(),
            before,
            "校验失败不得破坏已有文件"
        );
        // 读取损坏文件返回错误，不修改文件
        std::fs::write(&path, b"<patterns><broken>").unwrap();
        let broken = std::fs::read(&path).unwrap();
        assert!(load_library_file(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), broken);
    }

    #[test]
    fn patterns_应用到节点含子模式图标清除与脚本不执行() {
        let lib = sample_library();
        let mut map = MindMap::new();
        map.root.text = "根".into();
        map.root.link = Some("https://example.com".into());
        map.root.note = Some("保留备注".into());
        map.root.icons = vec!["star".into()];
        map.root.attributes.push(("k".into(), "v".into()));
        let child = map.add_child(map.root.id, "孩子", None).unwrap();
        map.find_mut(child).unwrap().icons = vec!["star".into()];
        let alert = lib.find("Alert").unwrap();
        let mut report = PatternApplyReport::default();
        apply_pattern_to_node(&mut map.root, alert, &lib, 0, &mut report);
        assert!(report.changed > 0);
        let n = &map.root;
        assert_eq!(n.color.as_deref(), Some("#112233"));
        assert_eq!(n.background.as_deref(), Some("#eef2ff"));
        assert_eq!(n.style.as_deref(), Some("bubble"));
        assert_eq!(n.text, "新文字 <&>", "FreeMind 模式含节点文字时按原义设置");
        assert_eq!(n.link.as_deref(), Some("https://example.com"), "链接不变");
        assert_eq!(n.note.as_deref(), Some("保留备注"), "备注不变");
        assert_eq!(n.attributes, vec![("k".to_string(), "v".to_string())]);
        assert_eq!(n.icons, vec!["star".to_string(), "idea".to_string()]);
        let font = n.font.as_ref().unwrap();
        assert_eq!(font.name.as_deref(), Some("SansSerif"));
        assert_eq!(font.size, Some(16.0));
        assert!(font.bold);
        assert!(!font.italic);
        let edge = n.edge.as_ref().unwrap();
        assert_eq!(edge.color.as_deref(), Some("#ff0000"));
        assert_eq!(edge.style.as_deref(), Some("bezier"));
        assert_eq!(edge.width, Some(3.0));
        // 子样式模式递归：Child 设置孩子背景并清除孩子颜色/图标
        let c = map.find(child).unwrap();
        assert_eq!(c.background.as_deref(), Some("#d1fae5"));
        assert_eq!(c.color, None);
        assert!(c.icons.is_empty());
        // 脚本只警告不执行
        assert!(report.warnings.iter().any(|w| w.contains("脚本")));
        // 无变化时 changed == 0（再次应用同模式：图标已存在，文字一致，背景一致）
        let mut second = PatternApplyReport::default();
        apply_pattern_to_node(&mut map.root, alert, &lib, 0, &mut second);
        assert_eq!(second.changed, 0, "重复应用应无真实变化");
        // 清除型字段：Child 的颜色清除仅当节点有颜色时计为变化
        let mut cleared = PatternApplyReport::default();
        apply_pattern_to_node(
            &mut map.root,
            lib.find("Child").unwrap(),
            &lib,
            0,
            &mut cleared,
        );
        assert_eq!(map.root.color, None);
        assert!(map.root.icons.is_empty());
        assert!(cleared.changed > 0);
        // 折叠节点不递归子样式模式
        map.root.folded = true;
        map.root.icons = vec!["star".into()];
        map.find_mut(child).unwrap().background = None;
        let mut folded = PatternApplyReport::default();
        apply_pattern_to_node(&mut map.root, alert, &lib, 0, &mut folded);
        assert_eq!(
            map.find(child).unwrap().background,
            None,
            "折叠时不递归子模式"
        );
        assert!(folded.warnings.iter().any(|w| w.contains("折叠")));
    }

    #[test]
    fn patterns_存储位置加载回退与保存原子性() {
        let dir = temp_dir("store");
        let prefs_path = dir.join("prefs.txt");
        let path = store_path(Some(&prefs_path));
        assert_eq!(path, dir.join("patterns.xml"));
        assert!(!path.exists());
        let ctx = Context::default();
        // 文件缺失：内置默认，无错误
        let snap = store_snapshot(&ctx, &path);
        assert_eq!(snap.source, PatternSource::Builtin);
        assert!(snap.error.is_none());
        assert_eq!(snap.library, default_library());
        // 保存自定义库后缓存刷新，可重新加载
        let lib = sample_library();
        save_store(&ctx, &path, &lib).unwrap();
        assert!(path.is_file());
        assert_eq!(store_snapshot(&ctx, &path).library, lib);
        let loaded = load_library_file(&path).unwrap();
        assert_eq!(loaded, lib);
        // 本应用文件缺失时只读回退 FreeMind 用户目录文件；保存仍写回本应用路径，不改回退文件。
        let app_missing = dir.join("fresh").join("patterns.xml");
        let fb = dir
            .join("freemind-home")
            .join(".freemind")
            .join("patterns.xml");
        write_library_file(&fb, &lib).unwrap();
        let fallback_snap = load_snapshot_with_fallback(&app_missing, Some(&fb));
        assert_eq!(fallback_snap.library, lib);
        assert_eq!(fallback_snap.error, None);
        assert_eq!(
            fallback_snap.source,
            PatternSource::FreemindFallback(fb.clone())
        );
        assert!(!app_missing.exists(), "回退读取不得创建本应用文件");
        save_store(&ctx, &app_missing, &default_library()).unwrap();
        assert!(app_missing.is_file());
        assert_eq!(
            load_library_file(&fb).unwrap(),
            lib,
            "不得改写 FreeMind 回退文件"
        );
        // 回退文件也损坏：内置默认 + 明确错误，仍不改原文件。
        let bad_fb = dir.join("bad-freemind").join("patterns.xml");
        std::fs::create_dir_all(bad_fb.parent().unwrap()).unwrap();
        std::fs::write(&bad_fb, "<patterns><oops>").unwrap();
        let bad_bytes = std::fs::read(&bad_fb).unwrap();
        let app_missing_2 = dir.join("fresh2").join("patterns.xml");
        let bad_fb_snap = load_snapshot_with_fallback(&app_missing_2, Some(&bad_fb));
        assert_eq!(bad_fb_snap.library, default_library());
        assert!(bad_fb_snap
            .error
            .as_deref()
            .unwrap_or("")
            .contains("FreeMind 样式模式文件无效"));
        assert_eq!(std::fs::read(&bad_fb).unwrap(), bad_bytes);
        // 损坏文件：返回内置默认 + 明确错误，不改动损坏文件
        std::fs::write(&path, "<patterns><oops>").unwrap();
        let broken = std::fs::read(&path).unwrap();
        let ctx2 = Context::default();
        let snap = store_snapshot(&ctx2, &path);
        assert_eq!(snap.library, default_library());
        assert!(snap
            .error
            .as_deref()
            .unwrap_or("")
            .contains("样式模式文件无效"));
        assert_eq!(
            std::fs::read(&path).unwrap(),
            broken,
            "加载失败不得改写损坏文件"
        );
        // 保存非法库失败时，缓存与磁盘都保持原样
        let before = std::fs::read(&path).unwrap();
        let mut bad = lib.clone();
        bad.patterns[0].name = String::new();
        assert!(save_store(&ctx2, &path, &bad).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(store_snapshot(&ctx2, &path).library, default_library());
        // 错误场景下通过管理窗口恢复内置默认并保存可修复文件
        open_manager(&ctx2, &path);
        assert!(manager_is_open(&ctx2));
        let ctx3 = Context::default();
        save_store(&ctx3, &path, &default_library()).unwrap();
        assert!(load_library_file(&path).is_ok());
    }

    #[test]
    fn patterns_英文界面资源覆盖新增文案() {
        use crate::i18n::{translate, UiLocale};
        for (zh, en) in [
            ("样式模式", "Style Patterns"),
            ("管理样式模式…", "Manage Style Patterns…"),
            ("应用：OK", "Apply: OK"),
            ("样式模式管理（patterns.xml）", "Style Pattern Manager (patterns.xml)"),
            ("不修改", "Leave unchanged"),
            ("清除", "Clear"),
            ("已应用样式模式：Alert（1 个节点，可撤销）", "Applied style pattern: Alert (1 nodes, undoable)"),
            ("未定义第 19 个样式模式（当前共 3 个）", "Style pattern #19 is not defined (3 available)"),
            ("应用样式模式", "applying a style pattern"),
            (
                "样式模式文件无效：bad（已回退内置默认；原文件未改动）",
                "Invalid style pattern file: bad (fell back to built-in defaults; the original file was not modified)",
            ),
        ] {
            assert_eq!(translate(UiLocale::En, zh), en, "英文资源缺失或错误：{zh}");
        }
    }
}
