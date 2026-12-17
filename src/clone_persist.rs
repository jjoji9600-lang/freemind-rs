//! FreeMind 1.0.1 克隆关系的持久化 hook 解析与生成（N-02）。
//!
//! FreeMind 把克隆组保存在节点子元素里：
//!
//! ```xml
//! <hook NAME="accessories/plugins/ClonePlugin.properties">
//!   <Parameters CLONE_ID="CLONE_..." CLONE_IDS="ID_a,ID_b," CLONE_ITSELF="true"/>
//! </hook>
//! ```
//!
//! - `CLONE_ID`：同一克隆组共享的组标识；
//! - `CLONE_IDS`：组内成员节点的文件内 ID 列表（FreeMind 写为逗号分隔、末尾带逗号）；
//! - `CLONE_ITSELF`：`true` 表示完整克隆（节点自身与子树都同步），`false` 表示
//!   children-only 克隆（仅同步子节点）。本模块只负责解析/生成与拷贝时清理；运行期
//!   克隆组恢复与不支持类型的保护在 `model` 中完成。
//!
//! 解析保持宽容：属性名大小写不敏感（FreeMind 的 `XMLElement` 序列化为大写属性名），
//! 但任何未知属性/子元素、重复 `Parameters` 等都会返回 `Malformed`，由调用方保留原
//! 始 XML 并保护，避免静默丢失或改写 FreeMind 的关系数据。

use crate::export::esc_xml;
use crate::model::Node;
use quick_xml::events::Event;
use quick_xml::Reader;

/// FreeMind 克隆插件在 `<hook NAME="...">` 中使用的标签名。
pub(crate) const CLONE_PLUGIN_HOOK_NAME: &str = "accessories/plugins/ClonePlugin.properties";

/// 克隆插件 hook 中承载键值对的子元素名。
const CLONE_PARAMETERS_ELEMENT: &str = "Parameters";

/// 解析得到的标准克隆 hook 参数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FreeMindCloneHook {
    /// `CLONE_ID`（去空白；空字符串视为缺失）。
    pub(crate) clone_id: Option<String>,
    /// `CLONE_IDS` 拆分后的成员文件内 ID（去空白、忽略空项，保留原顺序与重复项由使用方去重）。
    pub(crate) clone_ids: Vec<String>,
    /// `CLONE_ITSELF="true"` 表示完整克隆；缺失或 `false` 视为 children-only（FreeMind 语义）。
    pub(crate) clone_itself: bool,
}

/// 单个 `<hook>` 原文的解析结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CloneHookParse {
    /// 不是 FreeMind 克隆插件 hook（其它插件 hook 或普通未知元素），应原样保留。
    NotCloneHook,
    /// 标准克隆 hook。
    Standard(FreeMindCloneHook),
    /// 是克隆插件 hook，但结构/属性无法安全识别；调用方应原样保留并保护。
    Malformed,
}

fn local_name(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    match s.rsplit(':').next() {
        Some(v) => v.to_string(),
        None => s.into_owned(),
    }
}

