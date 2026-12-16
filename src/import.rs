//! 外部大纲格式导入：OPML 2.0、Markdown、剪贴板缩进文本，以及 JSON / CSV 节点数据（T53）。

use crate::model::{MindMap, Node, NodeId};
use anyhow::{anyhow, bail, Context, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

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
}
