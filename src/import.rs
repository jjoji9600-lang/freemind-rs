//! 外部大纲格式导入：OPML 2.0、Markdown、剪贴板缩进文本、JSON / CSV 节点数据（T53）、
//! TXT 缩进文本 / 结构化 HTML / 目录树（T52）以及 XMind 文件（T54）。

use crate::model::{MindMap, Node, NodeId};
use anyhow::{anyhow, bail, Context, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// OPML 导入
// ---------------------------------------------------------------------------

/// 从 OPML 2.0 字节流解析思维导图（UTF-8 优先，失败回退 GB18030）。
pub fn from_opml(bytes: &[u8]) -> Result<MindMap> {
    let text = decode_bytes(bytes);
    let mut reader = Reader::from_str(&text);
    reader.config_mut().trim_text(false);

    let mut title: Option<String> = None;
    let mut in_title = false;
    let mut in_body = false;
    let mut stack: Vec<Node> = Vec::new();
    let mut top_nodes: Vec<Node> = Vec::new();
    let mut next_id: NodeId = 1;

    loop {
        match reader.read_event().context("解析 OPML XML 失败")? {
            Event::Start(e) => {
                let name = local_name_lower(e.name().as_ref());
                match name.as_str() {
                    "title" if !in_body => in_title = true,
                    "body" => in_body = true,
                    "outline" if in_body => {
                        let node = outline_from_start(&e, &mut next_id);
                        stack.push(node);
                    }
                    _ => {}
                }
            }
            Event::Empty(e) => {
                let name = local_name_lower(e.name().as_ref());
                if name == "outline" && in_body {
                    let node = outline_from_start(&e, &mut next_id);
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    } else {
                        top_nodes.push(node);
                    }
                }
            }
            Event::Text(t) if in_title => {
                let s = t.unescape().unwrap_or_default().trim().to_string();
                if !s.is_empty() {
                    title = Some(s);
                }
            }
            Event::End(e) => {
                let name = local_name_lower(e.name().as_ref());
                match name.as_str() {
                    "title" => in_title = false,
                    "body" => in_body = false,
                    "outline" if in_body => {
                        if let Some(node) = stack.pop() {
                            if let Some(parent) = stack.last_mut() {
                                parent.children.push(node);
                            } else {
                                top_nodes.push(node);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    // 兜底弹出未闭合节点
    while let Some(node) = stack.pop() {
        if let Some(parent) = stack.last_mut() {
            parent.children.push(node);
        } else {
            top_nodes.push(node);
        }
    }

    if top_nodes.is_empty() {
        bail!("不是有效的 OPML 文件：没有找到 <outline> 节点");
    }

    let root = if top_nodes.len() == 1 {
        top_nodes.remove(0)
    } else {
        let mut r = Node::new(next_id, title.unwrap_or_else(|| "导入的大纲".to_string()));
        r.children = top_nodes;
        r
    };

    Ok(MindMap::from_root(root, crate::mm::DEFAULT_VERSION))
}

fn outline_from_start(e: &BytesStart, next_id: &mut NodeId) -> Node {
    let mut text = String::new();
    let mut note: Option<String> = None;
    let mut link: Option<String> = None;

    for a in e.attributes().flatten() {
        let k = String::from_utf8_lossy(a.key.as_ref()).to_ascii_lowercase();
        let v = a
            .unescape_value()
            .map(|x| x.into_owned())
            .unwrap_or_default();
        match k.as_str() {
            "text" => text = v,
            "title" if text.is_empty() => text = v,
            "_note" | "note" if !v.trim().is_empty() => note = Some(v),
            "url" | "htmlurl" | "xmlurl" if link.is_none() && !v.trim().is_empty() => {
                link = Some(v)
            }
            _ => {}
        }
    }

    let id = *next_id;
    *next_id += 1;
    let mut node = Node::new(id, text);
    node.note = note;
    node.link = link;
    node
}

// ---------------------------------------------------------------------------
// Markdown & 缩进大纲导入
// ---------------------------------------------------------------------------

/// 从 Markdown 大纲解析思维导图（支持 `#` 标题层级、缩进列表、引用备注与行内链接）。
pub fn from_markdown(raw: &str, fallback_title: &str) -> MindMap {
    let nodes = parse_outline_forest(raw);
    let root = if nodes.len() == 1 {
        nodes.into_iter().next().unwrap()
    } else {
        let mut r = Node::new(1, fallback_title);
        r.children = nodes;
        r
    };
    let mut map = MindMap::from_root(root, crate::mm::DEFAULT_VERSION);
    reassign_sequential_ids(&mut map);
    map
}

/// 解析剪贴板或 Markdown 片段为一组顶层节点（用于 `Ctrl+V` 粘贴外部多行大纲）。
pub fn parse_outline_forest(raw: &str) -> Vec<Node> {
    let mut next_id: NodeId = 10;
    // 栈项：(逻辑深度, 节点)
    let mut stack: Vec<(usize, Node)> = Vec::new();
    let mut roots: Vec<Node> = Vec::new();
    // 记录最近标题的逻辑深度，使标题后的列表自然成为其子节点
    let mut heading_base_depth: usize = 0;

    let flush_to = |target_depth: usize, stack: &mut Vec<(usize, Node)>, roots: &mut Vec<Node>| {
        while let Some((d, _)) = stack.last() {
            if *d >= target_depth {
                let (_, finished) = stack.pop().unwrap();
                if let Some((_, parent)) = stack.last_mut() {
                    parent.children.push(finished);
                } else {
                    roots.push(finished);
                }
            } else {
                break;
            }
        }
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // 1. 引用行 `> ...`：附加为最近一个节点的备注
        if let Some(quote) = trimmed.strip_prefix('>') {
            let content = quote.trim_start();
            if let Some((_, last)) = stack.last_mut() {
                match last.note.as_mut() {
                    Some(existing) => {
                        existing.push('\n');
                        existing.push_str(content);
                    }
                    None => last.note = Some(content.to_string()),
                }
            }
            continue;
        }

        // 2. Markdown 标题 `# 标题`
        let hash_count = trimmed.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hash_count)
            && trimmed
                .as_bytes()
                .get(hash_count)
                .map(|&b| b == b' ' || b == b'\t')
                .unwrap_or(false)
        {
            let content = trimmed[hash_count..].trim();
            let depth = hash_count - 1;
            heading_base_depth = hash_count;
            flush_to(depth, &mut stack, &mut roots);
            let node = build_text_node(&mut next_id, content);
            stack.push((depth, node));
            continue;
        }

        // 3. 缩进列表或普通缩进行
        let indent_spaces = count_indent_spaces(line);
        let (is_list, body) = strip_list_marker(trimmed);
        let rel_level = indent_spaces / 2;
        let depth = if heading_base_depth > 0 && (is_list || indent_spaces > 0) {
            heading_base_depth + rel_level
        } else {
            rel_level
        };
        flush_to(depth, &mut stack, &mut roots);
        let node = build_text_node(&mut next_id, body);
        stack.push((depth, node));
    }

    flush_to(0, &mut stack, &mut roots);
    roots
}

/// 构造文本节点，自动识别纯 `[标题](https://...)` 形式的 Markdown 链接。
fn build_text_node(next_id: &mut NodeId, raw: &str) -> Node {
    let id = *next_id;
    *next_id += 1;
    let s = raw.trim();
    if let Some((label, url)) = parse_pure_md_link(s) {
        let mut n = Node::new(id, label);
        n.link = Some(url.to_string());
        return n;
    }
    Node::new(id, s)
}

/// 解析整个字符串恰好为 `[label](url)` 的 Markdown 链接。
fn parse_pure_md_link(s: &str) -> Option<(&str, &str)> {
    let rest = s.strip_prefix('[')?;
    let close_bracket = rest.find("](")?;
    let label = &rest[..close_bracket];
    let after = &rest[close_bracket + 2..];
    let url = after.strip_suffix(')')?;
    if !label.is_empty() && !url.is_empty() && !url.contains(' ') {
        Some((label, url))
    } else {
        None
    }
}

/// 计算行首缩进（1 个 Tab 按 2 空格计）。
fn count_indent_spaces(line: &str) -> usize {
    let mut n = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => n += 1,
            '\t' => n += 2,
            _ => break,
        }
    }
    n
}

/// 剥离常见 Markdown 列表前缀（`- ` / `* ` / `+ ` / `1. ` / `[ ] `）。
fn strip_list_marker(trimmed: &str) -> (bool, &str) {
    for prefix in ["- ", "* ", "+ ", "• "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let rest = rest.trim_start();
            // 兼容任务列表 `- [ ] foo` / `- [x] foo`
            if let Some(task) = rest
                .strip_prefix("[ ] ")
                .or_else(|| rest.strip_prefix("[x] "))
                .or_else(|| rest.strip_prefix("[X] "))
            {
                return (true, task.trim());
            }
            return (true, rest);
        }
    }
    // 有序列表 `1. foo`
    let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 {
        let after = &trimmed[digits..];
        if let Some(rest) = after
            .strip_prefix(". ")
            .or_else(|| after.strip_prefix(") "))
        {
            return (true, rest.trim());
        }
    }
    (false, trimmed)
}

fn reassign_sequential_ids(map: &mut MindMap) {
    let mut next: NodeId = 1;
    fn rec(n: &mut Node, next: &mut NodeId) {
        n.id = *next;
        *next += 1;
        for c in &mut n.children {
            rec(c, next);
        }
    }
    rec(&mut map.root, &mut next);
    map.refresh_next_id();
}

fn decode_bytes(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::GB18030.decode(bytes).0.into_owned(),
    }
}

fn local_name_lower(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    s.rsplit(':').next().unwrap_or(&s).to_ascii_lowercase()
}

// ---------------------------------------------------------------------------
// JSON / CSV 节点数据导入（T53）
// ---------------------------------------------------------------------------
//
// 设计说明（schema、默认值与错误格式都在这里集中约定）：
//
// 字段（JSON 对象键名与 CSV 表头一致；CSV 表头大小写不敏感，首尾空白忽略）：
// - `id`：必需。JSON 可写字符串或整数（1 与 "1" 视为同一 ID），CSV 为字符串。
//   首尾空白会被去掉，去空白后必须非空且全局唯一。
// - `parent_id`：可选。字符串、JSON 整数或 null；缺省、null、空字符串都表示
//   “没有父节点”，是根节点候选。非空时必须指向某条记录的 `id`。
// - `order`：可选整数（JSON 整数或数字字符串，CSV 文本；不支持小数/指数形式）。
//   同级节点按 order 升序排列；order 相同保持输入顺序（稳定排序）。
//   order 缺省、null 或空字符串时取该记录在输入中的 1 基序号
//   （JSON 为数组下标 + 1，CSV 为数据行序号，均从 1 开始），因此全部省略时
//   自然保持输入顺序；与其他显式 order 混用时按上述数值参与排序。
// - `text`：标题文字，字符串，内容原样保留（仅换行统一成 \n）。
//   除根节点外不能为空/纯空白。唯一根节点的 text 为空时，用 JSON 顶层 `title`
//   或调用参数 `fallback_title` 兜底（都不为空时优先 JSON `title`）。
// - `note`：可选字符串；缺省、null、空字符串或纯空白表示无备注。
//   由于 .mm 备注（`<richcontent TYPE="NOTE">` 的 `<p>` 段落）重新解析为纯文本时
//   会逐行 trim 并去掉首尾空行（见 mm.rs 的 read_richcontent），导入时按同样规则
//   规范化：逐行去掉首尾空白、去掉首尾空行、保留内部空行；结果为空则写为 None
//   （不生成 NOTE 富文本，避免保存后出现“空备注”与“无备注”不一致）。
//   这样导入结果与保存 .mm 重开后的 note 完全一致。
// 未知字段（JSON）与未知 CSV 列会被忽略。
//
// JSON 顶层支持两种形式：
// 1) 节点记录数组：`[ {..}, {..} ]`；
// 2) 对象：`{ "title": "可选标题", "nodes": [ {..}, ... ] }`。
// 其他顶层类型、缺少 `nodes` 或 `nodes` 不是数组都会报错。
//
// CSV：必须带表头，逗号分隔，字符串按 RFC 4180 规则用双引号包裹（内部逗号、
// 换行以及 `""` 转义双引号均可出现在引号字段中）。表头必需 `id`、`text`，
// 可选 `parent_id`、`order`、`note`；完全空行忽略；每个数据行的列数必须与表头
// 一致。行号按源物理行统计（字段内换行的每个换行都计一行）：记录的业务错误报
// 该记录的起始物理行，CSV 语法错误报出错所在的物理行。
//
// 根节点规则：恰好 1 条 parent_id 为空的记录；0 条（无根）或 >=2 条（多根）报错，
// 多根错误列出所有根的 ID 与源行号。父子关系成环（含自引用）报错并列出环上每个
// 节点的 ID 与源行号。非根节点的 parent_id 指向不存在的 ID 时按“缺父”报错并带
// 该子节点的源行号。
//
// 文件编码（`*_bytes` 系列）：支持 UTF-8（含 UTF-8 BOM）与 GB18030/GBK 回退；
// UTF-16 BOM 以及带 UTF-8 BOM 却不是有效 UTF-8 的内容会明确报错，GB18030 解码
// 出现无法映射的字节也会报错。
//
// ID 仅用于建立父子关系，不写入 `node.file_id`：外部 ID 可以是任意字符串，直接
// 写进 .mm 的 ID 属性可能与 FreeMind 的 ID_x 约定、arrowlink 目标或其他文件 ID
// 冲突，也会让之后重新导入/合并时的引用变得不可控。导入后运行期 `Node.id` 按
// 先序遍历重新编号为 1..N。text/note 中若含 XML 1.0 不允许的控制字符（U+0000–
// U+0008、U+000B、U+000C、U+000E–U+001F、U+FFFE、U+FFFF）会报错，避免导入后
// 无法保存成合法 .mm；层级上限 1024 层，超出报错。

/// 统一的源记录中间表示（JSON 与 CSV 共用）。
#[derive(Debug, Clone)]
struct SourceRecord {
    id: String,
    parent: Option<String>,
    order: Option<i64>,
    text: String,
    note: Option<String>,
    /// 源物理行号（从 1 开始）；0 表示 JSON 行号定位器未能给出（防御性兜底）。
    line: usize,
    /// 源记录序号（从 1 开始）。
    seq: usize,
}

/// 单条记录的位置标签，例如 `第 4 行（记录 #3）`。
fn record_label(line: usize, seq: usize) -> String {
    if line > 0 {
        format!("第 {line} 行（记录 #{seq}）")
    } else {
        format!("记录 #{seq}（无法定位源行）")
    }
}

/// 行内引用用的短位置标签。
fn short_loc(line: usize, seq: usize) -> String {
    if line > 0 {
        format!("第 {line} 行")
    } else {
        format!("记录 #{seq}")
    }
}

// ---------------------------------------------------------------------------
// JSON 导入
// ---------------------------------------------------------------------------

/// 从 JSON 文本导入思维导图。
///
/// 顶层为节点记录数组，或 `{ "title": "...", "nodes": [...] }`；字段见文件顶部的
/// T53 设计说明。`fallback_title` 仅在唯一根节点的 `text` 为空且 JSON 未提供非空
/// `title` 时使用。错误信息为中文，并尽量包含源物理行号。
pub fn from_json(raw: &str, fallback_title: &str) -> Result<MindMap> {
    let text = normalize_structured_text(raw);
    let value: Value = serde_json::from_str(&text).map_err(|e| {
        anyhow!(
            "JSON 解析失败（第 {} 行第 {} 列）：{e}",
            e.line(),
            e.column()
        )
    })?;
    let top_line = first_json_token_line(&text);
    let (items, top_title, lines) = match &value {
        Value::Array(items) => {
            let lines = reconcile_lines(scan_top_array_lines(&text), items.len());
            (items.as_slice(), None, lines)
        }
        Value::Object(map) => {
            let nodes = match map.get("nodes") {
                Some(Value::Array(nodes)) => nodes,
                Some(_) => {
                    bail!("第 {top_line} 行：JSON 顶层对象的 \"nodes\" 必须是数组")
                }
                None => bail!(
                    "第 {top_line} 行：JSON 顶层对象缺少 \"nodes\" 数组（顶层应为节点记录数组，或 {{\"nodes\": [...]}}）"
                ),
            };
            let title = match map.get("title") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.as_str()),
                Some(_) => {
                    bail!("第 {top_line} 行：JSON 顶层对象的 \"title\" 必须是字符串")
                }
            };
            let lines = reconcile_lines(scan_object_nodes_lines(&text), nodes.len());
            (nodes.as_slice(), title, lines)
        }
        _ => bail!("第 {top_line} 行：JSON 顶层必须是节点记录数组，或包含 nodes 数组的对象"),
    };
    if items.is_empty() {
        bail!("第 {top_line} 行：JSON 中没有节点记录（节点数组为空）");
    }
    let mut records = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let seq = i + 1;
        // 行号扫描数量与记录数不一致时不使用错位行号，由 record_label 退回“记录 #n”。
        let line = lines.get(i).copied().unwrap_or(0);
        records.push(json_record(item, line, seq)?);
    }
    build_map(records, fallback_title, top_title)
}

/// 从 JSON 文件字节导入（UTF-8/BOM 优先，失败回退 GB18030/GBK；编码失败报错）。
pub fn from_json_bytes(bytes: &[u8], fallback_title: &str) -> Result<MindMap> {
    let text = decode_text_bytes(bytes)?;
    from_json(&text, fallback_title)
}

/// 把一条 JSON 记录转换为统一的源记录。
fn json_record(item: &Value, line: usize, seq: usize) -> Result<SourceRecord> {
    let Some(obj) = item.as_object() else {
        bail!("{}：每条节点记录必须是 JSON 对象", record_label(line, seq));
    };
    let id = match json_id_field(obj, "id", line, seq)? {
        Some(id) => id,
        None => bail!(
            "{}：字段 \"id\" 缺失或为空（必须是字符串或整数）",
            record_label(line, seq)
        ),
    };
    let parent = json_id_field(obj, "parent_id", line, seq)?;
    let order = json_order_field(obj, line, seq)?;
    let text = match obj.get("text") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => bail!("{}：字段 \"text\" 必须是字符串", record_label(line, seq)),
    };
    let note = match obj.get("note") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => normalize_note(s),
        Some(_) => bail!("{}：字段 \"note\" 必须是字符串", record_label(line, seq)),
    };
    Ok(SourceRecord {
        id,
        parent,
        order,
        text,
        note,
        line,
        seq,
    })
}

/// 解析 JSON 中的 `id` / `parent_id`：字符串去首尾空白，整数转十进制字符串，
/// null/缺省/空字符串返回 None。小数与布尔值等非法类型报错。
fn json_id_field(
    obj: &Map<String, Value>,
    key: &str,
    line: usize,
    seq: usize,
) -> Result<Option<String>> {
    let value = match obj.get(key) {
        None | Some(Value::Null) => return Ok(None),
        Some(v) => v,
    };
    let s = match value {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => {
            if let Some(v) = n.as_i64() {
                v.to_string()
            } else if let Some(v) = n.as_u64() {
                v.to_string()
            } else {
                bail!(
                    "{}：字段 \"{key}\" 必须是字符串或整数（不支持小数或指数形式）",
                    record_label(line, seq)
                );
            }
        }
        _ => bail!(
            "{}：字段 \"{key}\" 必须是字符串、整数或 null",
            record_label(line, seq)
        ),
    };
    if s.is_empty() {
        Ok(None)
    } else {
        Ok(Some(s))
    }
}

/// 解析 JSON 中的 `order`：整数或数字字符串，缺省/null/空返回 None。
fn json_order_field(obj: &Map<String, Value>, line: usize, seq: usize) -> Result<Option<i64>> {
    let value = match obj.get("order") {
        None | Some(Value::Null) => return Ok(None),
        Some(v) => v,
    };
    match value {
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return Ok(None);
            }
            t.parse::<i64>().map(Some).map_err(|_| {
                anyhow!(
                    "{}：字段 \"order\" 必须是整数（当前为 \"{}\"）",
                    record_label(line, seq),
                    t
                )
            })
        }
        Value::Number(n) => {
            if let Some(v) = n.as_i64() {
                Ok(Some(v))
            } else if let Some(v) = n.as_u64() {
                i64::try_from(v).map(Some).map_err(|_| {
                    anyhow!(
                        "{}：字段 \"order\" 超出 64 位整数范围",
                        record_label(line, seq)
                    )
                })
            } else {
                bail!(
                    "{}：字段 \"order\" 必须是整数，不支持小数或指数形式（当前为 {n}）",
                    record_label(line, seq)
                )
            }
        }
        _ => bail!(
            "{}：字段 \"order\" 必须是整数（JSON 整数或数字字符串）",
            record_label(line, seq)
        ),
    }
}

/// 归一化备注为 .mm 重开后可稳定还原的纯文本（规则见文件顶部设计说明）。
fn normalize_note(raw: &str) -> Option<String> {
    let mut lines: Vec<&str> = raw.lines().map(|l| l.trim()).collect();
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

/// XML 1.0 中不允许出现的字符；它们写进 .mm 会导致保存后无法打开。
fn invalid_xml_char(s: &str) -> Option<char> {
    s.chars().find(|&c| {
        matches!(
            c as u32,
            0x0..=0x8 | 0xB | 0xC | 0xE..=0x1F | 0xFFFE | 0xFFFF
        )
    })
}

/// JSON 源码行号扫描器：只跟踪 ASCII 结构字符、字符串转义和物理行号。
/// 输入已通过 serde_json 语法校验，这里用于把数组元素映射到其起始物理行。
struct JsonLineScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    line: usize,
}