/// 读取元素属性（保留原属性顺序；值做 XML 反转义）。
fn attr_pairs(e: &quick_xml::events::BytesStart<'_>) -> Vec<(String, String)> {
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

/// 根元素是否是克隆插件 hook：`Some(extra_attrs)` 表示是插件 hook，`extra_attrs` 表示还有
/// `NAME` 之外的属性；`None` 表示不是克隆插件 hook。
fn root_clone_hook(e: &quick_xml::events::BytesStart<'_>) -> Option<bool> {
    let attrs = attr_pairs(e);
    let mut name_matches = false;
    let mut extra = false;
    for (k, v) in attrs {
        if k.eq_ignore_ascii_case("NAME") {
            if v.trim() == CLONE_PLUGIN_HOOK_NAME {
                name_matches = true;
            }
        } else {
            extra = true;
        }
    }
    if name_matches {
        Some(extra)
    } else {
        None
    }
}

#[derive(Default)]
struct RawParams {
    clone_id: Option<String>,
    clone_ids: Vec<String>,
    clone_itself: bool,
    bad: bool,
    seen_id: bool,
    seen_ids: bool,
    seen_itself: bool,
}

fn parse_params(e: &quick_xml::events::BytesStart<'_>) -> RawParams {
    let mut p = RawParams::default();
    for (k, v) in attr_pairs(e) {
        let ku = k.to_ascii_uppercase();
        match ku.as_str() {
            "CLONE_ID" => {
                if p.seen_id {
                    p.bad = true;
                }
                p.seen_id = true;
                let t = v.trim();
                if !t.is_empty() {
                    p.clone_id = Some(t.to_string());
                }
            }
            "CLONE_IDS" => {
                if p.seen_ids {
                    p.bad = true;
                }
                p.seen_ids = true;
                p.clone_ids = v
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            "CLONE_ITSELF" => {
                if p.seen_itself {
                    p.bad = true;
                }
                p.seen_itself = true;
                let t = v.trim();
                if t.eq_ignore_ascii_case("true") {
                    p.clone_itself = true;
                } else if t.eq_ignore_ascii_case("false") {
                    p.clone_itself = false;
                } else {
                    p.bad = true;
                }
            }
            _ => p.bad = true,
        }
    }
    p
}

/// 解析一段以 `<hook>` 为根的原始 XML。
pub(crate) fn parse_clone_hook(raw: &str) -> CloneHookParse {
    let mut reader = Reader::from_str(raw);
    reader.config_mut().trim_text(false);
    let mut saw_root = false;
    let mut root_is_plugin = false;
    let mut malformed = false;
    let mut params_count = 0usize;
    let mut params: Option<RawParams> = None;
    let mut depth = 0usize;
    loop {
        let ev = match reader.read_event() {
            Ok(ev) => ev,
            Err(_) => {
                return if saw_root && root_is_plugin {
                    CloneHookParse::Malformed
                } else {
                    CloneHookParse::NotCloneHook
                };
            }
        };
        match ev {
            Event::Start(e) => {
                let name = local_name(e.name().as_ref());
                if !saw_root {
                    saw_root = true;
                    match root_clone_hook(&e) {
                        None => return CloneHookParse::NotCloneHook,
                        Some(extra) => {
                            root_is_plugin = true;
                            if extra || !name.eq_ignore_ascii_case("hook") {
                                malformed = true;
                            }
                        }
                    }
                } else if depth == 1 && name.eq_ignore_ascii_case(CLONE_PARAMETERS_ELEMENT) {
                    params_count += 1;
                    if params_count > 1 {
                        malformed = true;
                    }
                    let parsed = parse_params(&e);
                    if parsed.bad {
                        malformed = true;
                    }
                    params = Some(parsed);
                } else {
                    // 其它子元素或 Parameters 内部嵌套：保留原样由调用方保护。
                    malformed = true;
                }
                depth += 1;
            }
            Event::Empty(e) => {
                let name = local_name(e.name().as_ref());
                if !saw_root {
                    match root_clone_hook(&e) {
                        None => return CloneHookParse::NotCloneHook,
                        Some(_) => return CloneHookParse::Malformed,
                    }
                } else if depth == 1 && name.eq_ignore_ascii_case(CLONE_PARAMETERS_ELEMENT) {
                    params_count += 1;
                    if params_count > 1 {
                        malformed = true;
                    }
                    let parsed = parse_params(&e);
                    if parsed.bad {
                        malformed = true;
                    }
                    params = Some(parsed);
                } else {
                    malformed = true;
                }
            }
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                if depth == 0 && saw_root {
                    break;
                }
            }
            Event::Text(t) => {
                // 允许元素之间的缩进空白；非空白文本或 CDATA 一律视为未知内容。
                if !String::from_utf8_lossy(t.as_ref()).trim().is_empty() {
                    malformed = true;
                }
            }
            Event::CData(_) => malformed = true,
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) => {}
            Event::Eof => break,
        }
    }
    if !saw_root || !root_is_plugin {
        return CloneHookParse::NotCloneHook;
    }
    if malformed || params_count != 1 {
        return CloneHookParse::Malformed;
    }
    let Some(p) = params else {
        return CloneHookParse::Malformed;
    };
    CloneHookParse::Standard(FreeMindCloneHook {
        clone_id: p.clone_id,
        clone_ids: p.clone_ids,
        clone_itself: p.clone_itself,
    })
}

/// 该未知 XML 片段是否是（标准或损坏的）FreeMind 克隆插件 hook。
pub(crate) fn is_clone_plugin_hook(raw: &str) -> bool {
    !matches!(parse_clone_hook(raw), CloneHookParse::NotCloneHook)
}

fn esc_attr(s: &str) -> String {
    esc_xml(s)
        .replace('\n', "&#10;")
        .replace('\r', "&#13;")
        .replace('\t', "&#9;")
}

/// 生成 FreeMind 1.0.1 兼容的完整克隆 hook（规范化属性顺序：CLONE_ID/CLONE_IDS/CLONE_ITSELF）。
pub(crate) fn format_clone_hook(clone_id: &str, member_ids: &[String]) -> String {
    let mut ids = String::new();
    for id in member_ids {
        ids.push_str(id.trim());
        ids.push(',');
    }
    format!(
        "<hook NAME=\"{}\"><Parameters CLONE_ID=\"{}\" CLONE_IDS=\"{}\" CLONE_ITSELF=\"true\"/></hook>",
        esc_attr(CLONE_PLUGIN_HOOK_NAME),
        esc_attr(clone_id.trim()),
        esc_attr(&ids)
    )
}

/// 删除单个节点上所有 FreeMind 克隆插件 hook（复制/粘贴/插入/镜像副本不得携带原关系）。
pub(crate) fn strip_clone_hooks_from_node(n: &mut Node) {
    n.extra_xml.retain(|x| !is_clone_plugin_hook(&x.raw));
}

/// 递归删除子树内所有 FreeMind 克隆插件 hook。
pub(crate) fn strip_clone_hooks_from_tree(n: &mut Node) {
    strip_clone_hooks_from_node(n);
    for c in &mut n.children {
        strip_clone_hooks_from_tree(c);
    }
}
