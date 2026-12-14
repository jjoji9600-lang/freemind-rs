//! 外部大纲格式导入：OPML 2.0、Markdown 与剪贴板缩进文本。

use crate::model::{MindMap, Node, NodeId};
use anyhow::{bail, Context, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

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
}