impl<'a> JsonLineScanner<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
            line: 1,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
        }
        Some(b)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n')) {
            self.bump();
        }
    }

    /// 跳过字符串剩余部分（调用时起始引号已被消费）。
    fn skip_string_body(&mut self) {
        while let Some(b) = self.bump() {
            match b {
                b'\\' => {
                    self.bump();
                }
                b'"' => break,
                _ => {}
            }
        }
    }

    /// 跳过当前字符串（当前位置是起始引号）。
    fn skip_string(&mut self) {
        if self.peek() == Some(b'"') {
            self.bump();
            self.skip_string_body();
        }
    }

    /// 跳过任意 JSON 值（用于跳过不关心的顶层字段或嵌套内容）。
    fn skip_value(&mut self) {
        self.skip_ws();
        match self.peek() {
            Some(b'"') => self.skip_string(),
            Some(b'{') | Some(b'[') => {
                let mut depth = 0usize;
                while let Some(b) = self.bump() {
                    match b {
                        b'"' => self.skip_string_body(),
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {
                while let Some(b) = self.peek() {
                    if matches!(b, b',' | b'}' | b']' | b' ' | b'\t' | b'\n') {
                        break;
                    }
                    self.bump();
                }
            }
        }
    }

    /// 读取一个 JSON 字符串（当前位置是起始引号），返回反转义后的内容。
    fn read_string(&mut self) -> Option<String> {
        let start = self.pos;
        if self.peek()? != b'"' {
            return None;
        }
        self.bump();
        loop {
            match self.bump()? {
                b'\\' => {
                    self.bump()?;
                }
                b'"' => break,
                _ => {}
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        serde_json::from_str::<String>(raw).ok()
    }

    /// 扫描当前数组（当前位置应为 `[`），返回每个元素的起始物理行。
    fn scan_array_elements(&mut self) -> Option<Vec<usize>> {
        self.skip_ws();
        if self.peek()? != b'[' {
            return None;
        }
        self.bump();
        self.skip_ws();
        let mut lines = Vec::new();
        if self.peek()? == b']' {
            self.bump();
            return Some(lines);
        }
        loop {
            self.skip_ws();
            lines.push(self.line);
            self.skip_value();
            self.skip_ws();
            match self.bump()? {
                b',' => continue,
                b']' => break,
                _ => return None,
            }
        }
        Some(lines)
    }
}

/// 扫描顶层节点数组，返回各元素的起始物理行。
fn scan_top_array_lines(text: &str) -> Option<Vec<usize>> {
    let mut scanner = JsonLineScanner::new(text);
    scanner.skip_ws();
    scanner.scan_array_elements()
}

/// 扫描顶层对象中的 `nodes` 数组（重复键取最后一个，与 serde_json 一致），
/// 返回各元素的起始物理行。
fn scan_object_nodes_lines(text: &str) -> Option<Vec<usize>> {
    let mut scanner = JsonLineScanner::new(text);
    scanner.skip_ws();
    if scanner.peek()? != b'{' {
        return None;
    }
    scanner.bump();
    scanner.skip_ws();
    if scanner.peek()? == b'}' {
        return None;
    }
    let mut result: Option<Vec<usize>> = None;
    loop {
        scanner.skip_ws();
        let key = scanner.read_string()?;
        scanner.skip_ws();
        if scanner.bump()? != b':' {
            return None;
        }
        scanner.skip_ws();
        if key == "nodes" {
            if scanner.peek()? == b'[' {
                result = scanner.scan_array_elements();
            } else {
                result = None;
                scanner.skip_value();
            }
        } else {
            scanner.skip_value();
        }
        scanner.skip_ws();
        match scanner.bump()? {
            b',' => continue,
            b'}' => break,
            _ => return None,
        }
    }
    result
}

/// 只有扫描到的行号数量与记录数一致时才采用，避免错位行号。
fn reconcile_lines(lines: Option<Vec<usize>>, expected: usize) -> Vec<usize> {
    match lines {
        Some(v) if v.len() == expected => v,
        _ => Vec::new(),
    }
}

/// 顶层第一个非空白 token 所在物理行（用于顶层结构错误定位）。
fn first_json_token_line(text: &str) -> usize {
    let mut scanner = JsonLineScanner::new(text);
    scanner.skip_ws();
    scanner.line
}

// ---------------------------------------------------------------------------
// CSV 导入
// ---------------------------------------------------------------------------

/// 从 CSV 文本导入思维导图（表头规则与引号规则见文件顶部的 T53 设计说明）。
///
/// `fallback_title` 仅在唯一根节点的 `text` 为空时使用。
pub fn from_csv(raw: &str, fallback_title: &str) -> Result<MindMap> {
    let text = normalize_structured_text(raw);
    let parsed = parse_csv_records(&text)?;
    let Some(header) = parsed.first() else {
        bail!("CSV 第 1 行：文件为空，缺少表头行（需要 id,parent_id,order,text,note）");
    };
    let cols = CsvColumns::from_header(header)?;
    if parsed.len() == 1 {
        bail!("CSV 第 {} 行：只有表头，没有节点记录", header.line);
    }
    let mut records = Vec::with_capacity(parsed.len() - 1);
    for (i, row) in parsed.iter().skip(1).enumerate() {
        let seq = i + 1;
        if row.fields.len() != header.fields.len() {
            bail!(
                "CSV 第 {} 行：列数 {} 与表头列数 {} 不一致",
                row.line,
                row.fields.len(),
                header.fields.len()
            );
        }
        let id = row.fields[cols.id].trim();
        if id.is_empty() {
            bail!("{}：字段 \"id\" 不能为空", record_label(row.line, seq));
        }
        let parent = match cols.parent {
            Some(c) => {
                let p = row.fields[c].trim();
                if p.is_empty() {
                    None
                } else {
                    Some(p.to_string())
                }
            }
            None => None,
        };
        let order = match cols.order {
            Some(c) => {
                let t = row.fields[c].trim();
                if t.is_empty() {
                    None
                } else {
                    Some(t.parse::<i64>().map_err(|_| {
                        anyhow!(
                            "{}：字段 \"order\" 必须是整数（当前为 \"{}\"）",
                            record_label(row.line, seq),
                            t
                        )
                    })?)
                }
            }
            None => None,
        };
        let text = row.fields[cols.text].clone();
        let note = cols.note.and_then(|c| normalize_note(&row.fields[c]));
        records.push(SourceRecord {
            id: id.to_string(),
            parent,
            order,
            text,
            note,
            line: row.line,
            seq,
        });
    }
    build_map(records, fallback_title, None)
}

/// 从 CSV 文件字节导入（UTF-8/BOM 优先，失败回退 GB18030/GBK；编码失败报错）。
pub fn from_csv_bytes(bytes: &[u8], fallback_title: &str) -> Result<MindMap> {
    let text = decode_text_bytes(bytes)?;
    from_csv(&text, fallback_title)
}

/// CSV 的一条物理记录及其起始物理行。
#[derive(Debug)]
struct CsvRecord {
    /// 该记录第一个字符所在的源物理行（从 1 开始）。
    line: usize,
    fields: Vec<String>,
}

/// 手写 RFC 4180 风格 CSV 解析：逗号分隔、双引号字段、`""` 转义、字段内换行。
/// 完全空行忽略；行号按源物理行统计（字段内换行也计入）。
fn parse_csv_records(text: &str) -> Result<Vec<CsvRecord>> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut records: Vec<CsvRecord> = Vec::new();
    while i < chars.len() {
        // 只有位于记录边界时才会直接遇到换行：完全空行，忽略但计入行号。
        if chars[i] == '\n' {
            i += 1;
            line += 1;
            continue;
        }
        let rec_line = line;
        let mut fields: Vec<String> = Vec::new();
        loop {
            if i < chars.len() && chars[i] == '"' {
                let quote_line = line;
                i += 1;
                let mut field = String::new();
                let mut closed = false;
                while i < chars.len() {
                    let c = chars[i];
                    if c == '"' {
                        if i + 1 < chars.len() && chars[i + 1] == '"' {
                            // 转义双引号
                            field.push('"');
                            i += 2;
                        } else {
                            i += 1;
                            closed = true;
                            break;
                        }
                    } else {
                        if c == '\n' {
                            line += 1;
                        }
                        field.push(c);
                        i += 1;
                    }
                }
                if !closed {
                    bail!(
                        "CSV 第 {quote_line} 行：引号字段未闭合（直到文件结束都没有找到结束引号）"
                    );
                }
                // 闭合引号后只允许逗号、换行或文件结束；尾随空格等按“多余字符”报错，
                // 避免悄悄改写用户数据。
                if i < chars.len() && chars[i] != ',' && chars[i] != '\n' {
                    bail!(
                        "CSV 第 {line} 行：引号字段闭合后出现多余字符 '{}'（闭合引号后只能跟逗号、换行或文件结束）",
                        chars[i]
                    );
                }
                fields.push(field);
            } else {
                let mut field = String::new();
                while i < chars.len() {
                    let c = chars[i];
                    if c == ',' || c == '\n' {
                        break;
                    }
                    if c == '"' {
                        bail!(
                            "CSV 第 {line} 行：未加引号的字段中出现双引号（若引号是内容，请用双引号包裹整个字段并把内部引号写成 \"\"）"
                        );
                    }
                    field.push(c);
                    i += 1;
                }
                fields.push(field);
            }
            // 字段分隔符或记录结束
            if i < chars.len() && chars[i] == ',' {
                i += 1;
                continue;
            }
            if i < chars.len() && chars[i] == '\n' {
                i += 1;
                line += 1;
            }
            break;
        }
        records.push(CsvRecord {
            line: rec_line,
            fields,
        });
    }
    Ok(records)
}

/// CSV 表头到列下标的映射。
struct CsvColumns {
    id: usize,
    text: usize,
    parent: Option<usize>,
    order: Option<usize>,
    note: Option<usize>,
}

impl CsvColumns {
    fn from_header(header: &CsvRecord) -> Result<Self> {
        let mut id = None;
        let mut text = None;
        let mut parent = None;
        let mut order = None;
        let mut note = None;
        let mut seen: HashSet<String> = HashSet::new();
        for (idx, raw) in header.fields.iter().enumerate() {
            let name = raw.trim().to_ascii_lowercase();
            if !matches!(
                name.as_str(),
                "id" | "text" | "parent_id" | "order" | "note"
            ) {
                // 未知列忽略，方便用户在表格里附加自己的辅助列
                continue;
            }
            if !seen.insert(name.clone()) {
                bail!("CSV 第 {} 行：表头列 \"{}\" 重复", header.line, name);
            }
            match name.as_str() {
                "id" => id = Some(idx),
                "text" => text = Some(idx),
                "parent_id" => parent = Some(idx),
                "order" => order = Some(idx),
                "note" => note = Some(idx),
                _ => {}
            }
        }
        if id.is_none() || text.is_none() {
            let mut missing = Vec::new();
            if id.is_none() {
                missing.push("\"id\"");
            }
            if text.is_none() {
                missing.push("\"text\"");
            }
            bail!(
                "CSV 第 {} 行：表头缺少必需列 {}（支持列：id、parent_id、order、text、note；其余列会被忽略）",
                header.line,
                missing.join("、")
            );
        }
        Ok(CsvColumns {
            id: id.unwrap(),
            text: text.unwrap(),
            parent,
            order,
            note,
        })
    }
}

// ---------------------------------------------------------------------------
// 公共建树与校验（JSON / CSV 共用）
// ---------------------------------------------------------------------------

/// 导入允许的最大层级；超出报错，避免递归建树/后续解析栈溢出。
const MAX_IMPORT_DEPTH: usize = 1024;

/// 由统一源记录构建 MindMap：校验重复 ID、缺父、根数量、成环、文本与字符，
/// 再按 `(order, 输入序号)` 稳定排序建树。
fn build_map(
    records: Vec<SourceRecord>,
    fallback_title: &str,
    top_title: Option<&str>,
) -> Result<MindMap> {
    if records.is_empty() {
        bail!("没有节点记录：至少需要 1 条节点记录（恰好 1 条作为根节点）");
    }

    // 1) 重复 ID：报后出现记录的行号，并指出首次出现行号。
    let mut id_to_idx: HashMap<&str, usize> = HashMap::with_capacity(records.len());
    for (i, rec) in records.iter().enumerate() {
        if let Some(&first) = id_to_idx.get(rec.id.as_str()) {
            bail!(
                "{}：重复的 id \"{}\"（首次出现在{}）",
                record_label(rec.line, rec.seq),
                rec.id,
                short_loc(records[first].line, records[first].seq)
            );
        }
        id_to_idx.insert(rec.id.as_str(), i);
    }

    // 2) 缺父：非空 parent_id 必须能找到对应 id。
    let mut parents: Vec<Option<usize>> = Vec::with_capacity(records.len());
    for rec in &records {
        let parent = match &rec.parent {
            None => None,
            Some(pid) => match id_to_idx.get(pid.as_str()) {
                Some(&idx) => Some(idx),
                None => bail!(
                    "{}：节点 \"{}\" 的 parent_id \"{}\" 不存在（缺少父节点）",
                    record_label(rec.line, rec.seq),
                    rec.id,
                    pid
                ),
            },
        };
        parents.push(parent);
    }

    // 3) 根节点数量：恰好 1 个。放在环检测之前，保证“无根”也能给出明确错误。
    let roots: Vec<usize> = parents
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.is_none().then_some(i))
        .collect();
    if roots.is_empty() {
        let first = &records[0];
        bail!(
            "没有根节点：需要恰好 1 条 parent_id 为空的记录（当前 0 条；第一条记录位于{}，共 {} 条记录；若所有记录都有父节点，通常说明父链成环或缺少根节点）",
            short_loc(first.line, first.seq),
            records.len()
        );
    }
    if roots.len() > 1 {
        let list = roots
            .iter()
            .map(|&i| {
                format!(
                    "\"{}\"（{}）",
                    records[i].id,
                    short_loc(records[i].line, records[i].seq)
                )
            })
            .collect::<Vec<_>>()
            .join("、");
        bail!(
            "存在 {} 个根节点（必须恰好 1 条 parent_id 为空的记录）：{}",
            roots.len(),
            list
        );
    }
    let root_idx = roots[0];

    // 4) 成环检测（含自引用）：边沿 parent 链上溯，每个节点只处理一次，整体 O(n)。
    // color: 0=未访问，1=在当前路径上，2=已确认能走到根（无环）。找到环后从当前
    // 路径中截取环，并列出环上每个节点的 ID 与源行号。
    let mut color: Vec<u8> = vec![0; records.len()];
    let mut path: Vec<usize> = Vec::new();
    let mut path_pos: HashMap<usize, usize> = HashMap::new();
    for start in 0..records.len() {
        if color[start] != 0 {
            continue;
        }
        path.clear();
        path_pos.clear();
        let mut cur = Some(start);
        while let Some(node) = cur {
            match color[node] {
                0 => {
                    color[node] = 1;
                    path_pos.insert(node, path.len());
                    path.push(node);
                    cur = parents[node];
                }
                1 => {
                    // 回到本轮路径上的节点：path[pos..] + node 构成环。
                    let pos = path_pos[&node];
                    let mut parts: Vec<String> = path[pos..]
                        .iter()
                        .map(|&i| {
                            format!(
                                "\"{}\"（{}）",
                                records[i].id,
                                short_loc(records[i].line, records[i].seq)
                            )
                        })
                        .collect();
                    parts.push(format!(
                        "\"{}\"（{}）",
                        records[node].id,
                        short_loc(records[node].line, records[node].seq)
                    ));
                    bail!(
                        "{}：父子关系成环：{}",
                        record_label(records[node].line, records[node].seq),
                        parts.join(" → ")
                    );
                }
                // 走到已确认无环的节点（通常是根），结束本轮。
                _ => break,
            }
        }
        for &node in &path {
            color[node] = 2;
        }
    }

    // 5) 非根节点 text 不能为空；根节点为空时用 title/fallback_title 兜底。
    for (i, rec) in records.iter().enumerate() {
        if i != root_idx && rec.text.trim().is_empty() {
            bail!(
                "{}：非根节点 \"{}\" 的 text 不能为空（只有根节点可用 title/fallback_title 兜底）",
                record_label(rec.line, rec.seq),
                rec.id
            );
        }
    }
    let root_text = if records[root_idx].text.trim().is_empty() {
        let title = top_title.filter(|s| !s.trim().is_empty()).or_else(|| {
            if fallback_title.trim().is_empty() {
                None
            } else {
                Some(fallback_title)
            }
        });
        match title {
            Some(t) => t.to_string(),
            None => bail!(
                "{}：根节点 \"{}\" 的 text 为空，且没有可用的 title/fallback_title",
                record_label(records[root_idx].line, records[root_idx].seq),
                records[root_idx].id
            ),
        }
    } else {
        records[root_idx].text.clone()
    };

    // 6) XML 1.0 非法控制字符检查（避免保存出无法重开的 .mm）。
    for rec in &records {
        if let Some(c) = invalid_xml_char(&rec.text) {
            bail!(
                "{}：节点 \"{}\" 的 text 含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
                record_label(rec.line, rec.seq),
                rec.id,
                c as u32
            );
        }
        if let Some(note) = &rec.note {
            if let Some(c) = invalid_xml_char(note) {
                bail!(
                    "{}：节点 \"{}\" 的 note 含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
                    record_label(rec.line, rec.seq),
                    rec.id,
                    c as u32
                );
            }
        }
    }
    if let Some(c) = invalid_xml_char(&root_text) {
        bail!(
            "{}：根节点标题含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
            record_label(records[root_idx].line, records[root_idx].seq),
            c as u32
        );
    }

    // 7) 建树：同级按 (有效 order, 输入序号) 升序，相同 order 稳定保持输入顺序。
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); records.len()];
    for (i, parent) in parents.iter().enumerate() {
        if let Some(parent) = *parent {
            children[parent].push(i);
        }
    }
    for list in &mut children {
        list.sort_by_key(|&i| (effective_order(&records[i], i), i));
    }
    let root = build_node(root_idx, &records, &children, &root_text, 1)?;
    let mut map = MindMap::from_root(root, crate::mm::DEFAULT_VERSION);
    reassign_sequential_ids(&mut map);
    Ok(map)
}

/// 有效 order：显式 order 优先，否则取记录在输入中的 1 基序号。
fn effective_order(rec: &SourceRecord, idx: usize) -> i64 {
    rec.order
        .unwrap_or_else(|| i64::try_from(idx + 1).unwrap_or(i64::MAX))
}

/// 递归建树；`depth` 从 1 开始，用于深度上限与识别根节点。
fn build_node(
    idx: usize,
    records: &[SourceRecord],
    children: &[Vec<usize>],
    root_text: &str,
    depth: usize,
) -> Result<Node> {
    if depth > MAX_IMPORT_DEPTH {
        bail!(
            "节点层级超过上限 {MAX_IMPORT_DEPTH} 层，无法导入（涉及节点 \"{}\"，{}）",
            records[idx].id,
            short_loc(records[idx].line, records[idx].seq)
        );
    }
    let rec = &records[idx];
    let text = if depth == 1 {
        root_text.to_string()
    } else {
        rec.text.clone()
    };
    let mut node = Node::new(0, text);
    // 备注只写入纯文本 note，不写 note_html/rich_html；保存时由 mm.rs 生成 NOTE 富文本。
    node.note = rec.note.clone();
    for &child in &children[idx] {
        node.children
            .push(build_node(child, records, children, root_text, depth + 1)?);
    }
    Ok(node)
}

// ---------------------------------------------------------------------------
// 公共文本 / 编码处理
// ---------------------------------------------------------------------------

/// 统一导入文本：去掉开头的 BOM，把 CRLF / 孤立 CR 归一化为 LF。
/// 归一化不改变物理行号（CRLF 视为一个换行），也保证导入后的换行统一为 \n。
fn normalize_structured_text(raw: &str) -> String {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    if raw.contains('\r') {
        raw.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        raw.to_string()
    }
}

/// 把导入文件字节解码为文本：UTF-8（含 BOM）优先，失败回退 GB18030/GBK；
/// UTF-16 BOM、带 UTF-8 BOM 但内容非法、GB18030 也无法解码时报错。
fn decode_text_bytes(bytes: &[u8]) -> Result<String> {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        bail!("不支持 UTF-16 编码的导入文件，请另存为 UTF-8 或 GBK/GB18030");
    }
    let (body, has_utf8_bom) = match bytes.strip_prefix(b"\xEF\xBB\xBF") {
        Some(rest) => (rest, true),
        None => (bytes, false),
    };
    match std::str::from_utf8(body) {
        Ok(s) => Ok(s.to_string()),
        Err(_) if has_utf8_bom => {
            bail!("导入文件带 UTF-8 BOM，但内容不是有效的 UTF-8")
        }
        Err(_) => {
            let (decoded, _, had_errors) = encoding_rs::GB18030.decode(body);
            if had_errors {
                bail!("导入文件编码无法识别：既不是有效的 UTF-8，也不是有效的 GB18030/GBK 编码");
            }
            Ok(decoded.into_owned())
        }
    }
}

// ---------------------------------------------------------------------------
// T52 文本、结构化 HTML 与目录树导入
// ---------------------------------------------------------------------------
//
// T52 范围说明（与 UI 的取消/预览流程对应）：
// 1) 编码：TXT/HTML 使用 `decode_text_import` 严格识别（UTF-8 含 BOM 优先，无 BOM
//    时尝试 GB18030，只有无非法字节才接受）。失败时返回带原因的 Err，由 UI 弹出
//    对话框让用户选择“取消”或“有损强制导入”（`decode_text_lossy`）。取消时不会
//    调用任何 `apply_imported_map`，当前导图与撤销栈保持不变。
// 2) TXT：按行首缩进（空格计 1 列，Tab 对齐到 4 列）建立层级；空行忽略；行内容
//    去除首尾空白后作为节点文字；缩进更深即成为上一节点的子节点，否则按缩进回退。
//    顶层节点恰好 1 个时它就是根；多个顶层节点时用 `fallback_title` 作为根标题。
//    层级超过 `MAX_IMPORT_DEPTH`（1024）报错；空文本报错；不解析 Markdown 标记。
// 3) 结构化 HTML：支持嵌套 `<ul>/<ol>/<li>`、`<h1>`–`<h6>` 标题层级与 `<p>` 段落；
//    内联标签只取文字（空白折叠），`<br>` 转成换行；`<a href>` 映射为节点链接；
//    `<title>` 作为多顶层节点时的根标题兜底；`<script>/<style>/<svg>` 等跳过。
//    不含任何列表/标题/段落的 HTML 报错。不映射富文本样式/图片/表格，未支持内容
//    不会静默写入（被忽略，且 T54 的 XMind 报告机制不适用于普通 HTML）。
// 4) 目录树：只读扫描（`read_dir` + `metadata`，不写源目录），可选最大深度
//    （默认 8，上限 64；0 表示只保留根目录）、是否包含文件（默认包含）与节点上限
//    （默认 20000）。不跟随符号链接/重解析点目录；并用规范化路径的祖先集合检测
//    循环目录，命中后跳过并记录在预览报告中。目录先于文件、按名称不区分大小写
//    排序，保证预览与导入稳定。`DirectoryPlan` 先用于预览，用户确认后再转换为
//    `MindMap`（源目录在此期间保持只读）。

/// 宽松解码时可选的源编码。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Gb18030,
}

/// 去掉文本开头的 BOM。
fn strip_text_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

/// 严格解码 TXT/HTML 导入文本。
///
/// - UTF-8（可带 BOM）直接接受；
/// - 无 BOM 且不是合法 UTF-8 时尝试 GB18030，且必须完全没有非法字节；
/// - UTF-16 BOM、带 UTF-8 BOM 却非 UTF-8、GB18030 也有非法字节时返回 Err。
///
/// 调用方可以在 Err 时让用户取消（当前图不变），或改用 [`decode_text_lossy`]。
pub fn decode_text_import(bytes: &[u8]) -> Result<String> {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        bail!("检测到 UTF-16 BOM，暂不支持该编码（请另存为 UTF-8 或 GB18030/GBK）");
    }
    let (body, has_bom) = match bytes.strip_prefix(b"\xEF\xBB\xBF") {
        Some(rest) => (rest, true),
        None => (bytes, false),
    };
    match std::str::from_utf8(body) {
        Ok(s) => Ok(strip_text_bom(s).to_string()),
        Err(_) if has_bom => bail!("文件带 UTF-8 BOM，但内容不是有效的 UTF-8"),
        Err(_) => {
            let (decoded, _, had_errors) = encoding_rs::GB18030.decode(body);
            if had_errors {
                bail!("无法识别文本编码：既不是有效的 UTF-8，也不是有效的 GB18030/GBK");
            }
            Ok(strip_text_bom(&decoded).to_string())
        }
    }
}

/// 有损解码：无法映射的字节替换为 U+FFFD。仅在用户明确确认后使用。
pub fn decode_text_lossy(bytes: &[u8], encoding: TextEncoding) -> String {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = match encoding {
        TextEncoding::Utf8 => String::from_utf8_lossy(body).into_owned(),
        TextEncoding::Gb18030 => encoding_rs::GB18030.decode(body).0.into_owned(),
    };
    strip_text_bom(&text).to_string()
}

/// TXT 缩进导入：Tab 的对齐列宽。
pub const TXT_TAB_COLUMNS: usize = 4;

/// 从 TXT 文本导入：按行首缩进建立层级（不是 Markdown 解析）。
pub fn from_txt(raw: &str, fallback_title: &str) -> Result<MindMap> {
    let raw = strip_text_bom(raw);
    let mut roots: Vec<Node> = Vec::new();
    // 栈中保存仍未闭合（可能还有更深缩进子节点）的节点及其缩进列数。
    let mut stack: Vec<(usize, Node)> = Vec::new();
    for (index, line) in raw.lines().enumerate() {
        let line_no = index + 1;
        if line.trim().is_empty() {
            continue;
        }
        let indent = txt_indent_columns(line);
        let text = line.trim();
        if let Some(c) = invalid_xml_char(text) {
            bail!(
                "文本第 {line_no} 行含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
                c as u32
            );
        }
        // 当前缩进不大于栈顶时，栈顶节点结束并挂到它的父节点或顶层。
        while let Some((top_indent, _)) = stack.last() {
            if *top_indent >= indent {
                let (_, finished) = stack.pop().unwrap();
                push_finished_node(finished, &mut stack, &mut roots);
            } else {
                break;
            }
        }
        if stack.len() + 1 > MAX_IMPORT_DEPTH {
            bail!("文本第 {line_no} 行的缩进层级超过上限 {MAX_IMPORT_DEPTH} 层");
        }
        stack.push((indent, Node::new(0, text)));
    }
    while let Some((_, finished)) = stack.pop() {
        push_finished_node(finished, &mut stack, &mut roots);
    }
    if roots.is_empty() {
        bail!("文本为空：没有可导入的非空行");
    }
    let map = forest_to_map(roots, fallback_title);
    if let Some(c) = invalid_xml_char(&map.root.text) {
        bail!(
            "根节点标题含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
            c as u32
        );
    }
    Ok(map)
}

/// 从 TXT 文件字节导入（严格编码识别，失败返回 Err 供 UI 询问取消/强制）。
/// 当前 UI 为了区分“编码失败可取消”而先调用 `decode_text_import`；此便捷入口供
/// 命令行/后续集成与测试使用。
#[allow(dead_code)]
pub fn from_txt_bytes(bytes: &[u8], fallback_title: &str) -> Result<MindMap> {
    let text = decode_text_import(bytes)?;
    from_txt(&text, fallback_title)
}

/// 计算 TXT 行首缩进列数：空格 1 列，Tab 前进到下一个 4 列制表位。
fn txt_indent_columns(line: &str) -> usize {
    let mut cols = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => cols += 1,
            '\t' => cols = (cols / TXT_TAB_COLUMNS + 1) * TXT_TAB_COLUMNS,
            _ => break,
        }
    }
    cols
}

/// 把结束的节点挂到当前栈顶父节点或顶层列表。
fn push_finished_node(node: Node, stack: &mut [(usize, Node)], roots: &mut Vec<Node>) {
    if let Some((_, parent)) = stack.last_mut() {
        parent.children.push(node);
    } else {
        roots.push(node);
    }
}

/// 把顶层森林包装为 MindMap：单顶层直接作根，多顶层时用标题创建根。
fn forest_to_map(mut roots: Vec<Node>, fallback_title: &str) -> MindMap {
    let root = if roots.len() == 1 {
        roots.remove(0)
    } else {
        let title = if fallback_title.trim().is_empty() {
            "导入的大纲"
        } else {
            fallback_title
        };
        let mut r = Node::new(0, title);
        r.children = roots;
        r
    };
    let mut map = MindMap::from_root(root, crate::mm::DEFAULT_VERSION);
    reassign_sequential_ids(&mut map);
    map
}

// ---- 结构化 HTML ----------------------------------------------------------

/// HTML 解析用的临时节点（用下标组成森林，避免在解析过程中移动 Node）。
#[derive(Debug, Default)]
struct HtmlArenaNode {
    text: String,
    link: Option<String>,
    children: Vec<usize>,
    /// 该节点在树中的层级（顶层为 1），用于深度上限检查。
    depth: usize,
}

#[derive(Debug, Default)]
struct HtmlArena {
    nodes: Vec<HtmlArenaNode>,
    roots: Vec<usize>,
}

/// 流式结构化 HTML 解析状态。
struct HtmlState {
    arena: HtmlArena,
    document_title: String,
    title_buf: String,
    /// 打开中的标题层级栈：(hN 的 N, 节点下标)。仅追踪列表项之外的标题。
    headings: Vec<(u8, usize)>,
    /// 打开中的 li 节点栈。
    li_stack: Vec<usize>,
    /// 打开中的列表帧：记录列表打开时的 li 栈深度，用于自动闭合未写 `</li>`。
    list_stack: Vec<usize>,
    /// 当前段落节点（仅列表项之外）。
    paragraph: Option<usize>,
    in_head: bool,
    in_title: bool,
    /// 正在跳过内容的标签（script/style/svg 等），处理嵌套同名标签。
    skip_stack: Vec<String>,
}

impl HtmlState {
    fn new() -> Self {
        Self {
            arena: HtmlArena::default(),
            document_title: String::new(),
            title_buf: String::new(),
            headings: Vec::new(),
            li_stack: Vec::new(),
            list_stack: Vec::new(),
            paragraph: None,
            in_head: false,
            in_title: false,
            skip_stack: Vec::new(),
        }
    }

    /// 新建节点：parent 为 None 时加入顶层森林，并检查深度上限。
    fn new_node(&mut self, parent: Option<usize>) -> Result<usize> {
        let depth = match parent {
            Some(p) => self.arena.nodes[p].depth + 1,
            None => 1,
        };
        if depth > MAX_IMPORT_DEPTH {
            bail!("HTML 的嵌套层级超过上限 {MAX_IMPORT_DEPTH} 层，无法导入");
        }
        let idx = self.arena.nodes.len();
        self.arena.nodes.push(HtmlArenaNode {
            text: String::new(),
            link: None,
            children: Vec::new(),
            depth,
        });
        if let Some(p) = parent {
            self.arena.nodes[p].children.push(idx);
        } else {
            self.arena.roots.push(idx);
        }
        Ok(idx)
    }

    /// 当前最内层列表里是否有一个未闭合的 li。
    fn inside_open_li(&self) -> bool {
        self.list_stack
            .last()
            .is_some_and(|&depth| self.li_stack.len() > depth)
    }

    /// 新块级节点的父节点：优先当前 li，否则当前标题，否则顶层。
    fn block_parent(&self) -> Option<usize> {
        if let Some(&li) = self.li_stack.last() {
            Some(li)
        } else {
            self.headings.last().map(|&(_, h)| h)
        }
    }

    /// 当前文字应写入的节点：段落 > 打开中的 li > 标题；不在可写结构中返回 None。
    fn text_target(&self) -> Option<usize> {
        if let Some(p) = self.paragraph {
            return Some(p);
        }
        if let Some(&depth) = self.list_stack.last() {
            if self.li_stack.len() > depth {
                return self.li_stack.last().copied();
            }
            // 列表内但不在 li 中（例如 <ul> 与 <li> 之间的空白）不写文字。
            return None;
        }
        self.headings.last().map(|&(_, h)| h)
    }

    /// 处理文本 token 的已解码内容。
    fn handle_text(&mut self, decoded: &str) {
        if self.in_title {
            self.title_buf.push_str(decoded);
            return;
        }
        if self.in_head {
            return;
        }
        let Some(target) = self.text_target() else {
            return;
        };
        let collapsed = collapse_html_ws(decoded);
        if collapsed.is_empty() {
            return;
        }
        append_html_segment(&mut self.arena.nodes[target].text, &collapsed);
    }

    /// 在文字目标末尾追加换行（`<br>` 或列表项内 `<p>`）。
    fn append_break(&mut self) {
        if let Some(target) = self.text_target() {
            let text = &mut self.arena.nodes[target].text;
            while text.ends_with(' ') {
                text.pop();
            }
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
        }
    }

    /// 记录 `<a href>` 到当前文字目标（每个节点只保留第一个链接）。
    fn handle_link(&mut self, href: &str) {
        let href = decode_html_entities(href);
        let href = href.trim();
        if href.is_empty() {
            return;
        }
        if let Some(target) = self.text_target() {
            let node = &mut self.arena.nodes[target];
            if node.link.is_none() {
                node.link = Some(href.to_string());
            }
        }
    }

    fn start_heading(&mut self, level: u8) -> Result<()> {
        self.paragraph = None;
        if !self.list_stack.is_empty() {
            if self.inside_open_li() {
                // 列表项内部的标题按该 li 的一行文字处理，不改变外层标题层级。
                self.append_break();
                return Ok(());
            }
            // 容忍未闭合的列表：标题开始前结束它。
            self.list_stack.clear();
            self.li_stack.clear();
        }
        while let Some(&(lvl, _)) = self.headings.last() {
            if lvl >= level {
                self.headings.pop();
            } else {
                break;
            }
        }
        let parent = self.headings.last().map(|&(_, h)| h);
        let idx = self.new_node(parent)?;
        self.headings.push((level, idx));
        Ok(())
    }

    fn start_list(&mut self) {
        self.paragraph = None;
        self.list_stack.push(self.li_stack.len());
    }

    fn end_list(&mut self) {
        if let Some(base) = self.list_stack.pop() {
            while self.li_stack.len() > base {
                self.li_stack.pop();
            }
        }
        self.paragraph = None;
    }

    fn start_li(&mut self) -> Result<()> {
        if self.list_stack.is_empty() {
            // 容忍孤立的 <li>
            self.list_stack.push(self.li_stack.len());
        }
        let base = *self.list_stack.last().unwrap();
        while self.li_stack.len() > base {
            self.li_stack.pop();
        }
        self.paragraph = None;
        let parent = self.block_parent();
        let idx = self.new_node(parent)?;
        self.li_stack.push(idx);
        Ok(())
    }

    fn end_li(&mut self) {
        if let Some(&base) = self.list_stack.last() {
            if self.li_stack.len() > base {
                self.li_stack.pop();
            }
        }
    }

    fn start_paragraph(&mut self) -> Result<()> {
        if !self.list_stack.is_empty() {
            if self.inside_open_li() {
                // 列表项内的 <p> 不新建节点，仅按行分隔。
                self.append_break();
                return Ok(());
            }
            // 未闭合的列表已经结束，段落回到标题/顶层。
            self.list_stack.clear();
            self.li_stack.clear();
        }
        let parent = self.headings.last().map(|&(_, h)| h);
        self.paragraph = Some(self.new_node(parent)?);
        Ok(())
    }

    fn end_paragraph(&mut self) {
        if self.paragraph.is_some() {
            self.paragraph = None;
        } else if self.inside_open_li() {
            self.append_break();
        }
    }

    fn finish_title(&mut self) {
        if !self.in_title {
            return;
        }
        self.in_title = false;
        let title = collapse_ws_trim(&self.title_buf);
        self.title_buf.clear();
        if !title.is_empty() {
            self.document_title = title;
        }
    }

    /// 位于 script/style/svg 等跳过标签内时，只等待对应结束标签。
    fn skip_token(&mut self, token: HtmlToken) {
        let Some(top) = self.skip_stack.last().cloned() else {
            return;
        };
        match token {
            HtmlToken::Start {
                name, self_closing, ..
            } => {
                if name == top && !self_closing {
                    self.skip_stack.push(name);
                }
            }
            HtmlToken::End { name } => {
                if name == top {
                    self.skip_stack.pop();
                }
            }
            HtmlToken::Text(_) => {}
        }
    }
}

/// HTML token（标签名和属性保持原始字符串切片，属性按需解析）。
enum HtmlToken<'a> {
    Text(&'a str),
    Start {
        name: String,
        attrs: &'a str,
        self_closing: bool,
    },
    End {
        name: String,
    },
}

/// 需要整段跳过内容的标签。
const HTML_SKIP_TAGS: &[&str] = &[
    "script", "style", "template", "noscript", "svg", "iframe", "object", "canvas",
];

/// 结构化 HTML 导入。
///
/// 支持嵌套列表、h1–h6 标题与 p 段落；单顶层节点直接作根，多顶层时用
/// `<title>` 或 `fallback_title` 作根标题。空结构或只有被忽略内容时报错。
pub fn from_html(raw: &str, fallback_title: &str) -> Result<MindMap> {
    let mut state = HtmlState::new();
    let mut pos = 0usize;
    let source = raw;
    while let Some(token) = next_html_token(source, &mut pos) {
        if !state.skip_stack.is_empty() {
            state.skip_token(token);
            continue;
        }
        match token {
            HtmlToken::Text(raw_text) => {
                let decoded = decode_html_entities(raw_text);
                state.handle_text(&decoded);
            }
            HtmlToken::Start {
                name,
                attrs,
                self_closing,
            } => {
                if name == "title" {
                    if !state.in_title {
                        state.in_title = true;
                        state.title_buf.clear();
                    }
                    continue;
                }
                if state.in_title {
                    continue;
                }
                if name == "head" {
                    if !self_closing {
                        state.in_head = true;
                    }
                    continue;
                }
                if name == "body" {
                    state.in_head = false;
                    continue;
                }
                if state.in_head {
                    continue;
                }
                if HTML_SKIP_TAGS.contains(&name.as_str()) {
                    if !self_closing {
                        state.skip_stack.push(name);
                    }
                    continue;
                }
                match name.as_str() {
                    "br" => state.append_break(),
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        if !self_closing {
                            let level = name.as_bytes()[1] - b'0';
                            state.start_heading(level)?;
                        }
                    }
                    "ul" | "ol" => {
                        if !self_closing {
                            state.start_list();
                        }
                    }
                    "li" => {
                        if !self_closing {
                            state.start_li()?;
                        }
                    }
                    "p" => {
                        if !self_closing {
                            state.start_paragraph()?;
                        }
                    }
                    "a" => {
                        if let Some(href) = html_attr(attrs, "href") {
                            state.handle_link(&href);
                        }
                    }
                    _ => {}
                }
            }
            HtmlToken::End { name } => {
                if name == "title" {
                    state.finish_title();
                    continue;
                }
                if state.in_title {
                    continue;
                }
                if name == "head" {
                    state.in_head = false;
                    continue;
                }
                if state.in_head {
                    continue;
                }
                match name.as_str() {
                    "ul" | "ol" => state.end_list(),
                    "li" => state.end_li(),
                    "p" => state.end_paragraph(),
                    "div" if state.inside_open_li() => state.append_break(),
                    _ => {}
                }
            }
        }
    }
    state.finish_title();
    if let Some(c) = invalid_xml_char(&state.document_title) {
        bail!(
            "HTML 的 <title> 含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
            c as u32
        );
    }
    let mut top: Vec<Node> = Vec::new();
    for &root_idx in &state.arena.roots {
        top.extend(html_arena_to_nodes(&state.arena, root_idx)?);
    }
    if top.is_empty() {
        bail!("HTML 中没有可导入的结构化内容（支持嵌套 ul/ol/li、h1–h6 与 p）");
    }
    let title = if state.document_title.trim().is_empty() {
        fallback_title
    } else {
        state.document_title.trim()
    };
    let map = forest_to_map(top, title);
    if let Some(c) = invalid_xml_char(&map.root.text) {
        bail!(
            "根节点标题含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
            c as u32
        );
    }
    Ok(map)
}

/// 从 HTML 文件字节导入（严格编码识别，失败返回 Err 供 UI 询问取消/强制）。
/// 当前 UI 先调用 `decode_text_import`；此便捷入口供后续集成与测试使用。
#[allow(dead_code)]
pub fn from_html_bytes(bytes: &[u8], fallback_title: &str) -> Result<MindMap> {
    let text = decode_text_import(bytes)?;
    from_html(&text, fallback_title)
}

/// 递归把 HTML 森林节点转为 Node；空文字且无链接的节点被裁剪并提升其子节点。
fn html_arena_to_nodes(arena: &HtmlArena, idx: usize) -> Result<Vec<Node>> {
    let item = &arena.nodes[idx];
    let text = finalize_html_text(&item.text);
    if let Some(c) = invalid_xml_char(&text) {
        bail!(
            "HTML 节点文字含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
            c as u32
        );
    }
    if let Some(link) = &item.link {
        if let Some(c) = invalid_xml_char(link) {
            bail!(
                "HTML 链接含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
                c as u32
            );
        }
    }
    let mut children: Vec<Node> = Vec::new();
    for &child in &item.children {
        children.extend(html_arena_to_nodes(arena, child)?);
    }
    if text.is_empty() && item.link.is_none() {
        // 空的 <li>/<p> 不生成节点；有子节点则提升到父级。
        return Ok(children);
    }
    let mut node = Node::new(0, text);
    node.link = item.link.clone();
    node.children = children;
    Ok(vec![node])
}

/// 去掉每行首尾空白并删除首尾空行，保留由 `<br>` 产生的内部换行。
fn finalize_html_text(raw: &str) -> String {
    let mut lines: Vec<&str> = raw.split('\n').map(|l| l.trim()).collect();
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

/// HTML 空白折叠：任意连续空白（含换行、Tab）变为一个空格；保留首尾是否带空白。
fn collapse_html_ws(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            pending_space = true;
        } else {
            // 开头若就是空白，也要保留一个前导空格（由 append_html_segment 决定是否拼接）。
            if pending_space {
                out.push(' ');
            }
            pending_space = false;
            out.push(ch);
        }
    }
    if pending_space {
        out.push(' ');
    }
    out
}

/// 把已折叠的一个文本片段追加到节点文字；处理片段之间的空格。
fn append_html_segment(text: &mut String, segment: &str) {
    let leading = segment.starts_with(' ');
    let trailing = segment.ends_with(' ');
    let seg = segment.trim();
    if seg.is_empty() {
        if !text.is_empty() && !text.ends_with(' ') && !text.ends_with('\n') {
            text.push(' ');
        }
        return;
    }
    if leading && !text.is_empty() && !text.ends_with(' ') && !text.ends_with('\n') {
        text.push(' ');
    }
    text.push_str(seg);
    if trailing {
        text.push(' ');
    }
}

/// 用于 `<title>` 的空白折叠并去首尾空白。
fn collapse_ws_trim(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 解码常见 HTML 实体与十进制/十六进制数字实体；未知实体按字面量保留。
fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    const NAMED: &[(&str, char)] = &[
        ("amp", '&'),
        ("lt", '<'),
        ("gt", '>'),
        ("quot", '"'),
        ("apos", '\''),
        ("nbsp", ' '),
        ("copy", '©'),
        ("reg", '®'),
        ("trade", '™'),
        ("hellip", '…'),
        ("mdash", '—'),
        ("ndash", '–'),
        ("laquo", '«'),
        ("raquo", '»'),
        ("ldquo", '“'),
        ("rdquo", '”'),
        ("lsquo", '‘'),
        ("rsquo", '’'),
        ("bull", '•'),
        ("middot", '·'),
        ("times", '×'),
        ("divide", '÷'),
        ("deg", '°'),
        ("euro", '€'),
        ("yen", '¥'),
        ("pound", '£'),
        ("sect", '§'),
        ("para", '¶'),
        ("plusmn", '±'),
    ];
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';').filter(|&p| p <= 32) else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..semi];
        let decoded = if let Some(hex) = entity
            .strip_prefix("#x")
            .or_else(|| entity.strip_prefix("#X"))
        {
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
        } else if let Some(dec) = entity.strip_prefix('#') {
            dec.parse::<u32>().ok().and_then(char::from_u32)
        } else {
            let lower = entity.to_ascii_lowercase();
            NAMED
                .iter()
                .find(|(name, _)| *name == lower)
                .map(|&(_, ch)| ch)
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 从标签内部文本读取某个属性（只按需读取 href；支持单/双引号与无引号值）。
fn html_attr(inner: &str, wanted: &str) -> Option<String> {
    let bytes = inner.as_bytes();
    let mut i = 0usize;
    // 跳过标签名
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'/' {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'/' {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = &inner[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let value = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let value_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                let value = &inner[value_start..i];
                if i < bytes.len() {
                    i += 1;
                }
                value
            } else {
                let value_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'/' {
                    i += 1;
                }
                &inner[value_start..i]
            };
            if name.eq_ignore_ascii_case(wanted) {
                return Some(value.to_string());
            }
        } else if name.eq_ignore_ascii_case(wanted) {
            return Some(String::new());
        }
    }
    None
}

/// 解析开始标签内部文本：返回小写标签名与是否自闭合。
fn parse_html_tag_name(inner: &str) -> (String, bool) {
    let trimmed = inner.trim_start();
    let self_closing = trimmed.trim_end().ends_with('/');
    let mut end = 0usize;
    for (idx, ch) in trimmed.char_indices() {
        if ch.is_whitespace() || ch == '/' {
            end = idx;
            break;
        }
        end = idx + ch.len_utf8();
    }
    let name = trimmed[..end].to_ascii_lowercase();
    (name, self_closing)
}

/// 宽容 HTML 分词：跳过注释/声明，识别开始/结束标签与文本，普通文本中的 `<` 不当作标签。
fn next_html_token<'a>(src: &'a str, pos: &mut usize) -> Option<HtmlToken<'a>> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    loop {
        let start = *pos;
        if start >= len {
            return None;
        }
        // 找到下一个像标签开头的 '<'；不像标签的 '<' 留在文本中。
        let mut search = start;
        let mut tag_at = None;
        while let Some(rel) = src[search..].find('<') {
            let lt = search + rel;
            let next = bytes.get(lt + 1).copied();
            if matches!(
                next,
                Some(b'/') | Some(b'!') | Some(b'?') | Some(b'a'..=b'z') | Some(b'A'..=b'Z')
            ) {
                tag_at = Some(lt);
                break;
            }
            search = lt + 1;
        }
        let Some(lt) = tag_at else {
            *pos = len;
            return if start < len {
                Some(HtmlToken::Text(&src[start..]))
            } else {
                None
            };
        };
        if lt > start {
            *pos = lt;
            return Some(HtmlToken::Text(&src[start..lt]));
        }
        // 注释
        if src[lt..].starts_with("<!--") {
            if let Some(end_rel) = src[lt + 4..].find("-->") {
                *pos = lt + 4 + end_rel + 3;
                continue;
            }
            *pos = len;
            return None;
        }
        // <!DOCTYPE ...> / <?xml ...?>
        if src[lt..].starts_with("<!") || src[lt..].starts_with("<?") {
            if let Some(end_rel) = src[lt..].find('>') {
                *pos = lt + end_rel + 1;
                continue;
            }
            *pos = len;
            return None;
        }
        // 结束标签
        if src[lt..].starts_with("</") {
            if let Some(end_rel) = src[lt..].find('>') {
                let inner = &src[lt + 2..lt + end_rel];
                *pos = lt + end_rel + 1;
                let name = inner
                    .trim()
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if name.is_empty() {
                    continue;
                }
                return Some(HtmlToken::End { name });
            }
            *pos = len;
            return None;
        }
        // 开始标签：找 '>'，跳过引号内的 '>'
        let mut i = lt + 1;
        let mut quote: Option<u8> = None;
        while i < len {
            let b = bytes[i];
            match quote {
                Some(q) => {
                    if b == q {
                        quote = None;
                    }
                }
                None => {
                    if b == b'"' || b == b'\'' {
                        quote = Some(b);
                    } else if b == b'>' {
                        break;
                    }
                }
            }
            i += 1;
        }
        if i >= len {
            *pos = len;
            return None;
        }
        let inner = &src[lt + 1..i];
        *pos = i + 1;
        let (name, self_closing) = parse_html_tag_name(inner);
        if name.is_empty() {
            continue;
        }
        return Some(HtmlToken::Start {
            name,
            attrs: inner,
            self_closing,
        });
    }
}

// ---- 目录树扫描与预览 ------------------------------------------------------

/// 目录树导入选项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirImportOptions {
    /// 最大展开深度：所选目录为 0 层；默认 8，上限 64；0 表示只保留根目录。
    pub max_depth: usize,
    /// 是否把普通文件作为叶子节点（默认包含）。
    pub include_files: bool,
    /// 节点（目录 + 文件）上限，默认 20000，防止一次导入过大目录。
    pub max_nodes: usize,
}

impl Default for DirImportOptions {
    fn default() -> Self {
        Self {
            max_depth: 8,
            include_files: true,
            max_nodes: 20_000,
        }
    }
}

/// 目录树最大深度硬上限（UI 可调范围更小）。
pub const DIR_MAX_DEPTH_LIMIT: usize = 64;
/// 目录树节点数量硬上限。
pub const DIR_MAX_NODES_LIMIT: usize = 200_000;

/// 目录树预览/导入计划（只读扫描结果）。
#[derive(Clone, Debug)]
pub struct DirectoryPlan {
    root: DirTreeNode,
    total_directories: usize,
    total_files: usize,
    skipped: Vec<String>,
    truncated: Vec<String>,
}

#[derive(Clone, Debug)]
struct DirTreeNode {
    name: String,
    is_dir: bool,
    children: Vec<DirTreeNode>,
}

#[derive(Clone, Debug)]
struct DirEntryInfo {
    name: String,
    is_dir: bool,
    is_symlink: bool,
}

/// 目录读取抽象：正式实现读取文件系统，测试可注入伪造目录（用于循环/权限场景）。
trait DirLister {
    fn list_dir(&self, path: &Path) -> std::io::Result<Vec<DirEntryInfo>>;
    fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf>;
}

struct FsDirLister;

impl DirLister for FsDirLister {
    fn list_dir(&self, path: &Path) -> std::io::Result<Vec<DirEntryInfo>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let file_type = match entry.file_type() {
                Ok(ft) => ft,
                Err(_) => continue,
            };
            out.push(DirEntryInfo {
                name: entry.file_name().to_string_lossy().into_owned(),
                is_dir: file_type.is_dir(),
                is_symlink: file_type.is_symlink(),
            });
        }
        Ok(out)
    }

    fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }
}

/// 扫描目录，生成只读预览计划（不修改源目录，也不修改当前导图）。
///
/// 不跟随符号链接/重解析点目录，并用规范化路径祖先集合跳过循环目录；
/// 无法读取的子目录保留节点并记入 `skipped`；深度/节点上限触发时记入 `truncated`。
pub fn preview_directory(path: &Path, options: &DirImportOptions) -> Result<DirectoryPlan> {
    let meta =
        std::fs::metadata(path).with_context(|| format!("无法读取目录信息：{}", path.display()))?;
    if !meta.is_dir() {
        bail!("不是目录：{}", path.display());
    }
    preview_directory_with(&FsDirLister, path, options)
}

fn preview_directory_with<L: DirLister>(
    lister: &L,
    path: &Path,
    options: &DirImportOptions,
) -> Result<DirectoryPlan> {
    if options.max_depth > DIR_MAX_DEPTH_LIMIT {
        bail!(
            "目录深度上限 {} 超过允许的最大值 {DIR_MAX_DEPTH_LIMIT}",
            options.max_depth
        );
    }
    if options.max_nodes == 0 {
        bail!("节点上限 max_nodes 必须大于 0");
    }
    if options.max_nodes > DIR_MAX_NODES_LIMIT {
        bail!(
            "节点上限 {} 超过允许的最大值 {DIR_MAX_NODES_LIMIT}",
            options.max_nodes
        );
    }
    let root_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let root_canon = lister
        .canonicalize(path)
        .with_context(|| format!("无法解析目录路径：{}", path.display()))?;
    let mut scan = DirScan {
        lister,
        options,
        root_path: path.to_path_buf(),
        skipped: Vec::new(),
        depth_truncated: 0,
        node_limit_hit: false,
        total_directories: 1,
        total_files: 0,
    };
    let mut ancestors = vec![root_canon];
    let children = scan.scan_dir(path, 0, &mut ancestors);
    let mut truncated = Vec::new();
    if scan.depth_truncated > 0 {
        truncated.push(format!(
            "有 {} 个目录达到深度上限（{} 层），其内容未展开",
            scan.depth_truncated, options.max_depth
        ));
    }
    if scan.node_limit_hit {
        truncated.push(format!(
            "达到节点上限 {}，其余目录/文件未导入",
            options.max_nodes
        ));
    }
    Ok(DirectoryPlan {
        root: DirTreeNode {
            name: root_name,
            is_dir: true,
            children,
        },
        total_directories: scan.total_directories,
        total_files: scan.total_files,
        skipped: scan.skipped,
        truncated,
    })
}

struct DirScan<'a, L: DirLister> {
    lister: &'a L,
    options: &'a DirImportOptions,
    root_path: PathBuf,
    skipped: Vec<String>,
    depth_truncated: usize,
    node_limit_hit: bool,
    total_directories: usize,
    total_files: usize,
}

impl<L: DirLister> DirScan<'_, L> {
    fn total_nodes(&self) -> usize {
        self.total_directories + self.total_files
    }

    fn relative_display(&self, path: &Path) -> String {
        path.strip_prefix(&self.root_path)
            .unwrap_or(path)
            .display()
            .to_string()
    }

    /// 递归扫描一个目录（depth 为它在树中的层级，根为 0），返回其子节点。
    fn scan_dir(
        &mut self,
        path: &Path,
        depth: usize,
        ancestors: &mut Vec<PathBuf>,
    ) -> Vec<DirTreeNode> {
        if depth >= self.options.max_depth {
            self.depth_truncated += 1;
            return Vec::new();
        }
        let mut entries = match self.lister.list_dir(path) {
            Ok(entries) => entries,
            Err(e) => {
                self.skipped
                    .push(format!("无法读取目录 {}：{e}", self.relative_display(path)));
                return Vec::new();
            }
        };
        // 目录在前、文件在后；各自按名称不区分大小写排序，保证预览稳定。
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.name.cmp(&b.name))
        });
        let mut children = Vec::new();
        for entry in entries {
            if self.total_nodes() >= self.options.max_nodes {
                self.node_limit_hit = true;
                break;
            }
            let child_path = path.join(&entry.name);
            let rel = self.relative_display(&child_path);
            if let Some(c) = invalid_xml_char(&entry.name) {
                self.skipped.push(format!(
                    "文件名含有无法保存的控制字符 U+{:04X}，已跳过：{}",
                    c as u32, rel
                ));
                continue;
            }
            if entry.is_symlink {
                self.skipped
                    .push(format!("跳过符号链接/重解析点（不跟随）：{rel}"));
                continue;
            }
            if entry.is_dir {
                // 循环目录检测：规范化路径若已在祖先链中则跳过。
                let canon = match self.lister.canonicalize(&child_path) {
                    Ok(c) => c,
                    Err(e) => {
                        self.skipped.push(format!("无法解析目录路径 {rel}：{e}"));
                        continue;
                    }
                };
                if ancestors.contains(&canon) {
                    self.skipped.push(format!("检测到循环目录，已跳过：{rel}"));
                    continue;
                }
                self.total_directories += 1;
                ancestors.push(canon);
                let grandchildren = self.scan_dir(&child_path, depth + 1, ancestors);
                ancestors.pop();
                children.push(DirTreeNode {
                    name: entry.name,
                    is_dir: true,
                    children: grandchildren,
                });
            } else {
                if !self.options.include_files {
                    continue;
                }
                self.total_files += 1;
                children.push(DirTreeNode {
                    name: entry.name,
                    is_dir: false,
                    children: Vec::new(),
                });
            }
        }
        children
    }
}

impl DirectoryPlan {
    /// 根目录显示名。
    #[allow(dead_code)] // 预览对话框由 app 直接显示路径；保留给后续集成与测试
    pub fn root_name(&self) -> &str {
        &self.root.name
    }

    /// 目录数量（含根目录）。
    pub fn total_directories(&self) -> usize {
        self.total_directories
    }

    /// 文件数量。
    pub fn total_files(&self) -> usize {
        self.total_files
    }

    /// 节点总数（目录 + 文件，等于导入后导图节点数）。
    pub fn total_nodes(&self) -> usize {
        self.total_directories + self.total_files
    }

    /// 被跳过的项（符号链接、循环目录、不可读目录、非法文件名等）。
    pub fn skipped(&self) -> &[String] {
        &self.skipped
    }

    /// 截断说明（超过深度或节点上限）。
    pub fn truncated(&self) -> &[String] {
        &self.truncated
    }

    /// 生成用于对话框预览的文本行（最多 `max_lines` 行）。
    pub fn preview_lines(&self, max_lines: usize) -> Vec<String> {
        let mut lines = Vec::new();
        fn rec(node: &DirTreeNode, depth: usize, max_lines: usize, out: &mut Vec<String>) {
            if out.len() >= max_lines {
                return;
            }
            let mut line = "  ".repeat(depth);
            line.push_str(&node.name);
            if node.is_dir {
                line.push('/');
            }
            out.push(line);
            for child in &node.children {
                rec(child, depth + 1, max_lines, out);
            }
        }
        if max_lines > 0 {
            rec(&self.root, 0, max_lines, &mut lines);
        }
        lines
    }

    /// 把已确认的目录树计划转为 MindMap（只读计划，不访问磁盘）。
    pub fn to_mind_map(&self, fallback_title: &str) -> Result<MindMap> {
        let root_text =
            if self.root.name.trim().is_empty() || invalid_xml_char(&self.root.name).is_some() {
                if fallback_title.trim().is_empty() || invalid_xml_char(fallback_title).is_some() {
                    "目录树"
                } else {
                    fallback_title
                }
            } else {
                &self.root.name
            };
        let root = build_dir_node(&self.root, root_text, true)?;
        let mut map = MindMap::from_root(root, crate::mm::DEFAULT_VERSION);
        reassign_sequential_ids(&mut map);
        Ok(map)
    }
}

/// 递归把目录树计划转为 Node；只应包含扫描器已验证过的名称。
fn build_dir_node(item: &DirTreeNode, text: &str, is_root: bool) -> Result<Node> {
    let label = if is_root {
        text.to_string()
    } else {
        item.name.clone()
    };
    if let Some(c) = invalid_xml_char(&label) {
        bail!(
            "目录/文件名含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
            c as u32
        );
    }
    let mut node = Node::new(0, label);
    for child in &item.children {
        node.children.push(build_dir_node(child, "", false)?);
    }
    Ok(node)
}

// ---------------------------------------------------------------------------
// T54 XMind 导入（只读；支持版本/字段与未支持内容报告）
// ---------------------------------------------------------------------------
//
// 支持范围（不承诺完整兼容；未支持的已知内容会在 `XmindImportReport` 中逐项计数）：
// 1) XMind 8 / XMind 2013 等旧格式：ZIP 内 `content.xml`（xmap-content 2.0）。
//    映射：`sheet`（多画布）、`topic` 的 `title`、`children/topics type="attached"`
//    的层级、`notes/plain` 备注（无 plain 时取 html 的纯文字）、`topic/@href`。
//    报告：detached/summary/callout 等其他 topics 类型、labels、markers、theme、
//    relationships、boundaries、extensions、备注富文本格式等。
// 2) XMind Zen / XMind 2020–2024 等 JSON 格式：ZIP 内 `content.json`（画布数组；
//    也容忍被对象包裹的 `{"sheets": [...]}`）。映射：`sheet.title`、
//    `rootTopic`、`children.attached` 层级、`title`、`href`、`notes.plain.content`
//    （无 plain 时回退 `realHTML`/`html` 的纯文字）。报告：`children.detached`、
//    `summary`、`callout`、`labels`、`markers`、`image`、`task`、`extensions`、
//    `theme`、`relationships` 等未映射内容。
// 3) 同时存在 content.json 与 content.xml 时优先 content.json，并在报告 warnings 中说明。
// 4) ZIP 容器：仅支持 stored(0) / deflate(8)，不支持加密、ZIP64、分卷或其他压缩方法；
//    只读取 content.json 或 content.xml 一个条目，不读取/不写回 resources 等条目。
//    解压输出上限 64 MiB、ZIP 条目上限 4096、CRC32/长度校验；原文件只读（API 只接收
//    字节切片，不提供任何写回路径）。
// 5) 多画布：`xmind_list_sheets` 返回每个画布标题、可导入主题数与格式；
//    `from_xmind_sheet(bytes, index, fallback_title)` 导入指定画布并返回导图与报告。
//    画布序号从 0 开始。未映射：样式/主题配色字体、布局（structureClass）、浮动主题、
//    概要、标注、关系线、边界、标签、标记、图片、附件、任务、评论、公式、富文本样式。
// 6) 编码：content.json/xml 按 UTF-8 解码（允许开头 BOM）；失败报错。
// 7) 根节点标题为空时依次回退 fallback_title、画布标题、“未命名主题”；备注只写入
//    node.note（纯文本），不写 note_html/rich_html，不写入 file_id。

/// XMind 内嵌内容格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XmindFormat {
    /// XMind Zen / 2020+：`content.json`。
    ContentJson,
    /// XMind 8 / 更早：`content.xml`。
    ContentXml,
}

impl XmindFormat {
    /// 对话框/报告中的格式显示名。
    pub fn label(self) -> &'static str {
        match self {
            XmindFormat::ContentJson => "XMind Zen/2020+（content.json）",
            XmindFormat::ContentXml => "XMind 8 及更早（content.xml）",
        }
    }
}

/// XMind 画布（sheet）简要信息，用于多画布选择。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmindSheetInfo {
    /// 画布序号（0 基，与 `from_xmind_sheet` 的 `sheet_index` 一致）。
    pub index: usize,
    /// 画布标题（缺失时回退“画布 N”）。
    pub title: String,
    /// 该画布可导入的 attached 主题总数（含根主题；不含被跳过的浮动/概要/标注主题）。
    pub topic_count: usize,
    pub format: XmindFormat,
}

/// XMind 导入结果与未支持内容报告。
#[derive(Clone, Debug)]
pub struct XmindImport {
    pub map: MindMap,
    pub report: XmindImportReport,
}

/// 未支持内容报告（仅统计选中的画布与该文件内嵌资源）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmindImportReport {
    pub format: XmindFormat,
    pub sheet_title: String,
    pub sheet_count: usize,
    pub node_count: usize,
    /// 未映射内容：显示名与数量（如“浮动主题（detached）”“主题标签（labels）”）。
    pub unsupported: Vec<(String, usize)>,
    pub warnings: Vec<String>,
}

impl XmindImportReport {
    /// 供 UI 展示的一行/多行摘要；没有已知未支持内容时也明确说明“不保证完整兼容”。
    pub fn unsupported_summary(&self) -> String {
        if self.unsupported.is_empty() {
            "未发现已知未支持内容（仍不保证与 XMind 完全兼容）".to_string()
        } else {
            self.unsupported
                .iter()
                .map(|(label, count)| format!("{label}：{count}"))
                .collect::<Vec<_>>()
                .join("；")
        }
    }
}

/// XMind 内容条目解压上限。
const MAX_XMIND_CONTENT_BYTES: usize = 64 * 1024 * 1024;
/// ZIP 中央目录条目数上限。
const MAX_XMIND_ZIP_ENTRIES: usize = 4096;

/// 列出 XMind 文件中的画布（只读解析；不修改文件）。
pub fn xmind_list_sheets(bytes: &[u8]) -> Result<Vec<XmindSheetInfo>> {
    let parsed = parse_xmind(bytes)?;
    Ok(parsed
        .sheets
        .iter()
        .enumerate()
        .map(|(index, sheet)| XmindSheetInfo {
            index,
            title: sheet.title.clone(),
            topic_count: count_topic_nodes(&sheet.root),
            format: parsed.format,
        })
        .collect())
}

/// 导入 XMind 指定画布（序号从 0 开始），返回导图与未支持内容报告。
pub fn from_xmind_sheet(
    bytes: &[u8],
    sheet_index: usize,
    fallback_title: &str,
) -> Result<XmindImport> {
    let parsed = parse_xmind(bytes)?;
    let sheet = parsed.sheets.get(sheet_index).ok_or_else(|| {
        anyhow!(
            "画布序号 {sheet_index} 超出范围（共 {} 个画布，序号从 0 开始）",
            parsed.sheets.len()
        )
    })?;
    let root_fallback = if !fallback_title.trim().is_empty() {
        fallback_title
    } else if !sheet.title.trim().is_empty() {
        sheet.title.as_str()
    } else {
        "未命名主题"
    };
    let root = topic_to_node(&sheet.root, 1, true, root_fallback)?;
    let mut map = MindMap::from_root(root, crate::mm::DEFAULT_VERSION);
    reassign_sequential_ids(&mut map);
    let mut unsupported = sheet.unsupported.clone();
    if parsed.resource_entries > 0 {
        add_unsupported(
            &mut unsupported,
            "ZIP 内嵌图片/资源条目（resources/ 等）",
            parsed.resource_entries,
        );
    }
    let report = XmindImportReport {
        format: parsed.format,
        sheet_title: sheet.title.clone(),
        sheet_count: parsed.sheets.len(),
        node_count: map.total_nodes(),
        unsupported,
        warnings: parsed.warnings.clone(),
    };
    Ok(XmindImport { map, report })
}

/// 解析后的 XMind 文档。
struct ParsedXmind {
    format: XmindFormat,
    sheets: Vec<ParsedSheet>,
    resource_entries: usize,
    warnings: Vec<String>,
}

struct ParsedSheet {
    title: String,
    root: TopicNode,
    unsupported: Vec<(String, usize)>,
}

/// XMind 主题的中间表示（只保留映射到 MindMap 的字段）。
#[derive(Clone, Debug)]
struct TopicNode {
    title: String,
    link: Option<String>,
    note: Option<String>,
    children: Vec<TopicNode>,
}

/// 读取 ZIP 中央目录、选择内容条目并解析 XMind。
fn parse_xmind(bytes: &[u8]) -> Result<ParsedXmind> {
    let entries = read_zip_directory(bytes)?;
    let json_idx = entries
        .iter()
        .position(|e| entry_matches(&e.name, "content.json"));
    let xml_idx = entries
        .iter()
        .position(|e| entry_matches(&e.name, "content.xml"));
    let (format, content_idx) = match (json_idx, xml_idx) {
        (Some(i), _) => (XmindFormat::ContentJson, i),
        (None, Some(i)) => (XmindFormat::ContentXml, i),
        (None, None) => bail!(
            "不是受支持的 XMind 文件：ZIP 内缺少 content.json（XMind Zen/2020+）或 content.xml（XMind 8）"
        ),
    };
    let mut warnings = Vec::new();
    if json_idx.is_some() && xml_idx.is_some() {
        warnings
            .push("ZIP 同时包含 content.json 与 content.xml，已优先使用 content.json".to_string());
    }
    let resource_entries = entries
        .iter()
        .filter(|e| is_resource_entry(&e.name))
        .count();
    let content = read_zip_entry(bytes, &entries[content_idx])?;
    let content = content.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&content);
    let text = std::str::from_utf8(content).map_err(|_| {
        anyhow!(
            "XMind {} 不是有效的 UTF-8 文本",
            match format {
                XmindFormat::ContentJson => "content.json",
                XmindFormat::ContentXml => "content.xml",
            }
        )
    })?;
    let sheets = match format {
        XmindFormat::ContentJson => parse_xmind_json(text)?,
        XmindFormat::ContentXml => parse_xmind_xml(text)?,
    };
    if sheets.is_empty() {
        bail!("XMind 文件中没有画布（sheet）");
    }
    Ok(ParsedXmind {
        format,
        sheets,
        resource_entries,
        warnings,
    })
}

fn add_unsupported(list: &mut Vec<(String, usize)>, label: &str, count: usize) {
    if count == 0 {
        return;
    }
    if let Some((_, existing)) = list.iter_mut().find(|(name, _)| name == label) {
        *existing += count;
    } else {
        list.push((label.to_string(), count));
    }
}

fn count_topic_nodes(topic: &TopicNode) -> usize {
    1 + topic.children.iter().map(count_topic_nodes).sum::<usize>()
}

/// 将中间主题树转为 Node（根标题为空时用 fallback；检查 XML 非法控制字符与深度）。
fn topic_to_node(
    topic: &TopicNode,
    depth: usize,
    is_root: bool,
    fallback_title: &str,
) -> Result<Node> {
    if depth > MAX_IMPORT_DEPTH {
        bail!("XMind 主题层级超过上限 {MAX_IMPORT_DEPTH} 层，无法导入");
    }
    let text = if is_root && topic.title.trim().is_empty() {
        fallback_title.to_string()
    } else {
        topic.title.clone()
    };
    if let Some(c) = invalid_xml_char(&text) {
        bail!(
            "XMind 主题标题含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
            c as u32
        );
    }
    if let Some(note) = &topic.note {
        if let Some(c) = invalid_xml_char(note) {
            bail!(
                "XMind 备注含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
                c as u32
            );
        }
    }
    if let Some(link) = &topic.link {
        if let Some(c) = invalid_xml_char(link) {
            bail!(
                "XMind 链接含有 XML 1.0 不允许的控制字符 U+{:04X}，无法保存为 .mm",
                c as u32
            );
        }
    }
    let mut node = Node::new(0, text);
    node.link = topic.link.clone();
    node.note = topic.note.clone();
    for child in &topic.children {
        node.children
            .push(topic_to_node(child, depth + 1, false, fallback_title)?);
    }
    Ok(node)
}

/// 处理 href：外部链接映射到节点；`xmind:#` 内部主题链接不映射并计入报告。
fn classify_xmind_href(
    href: Option<String>,
    unsupported: &mut Vec<(String, usize)>,
) -> Option<String> {
    let href = href?;
    let href = href.trim();
    if href.is_empty() {
        return None;
    }
    if href.starts_with("xmind:#") {
        add_unsupported(unsupported, "内部主题链接（xmind:#…）", 1);
        return None;
    }
    Some(href.to_string())
}

// ---- XMind JSON (content.json) ---------------------------------------------

fn parse_xmind_json(text: &str) -> Result<Vec<ParsedSheet>> {
    let value: Value = serde_json::from_str(text).map_err(|e| {
        anyhow!(
            "XMind content.json 解析失败（第 {} 行第 {} 列）：{e}",
            e.line(),
            e.column()
        )
    })?;
    let sheet_values = match value {
        Value::Array(arr) => arr,
        Value::Object(mut map) => match map.remove("sheets") {
            Some(Value::Array(arr)) => arr,
            _ => bail!("XMind content.json 顶层应为画布数组（或包含 sheets 数组的对象）"),
        },
        _ => bail!("XMind content.json 顶层应为画布数组"),
    };
    if sheet_values.is_empty() {
        bail!("XMind 文件中没有画布（sheet）");
    }
    let mut sheets = Vec::with_capacity(sheet_values.len());
    for (i, sheet_value) in sheet_values.iter().enumerate() {
        let sheet_obj = sheet_value
            .as_object()
            .ok_or_else(|| anyhow!("XMind 第 {} 个画布不是 JSON 对象", i + 1))?;
        let mut unsupported = Vec::new();
        let title = json_sheet_title(sheet_obj, i, &mut unsupported);
        for (key, val) in sheet_obj {
            if val.is_null() {
                continue;
            }
            match key.as_str() {
                "id" | "class" | "title" | "rootTopic" | "topicPositioning" | "structureClass" => {}
                "theme" => add_unsupported(&mut unsupported, "画布主题样式（颜色/字体/布局）", 1),
                "relationships" => {
                    add_unsupported(&mut unsupported, "画布关系线", array_len(val).max(1));
                }
                "extensions" => {
                    add_unsupported(
                        &mut unsupported,
                        "画布扩展字段（extensions）",
                        array_len(val).max(1),
                    );
                }
                other => add_unsupported(&mut unsupported, &format!("未识别字段 {other}"), 1),
            }
        }
        let root_value = sheet_obj
            .get("rootTopic")
            .ok_or_else(|| anyhow!("XMind 画布「{title}」缺少 rootTopic"))?;
        let root = json_topic(root_value, &mut unsupported, 1)
            .with_context(|| format!("解析 XMind 画布「{title}」失败"))?;
        sheets.push(ParsedSheet {
            title,
            root,
            unsupported,
        });
    }
    Ok(sheets)
}

fn json_sheet_title(
    sheet_obj: &Map<String, Value>,
    index: usize,
    unsupported: &mut Vec<(String, usize)>,
) -> String {
    match sheet_obj.get("title") {
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
        Some(Value::String(_)) | None | Some(Value::Null) => format!("画布 {}", index + 1),
        Some(_) => {
            add_unsupported(unsupported, "非字符串的画布标题已忽略", 1);
            format!("画布 {}", index + 1)
        }
    }
}

fn array_len(value: &Value) -> usize {
    match value {
        Value::Array(arr) => arr.len(),
        Value::Null => 0,
        _ => 1,
    }
}

/// 统计任意 JSON 主题树（用于 detached/summary/callout 等未支持分组）的主题数。
fn count_json_topic_tree(value: &Value) -> usize {
    match value {
        Value::Array(arr) => arr.iter().map(count_json_topic_tree).sum(),
        Value::Object(obj) => {
            1 + obj
                .get("children")
                .map(|children| match children {
                    Value::Object(groups) => {
                        groups.values().map(count_json_topic_tree).sum::<usize>()
                    }
                    _ => 0,
                })
                .unwrap_or(0)
        }
        _ => 0,
    }
}

fn json_topic(
    value: &Value,
    unsupported: &mut Vec<(String, usize)>,
    depth: usize,
) -> Result<TopicNode> {
    if depth > MAX_IMPORT_DEPTH {
        bail!("XMind 主题层级超过上限 {MAX_IMPORT_DEPTH} 层，无法导入");
    }
    let obj = value
        .as_object()
        .ok_or_else(|| anyhow!("主题节点不是 JSON 对象"))?;
    let title = match obj.get("title") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(_) => {
            add_unsupported(unsupported, "非字符串的主题标题已忽略", 1);
            String::new()
        }
    };
    let href = match obj.get("href") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Null) | None => None,
        Some(_) => {
            add_unsupported(unsupported, "非字符串的 href 已忽略", 1);
            None
        }
    };
    let link = classify_xmind_href(href, unsupported);
    let note = obj
        .get("notes")
        .and_then(|n| json_extract_note(n, unsupported));
    let mut children = Vec::new();
    if let Some(children_value) = obj.get("children") {
        if let Some(groups) = children_value.as_object() {
            for (kind, group) in groups {
                match kind.as_str() {
                    "attached" => {
                        let Some(arr) = group.as_array() else {
                            add_unsupported(unsupported, "attached 子主题不是数组已忽略", 1);
                            continue;
                        };
                        for child in arr {
                            children.push(json_topic(child, unsupported, depth + 1)?);
                        }
                    }
                    "detached" => add_unsupported(
                        unsupported,
                        "浮动主题（detached）",
                        count_json_topic_tree(group),
                    ),
                    "summary" => add_unsupported(
                        unsupported,
                        "概要主题（summary）",
                        count_json_topic_tree(group),
                    ),
                    "callout" => add_unsupported(
                        unsupported,
                        "标注主题（callout）",
                        count_json_topic_tree(group),
                    ),
                    other => add_unsupported(
                        unsupported,
                        &format!("未识别的子主题分组 {other}"),
                        count_json_topic_tree(group),
                    ),
                }
            }
        } else if !children_value.is_null() {
            add_unsupported(unsupported, "未识别的 children 结构", 1);
        }
    }
    for (key, val) in obj {
        if val.is_null() {
            continue;
        }
        match key.as_str() {
            "id" | "class" | "title" | "children" | "notes" | "href" | "structureClass" => {}
            "labels" => add_unsupported(unsupported, "主题标签（labels）", array_len(val).max(1)),
            "markers" => add_unsupported(unsupported, "主题标记（markers）", array_len(val).max(1)),
            "image" => add_unsupported(unsupported, "主题图片（image）", 1),
            "task" => add_unsupported(unsupported, "任务信息（task）", 1),
            "extensions" => {
                add_unsupported(unsupported, "主题扩展（extensions）", array_len(val).max(1))
            }
            "style" | "properties" => {
                add_unsupported(unsupported, "主题样式（style/properties）", 1)
            }
            other => add_unsupported(unsupported, &format!("未识别字段 {other}"), 1),
        }
    }
    Ok(TopicNode {
        title,
        link,
        note,
        children,
    })
}

/// 从 JSON `notes` 中提取纯文本备注；富文本格式存在时只保留文字并计入报告。
fn json_extract_note(value: &Value, unsupported: &mut Vec<(String, usize)>) -> Option<String> {
    let Value::Object(obj) = value else {
        if let Some(s) = value.as_str() {
            return normalize_note(s);
        }
        if !value.is_null() {
            add_unsupported(unsupported, "未识别的备注结构", 1);
        }
        return None;
    };
    let mut plain: Option<&str> = None;
    if let Some(p) = obj.get("plain") {
        plain = p
            .as_str()
            .or_else(|| p.get("content").and_then(Value::as_str));
    }
    let mut rich: Option<&str> = None;
    for key in ["realHTML", "html"] {
        if let Some(v) = obj.get(key) {
            if let Some(s) = v
                .as_str()
                .or_else(|| v.get("content").and_then(Value::as_str))
            {
                if rich.is_none() || !s.trim().is_empty() {
                    rich = Some(s);
                }
            }
        }
    }
    if obj.contains_key("realHTML") || obj.contains_key("html") {
        add_unsupported(unsupported, "备注富文本格式（仅保留纯文本）", 1);
    }
    for (key, val) in obj {
        if matches!(key.as_str(), "plain" | "realHTML" | "html") || val.is_null() {
            continue;
        }
        add_unsupported(unsupported, &format!("备注未识别字段 {key}"), 1);
    }
    let content = match plain {
        Some(p) if !p.trim().is_empty() => p.to_string(),
        _ => strip_html_to_text(rich?),
    };
    normalize_note(&content)
}

// ---- XMind 8 XML (content.xml) ---------------------------------------------

/// 极简 XML DOM（只用于解析 XMind 8 的 content.xml）。
#[derive(Debug, Default)]
struct XmlNode {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<XmlNode>,
    text: String,
}

fn xml_attr<'a>(node: &'a XmlNode, name: &str) -> Option<&'a str> {
    node.attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn parse_xml_dom(text: &str) -> Result<XmlNode> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;
    loop {
        match reader
            .read_event()
            .context("解析 XMind content.xml 失败（XML 不合法或已损坏）")?
        {
            Event::Start(e) => stack.push(xml_node_from_start(&e)),
            Event::Empty(e) => {
                let node = xml_node_from_start(&e);
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else if root.is_none() {
                    root = Some(node);
                }
            }
            Event::Text(t) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&t.unescape().unwrap_or_default());
                }
            }
            Event::CData(t) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&String::from_utf8_lossy(&t));
                }
            }
            Event::End(_) => {
                if let Some(node) = stack.pop() {
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    } else if root.is_none() {
                        root = Some(node);
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    root.ok_or_else(|| anyhow!("XMind content.xml 为空或没有根元素"))
}

fn xml_node_from_start(e: &BytesStart) -> XmlNode {
    let name = local_name_lower(e.name().as_ref());
    let mut attrs = Vec::new();
    for a in e.attributes().flatten() {
        let key = local_name_lower(a.key.as_ref());
        let value = a
            .unescape_value()
            .map(|v| v.into_owned())
            .unwrap_or_default();
        attrs.push((key, value));
    }
    XmlNode {
        name,
        attrs,
        children: Vec::new(),
        text: String::new(),
    }
}

/// 迭代收集一个 XML 子树内的文字，非空文字块之间用换行分隔。
fn xml_collect_text(node: &XmlNode) -> String {
    let mut out = String::new();
    let mut stack: Vec<&XmlNode> = vec![node];
    while let Some(current) = stack.pop() {
        if !current.text.is_empty() {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&current.text);
        }
        for child in current.children.iter().rev() {
            stack.push(child);
        }
    }
    out
}

fn count_xml_descendants(node: &XmlNode, names: &[&str]) -> usize {
    let mut count = 0usize;
    let mut stack: Vec<&XmlNode> = node.children.iter().collect();
    while let Some(current) = stack.pop() {
        if names.contains(&current.name.as_str()) {
            count += 1;
        }
        stack.extend(current.children.iter());
    }
    count
}

fn parse_xmind_xml(text: &str) -> Result<Vec<ParsedSheet>> {
    let root = parse_xml_dom(text)?;
    if root.name != "xmap-content" {
        bail!(
            "不是受支持的 XMind content.xml（根元素应为 xmap-content，实际为 {}）",
            root.name
        );
    }
    let sheet_nodes: Vec<&XmlNode> = root
        .children
        .iter()
        .filter(|child| child.name == "sheet")
        .collect();
    if sheet_nodes.is_empty() {
        bail!("XMind content.xml 中没有画布（sheet）");
    }
    let mut sheets = Vec::with_capacity(sheet_nodes.len());
    for (i, sheet_node) in sheet_nodes.iter().enumerate() {
        let mut unsupported = Vec::new();
        let mut title = String::new();
        let mut root_topic: Option<&XmlNode> = None;
        for child in &sheet_node.children {
            match child.name.as_str() {
                "title" => {
                    let t = xml_collect_text(child);
                    let t = t.trim();
                    if !t.is_empty() {
                        title = t.to_string();
                    }
                }
                "topic" => {
                    if root_topic.is_none() {
                        root_topic = Some(child);
                    } else {
                        add_unsupported(&mut unsupported, "画布中的额外根主题", 1);
                    }
                }
                "relationships" => add_unsupported(
                    &mut unsupported,
                    "画布关系线（relationships）",
                    count_xml_descendants(child, &["relationship"]).max(1),
                ),
                "boundaries" => add_unsupported(
                    &mut unsupported,
                    "画布边界（boundaries）",
                    count_xml_descendants(child, &["boundary"]).max(1),
                ),
                "summaries" => add_unsupported(
                    &mut unsupported,
                    "画布概要（summaries）",
                    count_xml_descendants(child, &["summary"]).max(1),
                ),
                "extensions" => add_unsupported(&mut unsupported, "画布扩展字段（extensions）", 1),
                other => add_unsupported(&mut unsupported, &format!("未识别元素 {other}"), 1),
            }
        }
        if xml_attr(sheet_node, "theme").is_some_and(|t| !t.trim().is_empty()) {
            add_unsupported(&mut unsupported, "画布主题样式（颜色/字体/布局）", 1);
        }
        if title.is_empty() {
            title = format!("画布 {}", i + 1);
        }
        let root_topic =
            root_topic.ok_or_else(|| anyhow!("XMind 画布「{title}」缺少根 <topic>"))?;
        let root = xml_parse_topic(root_topic, &mut unsupported, 1)
            .with_context(|| format!("解析 XMind 画布「{title}」失败"))?;
        sheets.push(ParsedSheet {
            title,
            root,
            unsupported,
        });
    }
    Ok(sheets)
}

fn xml_parse_topic(
    node: &XmlNode,
    unsupported: &mut Vec<(String, usize)>,
    depth: usize,
) -> Result<TopicNode> {
    if depth > MAX_IMPORT_DEPTH {
        bail!("XMind 主题层级超过上限 {MAX_IMPORT_DEPTH} 层，无法导入");
    }
    let title = node
        .children
        .iter()
        .find(|child| child.name == "title")
        .map(xml_collect_text)
        .unwrap_or_default()
        .trim()
        .to_string();
    let href = xml_attr(node, "href").map(|s| s.to_string());
    let link = classify_xmind_href(href, unsupported);
    let note = node
        .children
        .iter()
        .find(|child| child.name == "notes")
        .and_then(|notes| xml_extract_note(notes, unsupported));
    let mut children = Vec::new();
    for child in &node.children {
        match child.name.as_str() {
            "title" | "notes" | "position" => {}
            "children" => {
                for groups in &child.children {
                    if groups.name != "topics" {
                        add_unsupported(
                            unsupported,
                            &format!("未识别子主题容器 {}", groups.name),
                            1,
                        );
                        continue;
                    }
                    let kind = xml_attr(groups, "type").unwrap_or("attached");
                    if kind == "attached" {
                        for topic in &groups.children {
                            if topic.name == "topic" {
                                children.push(xml_parse_topic(topic, unsupported, depth + 1)?);
                            }
                        }
                    } else {
                        let label = match kind {
                            "detached" => "浮动主题（detached）",
                            "summary" => "概要主题（summary）",
                            "callout" => "标注主题（callout）",
                            other => {
                                add_unsupported(
                                    unsupported,
                                    &format!("未识别的子主题类型 {other}"),
                                    count_xml_descendants(groups, &["topic"]),
                                );
                                continue;
                            }
                        };
                        add_unsupported(
                            unsupported,
                            label,
                            count_xml_descendants(groups, &["topic"]),
                        );
                    }
                }
            }
            "labels" => add_unsupported(
                unsupported,
                "主题标签（labels）",
                count_xml_descendants(child, &["label"]).max(1),
            ),
            "markers" => add_unsupported(
                unsupported,
                "主题标记（markers）",
                count_xml_descendants(child, &["marker-ref", "marker"]).max(1),
            ),
            "extensions" => add_unsupported(unsupported, "主题扩展（extensions）", 1),
            "style" => add_unsupported(unsupported, "主题样式（style）", 1),
            other => add_unsupported(unsupported, &format!("未识别元素 {other}"), 1),
        }
    }
    Ok(TopicNode {
        title,
        link,
        note,
        children,
    })
}

fn xml_extract_note(notes: &XmlNode, unsupported: &mut Vec<(String, usize)>) -> Option<String> {
    let mut plain = String::new();
    let mut html_text = String::new();
    let mut has_html = false;
    for child in &notes.children {
        match child.name.as_str() {
            "plain" => {
                let t = xml_collect_text(child);
                if !t.trim().is_empty() {
                    plain = t;
                }
            }
            "html" => {
                has_html = true;
                let t = xml_collect_text(child);
                if !t.trim().is_empty() && html_text.trim().is_empty() {
                    html_text = t;
                }
            }
            "extensions" => add_unsupported(unsupported, "备注扩展字段", 1),
            other => add_unsupported(unsupported, &format!("备注未识别元素 {other}"), 1),
        }
    }
    if has_html {
        add_unsupported(unsupported, "备注富文本格式（仅保留纯文本）", 1);
    }
    let content = if !plain.trim().is_empty() {
        plain
    } else if has_html {
        html_text
    } else {
        return None;
    };
    normalize_note(&content)
}

/// 把 HTML 片段粗略转为纯文本（用于 XMind 备注 realHTML/html 回退）；
/// 跳过 script/style/head，块级标签转为换行，合并多余空白。
fn strip_html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    while i < html.len() {
        let Some(rel) = html[i..].find('<') else {
            out.push_str(&decode_html_entities(&html[i..]));
            break;
        };
        let lt = i + rel;
        out.push_str(&decode_html_entities(&html[i..lt]));
        let Some(gt_rel) = html[lt..].find('>') else {
            break;
        };
        let raw_tag = &html[lt + 1..lt + gt_rel];
        let trimmed = raw_tag.trim();
        let closing = trimmed.starts_with('/');
        let tag = trimmed
            .trim_start_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/')
            .to_ascii_lowercase();
        if !closing && matches!(tag.as_str(), "script" | "style" | "head") {
            let close = format!("</{tag}");
            let lower_rest = html[lt + gt_rel + 1..].to_ascii_lowercase();
            if let Some(pos) = lower_rest.find(&close) {
                let after = lt + gt_rel + 1 + pos;
                if let Some(end_rel) = html[after..].find('>') {
                    i = after + end_rel + 1;
                    continue;
                }
            }
            break;
        }
        if matches!(
            tag.as_str(),
            "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        ) && !out.is_empty()
            && !out.ends_with('\n')
        {
            out.push('\n');
        }
        i = lt + gt_rel + 1;
    }
    out.split('\n')
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

// ---- ZIP 容器与 DEFLATE 解压（无新增依赖的自包含实现） ----------------------

#[derive(Debug)]
struct ZipEntry {
    name: String,
    method: u16,
    flags: u16,
    crc32: u32,
    compressed_size: u64,
    uncompressed_size: u64,
    local_header_offset: u64,
}

fn read_u16_le(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32_le(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// 解析 ZIP 结束记录与中央目录（不支持 ZIP64/分卷/加密）。
fn read_zip_directory(data: &[u8]) -> Result<Vec<ZipEntry>> {
    if data.len() < 22 {
        bail!("不是有效的 ZIP/XMind 文件（文件过短）");
    }
    let min_start = data.len().saturating_sub(22 + 0xFFFF);
    let mut eocd = None;
    let mut pos = data.len() - 22;
    loop {
        if data[pos..pos + 4] == [0x50, 0x4b, 0x05, 0x06] {
            let comment_len = read_u16_le(data, pos + 20).unwrap_or(0) as usize;
            if pos + 22 + comment_len <= data.len() {
                eocd = Some(pos);
                break;
            }
        }
        if pos == min_start {
            break;
        }
        pos -= 1;
    }
    let eocd = eocd.ok_or_else(|| anyhow!("不是有效的 ZIP/XMind 文件（找不到 ZIP 结束记录）"))?;
    let disk = read_u16_le(data, eocd + 4).ok_or_else(|| anyhow!("ZIP 结束记录损坏"))?;
    let cd_disk = read_u16_le(data, eocd + 6).ok_or_else(|| anyhow!("ZIP 结束记录损坏"))?;
    let entries_on_disk = read_u16_le(data, eocd + 8).ok_or_else(|| anyhow!("ZIP 结束记录损坏"))?;
    let total_entries = read_u16_le(data, eocd + 10).ok_or_else(|| anyhow!("ZIP 结束记录损坏"))?;
    let cd_size = read_u32_le(data, eocd + 12).ok_or_else(|| anyhow!("ZIP 结束记录损坏"))? as usize;
    let cd_offset =
        read_u32_le(data, eocd + 16).ok_or_else(|| anyhow!("ZIP 结束记录损坏"))? as usize;
    if disk != 0 || cd_disk != 0 || entries_on_disk != total_entries {
        bail!("不支持分卷 ZIP（XMind 文件）");
    }
    if total_entries == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
        bail!("不支持 ZIP64 格式的 XMind 文件");
    }
    let entry_count = total_entries as usize;
    if entry_count > MAX_XMIND_ZIP_ENTRIES {
        bail!("ZIP 条目数过多（{entry_count}，上限 {MAX_XMIND_ZIP_ENTRIES}）");
    }
    let cd_end = cd_offset
        .checked_add(cd_size)
        .filter(|&end| end <= data.len())
        .ok_or_else(|| anyhow!("ZIP 中央目录超出文件范围"))?;
    let mut entries = Vec::with_capacity(entry_count);
    let mut pos = cd_offset;
    for _ in 0..entry_count {
        if pos.checked_add(46).is_none_or(|end| end > cd_end) {
            bail!("ZIP 中央目录损坏（条目头越界）");
        }
        if data[pos..pos + 4] != [0x50, 0x4b, 0x01, 0x02] {
            bail!("ZIP 中央目录损坏（条目标记错误）");
        }
        // 不依赖上方“条目头 46 字节已完整”的隐式假设：每个字段都显式判缺，
        // 即使将来调整边界检查，截断输入也只会得到错误而不会 panic。
        let flags = read_u16_le(data, pos + 8)
            .ok_or_else(|| anyhow!("ZIP 中央目录损坏（条目字段缺失：flags）"))?;
        let method = read_u16_le(data, pos + 10)
            .ok_or_else(|| anyhow!("ZIP 中央目录损坏（条目字段缺失：method）"))?;
        let crc = read_u32_le(data, pos + 16)
            .ok_or_else(|| anyhow!("ZIP 中央目录损坏（条目字段缺失：CRC32）"))?;
        let compressed = read_u32_le(data, pos + 20)
            .ok_or_else(|| anyhow!("ZIP 中央目录损坏（条目字段缺失：压缩大小）"))?;
        let uncompressed = read_u32_le(data, pos + 24)
            .ok_or_else(|| anyhow!("ZIP 中央目录损坏（条目字段缺失：原始大小）"))?;
        let name_len = read_u16_le(data, pos + 28)
            .ok_or_else(|| anyhow!("ZIP 中央目录损坏（条目字段缺失：文件名长度）"))?
            as usize;
        let extra_len = read_u16_le(data, pos + 30)
            .ok_or_else(|| anyhow!("ZIP 中央目录损坏（条目字段缺失：扩展字段长度）"))?
            as usize;
        let comment_len = read_u16_le(data, pos + 32)
            .ok_or_else(|| anyhow!("ZIP 中央目录损坏（条目字段缺失：注释长度）"))?
            as usize;
        let local_offset = read_u32_le(data, pos + 42)
            .ok_or_else(|| anyhow!("ZIP 中央目录损坏（条目字段缺失：本地文件头偏移）"))?;
        let header_end = pos + 46 + name_len + extra_len + comment_len;
        if header_end > cd_end {
            bail!("ZIP 中央目录损坏（条目长度越界）");
        }
        let name = String::from_utf8_lossy(&data[pos + 46..pos + 46 + name_len]).into_owned();
        if compressed == 0xFFFF_FFFF || uncompressed == 0xFFFF_FFFF || local_offset == 0xFFFF_FFFF {
            bail!("不支持 ZIP64 条目：{name}");
        }
        entries.push(ZipEntry {
            name,
            method,
            flags,
            crc32: crc,
            compressed_size: compressed as u64,
            uncompressed_size: uncompressed as u64,
            local_header_offset: local_offset as u64,
        });
        pos = header_end;
    }
    Ok(entries)
}

fn entry_matches(name: &str, target: &str) -> bool {
    let normalized = name.replace('\\', "/");
    let normalized = normalized.trim_start_matches("./").trim_start_matches('/');
    normalized.eq_ignore_ascii_case(target)
}

fn is_resource_entry(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("resources/") || lower.contains("/resources/") {
        return true;
    }
    const EXTS: &[&str] = &[
        ".png", ".jpg", ".jpeg", ".gif", ".svg", ".webp", ".bmp", ".mp3", ".mp4", ".wav", ".pdf",
    ];
    EXTS.iter().any(|ext| lower.ends_with(ext))
}

/// 读取一个 ZIP 条目（stored 或 deflate），校验声明长度与 CRC32。
fn read_zip_entry(data: &[u8], entry: &ZipEntry) -> Result<Vec<u8>> {
    if entry.flags & 0x0001 != 0 {
        bail!("XMind 文件已加密（ZIP 加密），暂不支持导入加密文件");
    }
    if entry.uncompressed_size as usize > MAX_XMIND_CONTENT_BYTES {
        bail!(
            "XMind 内容条目过大（{} 字节，超过上限 {MAX_XMIND_CONTENT_BYTES} 字节）：{}",
            entry.uncompressed_size,
            entry.name
        );
    }
    if entry.compressed_size as usize > MAX_XMIND_CONTENT_BYTES {
        bail!(
            "XMind 压缩条目过大（{} 字节，超过上限 {MAX_XMIND_CONTENT_BYTES} 字节）：{}",
            entry.compressed_size,
            entry.name
        );
    }
    let offset = entry.local_header_offset as usize;
    if offset.checked_add(30).is_none_or(|end| end > data.len()) {
        bail!("ZIP 本地文件头超出文件范围：{}", entry.name);
    }
    if data[offset..offset + 4] != [0x50, 0x4b, 0x03, 0x04] {
        bail!("ZIP 本地文件头损坏：{}", entry.name);
    }
    let name_len =
        read_u16_le(data, offset + 26).ok_or_else(|| anyhow!("ZIP 本地文件头损坏"))? as usize;
    let extra_len =
        read_u16_le(data, offset + 28).ok_or_else(|| anyhow!("ZIP 本地文件头损坏"))? as usize;
    let data_start = offset
        .checked_add(30)
        .and_then(|v| v.checked_add(name_len))
        .and_then(|v| v.checked_add(extra_len))
        .ok_or_else(|| anyhow!("ZIP 本地文件头长度溢出：{}", entry.name))?;
    let compressed_len = entry.compressed_size as usize;
    let data_end = data_start
        .checked_add(compressed_len)
        .filter(|&end| end <= data.len())
        .ok_or_else(|| anyhow!("ZIP 条目数据超出文件范围：{}", entry.name))?;
    let compressed = &data[data_start..data_end];
    let out = match entry.method {
        0 => {
            if entry.compressed_size != entry.uncompressed_size {
                bail!("ZIP 存储条目声明大小不一致：{}", entry.name);
            }
            compressed.to_vec()
        }
        8 => inflate_raw(
            compressed,
            entry.uncompressed_size as usize,
            MAX_XMIND_CONTENT_BYTES,
        )
        .with_context(|| format!("解压 ZIP 条目失败：{}", entry.name))?,
        other => bail!(
            "不支持的 ZIP 压缩方法 {other}（条目 {}；仅支持 stored/deflate）",
            entry.name
        ),
    };
    if out.len() != entry.uncompressed_size as usize {
        bail!("ZIP 解压长度与声明不一致：{}", entry.name);
    }
    if crc32(&out) != entry.crc32 {
        bail!("ZIP 数据校验失败（CRC32 不匹配）：{}", entry.name);
    }
    Ok(out)
}

/// 标准 CRC-32（IEEE 802.3，多项式 0xEDB88320）。
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

// ---- 自实现 raw DEFLATE 解压（RFC 1951） -----------------------------------

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u64,
    bit_count: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    fn read_bits(&mut self, n: u32) -> Result<u32> {
        while self.bit_count < n {
            let byte = *self
                .data
                .get(self.pos)
                .ok_or_else(|| anyhow!("deflate 数据不完整"))?;
            self.bit_buf |= (byte as u64) << self.bit_count;
            self.pos += 1;
            self.bit_count += 8;
        }
        let mask = if n >= 32 {
            u32::MAX as u64
        } else {
            (1u64 << n) - 1
        };
        let value = (self.bit_buf & mask) as u32;
        self.bit_buf >>= n;
        self.bit_count -= n;
        Ok(value)
    }

    /// 丢弃当前字节剩余的填充位（供 stored 块按字节读取）。
    fn align_to_byte(&mut self) {
        self.bit_buf = 0;
        self.bit_count = 0;
    }

    fn read_raw_byte(&mut self) -> Result<u8> {
        if self.bit_count != 0 {
            bail!("deflate 内部错误：未按字节对齐");
        }
        let byte = *self
            .data
            .get(self.pos)
            .ok_or_else(|| anyhow!("deflate 数据不完整"))?;
        self.pos += 1;
        Ok(byte)
    }

    fn read_raw_u16(&mut self) -> Result<u16> {
        let lo = self.read_raw_byte()? as u16;
        let hi = self.read_raw_byte()? as u16;
        Ok(lo | (hi << 8))
    }

    fn read_raw_slice(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&end| end <= self.data.len())
            .ok_or_else(|| anyhow!("deflate 存储块数据不完整"))?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }
}

/// DEFLATE 规范霍夫曼树：counts[len] 为码长计数，symbols 按码长、符号排序。
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn from_lengths(lengths: &[u8]) -> Result<Self> {
        let mut counts = [0u16; 16];
        for &len in lengths {
            if len > 15 {
                bail!("deflate 霍夫曼码长超过 15");
            }
            if len > 0 {
                counts[len as usize] += 1;
            }
        }
        // 拒绝超额树（left 为负）；允许不完整树（单符号距离树等）。
        let mut left: i32 = 1;
        for &count in counts.iter().skip(1) {
            left <<= 1;
            left -= count as i32;
            if left < 0 {
                bail!("deflate 霍夫曼树码长超额");
            }
        }
        let mut offsets = [0usize; 16];
        let mut total = 0usize;
        for len in 1..=15 {
            offsets[len] = total;
            total += counts[len] as usize;
        }
        let mut next = offsets;
        let mut symbols = vec![0u16; total];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                symbols[next[len as usize]] = sym as u16;
                next[len as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    /// 按 RFC 1951 的 MSB 优先码字逐位解码（与 zlib puff 相同算法）。
    fn decode(&self, reader: &mut BitReader) -> Result<u16> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..=15 {
            code |= reader.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        bail!("deflate 霍夫曼解码失败（非法码字）");
    }
}

fn read_dynamic_trees(reader: &mut BitReader) -> Result<(Huffman, Huffman)> {
    const ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let hlit = reader.read_bits(5)? as usize + 257;
    let hdist = reader.read_bits(5)? as usize + 1;
    let hclen = reader.read_bits(4)? as usize + 4;
    if hlit > 286 || hdist > 30 {
        bail!("deflate 动态头非法（HLIT={hlit}, HDIST={hdist}）");
    }
    let mut code_lengths = [0u8; 19];
    for &index in ORDER.iter().take(hclen) {
        code_lengths[index] = reader.read_bits(3)? as u8;
    }
    let code_tree = Huffman::from_lengths(&code_lengths)?;
    let total = hlit + hdist;
    let mut lengths: Vec<u8> = Vec::with_capacity(total);
    while lengths.len() < total {
        let sym = code_tree.decode(reader)?;
        match sym {
            0..=15 => lengths.push(sym as u8),
            16 => {
                let prev = *lengths
                    .last()
                    .ok_or_else(|| anyhow!("deflate 码长重复缺少前值"))?;
                let repeat = reader.read_bits(2)? as usize + 3;
                if lengths.len() + repeat > total {
                    bail!("deflate 码长重复越过表尾");
                }
                lengths.extend(std::iter::repeat_n(prev, repeat));
            }
            17 => {
                let repeat = reader.read_bits(3)? as usize + 3;
                if lengths.len() + repeat > total {
                    bail!("deflate 零码长重复越过表尾");
                }
                lengths.extend(std::iter::repeat_n(0u8, repeat));
            }
            18 => {
                let repeat = reader.read_bits(7)? as usize + 11;
                if lengths.len() + repeat > total {
                    bail!("deflate 零码长重复越过表尾");
                }
                lengths.extend(std::iter::repeat_n(0u8, repeat));
            }
            _ => bail!("deflate 码长码非法"),
        }
    }
    let lit = Huffman::from_lengths(&lengths[..hlit])?;
    let dist = Huffman::from_lengths(&lengths[hlit..])?;
    Ok((lit, dist))
}

fn inflate_block(
    reader: &mut BitReader,
    lit_tree: &Huffman,
    dist_tree: &Huffman,
    out: &mut Vec<u8>,
    limit: usize,
) -> Result<()> {
    loop {
        let sym = lit_tree.decode(reader)?;
        match sym {
            0..=255 => {
                if out.len() >= limit {
                    bail!("deflate 解压结果超过大小上限 {limit} 字节");
                }
                out.push(sym as u8);
            }
            256 => break,
            257..=285 => {
                let index = (sym - 257) as usize;
                let length =
                    LEN_BASE[index] as usize + reader.read_bits(LEN_EXTRA[index] as u32)? as usize;
                let dist_sym = dist_tree.decode(reader)? as usize;
                if dist_sym >= 30 {
                    bail!("deflate 距离码非法");
                }
                let distance = DIST_BASE[dist_sym] as usize
                    + reader.read_bits(DIST_EXTRA[dist_sym] as u32)? as usize;
                if distance == 0 || distance > out.len() {
                    bail!("deflate 回溯距离超出已解压数据");
                }
                if out.len() + length > limit {
                    bail!("deflate 解压结果超过大小上限 {limit} 字节");
                }
                for _ in 0..length {
                    let byte = out[out.len() - distance];
                    out.push(byte);
                }
            }
            _ => bail!("deflate 字面量/长度码非法"),
        }
    }
    Ok(())
}

/// 解压 raw DEFLATE 流（ZIP 条目内容不带 zlib 头/尾）。
/// `expected_len` 为 ZIP 声明的解压长度，`limit` 为安全上限；长度不符或越界报错。
fn inflate_raw(data: &[u8], expected_len: usize, limit: usize) -> Result<Vec<u8>> {
    if expected_len > limit {
        bail!("deflate 声明解压长度 {expected_len} 超过上限 {limit} 字节");
    }
    let mut reader = BitReader::new(data);
    let mut out: Vec<u8> = Vec::with_capacity(expected_len.min(limit));
    loop {
        let final_block = reader.read_bits(1)?;
        let block_type = reader.read_bits(2)?;
        match block_type {
            0 => {
                reader.align_to_byte();
                let len = reader.read_raw_u16()? as usize;
                let nlen = reader.read_raw_u16()?;
                if len != (!nlen) as usize {
                    bail!("deflate 存储块长度校验失败");
                }
                if out.len() + len > limit {
                    bail!("deflate 解压结果超过大小上限 {limit} 字节");
                }
                let bytes = reader.read_raw_slice(len)?;
                out.extend_from_slice(bytes);
            }
            1 => {
                let mut lit_lengths = [0u8; 288];
                for (i, len) in lit_lengths.iter_mut().enumerate() {
                    *len = match i {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    };
                }
                let lit_tree = Huffman::from_lengths(&lit_lengths)?;
                let dist_tree = Huffman::from_lengths(&[5u8; 32])?;
                inflate_block(&mut reader, &lit_tree, &dist_tree, &mut out, limit)?;
            }
            2 => {
                let (lit_tree, dist_tree) = read_dynamic_trees(&mut reader)?;
                inflate_block(&mut reader, &lit_tree, &dist_tree, &mut out, limit)?;
            }
            _ => bail!("deflate 块类型 3 非法"),
        }
        if final_block == 1 {
            break;
        }
    }
    if out.len() != expected_len {
        bail!(
            "deflate 解压长度与声明不一致（声明 {expected_len}，实际 {}）",
            out.len()
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opml_导入往返完整() {
        let mut orig = MindMap::with_root_text("产品规划");
        let a = orig.add_child(1, "需求", None).unwrap();
        orig.find_mut(a).unwrap().note = Some("核心备注".into());
        orig.find_mut(a).unwrap().link = Some("https://example.com".into());
        orig.add_child(a, "子项A", None);
        orig.add_child(1, "研发", None);

        let opml = crate::export::to_opml(&orig);
        let parsed = from_opml(opml.as_bytes()).unwrap();
        assert_eq!(parsed.root.text, "产品规划");
        assert_eq!(parsed.total_nodes(), 4);
        assert_eq!(parsed.root.children[0].note.as_deref(), Some("核心备注"));
        assert_eq!(
            parsed.root.children[0].link.as_deref(),
            Some("https://example.com")
        );
        assert_eq!(parsed.root.children[0].children[0].text, "子项A");
    }

    #[test]
    fn markdown_导入层级与备注链接() {
        let md = "\
# 系统架构

## 前端
- [界面文档](https://example.com/ui)
  > 这是备注第一行
  > 第二行
  - 画布渲染
- 快捷键

## 后端
1. XML 解析
2. 自动布局
";
        let map = from_markdown(md, "默认");
        assert_eq!(map.root.text, "系统架构");
        assert_eq!(map.root.children.len(), 2);
        let fe = &map.root.children[0];
        assert_eq!(fe.text, "前端");
        assert_eq!(fe.children[0].text, "界面文档");
        assert_eq!(
            fe.children[0].link.as_deref(),
            Some("https://example.com/ui")
        );
        assert_eq!(
            fe.children[0].note.as_deref(),
            Some("这是备注第一行\n第二行")
        );
        assert_eq!(fe.children[0].children[0].text, "画布渲染");
        assert_eq!(map.root.children[1].children.len(), 2);
    }

    #[test]
    fn 剪贴板缩进大纲解析() {
        let clip = "- 阶段一\n  - 调研\n  - 原型\n- 阶段二";
        let nodes = parse_outline_forest(clip);
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].text, "阶段一");
        assert_eq!(nodes[0].children.len(), 2);
        assert_eq!(nodes[1].text, "阶段二");
    }

    // -----------------------------------------------------------------------
    // T53 JSON / CSV 导入测试
    // -----------------------------------------------------------------------

    /// 取出导入错误的可读文本；成功时让测试失败。
    fn t53_err(result: Result<MindMap>) -> String {
        match result {
            Ok(_) => panic!("期望导入失败，但实际导入成功"),
            Err(e) => e.to_string(),
        }
    }

    #[test]
    fn t53_json_正常导入与顺序() {
        let raw = r#"[
  {"id": "root", "parent_id": null, "order": 1, "text": "项目计划", "note": "根备注"},
  {"id": "b", "parent_id": "root", "order": 2, "text": "B"},
  {"id": "a", "parent_id": "root", "order": 1, "text": "A"},
  {"id": "c", "parent_id": "root", "order": 1, "text": "C"},
  {"id": "d", "parent_id": "root", "text": "D"},
  {"id": "e", "parent_id": "a", "order": 0, "text": "A1"}
]"#;
        let map = from_json(raw, "兜底").unwrap();
        assert_eq!(map.root.text, "项目计划");
        assert_eq!(map.root.note.as_deref(), Some("根备注"));
        // a/c 同为 order 1，按输入顺序；b 为 order 2；d 缺省 order 取记录序号 5 排最后。
        assert_eq!(
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A", "C", "B", "D"]
        );
        assert_eq!(map.root.children[0].children[0].text, "A1");
        assert_eq!(map.total_nodes(), 6);
        // 运行期 id 按先序重新编号；外部 ID 不写入 file_id，不产生备注 HTML。
        assert_eq!(map.root.id, 1);
        assert_eq!(map.root.children[0].id, 2);
        assert_eq!(map.root.children[0].children[0].id, 3);
        map.for_each(|n| {
            assert!(n.file_id.is_none());
            assert!(n.note_html.is_none());
            assert!(n.rich_html.is_none());
        });
    }

    #[test]
    fn t53_csv_正常导入与引号换行() {
        // 含 CRLF、字段内换行、转义双引号、空备注与缺省 order。
        let raw = "id,parent_id,order,text,note\r\n\
root,,0,\"项目计划\",\"根备注\"\r\n\
a,root,1,\"第一项\",\"含逗号, 和\"\"引号\"\"\r\n以及换行\"\r\n\
c,root,1,同序第二,\"\"\r\n\
b,root,2,后面,有备注\r\n\
d,root,,无顺序,\r\n";
        let map = from_csv(raw, "兜底").unwrap();
        assert_eq!(map.root.text, "项目计划");
        assert_eq!(map.root.note.as_deref(), Some("根备注"));
        assert_eq!(
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["第一项", "同序第二", "后面", "无顺序"]
        );
        let a = &map.root.children[0];
        assert_eq!(a.note.as_deref(), Some("含逗号, 和\"引号\"\n以及换行"));
        assert!(map.root.children[1].note.is_none());
        assert!(map.root.children[3].note.is_none());
        assert_eq!(map.total_nodes(), 5);
    }

    #[test]
    fn t53_csv_表头顺序大小写与未知列() {
        // 表头乱序、大小写混合；未知列被忽略；可选列可省略。
        let raw = "Note,TEXT,Order,Parent_ID,ID,备注列\n\
备注,标题,1,,根,忽略\n";
        let map = from_csv(raw, "兜底").unwrap();
        assert_eq!(map.root.text, "标题");
        assert_eq!(map.root.note.as_deref(), Some("备注"));
        assert_eq!(map.total_nodes(), 1);

        let minimal = "id,text\na,A\n";
        let map = from_csv(minimal, "兜底").unwrap();
        assert_eq!(map.root.text, "A");
    }

    #[test]
    fn t53_重复id报行号() {
        let raw = r#"[
  {"id": "a", "text": "A"},
  {"id": "b", "parent_id": "a", "text": "B"},
  {"id": "a", "parent_id": "b", "text": "A2"}
]"#;
        let e = t53_err(from_json(raw, "兜底"));
        assert!(e.contains("第 4 行"), "{e}");
        assert!(e.contains("重复"), "{e}");
        assert!(e.contains("\"a\""), "{e}");
        assert!(e.contains("第 2 行"), "{e}");

        // 数字 ID 与字符串 ID 规范化后相同也算重复。
        let raw = r#"[
  {"id": 1, "text": "A"},
  {"id": "1", "parent_id": 1, "text": "B"}
]"#;
        let e = t53_err(from_json(raw, "兜底"));
        assert!(e.contains("第 3 行"), "{e}");
        assert!(e.contains("重复") && e.contains("首次出现在第 2 行"), "{e}");

        // CSV：第 2 行记录的引号备注里有换行，重复行实际在第 5 行，必须按物理行报。
        let raw = "id,parent_id,order,text,note\n\
root,,0,根,\"多行\n备注\"\n\
a,root,1,A,\n\
root,root,2,重,\n";
        let e = t53_err(from_csv(raw, "兜底"));
        assert!(e.contains("第 5 行"), "{e}");
        assert!(
            e.contains("重复的 id \"root\"") && e.contains("第 2 行"),
            "{e}"
        );
    }

    #[test]
    fn t53_缺父与成环报行号() {
        // 缺父：报子节点所在行。
        let missing = r#"[
  {"id": "root", "text": "R"},
  {"id": "orphan", "parent_id": "ghost", "text": "O"}
]"#;
        let e = t53_err(from_json(missing, "兜底"));
        assert!(e.contains("第 3 行"), "{e}");
        assert!(e.contains("\"ghost\"") && e.contains("不存在"), "{e}");

        // 成环：环上每个节点都带源行号。
        let cycle = r#"[
  {"id": "root", "text": "R"},
  {"id": "a", "parent_id": "b", "text": "A"},
  {"id": "b", "parent_id": "a", "text": "B"}
]"#;
        let e = t53_err(from_json(cycle, "兜底"));
        assert!(e.contains("成环"), "{e}");
        assert!(e.contains("第 3 行") && e.contains("第 4 行"), "{e}");
        assert!(e.contains("\"a\"") && e.contains("\"b\""), "{e}");

        // 自引用同样是环。
        let self_cycle = r#"[
  {"id": "root", "text": "R"},
  {"id": "x", "parent_id": "x", "text": "X"}
]"#;
        let e = t53_err(from_json(self_cycle, "兜底"));
        assert!(
            e.contains("成环") && e.contains("第 3 行") && e.contains("\"x\""),
            "{e}"
        );

        // CSV 成环也按物理行报（表头第 1 行，a 第 2 行，b 第 3 行被第二行记录占掉后顺延）。
        let csv_cycle = "id,parent_id,order,text,note\nroot,,0,根,\na,b,1,A,\nb,a,2,B,\n";
        let e = t53_err(from_csv(csv_cycle, "兜底"));
        assert!(e.contains("成环"), "{e}");
        // root 第 2 行、a 第 3 行、b 第 4 行
        assert!(e.contains("第 3 行") && e.contains("第 4 行"), "{e}");
    }

    #[test]
    fn t53_多根与无根报错() {
        let multi = r#"[
  {"id": "a", "text": "A"},
  {"id": "b", "text": "B"}
]"#;
        let e = t53_err(from_json(multi, "兜底"));
        assert!(e.contains("2 个根节点"), "{e}");
        assert!(e.contains("第 2 行") && e.contains("第 3 行"), "{e}");

        let no_root = r#"[
  {"id": "a", "parent_id": "b", "text": "A"},
  {"id": "b", "parent_id": "a", "text": "B"}
]"#;
        let e = t53_err(from_json(no_root, "兜底"));
        assert!(e.contains("没有根节点"), "{e}");
        assert!(e.contains("第 2 行") && e.contains("2 条记录"), "{e}");

        let csv_multi = "id,parent_id,order,text,note\na,,0,A,\nb,,1,B,\n";
        let e = t53_err(from_csv(csv_multi, "兜底"));
        assert!(e.contains("2 个根节点"), "{e}");
        assert!(e.contains("第 2 行") && e.contains("第 3 行"), "{e}");

        let empty = t53_err(from_json("[]", "兜底"));
        assert!(empty.contains("没有节点记录"), "{empty}");
        let header_only = t53_err(from_csv("id,text\n", "兜底"));
        assert!(
            header_only.contains("没有节点记录") && header_only.contains("第 1 行"),
            "{header_only}"
        );
        let empty_csv = t53_err(from_csv("\n\n", "兜底"));
        assert!(empty_csv.contains("缺少表头行"), "{empty_csv}");
    }

    #[test]
    fn t53_非法输入报行号() {
        // JSON 语法错误：serde_json 的行列号应保留；这里第 3 行是记录的右花括号前多余逗号。
        let bad_json =
            "[\n  {\"id\": \"a\", \"text\": \"A\"},\n  {\"id\": \"b\", \"text\": \"B\",}\n]";
        let e = t53_err(from_json(bad_json, "兜底"));
        assert!(e.contains("JSON 解析失败"), "{e}");
        assert!(e.contains("第 3 行"), "{e}");
        assert!(e.contains("第") && e.contains("列"), "{e}");

        let wrong_top = t53_err(from_json("\"hello\"", "兜底"));
        assert!(wrong_top.contains("顶层必须是节点记录数组"), "{wrong_top}");
        let no_nodes = t53_err(from_json("{\"title\": \"T\"}", "兜底"));
        assert!(no_nodes.contains("nodes"), "{no_nodes}");
        let bad_title = t53_err(from_json("{\"title\": 3, \"nodes\": []}", "兜底"));
        assert!(
            bad_title.contains("title") && bad_title.contains("字符串"),
            "{bad_title}"
        );
        let bad_nodes = t53_err(from_json("{\"nodes\": 1}", "兜底"));
        assert!(
            bad_nodes.contains("nodes") && bad_nodes.contains("数组"),
            "{bad_nodes}"
        );

        // CSV：未闭合引号，报引号开始的物理行。
        let unclosed = "id,parent_id,order,text,note\nroot,,0,根,\na,root,1,\"未闭合,\n";
        let e = t53_err(from_csv(unclosed, "兜底"));
        assert!(e.contains("第 3 行") && e.contains("未闭合"), "{e}");

        // CSV：未加引号字段中的双引号。
        let stray = "id,parent_id,order,text,note\nroot,,0,根\"枝,\n";
        let e = t53_err(from_csv(stray, "兜底"));
        assert!(e.contains("第 2 行") && e.contains("双引号"), "{e}");

        // CSV：闭合引号后多余字符。
        let extra = "id,parent_id,order,text,note\nroot,,0,\"根\"多余,\n";
        let e = t53_err(from_csv(extra, "兜底"));
        assert!(e.contains("第 2 行") && e.contains("多余字符"), "{e}");

        // CSV：列数与表头不一致。
        let cols = "id,parent_id,order,text,note\nroot,,0,根\n";
        let e = t53_err(from_csv(cols, "兜底"));
        assert!(
            e.contains("第 2 行") && e.contains("列数 4") && e.contains("表头列数 5"),
            "{e}"
        );

        // CSV：表头缺少必需列。
        let missing = "id,parent_id\nroot,\n";
        let e = t53_err(from_csv(missing, "兜底"));
        assert!(e.contains("第 1 行") && e.contains("缺少必需列"), "{e}");
        assert!(e.contains("\"text\""), "{e}");

        // CSV：表头重复列。
        let dup_header = "id,text,text\nroot,A,B\n";
        let e = t53_err(from_csv(dup_header, "兜底"));
        assert!(e.contains("第 1 行") && e.contains("重复"), "{e}");

        // CSV：order 不是整数。
        let bad_order = "id,parent_id,order,text,note\nroot,,1.5,根,\n";
        let e = t53_err(from_csv(bad_order, "兜底"));
        assert!(
            e.contains("第 2 行") && e.contains("order") && e.contains("整数"),
            "{e}"
        );

        // CSV：id 为空。
        let empty_id = "id,text\n,A\n";
        let e = t53_err(from_csv(empty_id, "兜底"));
        assert!(
            e.contains("第 2 行") && e.contains("id") && e.contains("不能为空"),
            "{e}"
        );
    }

    #[test]
    fn t53_记录字段类型与文本约束报行号() {
        let bad_id = r#"[
  {"id": "root", "text": "R"},
  {"id": 1.5, "parent_id": "root", "text": "小数 id"}
]"#;
        let e = t53_err(from_json(bad_id, "兜底"));
        assert!(
            e.contains("第 3 行") && e.contains("id") && e.contains("整数"),
            "{e}"
        );

        let bad_order = r#"[
  {"id": "root", "text": "R"},
  {"id": "a", "parent_id": "root", "order": 1.5, "text": "小数 order"}
]"#;
        let e = t53_err(from_json(bad_order, "兜底"));
        assert!(
            e.contains("第 3 行") && e.contains("order") && e.contains("整数"),
            "{e}"
        );

        let bad_text = r#"[
  {"id": "root", "text": "R"},
  {"id": "a", "parent_id": "root", "text": 42}
]"#;
        let e = t53_err(from_json(bad_text, "兜底"));
        assert!(
            e.contains("第 3 行") && e.contains("text") && e.contains("字符串"),
            "{e}"
        );

        let bad_note = r#"[
  {"id": "root", "text": "R"},
  {"id": "a", "parent_id": "root", "text": "A", "note": 42}
]"#;
        let e = t53_err(from_json(bad_note, "兜底"));
        assert!(
            e.contains("第 3 行") && e.contains("note") && e.contains("字符串"),
            "{e}"
        );

        let empty_text = r#"[
  {"id": "root", "text": "R"},
  {"id": "a", "parent_id": "root", "text": "  "}
]"#;
        let e = t53_err(from_json(empty_text, "兜底"));
        assert!(e.contains("第 3 行") && e.contains("text 不能为空"), "{e}");

        let not_object = r#"[
  {"id": "root", "text": "R"},
  "不是对象"
]"#;
        let e = t53_err(from_json(not_object, "兜底"));
        assert!(e.contains("第 3 行") && e.contains("JSON 对象"), "{e}");

        let missing_id = r#"[
  {"id": "root", "text": "R"},
  {"parent_id": "root", "text": "A"}
]"#;
        let e = t53_err(from_json(missing_id, "兜底"));
        assert!(e.contains("第 3 行") && e.contains("id"), "{e}");

        // 控制字符（JSON 转义 \u0001）无法写入 .mm，应带行号拒绝。
        let ctrl = "[{\"id\":\"root\",\"text\":\"R\\u0001\"}]";
        let e = t53_err(from_json(ctrl, "兜底"));
        assert!(
            e.contains("第 1 行") && e.contains("控制字符") && e.contains("U+0001"),
            "{e}"
        );
    }

    #[test]
    fn t53_json_对象包装与行号定位() {
        // 顶层对象 + 嵌套字段里出现同名 "nodes"（应跳过），并验证字符串/嵌套不干扰行号。
        let raw = r#"{
  "title": "T",
  "meta": {"nodes": "假的", "arr": [1, {"x": "]}\""}]},
  "nodes": [
    {"id": "root", "text": "R"},
    {"id": "x", "parent_id": "root", "text": "X"},
    {"id": "x", "parent_id": "root", "text": "X2"}
  ]
}"#;
        let e = t53_err(from_json(raw, "兜底"));
        assert!(e.contains("第 7 行"), "{e}");
        assert!(e.contains("首次出现在第 6 行"), "{e}");

        // CRLF 换行、字符串里的括号/引号转义不应打乱行号。
        let lf = r#"[
  {"id": "root", "text": "含 } 和 ] 和 \" 引号", "extra": {"a": [1, 2, {"b": "x]}"}]}},
  {"id": "a", "parent_id": "root", "text": "A"},
  {"id": "a", "parent_id": "root", "text": "重复"}
]"#;
        let raw = lf.replace('\n', "\r\n");
        let e = t53_err(from_json(&raw, "兜底"));
        assert!(e.contains("第 4 行"), "{e}");
        assert!(e.contains("首次出现在第 3 行"), "{e}");
    }

    #[test]
    fn t53_字节编码与标题兜底() {
        // UTF-8 BOM + 顶层对象 title 兜底根节点的空 text。
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(
            "{\"title\": \"标题兜底\", \"nodes\": [{\"id\": \"root\", \"text\": \"\"}, {\"id\": \"a\", \"parent_id\": \"root\", \"text\": \"子项\"}]}"
                .as_bytes(),
        );
        let map = from_json_bytes(&bytes, "参数兜底").unwrap();
        assert_eq!(map.root.text, "标题兜底");
        assert_eq!(map.root.children[0].text, "子项");

        // 无 title 时用 fallback_title 参数。
        let map = from_json_bytes(
            b"[{\"id\":\"root\",\"text\":\"\"},{\"id\":\"a\",\"parent_id\":\"root\",\"text\":\"A\"}]",
            "参数兜底",
        )
        .unwrap();
        assert_eq!(map.root.text, "参数兜底");
        // 根 text 非空时优先于 title/fallback。
        let map = from_json(
            "{\"title\":\"顶层\", \"nodes\":[{\"id\":\"root\",\"text\":\"根文字\"}]}",
            "参数",
        )
        .unwrap();
        assert_eq!(map.root.text, "根文字");
        // 根 text 为空且 title/fallback 都为空时报错。
        let e = t53_err(from_json(
            "{\"nodes\":[{\"id\":\"root\",\"text\":\"\"}]}",
            "   ",
        ));
        assert!(e.contains("第 1 行") && e.contains("text 为空"), "{e}");

        // CSV：根 text 为空用 fallback_title。
        let csv = "id,parent_id,order,text,note\nroot,,0,,\na,root,1,子项,\n";
        let map = from_csv(csv, "CSV 兜底").unwrap();
        assert_eq!(map.root.text, "CSV 兜底");
        assert_eq!(map.root.children[0].text, "子项");

        // GBK/GB18030 字节（Excel 常见中文编码）：UTF-8 解码失败后回退。
        let csv_gbk = "id,parent_id,order,text,note\r\nroot,,0,中文根,\"备注：中文\"\r\n";
        let (gbk_bytes, _, had_errors) = encoding_rs::GBK.encode(csv_gbk);
        assert!(!had_errors);
        let map = from_csv_bytes(&gbk_bytes, "兜底").unwrap();
        assert_eq!(map.root.text, "中文根");
        assert_eq!(map.root.note.as_deref(), Some("备注：中文"));

        // UTF-16 BOM 应明确报错。
        let e = t53_err(from_json_bytes(&[0xFF, 0xFE, b'{', 0], "兜底"));
        assert!(e.contains("UTF-16"), "{e}");
        // 带 UTF-8 BOM 但内容不是有效 UTF-8，不悄悄回退。
        let e = t53_err(from_json_bytes(&[0xEF, 0xBB, 0xBF, 0xFF, 0xFE], "兜底"));
        assert!(e.contains("BOM") && e.contains("UTF-8"), "{e}");
        // 无效字节序列无法按 GB18030 解码时报错（0xFF 不是合法起始字节）。
        let e = t53_err(from_csv_bytes(
            &[b'i', b'd', b',', b't', b'e', b'x', b't', b'\n', 0xFF],
            "兜底",
        ));
        assert!(e.contains("编码无法识别"), "{e}");
    }

    #[test]
    fn t53_往返保存重开保持中文引号换行与顺序() {
        let raw = r#"[
  {"id": "root", "text": "中心“主题”", "note": "根备注\n第二段"},
  {"id": "a", "parent_id": "root", "order": 2, "text": "第二项：“引号” & <标签>", "note": "备注第一行\n\n第三行（含“中文引号”与‘单引号’）"},
  {"id": "b", "parent_id": "root", "order": 1, "text": "第一项\n换行标题", "note": ""},
  {"id": "c", "parent_id": "root", "order": 1, "text": "第三项", "note": null},
  {"id": "d", "parent_id": "b", "order": 0, "text": "子项", "note": "子项备注"}
]"#;
        let map = from_json(raw, "兜底").unwrap();
        // 同级排序：b/c 同 order 1（按输入顺序 b、c），a 为 order 2。
        assert_eq!(
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["第一项\n换行标题", "第三项", "第二项：“引号” & <标签>"]
        );
        assert_eq!(map.root.children[0].note, None);
        assert_eq!(map.root.children[0].children[0].text, "子项");

        // 保存为 .mm 再重新解析。
        let xml = crate::mm::to_xml(&map).unwrap();
        let reopened = crate::mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(reopened.total_nodes(), 5);
        assert_eq!(reopened.root.text, "中心“主题”");
        assert_eq!(reopened.root.note.as_deref(), Some("根备注\n第二段"));
        assert_eq!(
            reopened
                .root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>()
        );
        // 标题里的换行与中文引号保持。
        assert_eq!(reopened.root.children[0].text, "第一项\n换行标题");
        assert_eq!(reopened.root.children[0].note, None);
        assert_eq!(reopened.root.children[1].text, "第三项");
        assert_eq!(reopened.root.children[1].note, None);
        // 备注里的中文引号、内部空行、& < 等字符保持；子项层级保持。
        assert_eq!(reopened.root.children[2].text, "第二项：“引号” & <标签>");
        assert_eq!(
            reopened.root.children[2].note.as_deref(),
            Some("备注第一行\n\n第三行（含“中文引号”与‘单引号’）")
        );
        assert_eq!(
            reopened.root.children[0].children[0].note.as_deref(),
            Some("子项备注")
        );
        // 备注写进 note/note_html，绝不污染 rich_html。
        reopened.for_each(|n| assert!(n.rich_html.is_none()));
        assert!(reopened.root.children[2]
            .note_html
            .as_deref()
            .is_some_and(|h| h.contains("<p>")));

        // 从重开后的地图再保存一次，内容仍一致（二次往返稳定）。
        let xml2 = crate::mm::to_xml(&reopened).unwrap();
        let reopened2 = crate::mm::parse(xml2.as_bytes()).unwrap();
        assert_eq!(reopened2.root.text, "中心“主题”");
        assert_eq!(reopened2.root.note.as_deref(), Some("根备注\n第二段"));
        assert_eq!(reopened2.root.children[0].text, "第一项\n换行标题");
        assert_eq!(
            reopened2.root.children[2].note.as_deref(),
            Some("备注第一行\n\n第三行（含“中文引号”与‘单引号’）")
        );
        assert_eq!(reopened2.root.children[0].children[0].text, "子项");
    }

    // -----------------------------------------------------------------------
    // T52 TXT / 结构化 HTML / 目录树导入测试
    // -----------------------------------------------------------------------

    #[test]
    fn t52_txt_按缩进建立层级且顶层多节点时用标题兜底() {
        let raw = "项目计划\n\t需求\n\t\t调研\n\t\t原型\n\t开发\n  测试\n  部署\n    上线\n\n";
        let map = from_txt(raw, "兜底").unwrap();
        assert_eq!(map.root.text, "项目计划");
        let top: Vec<&str> = map.root.children.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(top, vec!["需求", "开发", "测试", "部署"]);
        let need = &map.root.children[0];
        assert_eq!(
            need.children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["调研", "原型"]
        );
        assert_eq!(map.root.children[3].children[0].text, "上线");
        assert_eq!(map.total_nodes(), 8);

        // 多个顶层节点：创建标题根。
        let map = from_txt("第一项\n  子项\n第二项\n", "根标题").unwrap();
        assert_eq!(map.root.text, "根标题");
        assert_eq!(map.root.children.len(), 2);
        assert_eq!(map.root.children[0].text, "第一项");
        assert_eq!(map.root.children[0].children[0].text, "子项");
        assert_eq!(map.root.children[1].text, "第二项");

        // 空文本、控制字符（报行号）与层级上限。
        assert!(from_txt(" \n\t\n", "x")
            .unwrap_err()
            .to_string()
            .contains("文本为空"));
        let e = from_txt("第一行\n第二\u{0001}行\n", "x")
            .unwrap_err()
            .to_string();
        assert!(e.contains("第 2 行") && e.contains("控制字符"), "{e}");
        let mut deep = String::new();
        for i in 0..=MAX_IMPORT_DEPTH {
            deep.push_str(&"\t".repeat(i));
            deep.push_str("n\n");
        }
        let e = from_txt(&deep, "x").unwrap_err().to_string();
        assert!(e.contains("缩进层级超过上限"), "{e}");
    }

    #[test]
    fn t52_文本编码识别与有损解码() {
        // UTF-8 BOM
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice("根\n  子\n".as_bytes());
        let text = decode_text_import(&bom).unwrap();
        assert!(text.starts_with("根"));
        let map = from_txt_bytes(&bom, "兜底").unwrap();
        assert_eq!(map.root.text, "根");

        // GBK/GB18030 字节
        let (gbk, _, had_errors) = encoding_rs::GBK.encode("中文根\n  子项\n");
        assert!(!had_errors);
        let map = from_txt_bytes(&gbk, "兜底").unwrap();
        assert_eq!(map.root.text, "中文根");
        assert_eq!(map.root.children[0].text, "子项");

        // 无效字节：严格解码失败；有损解码替换为 U+FFFD；调用方可以选择取消。
        let bad = [b'a', 0xFF, b'\n'];
        let e = decode_text_import(&bad).unwrap_err().to_string();
        assert!(e.contains("无法识别文本编码"), "{e}");
        let lossy = decode_text_lossy(&bad, TextEncoding::Utf8);
        assert!(lossy.contains('\u{FFFD}'), "{lossy:?}");
        assert!(from_txt_bytes(&bad, "兜底").is_err());

        // UTF-16 BOM 与“带 UTF-8 BOM 但内容非法”明确报错。
        let e = decode_text_import(&[0xFF, 0xFE, b'a', 0])
            .unwrap_err()
            .to_string();
        assert!(e.contains("UTF-16"), "{e}");
        let e = decode_text_import(&[0xEF, 0xBB, 0xBF, 0xFF, 0xFE])
            .unwrap_err()
            .to_string();
        assert!(e.contains("BOM") && e.contains("UTF-8"), "{e}");
    }

    #[test]
    fn t52_html_嵌套列表链接与实体() {
        let html = r#"<html><head><title>文档标题</title><style>li{color:red}</style></head><body>
<ul>
  <li>项目 A
    <ul>
      <li>子项 A1</li>
      <li><a href="https://example.com/x?a=1&amp;b=2">链接项</a></li>
    </ul>
  </li>
  <li>项目 B<br>第二行</li>
</ul>
</body></html>"#;
        let map = from_html(html, "兜底").unwrap();
        // 顶层有两个 li，根使用 <title>。
        assert_eq!(map.root.text, "文档标题");
        assert_eq!(map.root.children.len(), 2);
        assert_eq!(map.root.children[0].text, "项目 A");
        let sub: Vec<&str> = map.root.children[0]
            .children
            .iter()
            .map(|n| n.text.as_str())
            .collect();
        assert_eq!(sub, vec!["子项 A1", "链接项"]);
        assert_eq!(
            map.root.children[0].children[1].link.as_deref(),
            Some("https://example.com/x?a=1&b=2")
        );
        assert_eq!(map.root.children[1].text, "项目 B\n第二行");
        map.for_each(|n| {
            assert!(n.note.is_none());
            assert!(n.rich_html.is_none());
        });

        // 单顶层 li 直接作根；内联标签/实体折叠为文字。
        let html = "<ul><li>Hello <b>世界</b> &amp; &lt;标签&gt;</li></ul>";
        let map = from_html(html, "兜底").unwrap();
        assert_eq!(map.root.text, "Hello 世界 & <标签>");

        // 注释、脚本、样式被跳过；脚本里的假标签不会成为节点。
        let html = r#"<!-- <ul><li>隐藏</li></ul> --><ul><li>安全<script>var s="<ul><li>bad</li></ul>";</script><style>li{}</style>文字</li></ul>"#;
        let map = from_html(html, "兜底").unwrap();
        assert_eq!(map.root.text, "安全文字");
        assert_eq!(map.total_nodes(), 1);
    }

    #[test]
    fn t52_html_标题层级段落与空内容() {
        let html = "<h1>第一章</h1>\n<p>说明一</p>\n<h2>1.1 小节</h2>\n<p>说明二</p>\n<ul><li>要点</li></ul>\n<h1>第二章</h1>\n<p>说明三</p>";
        let map = from_html(html, "兜底").unwrap();
        assert_eq!(map.root.text, "兜底");
        assert_eq!(map.root.children.len(), 2);
        let ch1 = &map.root.children[0];
        assert_eq!(ch1.text, "第一章");
        assert_eq!(ch1.children[0].text, "说明一");
        let sec = &ch1.children[1];
        assert_eq!(sec.text, "1.1 小节");
        assert_eq!(sec.children[0].text, "说明二");
        assert_eq!(sec.children[1].text, "要点");
        let ch2 = &map.root.children[1];
        assert_eq!(ch2.text, "第二章");
        assert_eq!(ch2.children[0].text, "说明三");

        // 没有任何列表/标题/段落：报错。
        let e = from_html(
            "<html><body><script>var x=1;</script>纯文本</body></html>",
            "x",
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("没有可导入的结构化内容"), "{e}");
        let e = from_html("<p> </p>", "x").unwrap_err().to_string();
        assert!(e.contains("没有可导入的结构化内容"), "{e}");

        // 深度上限：1025 层嵌套 li 报错。
        let deep = "<ul><li>".repeat(MAX_IMPORT_DEPTH + 1);
        let e = from_html(&deep, "x").unwrap_err().to_string();
        assert!(e.contains("嵌套层级超过上限"), "{e}");

        // 控制字符（HTML 数字实体）拒绝并说明无法保存。
        let e = from_html("<ul><li>&#1;坏</li></ul>", "x")
            .unwrap_err()
            .to_string();
        assert!(e.contains("控制字符") && e.contains("U+0001"), "{e}");
    }

    #[derive(Default)]
    struct FakeDirLister {
        entries: HashMap<PathBuf, Vec<DirEntryInfo>>,
        canon: HashMap<PathBuf, PathBuf>,
    }

    impl FakeDirLister {
        fn add_dir(&mut self, path: &str, entries: Vec<DirEntryInfo>) {
            self.entries.insert(PathBuf::from(path), entries);
        }

        fn canon_to(&mut self, path: &str, target: &str) {
            self.canon
                .insert(PathBuf::from(path), PathBuf::from(target));
        }
    }

    impl DirLister for FakeDirLister {
        fn list_dir(&self, path: &Path) -> std::io::Result<Vec<DirEntryInfo>> {
            self.entries.get(path).cloned().ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, "fake missing dir")
            })
        }

        fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf> {
            Ok(self
                .canon
                .get(path)
                .cloned()
                .unwrap_or_else(|| path.to_path_buf()))
        }
    }

    fn f_dir(name: &str) -> DirEntryInfo {
        DirEntryInfo {
            name: name.to_string(),
            is_dir: true,
            is_symlink: false,
        }
    }

    fn f_file(name: &str) -> DirEntryInfo {
        DirEntryInfo {
            name: name.to_string(),
            is_dir: false,
            is_symlink: false,
        }
    }

    fn f_link(name: &str, is_dir: bool) -> DirEntryInfo {
        DirEntryInfo {
            name: name.to_string(),
            is_dir,
            is_symlink: true,
        }
    }

    #[test]
    fn t52_目录预览_排序深度与截断() {
        let mut lister = FakeDirLister::default();
        lister.add_dir(
            "root",
            vec![f_file("b.txt"), f_dir("b"), f_file("A.txt"), f_dir("a")],
        );
        lister.add_dir("root/a", vec![f_dir("a1"), f_file("note.md")]);
        lister.add_dir("root/a/a1", vec![f_file("deep.txt")]);
        lister.add_dir("root/b", vec![]);

        let options = DirImportOptions {
            max_depth: 2,
            include_files: true,
            max_nodes: 100,
        };
        let plan = preview_directory_with(&lister, Path::new("root"), &options).unwrap();
        assert_eq!(plan.root_name(), "root");
        assert_eq!(plan.total_directories(), 4); // root、a、a1、b
        assert_eq!(plan.total_files(), 3); // A.txt、b.txt、note.md
        assert_eq!(plan.total_nodes(), 7);
        assert_eq!(
            plan.preview_lines(100),
            vec![
                "root/",
                "  a/",
                "    a1/",
                "    note.md",
                "  b/",
                "  A.txt",
                "  b.txt"
            ]
        );
        assert_eq!(plan.preview_lines(3).len(), 3);
        let truncated = plan.truncated().join("\n");
        assert!(
            truncated.contains("1 个目录达到深度上限（2 层）"),
            "{truncated}"
        );

        // 不包含文件。
        let only_dirs = DirImportOptions {
            max_depth: 8,
            include_files: false,
            max_nodes: 100,
        };
        let plan = preview_directory_with(&lister, Path::new("root"), &only_dirs).unwrap();
        assert_eq!(plan.total_files(), 0);
        assert_eq!(plan.total_directories(), 4);
        assert_eq!(plan.total_nodes(), 4);
        assert!(plan
            .preview_lines(100)
            .iter()
            .all(|l| !l.contains(".txt") && !l.contains(".md")));

        // max_depth = 0：只保留根节点。
        let root_only = DirImportOptions {
            max_depth: 0,
            include_files: true,
            max_nodes: 100,
        };
        let plan = preview_directory_with(&lister, Path::new("root"), &root_only).unwrap();
        assert_eq!(plan.total_nodes(), 1);
        assert_eq!(plan.preview_lines(100), vec!["root/"]);
        assert!(plan.truncated().join("\n").contains("深度上限（0 层）"));

        // 节点上限：root + a 后停止。
        let small = DirImportOptions {
            max_depth: 8,
            include_files: true,
            max_nodes: 2,
        };
        let plan = preview_directory_with(&lister, Path::new("root"), &small).unwrap();
        assert_eq!(plan.total_nodes(), 2);
        assert!(plan.truncated().join("\n").contains("达到节点上限 2"));

        // 深度与节点上限参数校验。
        let bad_depth = DirImportOptions {
            max_depth: DIR_MAX_DEPTH_LIMIT + 1,
            ..DirImportOptions::default()
        };
        assert!(preview_directory_with(&lister, Path::new("root"), &bad_depth).is_err());
        let zero_nodes = DirImportOptions {
            max_nodes: 0,
            ..DirImportOptions::default()
        };
        assert!(preview_directory_with(&lister, Path::new("root"), &zero_nodes).is_err());
    }

    #[test]
    fn t52_目录预览_跳过循环目录与符号链接() {
        let mut lister = FakeDirLister::default();
        lister.add_dir(
            "root",
            vec![
                f_dir("a"),
                f_dir("loop"),
                f_link("sym", true),
                f_link("filelink", false),
                f_dir("secret"),
                f_file("ok.txt"),
            ],
        );
        lister.add_dir("root/a", vec![]);
        lister.add_dir("root/loop", vec![f_file("x.txt")]);
        // loop 的规范化路径指回 root：检测成循环目录。
        lister.canon_to("root/loop", "root");
        // secret 未注册目录内容：模拟无法读取的子目录。
        let options = DirImportOptions {
            max_depth: 4,
            include_files: true,
            max_nodes: 100,
        };
        let plan = preview_directory_with(&lister, Path::new("root"), &options).unwrap();
        assert_eq!(plan.total_directories(), 3); // root、a、secret（loop 被跳过）
        assert_eq!(plan.total_files(), 1); // ok.txt（filelink 被跳过）
        let skipped = plan.skipped().join("\n");
        assert!(
            skipped.contains("循环目录") && skipped.contains("loop"),
            "{skipped}"
        );
        assert!(
            skipped.contains("符号链接") && skipped.contains("sym"),
            "{skipped}"
        );
        assert!(
            skipped.contains("符号链接") && skipped.contains("filelink"),
            "{skipped}"
        );
        assert!(
            skipped.contains("无法读取目录") && skipped.contains("secret"),
            "{skipped}"
        );
        let lines = plan.preview_lines(100);
        assert!(lines.contains(&"  secret/".to_string()), "{lines:?}");
        assert!(!lines
            .iter()
            .any(|l| l.contains("loop") || l.contains("sym")));

        // 确认后的计划转导图：只读计划本身即可构建。
        let map = plan.to_mind_map("兜底").unwrap();
        assert_eq!(map.root.text, "root");
        assert_eq!(
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "secret", "ok.txt"]
        );
    }

    #[test]
    fn t52_目录预览_真实文件系统只读() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t52-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("root");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("docs").join("a.txt"), "A").unwrap();
        std::fs::write(root.join("src").join("main.rs"), "fn main() {}").unwrap();
        std::fs::write(root.join("README.md"), "readme").unwrap();
        let before_docs = std::fs::read_dir(root.join("docs")).unwrap().count();

        let plan = preview_directory(&root, &DirImportOptions::default()).unwrap();
        assert_eq!(plan.total_directories(), 3);
        assert_eq!(plan.total_files(), 3);
        let map = plan.to_mind_map("兜底").unwrap();
        assert_eq!(map.root.text, "root");
        assert_eq!(
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["docs", "src", "README.md"]
        );
        assert_eq!(map.root.children[0].children[0].text, "a.txt");
        // 源目录未被修改或新增文件。
        assert_eq!(
            std::fs::read_dir(root.join("docs")).unwrap().count(),
            before_docs
        );
        assert_eq!(
            std::fs::read_to_string(root.join("README.md")).unwrap(),
            "readme"
        );

        let e = preview_directory(&root.join("README.md"), &DirImportOptions::default())
            .unwrap_err()
            .to_string();
        assert!(e.contains("不是目录"), "{e}");
        let missing = base.join("不存在");
        assert!(preview_directory(&missing, &DirImportOptions::default()).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    // -----------------------------------------------------------------------
    // T54 XMind / ZIP / DEFLATE 测试
    // -----------------------------------------------------------------------

    const T54_ZEN_XMIND_B64: &str = "UEsDBBQAAAAIAAAAIVhzFwQCMAIAAM0EAAAMAAAAY29udGVudC5qc29uhVTPaxNBFP5f5lyzbLyFJRcvBhQ89FZzmOxOu4OzM8vMLCSUhahgWonaQwXBCm3RUrCtB5GmafSPKdmkPfVf8O3sdpMY2d5m3nzf+/G992ZtE1EP1ZDyCdEPbLSCXIaVurPAXVPNCNyT82/j33vT3ctk8BrMUgi9KkLqolruIrXM8bV5nPFvDi6mn88m+xfjweXN4Sd4UVpGro4keZRThNyotAPKvUpEKwEOKxFvYYa5SzyAc6GJSqOFDFOeHlzBNeEamOA2+dqb/DyenpyMB93rg/5zvmAb9sGGYsibYPZ49emTRb7j64DVnZbwOnUnrC+7c6yw7ljZu2XAKAZvviTrQPe1DlXNskgbByEjFVcEVi4Hwy3CIO01yLE3Pf0D7sCan4d91FxBAZYviEwxm/m5keoZSiok1R3oSgwo16fMk8QUjrXGrg+qpBQjvrZLpE+23kx2f2SRy1TMcFnlprz7YtrzQU538s7GTeDeYarLeQz7t6OtZOf7VXcvGX1MPpxfdb+MB+8n7w7zvvXAy+1oG828PPxPNduoVH/gpLJ55N+0vfmsJ7/OkrfHxUiWF+zZy9TFsiGgigJoYmfGUguko1fXRy8LBkTEjIlIz+DuAnw/7cW8rkj7JCDF0pmb2VvYF7DGZsQZ1lRw5dNQzRyD2QAJ9+xGMTNwqzbyTqX5mNl5JhRNPVC+AS/rtA0qFM3IvopqyVeRLVzZV1FdQsPK3at/216iZcNgpImbfwFQSwMEFAAAAAgAAAAhWIK2c9IxAAAAOwAAAA0AAABtYW5pZmVzdC5qc29uq1ZKy8xJ1U3NKynKTC1WslKoVkrOzysB8vWyivPzQAK1OgpKuakliSmJJYkIwdpaAFBLAwQUAAAACAAAACFYKV61uyAAAAAgAAAADQAAAG1ldGFkYXRhLmpzb26rVkouSk0syS9SslKoVspLzE0FMpTSMitKSotSlWprAVBLAQIUABQAAAAIAAAAIVhzFwQCMAIAAM0EAAAMAAAAAAAAAAAAAACkAQAAAABjb250ZW50Lmpzb25QSwECFAAUAAAACAAAACFYgrZz0jEAAAA7AAAADQAAAAAAAAAAAAAApAFaAgAAbWFuaWZlc3QuanNvblBLAQIUABQAAAAIAAAAIVgpXrW7IAAAACAAAAANAAAAAAAAAAAAAACkAbYCAABtZXRhZGF0YS5qc29uUEsFBgAAAAADAAMAsAAAAAEDAAAAAA==";
    const T54_XMIND8_B64: &str = "UEsDBBQAAAAIAAAAIVg8ahv7WAIAALkFAAALAAAAY29udGVudC54bWyFVE1v1DAQvfdXRLkn3oQLG2XTW0/cAImrN3Ebq44dOU5394aERBHiwKEHJDgAAqmHfhwQYksFv2Y/1H/BJE62SZpdTmPPPI/nPc/Y358mzDghMqOCj0zHHpgG4aGIKD8amc+fHViPTSNTmEeYCU5GJhfmfrDnTxOcWqHginBlQAqejcxccm+aUB55RdQrvV6F8dwis3YdipEZK5V6CE0mE3vyyBbyCDnD4RC9ePoEHQiZYFWDs5OjPrQ7GAwQxGrYNFYJ25q2jG6gjPLj7dAiat4rUtQd7BmGn8WEKINGI7NcWY5pqJgkIElpYF/AAKhESsMSKIVQhXoyD1UuiRUynIFOcJdd6mTn1Aal7JyPMcM8JFGVo8hCFSPB3Zeb9cer1eebxfz27usHH2l3DeJCkSzwU4YpDwC1/Ha6+nHuI+3wkY7X6DCmLJKE14661sxQsxR4YKVwGDeK6NBRQDmW5FBrl4F4ZIqTlBE7FAlSTuvchsLyzevV2fVi/rJTfB8Fjd3JostlG4VW3U6x19Vcvm9LCbYA1hZKQQ91ggsr2BZl3J3cf7/r587wmDC4sbTwfqfry78+0rvKdnknWB5DawbVwoLnCFJJhaRqZjk+arjrTbaTx4b3lqaISI+i0b2gq59Xy7fn/9G07sCOtK1iasl+fV/8+bQ+u13OX7VU8yVhWMFMZjFNQYDmVk8bYcVQEh45uldh5ZZvg6CS9mmdcSxy+NckLRqwWs/KVGOnPNOIFz8AKge/9zNwe4bf3Wi0vriAHoD57ArUJK5BD4hvbvVR888N/gFQSwMEFAAAAAgAAAAhWPjZJcJ/AAAAoAAAABUAAABNRVRBLUlORi9tYW5pZmVzdC54bWw1jEEOgyAQRa9CZo+2u4YA7nqCegCiYzsJjATHBm9fbOLmL17ef3aoKaovlo1WdnDvbqCQp3UmfjsYX0/9gMHbFJgW3EQ1mzcHe2FTE/HcNmTzp+aSzFnxdqGIGlnKoZY9Rp2DfBxMK0uDXbuASjhT0HJkdCBYpT9p721/pfwPUEsBAhQAFAAAAAgAAAAhWDxqG/tYAgAAuQUAAAsAAAAAAAAAAAAAAKQBAAAAAGNvbnRlbnQueG1sUEsBAhQAFAAAAAgAAAAhWPjZJcJ/AAAAoAAAABUAAAAAAAAAAAAAAKQBgQIAAE1FVEEtSU5GL21hbmlmZXN0LnhtbFBLBQYAAAAAAgACAHwAAAAzAwAAAAA=";
    const T54_DEFLATE_SMALL_B64: &str = "80jNycnXUYjwzcxLUVR4snfB06V73+/pAfPf72nkAgA=";
    const T54_DEFLATE_STORED_B64: &str = "ARQA6/9zdG9yZWQtYmxvY2st5pWw5o2uCg==";
    const T54_DEFLATE_DYNAMIC_B64: &str = "tdM/TsJwHEDx3VNwAZN+/ykex0ScHD1AMQaMRuOABNHBGAeiASaSBks4jO2vZfIKurr71je87VNfDdJoWRWfu9fJfpZl3+W03T6myW/Kq+K9Gc2q9V1a3bTLh85J7/Ts+LzXqa9nKe/vnm/rt4/0VDbluHnpN9PLqpin8TAtVu395iu/2Kv/vgV8K/g28O3gO8D3Afg+BN9d8H3EvQV0KaBLAV0K6FJAlwK6FNClgC4FdCmgSwVdKuhSQZcKulTQpYIuFXSpoEsFXSro0kCXBro00KWBLg10aaBLA10a6NJAlwa6dNClgy4ddOmgSwddOujSQZcOunTQpYMuA3QZoMsAXQboMkCXAboM0GWALgN0Gf/q8gc=";

    fn t54_b64(s: &str) -> Vec<u8> {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD
            .decode(s)
            .expect("base64 夹具应可解码")
    }

    /// 构造测试用 ZIP（stored 条目；可覆盖 flags/method/声明大小/CRC 以测试错误路径）。
    struct T54ZipSpec<'a> {
        name: &'a str,
        data: &'a [u8],
        method: u16,
        flags: u16,
        declared_uncompressed: Option<u32>,
        declared_crc: Option<u32>,
    }

    impl<'a> T54ZipSpec<'a> {
        fn new(name: &'a str, data: &'a [u8]) -> Self {
            Self {
                name,
                data,
                method: 0,
                flags: 0,
                declared_uncompressed: None,
                declared_crc: None,
            }
        }
    }

    fn t54_build_zip(specs: &[T54ZipSpec]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        let mut central: Vec<u8> = Vec::new();
        for spec in specs {
            let name = spec.name.as_bytes();
            let crc = spec.declared_crc.unwrap_or_else(|| crc32(spec.data));
            let size = spec.declared_uncompressed.unwrap_or(spec.data.len() as u32);
            let local_offset = out.len() as u32;
            // 本地文件头（30 字节 + 名称 + 数据）
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&spec.flags.to_le_bytes());
            out.extend_from_slice(&spec.method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(spec.data.len() as u32).to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(spec.data);
            // 中央目录条目
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&spec.flags.to_le_bytes());
            central.extend_from_slice(&spec.method.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(spec.data.len() as u32).to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&local_offset.to_le_bytes());
            central.extend_from_slice(name);
        }
        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(specs.len() as u16).to_le_bytes());
        out.extend_from_slice(&(specs.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn t54_stored_zip(name: &str, data: &[u8]) -> Vec<u8> {
        t54_build_zip(&[T54ZipSpec::new(name, data)])
    }

    #[test]
    fn t54_deflate_固定动态存储块解压() {
        // 固定霍夫曼块（Python zlib 生成的真实 deflate 流）
        let small = t54_b64(T54_DEFLATE_SMALL_B64);
        let expected = "Hello, XMind! 你好，XMind！\n";
        assert_eq!(
            inflate_raw(&small, expected.len(), 1 << 20).unwrap(),
            expected.as_bytes()
        );
        // 输出上限：超过则拒绝
        let e = inflate_raw(&small, expected.len(), 8)
            .unwrap_err()
            .to_string();
        assert!(e.contains("上限"), "{e}");

        // 存储块（BTYPE=0）
        let stored = t54_b64(T54_DEFLATE_STORED_B64);
        let expected = "stored-block-数据\n";
        assert_eq!(
            inflate_raw(&stored, expected.len(), 1 << 20).unwrap(),
            expected.as_bytes()
        );

        // 动态霍夫曼块（BTYPE=2，含回溯距离/长度）
        let dynamic = t54_b64(T54_DEFLATE_DYNAMIC_B64);
        let expected: String = (0..60)
            .map(|i| {
                format!("分支主题-{i:03}：这是一个用于测试 deflate 动态霍夫曼编码的中文段落。\n")
            })
            .collect();
        assert_eq!(
            inflate_raw(&dynamic, expected.len(), 1 << 20).unwrap(),
            expected.as_bytes()
        );
        // 声明长度不符 / 截断流 / 垃圾数据：返回错误而不是 panic。
        assert!(inflate_raw(&dynamic, expected.len() - 1, 1 << 20).is_err());
        assert!(inflate_raw(&dynamic[..dynamic.len() / 2], expected.len(), 1 << 20).is_err());
        assert!(inflate_raw(b"not deflate data", 10, 1024).is_err());
    }

    #[test]
    fn t54_xmind_json_多画布报告与字段映射() {
        let bytes = t54_b64(T54_ZEN_XMIND_B64);
        let sheets = xmind_list_sheets(&bytes).unwrap();
        assert_eq!(sheets.len(), 2);
        assert_eq!(
            sheets[0],
            XmindSheetInfo {
                index: 0,
                title: "工作画布".into(),
                topic_count: 5,
                format: XmindFormat::ContentJson,
            }
        );
        assert_eq!(sheets[1].title, "第二画布");
        assert_eq!(sheets[1].topic_count, 2);
        assert_eq!(sheets[0].format.label(), "XMind Zen/2020+（content.json）");

        let imported = from_xmind_sheet(&bytes, 0, "兜底").unwrap();
        let map = &imported.map;
        assert_eq!(map.root.text, "项目根主题");
        assert_eq!(map.root.note.as_deref(), Some("根备注第一行\n根备注第二行"));
        assert_eq!(map.root.link.as_deref(), Some("https://example.com/root"));
        assert_eq!(
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["分支一", "分支二（含“引号”与换行\n标题）", "分支三"]
        );
        assert_eq!(map.root.children[0].note.as_deref(), Some("分支备注"));
        assert_eq!(map.root.children[0].children[0].text, "子主题");
        assert_eq!(
            map.root.children[2].link.as_deref(),
            Some("https://example.com/t3")
        );
        assert_eq!(map.total_nodes(), 5);
        map.for_each(|n| {
            assert!(n.rich_html.is_none());
            assert!(n.note_html.is_none());
            assert!(n.file_id.is_none());
        });

        let report = &imported.report;
        assert_eq!(report.format, XmindFormat::ContentJson);
        assert_eq!(report.sheet_title, "工作画布");
        assert_eq!(report.sheet_count, 2);
        assert_eq!(report.node_count, 5);
        let summary = report.unsupported_summary();
        assert!(summary.contains("浮动主题（detached）：2"), "{summary}");
        assert!(summary.contains("概要主题（summary）：1"), "{summary}");
        assert!(summary.contains("标注主题（callout）：1"), "{summary}");
        assert!(summary.contains("主题标签（labels）：2"), "{summary}");
        assert!(summary.contains("主题标记（markers）：1"), "{summary}");
        assert!(
            summary.contains("画布主题样式") && summary.contains("画布关系线"),
            "{summary}"
        );
        assert!(
            summary.contains("备注富文本格式（仅保留纯文本）：1"),
            "{summary}"
        );
        assert!(report.warnings.is_empty());

        // 第二画布：没有已知未支持内容时也要明确“不保证完整兼容”。
        let second = from_xmind_sheet(&bytes, 1, "兜底").unwrap();
        assert_eq!(second.map.root.text, "第二根");
        assert_eq!(second.map.root.children[0].text, "第二分支");
        assert!(
            second.report.unsupported.is_empty(),
            "{:?}",
            second.report.unsupported
        );
        assert_eq!(
            second.report.unsupported_summary(),
            "未发现已知未支持内容（仍不保证与 XMind 完全兼容）"
        );
        let e = from_xmind_sheet(&bytes, 2, "兜底").unwrap_err().to_string();
        assert!(e.contains("超出范围") && e.contains("2 个画布"), "{e}");
    }

    #[test]
    fn t54_xmind_xml_字段与报告() {
        let bytes = t54_b64(T54_XMIND8_B64);
        let sheets = xmind_list_sheets(&bytes).unwrap();
        assert_eq!(sheets.len(), 2);
        assert_eq!(sheets[0].title, "工作画布");
        assert_eq!(sheets[0].topic_count, 4);
        assert_eq!(sheets[0].format, XmindFormat::ContentXml);
        assert_eq!(sheets[0].format.label(), "XMind 8 及更早（content.xml）");

        let imported = from_xmind_sheet(&bytes, 0, "兜底").unwrap();
        let map = &imported.map;
        assert_eq!(map.root.text, "项目根主题");
        assert_eq!(map.root.note.as_deref(), Some("根备注"));
        assert_eq!(
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["分支一", "分支二"]
        );
        assert_eq!(
            map.root.children[0].link.as_deref(),
            Some("https://example.com/t1")
        );
        assert_eq!(map.root.children[0].note.as_deref(), Some("分支备注"));
        assert_eq!(map.root.children[0].children[0].text, "子主题");
        assert_eq!(map.total_nodes(), 4);
        let summary = imported.report.unsupported_summary();
        assert!(summary.contains("浮动主题（detached）：1"), "{summary}");
        assert!(summary.contains("主题标签（labels）：1"), "{summary}");
        assert!(summary.contains("主题标记（markers）：1"), "{summary}");
        assert!(
            summary.contains("画布关系线（relationships）：1"),
            "{summary}"
        );
        assert!(summary.contains("画布边界（boundaries）：1"), "{summary}");
        assert!(
            summary.contains("画布主题样式（颜色/字体/布局）：1"),
            "{summary}"
        );

        let second = from_xmind_sheet(&bytes, 1, "兜底").unwrap();
        assert_eq!(second.map.root.text, "第二根");
        assert!(
            second.report.unsupported.is_empty(),
            "{:?}",
            second.report.unsupported
        );
    }

    #[test]
    fn t54_zip容器错误与边界() {
        // 存储条目（非 deflate）也可以导入；根标题为空用画布标题/参数兜底。
        let json = r#"[{"title":"画布标题","rootTopic":{"title":"","children":{"attached":[{"title":"子"}]}}}]"#;
        let zip = t54_stored_zip("content.json", json.as_bytes());
        let sheets = xmind_list_sheets(&zip).unwrap();
        assert_eq!(sheets.len(), 1);
        assert_eq!(sheets[0].title, "画布标题");
        assert_eq!(sheets[0].topic_count, 2);
        let imported = from_xmind_sheet(&zip, 0, "参数标题").unwrap();
        assert_eq!(imported.map.root.text, "参数标题");
        assert_eq!(imported.map.root.children[0].text, "子");
        let imported = from_xmind_sheet(&zip, 0, "").unwrap();
        assert_eq!(imported.map.root.text, "画布标题");

        // 对象包裹的 sheets 也支持。
        let wrapped = r#"{"sheets":[{"title":"W","rootTopic":{"title":"R"}}]}"#;
        let zip = t54_stored_zip("content.json", wrapped.as_bytes());
        assert_eq!(xmind_list_sheets(&zip).unwrap()[0].title, "W");

        // 内部主题链接不映射到 LINK，并进入报告。
        let internal = r#"[{"title":"S","rootTopic":{"title":"R","href":"xmind:#topic-1"}}]"#;
        let zip = t54_stored_zip("content.json", internal.as_bytes());
        let imported = from_xmind_sheet(&zip, 0, "兜底").unwrap();
        assert!(imported.map.root.link.is_none());
        assert!(
            imported
                .report
                .unsupported_summary()
                .contains("内部主题链接"),
            "{}",
            imported.report.unsupported_summary()
        );

        // 同时存在 content.json 与 content.xml：优先 JSON 并给出警告。
        let zip = t54_build_zip(&[
            T54ZipSpec::new("content.xml", b"<xmap-content/>"),
            T54ZipSpec::new("content.json", json.as_bytes()),
        ]);
        let imported = from_xmind_sheet(&zip, 0, "兜底").unwrap();
        assert_eq!(imported.map.root.text, "兜底");
        assert!(imported
            .report
            .warnings
            .join("")
            .contains("优先使用 content.json"));

        // resources 图片条目进入未支持报告。
        let zip = t54_build_zip(&[
            T54ZipSpec::new("content.json", json.as_bytes()),
            T54ZipSpec::new("resources/pic.png", &[0u8, 1, 2, 3]),
        ]);
        let imported = from_xmind_sheet(&zip, 0, "兜底").unwrap();
        assert!(
            imported
                .report
                .unsupported_summary()
                .contains("ZIP 内嵌图片/资源条目（resources/ 等）：1"),
            "{}",
            imported.report.unsupported_summary()
        );

        // 错误路径：不是 ZIP / 缺少内容条目 / 加密 / 不支持压缩方法 / 过大 / CRC 不匹配。
        let e = xmind_list_sheets(b"this is not a zip file at all......")
            .unwrap_err()
            .to_string();
        assert!(e.contains("ZIP"), "{e}");
        let zip = t54_stored_zip("other.txt", b"hello");
        let e = xmind_list_sheets(&zip).unwrap_err().to_string();
        assert!(e.contains("缺少 content.json"), "{e}");

        let mut encrypted = T54ZipSpec::new("content.json", json.as_bytes());
        encrypted.flags = 1;
        let zip = t54_build_zip(&[encrypted]);
        let e = xmind_list_sheets(&zip).unwrap_err().to_string();
        assert!(e.contains("加密"), "{e}");

        let mut method = T54ZipSpec::new("content.json", json.as_bytes());
        method.method = 99;
        let zip = t54_build_zip(&[method]);
        let e = xmind_list_sheets(&zip).unwrap_err().to_string();
        assert!(e.contains("压缩方法 99"), "{e}");

        let mut huge = T54ZipSpec::new("content.json", json.as_bytes());
        huge.declared_uncompressed = Some(MAX_XMIND_CONTENT_BYTES as u32 + 1);
        let zip = t54_build_zip(&[huge]);
        let e = xmind_list_sheets(&zip).unwrap_err().to_string();
        assert!(e.contains("过大"), "{e}");

        let mut bad_crc = T54ZipSpec::new("content.json", json.as_bytes());
        bad_crc.declared_crc = Some(0x1234_5678);
        let zip = t54_build_zip(&[bad_crc]);
        let e = xmind_list_sheets(&zip).unwrap_err().to_string();
        assert!(e.contains("CRC32"), "{e}");

        // JSON / XML 内容错误。
        let zip = t54_stored_zip("content.json", b"[{\"rootTopic\": }]");
        let e = xmind_list_sheets(&zip).unwrap_err().to_string();
        assert!(
            e.contains("content.json 解析失败") && e.contains("第 1 行"),
            "{e}"
        );
        let zip = t54_stored_zip("content.json", b"[]");
        let e = xmind_list_sheets(&zip).unwrap_err().to_string();
        assert!(e.contains("没有画布"), "{e}");
        let zip = t54_stored_zip("content.xml", b"<foo/>");
        let e = xmind_list_sheets(&zip).unwrap_err().to_string();
        assert!(e.contains("根元素应为 xmap-content"), "{e}");
        let zip = t54_stored_zip("content.xml", &[0xFF, 0xFE, 0x00]);
        let e = xmind_list_sheets(&zip).unwrap_err().to_string();
        assert!(e.contains("不是有效的 UTF-8"), "{e}");
    }

    #[test]
    fn t54_截断中央目录不panic() {
        let json = r#"[{"title":"S","rootTopic":{"title":"R"}}]"#;
        let zip = t54_stored_zip("content.json", json.as_bytes());
        let eocd = zip.len() - 22;
        assert_eq!(&zip[eocd..eocd + 4], &[0x50, 0x4b, 0x05, 0x06]);
        let cd_offset = read_u32_le(&zip, eocd + 16).unwrap() as usize;
        let cd_size = read_u32_le(&zip, eocd + 12).unwrap() as usize;
        assert_eq!(read_u16_le(&zip, eocd + 10), Some(1));

        // 1) 文件尾部被截断（结束记录不完整）与过短文件都只返回错误。
        let e = xmind_list_sheets(&zip[..zip.len() - 10])
            .unwrap_err()
            .to_string();
        assert!(e.contains("ZIP"), "{e}");
        let e = xmind_list_sheets(&zip[..10]).unwrap_err().to_string();
        assert!(e.contains("文件过短"), "{e}");

        // 2) 结束记录完整但中央目录只声明 10 字节：条目头越界。
        let mut short_cd = zip.clone();
        short_cd[eocd + 12..eocd + 16].copy_from_slice(&10u32.to_le_bytes());
        let e = xmind_list_sheets(&short_cd).unwrap_err().to_string();
        assert!(e.contains("ZIP 中央目录损坏（条目头越界）"), "{e}");

        // 3) 中央目录被截掉一截、随后伪造结束记录声称还剩 38 字节：
        //    在逐个读取字段前就判定条目头越界，不 panic。
        let mut cut = zip[..eocd - 20].to_vec();
        let mut new_eocd = zip[eocd..].to_vec();
        new_eocd[12..16].copy_from_slice(&((cd_size - 20) as u32).to_le_bytes());
        cut.extend_from_slice(&new_eocd);
        let e = xmind_list_sheets(&cut).unwrap_err().to_string();
        assert!(e.contains("ZIP 中央目录损坏（条目头越界）"), "{e}");

        // 4) 中央目录条目头完整但声明了超长文件名：条目长度越界。
        let mut bad_len = zip.clone();
        bad_len[cd_offset + 28..cd_offset + 30].copy_from_slice(&0xFFFFu16.to_le_bytes());
        let e = xmind_list_sheets(&bad_len).unwrap_err().to_string();
        assert!(e.contains("ZIP 中央目录损坏（条目长度越界）"), "{e}");
    }
}
