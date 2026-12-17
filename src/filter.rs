//! T23/V-01 条件过滤：条件类型、匹配语义、视图隐藏、预设与 `.mmfilter` 兼容。
//!
//! 过滤只读取节点内容与当前界面上下文；应用过滤只写运行期视图标记，
//! 不修改文档内容、折叠状态、脏标记或撤销栈。

use crate::model::{parse_node_timestamp, MindMap, Node, NodeId};
use anyhow::{anyhow, bail, Result};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::cmp::Ordering;
use std::collections::HashSet;

// ---------------------------------------------------------------------------
// 条件过滤（T23）
// ---------------------------------------------------------------------------

/// 条件组合逻辑（T23）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FilterLogic {
    /// 所有条件都满足（AND）
    #[default]
    And,
    /// 任一条件满足（OR）
    Or,
}

impl FilterLogic {
    /// 界面显示与预设序列化用的短标签。
    pub fn label(self) -> &'static str {
        match self {
            FilterLogic::And => "AND",
            FilterLogic::Or => "OR",
        }
    }
}

/// 颜色条件针对的字段（T23）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FilterColorField {
    /// 节点文字颜色 `COLOR`
    #[default]
    Text,
    /// 节点背景色 `BACKGROUND_COLOR`
    Background,
    /// 文字色或背景色任一匹配
    Any,
}

impl FilterColorField {
    /// 界面显示与预设序列化用的标签。
    pub fn label(self) -> &'static str {
        match self {
            FilterColorField::Text => crate::i18n::trc("文字色"),
            FilterColorField::Background => crate::i18n::trc("背景色"),
            FilterColorField::Any => crate::i18n::trc("文字或背景色"),
        }
    }
}

/// 时间条件针对的时间字段（T23/T41）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FilterTimeField {
    /// 创建时间 `CREATED`
    Created,
    /// 修改时间 `MODIFIED`
    #[default]
    Modified,
}

impl FilterTimeField {
    /// 界面显示与预设序列化用的标签。
    pub fn label(self) -> &'static str {
        match self {
            FilterTimeField::Created => crate::i18n::trc("创建时间"),
            FilterTimeField::Modified => crate::i18n::trc("修改时间"),
        }
    }
}

/// 相对当前时间的比较方式（T23）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FilterTimeOp {
    /// 最近 `days` 天内（时间戳不早于当前时间减 `days` 天）
    #[default]
    WithinDays,
    /// 早于 `days` 天前（时间戳早于当前时间减 `days` 天）
    OlderThanDays,
}

impl FilterTimeOp {
    /// 界面显示与预设序列化用的标签。
    pub fn label(self) -> &'static str {
        match self {
            FilterTimeOp::WithinDays => crate::i18n::trc("最近 N 天内"),
            FilterTimeOp::OlderThanDays => crate::i18n::trc("早于 N 天前"),
        }
    }
}

/// 节点文字/属性比较操作（V-01）。
///
/// 对应 FreeMind `NodeCompareCondition` / `AttributeCompareCondition` 的
/// `comparation_result`（-1/0/1）+ `succeed` 组合；`Contains` 仅用于节点文字的
/// `NodeContainsCondition` / `IgnoreCaseNodeContainsCondition`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FilterCompareOp {
    /// 包含（仅节点文字；空值不匹配）
    Contains,
    /// 等于
    #[default]
    Eq,
    /// 不等于
    Ne,
    /// 大于
    Gt,
    /// 大于等于
    Ge,
    /// 小于
    Lt,
    /// 小于等于
    Le,
}

impl FilterCompareOp {
    /// 节点文字支持的比较操作（界面下拉顺序）。
    pub const TEXT_ALL: [FilterCompareOp; 7] = [
        FilterCompareOp::Contains,
        FilterCompareOp::Eq,
        FilterCompareOp::Ne,
        FilterCompareOp::Gt,
        FilterCompareOp::Ge,
        FilterCompareOp::Lt,
        FilterCompareOp::Le,
    ];
    /// 属性比较支持的操作（不含“包含”）。
    pub const ATTRIBUTE_ALL: [FilterCompareOp; 6] = [
        FilterCompareOp::Eq,
        FilterCompareOp::Ne,
        FilterCompareOp::Gt,
        FilterCompareOp::Ge,
        FilterCompareOp::Lt,
        FilterCompareOp::Le,
    ];

    /// 界面/摘要用标签。
    pub fn label(self) -> &'static str {
        match self {
            FilterCompareOp::Contains => crate::i18n::trc("包含"),
            FilterCompareOp::Eq => crate::i18n::trc("等于"),
            FilterCompareOp::Ne => crate::i18n::trc("不等于"),
            FilterCompareOp::Gt => crate::i18n::trc("大于"),
            FilterCompareOp::Ge => crate::i18n::trc("大于等于"),
            FilterCompareOp::Lt => crate::i18n::trc("小于"),
            FilterCompareOp::Le => crate::i18n::trc("小于等于"),
        }
    }

    /// 属性比较是否支持该操作（属性没有“包含”）。
    pub fn supports_attribute(self) -> bool {
        !matches!(self, FilterCompareOp::Contains)
    }

    /// 由 FreeMind 的 `comparation_result` + `succeed` 还原操作。
    fn from_free(comparation_result: i32, succeed: bool) -> Option<Self> {
        match (comparation_result, succeed) {
            (-1, true) => Some(FilterCompareOp::Lt),
            (-1, false) => Some(FilterCompareOp::Ge),
            (0, true) => Some(FilterCompareOp::Eq),
            (0, false) => Some(FilterCompareOp::Ne),
            (1, true) => Some(FilterCompareOp::Gt),
            (1, false) => Some(FilterCompareOp::Le),
            _ => None,
        }
    }

    /// 转换为 FreeMind 的 `(comparation_result, succeed)`；`Contains` 无对应比较器。
    fn to_free(self) -> Option<(i32, bool)> {
        match self {
            FilterCompareOp::Contains => None,
            FilterCompareOp::Lt => Some((-1, true)),
            FilterCompareOp::Ge => Some((-1, false)),
            FilterCompareOp::Eq => Some((0, true)),
            FilterCompareOp::Ne => Some((0, false)),
            FilterCompareOp::Gt => Some((1, true)),
            FilterCompareOp::Le => Some((1, false)),
        }
    }

    fn json_tag(self) -> &'static str {
        match self {
            FilterCompareOp::Contains => "contains",
            FilterCompareOp::Eq => "eq",
            FilterCompareOp::Ne => "ne",
            FilterCompareOp::Gt => "gt",
            FilterCompareOp::Ge => "ge",
            FilterCompareOp::Lt => "lt",
            FilterCompareOp::Le => "le",
        }
    }

    fn from_json_tag(raw: &str) -> Option<Self> {
        match raw {
            "contains" => Some(FilterCompareOp::Contains),
            "eq" => Some(FilterCompareOp::Eq),
            "ne" => Some(FilterCompareOp::Ne),
            "gt" => Some(FilterCompareOp::Gt),
            "ge" => Some(FilterCompareOp::Ge),
            "lt" => Some(FilterCompareOp::Lt),
            "le" => Some(FilterCompareOp::Le),
            _ => None,
        }
    }
}

/// 单个条件过滤的条件（T23/V-01）：图标、颜色、时间、属性、文字、选区、NOT/嵌套组合。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterCondition {
    /// 含指定内置图标；`*` 表示任意图标
    Icon { icon: String },
    /// 文字色/背景色匹配指定值（比较忽略大小写与首尾空白）
    Color {
        field: FilterColorField,
        hex: String,
    },
    /// 相对当前时间的创建/修改时间条件
    Time {
        field: FilterTimeField,
        op: FilterTimeOp,
        days: u32,
    },
    /// 含指定属性键；`value` 为 `Some` 时要求值完全相等，`None` 仅要求键存在
    Attribute { key: String, value: Option<String> },
    /// 节点文字条件（V-01）：包含/等于/不等于/大小比较；`ignore_case` 仅影响字符串比较。
    Text {
        op: FilterCompareOp,
        value: String,
        ignore_case: bool,
    },
    /// 图标“不包含”（V-01，FreeMind `IconNotContainedCondition`）；`*` 表示没有任何图标。
    IconNotContained { icon: String },
    /// 属性不存在（V-01，FreeMind `AttributeNotExistsCondition`）。
    AttributeNotExists { key: String },
    /// 属性比较（V-01，FreeMind `AttributeCompareCondition`）：缺失值不匹配；
    /// 数值/字符串比较规则见 [`compare_condition_value`]。
    AttributeCompare {
        key: String,
        op: FilterCompareOp,
        value: String,
        ignore_case: bool,
    },
    /// 仅匹配当前选区/选中节点（V-01，FreeMind `SelectedViewCondition` 等价）。
    Selected,
    /// 条件取反（V-01，FreeMind `ConditionNotSatisfiedDecorator`）。
    Not(Box<FilterCondition>),
    /// 嵌套 AND/OR 组合（V-01，FreeMind `ConjunctConditions` / `DisjunctConditions`）。
    Group {
        logic: FilterLogic,
        conditions: Vec<FilterCondition>,
    },
}

impl FilterCondition {
    /// 条件类型的中文名（UI/状态提示）。
    pub fn kind_label(&self) -> &'static str {
        match self {
            FilterCondition::Icon { .. } => crate::i18n::trc("图标"),
            FilterCondition::Color { .. } => crate::i18n::trc("颜色"),
            FilterCondition::Time { .. } => crate::i18n::trc("时间"),
            FilterCondition::Attribute { .. } => crate::i18n::trc("属性"),
            FilterCondition::Text { .. } => crate::i18n::trc("文字"),
            FilterCondition::IconNotContained { .. } => crate::i18n::trc("图标不含"),
            FilterCondition::AttributeNotExists { .. } => crate::i18n::trc("属性不存在"),
            FilterCondition::AttributeCompare { .. } => crate::i18n::trc("属性比较"),
            FilterCondition::Selected => crate::i18n::trc("选区"),
            FilterCondition::Not(_) => "NOT",
            FilterCondition::Group { .. } => crate::i18n::trc("组合"),
        }
    }

    /// 判断节点是否满足本条件；`now_ms` 为当前 UTC 毫秒（便于测试注入）。
    ///
    /// 该入口没有选区上下文，`Selected` 条件始终不匹配；需要选区过滤时使用
    /// [`Self::matches_with_selection`] 或 [`MindMap::filter_matches_with_options`]。
    #[allow(dead_code)] // 兼容 T23 单条件测试入口；运行时由 matches_with_selection 驱动选区上下文
    pub fn matches(&self, node: &Node, now_ms: i64) -> bool {
        self.matches_with_selection(node, now_ms, &HashSet::new())
    }

    /// 带当前选区上下文的匹配（V-01）：`selected` 为应用过滤时的选中节点集合。
    pub fn matches_with_selection(
        &self,
        node: &Node,
        now_ms: i64,
        selected: &HashSet<NodeId>,
    ) -> bool {
        match self {
            FilterCondition::Icon { icon } => {
                let icon = icon.trim();
                if icon == "*" {
                    !node.icons.is_empty()
                } else if icon.is_empty() {
                    false
                } else {
                    node.icons.iter().any(|code| code == icon)
                }
            }
            FilterCondition::Color { field, hex } => {
                let target = hex.trim();
                if target.is_empty() {
                    return false;
                }
                let matches = |value: &Option<String>| {
                    value
                        .as_deref()
                        .map(|v| v.trim().eq_ignore_ascii_case(target))
                        .unwrap_or(false)
                };
                match field {
                    FilterColorField::Text => matches(&node.color),
                    FilterColorField::Background => matches(&node.background),
                    FilterColorField::Any => matches(&node.color) || matches(&node.background),
                }
            }
            FilterCondition::Time { field, op, days } => {
                let raw = match field {
                    FilterTimeField::Created => node.created.as_deref(),
                    FilterTimeField::Modified => node.modified.as_deref(),
                };
                let Some(stamp) = raw.and_then(parse_node_timestamp) else {
                    return false;
                };
                let window = i64::from(*days).saturating_mul(86_400_000);
                let threshold = now_ms.saturating_sub(window);
                match op {
                    FilterTimeOp::WithinDays => stamp >= threshold,
                    FilterTimeOp::OlderThanDays => stamp < threshold,
                }
            }
            FilterCondition::Attribute { key, value } => {
                let key = key.trim();
                if key.is_empty() {
                    return false;
                }
                node.attributes.iter().any(|(k, v)| {
                    k == key && value.as_deref().map(|want| v == want).unwrap_or(true)
                })
            }
            FilterCondition::Text {
                op,
                value,
                ignore_case,
            } => node_text_matches(*op, value, *ignore_case, &node.text),
            FilterCondition::IconNotContained { icon } => {
                let icon = icon.trim();
                if icon.is_empty() {
                    false
                } else if icon == "*" {
                    node.icons.is_empty()
                } else {
                    !node.icons.iter().any(|code| code == icon)
                }
            }
            FilterCondition::AttributeNotExists { key } => {
                let key = key.trim();
                !key.is_empty() && !node.attributes.iter().any(|(k, _)| k == key)
            }
            FilterCondition::AttributeCompare {
                key,
                op,
                value,
                ignore_case,
            } => {
                let key = key.trim();
                if key.is_empty() || !op.supports_attribute() {
                    return false;
                }
                node.attributes.iter().any(|(k, v)| {
                    k == key
                        && compare_condition_value(value, v, *ignore_case)
                            .map(|ordering| ordering_matches(ordering, *op))
                            .unwrap_or(false)
                })
            }
            FilterCondition::Selected => selected.contains(&node.id),
            FilterCondition::Not(inner) => !inner.matches_with_selection(node, now_ms, selected),
            FilterCondition::Group { logic, conditions } => match logic {
                FilterLogic::And => conditions
                    .iter()
                    .all(|c| c.matches_with_selection(node, now_ms, selected)),
                FilterLogic::Or => conditions
                    .iter()
                    .any(|c| c.matches_with_selection(node, now_ms, selected)),
            },
        }
    }

    /// 一行中文摘要（预设列表/状态显示）。
    pub fn summary(&self) -> String {
        match self {
            FilterCondition::Icon { icon } => {
                if icon.trim() == "*" {
                    crate::i18n::trc("含任意图标").to_string()
                } else {
                    crate::ui_fmt!("图标 = {}", icon.trim())
                }
            }
            FilterCondition::Color { field, hex } => {
                crate::ui_fmt!("{} = {}", field.label(), hex.trim())
            }
            FilterCondition::Time { field, op, days } => {
                format!(
                    "{} {}",
                    field.label(),
                    op.label().replace('N', &days.to_string())
                )
            }
            FilterCondition::Attribute { key, value } => match value {
                Some(v) => crate::ui_fmt!("属性 {} = {v}", key.trim()),
                None => crate::ui_fmt!("存在属性 {}", key.trim()),
            },
            FilterCondition::Text {
                op,
                value,
                ignore_case,
            } => {
                let base = crate::ui_fmt!("文字 {} {}", op.label(), value);
                if *ignore_case {
                    format!("{base}{}", crate::i18n::trc("（忽略大小写）"))
                } else {
                    base
                }
            }
            FilterCondition::IconNotContained { icon } => {
                if icon.trim() == "*" {
                    crate::i18n::trc("不含任意图标").to_string()
                } else {
                    crate::ui_fmt!("不含图标 {}", icon.trim())
                }
            }
            FilterCondition::AttributeNotExists { key } => {
                crate::ui_fmt!("属性 {} 不存在", key.trim())
            }
            FilterCondition::AttributeCompare {
                key,
                op,
                value,
                ignore_case,
            } => {
                let base = crate::ui_fmt!("属性 {} {} {}", key.trim(), op.label(), value);
                if *ignore_case {
                    format!("{base}{}", crate::i18n::trc("（忽略大小写）"))
                } else {
                    base
                }
            }
            FilterCondition::Selected => crate::i18n::trc("当前选区/选中节点").to_string(),
            FilterCondition::Not(inner) => crate::ui_fmt!("NOT ({})", inner.summary()),
            FilterCondition::Group { logic, conditions } => {
                let parts: Vec<String> = conditions.iter().map(|c| c.summary()).collect();
                let joiner = match logic {
                    FilterLogic::And => " AND ",
                    FilterLogic::Or => " OR ",
                };
                format!("({})", parts.join(joiner))
            }
        }
    }
}

/// 节点文字条件匹配（V-01）。
///
/// - `Contains`：FreeMind `NodeContainsCondition` / `IgnoreCaseNodeContainsCondition`
///   的子串语义；空子串不作为条件命中（FreeMind 创建时会拒绝空值条件）；
/// - 其他操作：按 [`compare_condition_value`] 的 FreeMind 数值/字符串规则比较。
fn node_text_matches(
    op: FilterCompareOp,
    condition_value: &str,
    ignore_case: bool,
    node_text: &str,
) -> bool {
    match op {
        FilterCompareOp::Contains => {
            if condition_value.is_empty() {
                return false;
            }
            if ignore_case {
                node_text
                    .to_lowercase()
                    .contains(&condition_value.to_lowercase())
            } else {
                node_text.contains(condition_value)
            }
        }
        _ => compare_condition_value(condition_value, node_text, ignore_case)
            .map(|ordering| ordering_matches(ordering, op))
            .unwrap_or(false),
    }
}

/// 按 FreeMind `CompareConditionAdapter.compareTo` 语义比较条件值与节点/属性值。
///
/// 返回 `actual` 相对于 `condition` 的顺序，不可比较（例如条件为数值而实际值不是数值）
/// 返回 `None`。规则：
/// 1. 条件与实际值都能解析为 Java `int`（32 位）→ 按整数比较；
/// 2. 否则条件可解析为 Java `double` → 实际值也必须可解析为 double，按浮点比较；
/// 3. 否则按字符串比较；`ignore_case` 仅影响字符串比较（数值比较忽略大小写开关）。
///
/// 该实现复刻 FreeMind 1.0.1 `CompareConditionAdapter` 的“先尝试整数、再尝试浮点、
/// 最后退化为字符串”的行为，因此 `"2"` 与 `"2.0"` 在“等于”条件（条件值为数值）下相等，
/// 且 `"10"` 按数值大于 `"2"`。
pub(crate) fn compare_condition_value(
    condition_value: &str,
    actual_value: &str,
    ignore_case: bool,
) -> Option<Ordering> {
    if let (Ok(condition), Ok(actual)) =
        (condition_value.parse::<i32>(), actual_value.parse::<i32>())
    {
        return Some(actual.cmp(&condition));
    }
    if let Ok(condition) = condition_value.trim().parse::<f64>() {
        let actual = actual_value.trim().parse::<f64>().ok()?;
        return Some(actual.total_cmp(&condition));
    }
    Some(cmp_free_string(actual_value, condition_value, ignore_case))
}

/// Java `String.compareTo`（UTF-16 代码单元顺序）或 `compareToIgnoreCase` 的近似实现。
fn cmp_free_string(actual: &str, condition: &str, ignore_case: bool) -> Ordering {
    if ignore_case {
        cmp_utf16(&actual.to_lowercase(), &condition.to_lowercase())
    } else {
        cmp_utf16(actual, condition)
    }
}

fn cmp_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn ordering_matches(ordering: Ordering, op: FilterCompareOp) -> bool {
    match op {
        FilterCompareOp::Contains => false,
        FilterCompareOp::Eq => ordering == Ordering::Equal,
        FilterCompareOp::Ne => ordering != Ordering::Equal,
        FilterCompareOp::Gt => ordering == Ordering::Greater,
        FilterCompareOp::Ge => ordering != Ordering::Less,
        FilterCompareOp::Lt => ordering == Ordering::Less,
        FilterCompareOp::Le => ordering != Ordering::Greater,
    }
}

/// 保存的过滤预设（T23）；JSON 单行用于偏好文件持久化。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterPreset {
    pub name: String,
    pub logic: FilterLogic,
    pub conditions: Vec<FilterCondition>,
    /// 整体取反（NOT 整个 AND/OR 结果；V-01）
    pub negate: bool,
    /// 同时显示匹配节点的后代（V-01，FreeMind Show Descendants）
    pub show_descendants: bool,
    /// 过滤视图临时展开过滤祖先/节点（V-01；仅视图，不改文档折叠）
    pub unfold_ancestors: bool,
}

impl FilterPreset {
    /// 构造一个预设。
    pub fn new(
        name: impl Into<String>,
        logic: FilterLogic,
        conditions: Vec<FilterCondition>,
    ) -> Self {
        Self {
            name: name.into(),
            logic,
            conditions,
            negate: false,
            show_descendants: false,
            unfold_ancestors: false,
        }
    }

    /// 序列化为单行 JSON（不包含换行；供偏好 `filter_preset=` 行使用；T23）。
    pub fn to_json(&self) -> String {
        let conditions: Vec<serde_json::Value> =
            self.conditions.iter().map(condition_to_json).collect();
        serde_json::json!({
            "name": self.name,
            "logic": match self.logic {
                FilterLogic::And => "and",
                FilterLogic::Or => "or",
            },
            "conditions": conditions,
            "negate": self.negate,
            "show_descendants": self.show_descendants,
            "unfold_ancestors": self.unfold_ancestors,
        })
        .to_string()
    }

    /// 从单行 JSON 解析预设；格式错误或字段缺失返回 `None`（不 panic，T23）。
    pub fn from_json(text: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
        let object = value.as_object()?;
        let name = object.get("name")?.as_str()?.trim().to_string();
        if name.is_empty() {
            return None;
        }
        let logic = match object.get("logic").and_then(|v| v.as_str()) {
            Some("or") => FilterLogic::Or,
            Some("and") | None => FilterLogic::And,
            _ => return None,
        };
        let optional_bool = |key: &str| -> Option<bool> {
            match object.get(key) {
                None => Some(false),
                Some(v) => v.as_bool(),
            }
        };
        let negate = optional_bool("negate")?;
        let show_descendants = optional_bool("show_descendants")?;
        let unfold_ancestors = optional_bool("unfold_ancestors")?;
        let raw_conditions = object.get("conditions")?.as_array()?;
        if raw_conditions.len() > MAX_FILTER_CONDITIONS {
            return None;
        }
        let mut conditions = Vec::with_capacity(raw_conditions.len());
        for item in raw_conditions {
            conditions.push(parse_condition_json(item, 0)?);
        }
        Some(FilterPreset {
            name,
            logic,
            conditions,
            negate,
            show_descendants,
            unfold_ancestors,
        })
    }
}

/// 过滤预设/嵌套条件的最大深度与扁平条件数（损坏/恶意输入保护；V-01）。
pub(crate) const MAX_FILTER_DEPTH: usize = 48;
/// 单个条件列表的最大条目数（损坏/恶意输入保护；V-01）。
pub(crate) const MAX_FILTER_CONDITIONS: usize = 1024;

/// 单个条件序列化为 JSON（递归支持 NOT/Group；V-01）。
fn condition_to_json(condition: &FilterCondition) -> serde_json::Value {
    match condition {
        FilterCondition::Icon { icon } => serde_json::json!({"kind": "icon", "icon": icon}),
        FilterCondition::Color { field, hex } => {
            let field = match field {
                FilterColorField::Text => "text",
                FilterColorField::Background => "background",
                FilterColorField::Any => "any",
            };
            serde_json::json!({"kind": "color", "field": field, "hex": hex})
        }
        FilterCondition::Time { field, op, days } => {
            let field = match field {
                FilterTimeField::Created => "created",
                FilterTimeField::Modified => "modified",
            };
            let op = match op {
                FilterTimeOp::WithinDays => "within",
                FilterTimeOp::OlderThanDays => "older",
            };
            serde_json::json!({"kind": "time", "field": field, "op": op, "days": days})
        }
        FilterCondition::Attribute { key, value } => {
            serde_json::json!({"kind": "attr", "key": key, "value": value})
        }
        FilterCondition::Text {
            op,
            value,
            ignore_case,
        } => serde_json::json!({
            "kind": "text",
            "op": op.json_tag(),
            "value": value,
            "ignore_case": ignore_case,
        }),
        FilterCondition::IconNotContained { icon } => {
            serde_json::json!({"kind": "icon_not_contained", "icon": icon})
        }
        FilterCondition::AttributeNotExists { key } => {
            serde_json::json!({"kind": "attr_not_exists", "key": key})
        }
        FilterCondition::AttributeCompare {
            key,
            op,
            value,
            ignore_case,
        } => serde_json::json!({
            "kind": "attr_compare",
            "key": key,
            "op": op.json_tag(),
            "value": value,
            "ignore_case": ignore_case,
        }),
        FilterCondition::Selected => serde_json::json!({"kind": "selected"}),
        FilterCondition::Not(inner) => {
            serde_json::json!({"kind": "not", "inner": condition_to_json(inner)})
        }
        FilterCondition::Group { logic, conditions } => {
            let conditions: Vec<serde_json::Value> =
                conditions.iter().map(condition_to_json).collect();
            serde_json::json!({
                "kind": "group",
                "logic": match logic {
                    FilterLogic::And => "and",
                    FilterLogic::Or => "or",
                },
                "conditions": conditions,
            })
        }
    }
}

/// 从 JSON 解析单个条件（递归、限制深度与数量；未知字段/类型返回 None；V-01）。
fn parse_condition_json(value: &serde_json::Value, depth: usize) -> Option<FilterCondition> {
    if depth > MAX_FILTER_DEPTH {
        return None;
    }
    let obj = value.as_object()?;
    let condition = match obj.get("kind")?.as_str()? {
        "icon" => FilterCondition::Icon {
            icon: obj.get("icon")?.as_str()?.to_string(),
        },
        "color" => {
            let field = match obj.get("field")?.as_str()? {
                "text" => FilterColorField::Text,
                "background" => FilterColorField::Background,
                "any" => FilterColorField::Any,
                _ => return None,
            };
            FilterCondition::Color {
                field,
                hex: obj.get("hex")?.as_str()?.to_string(),
            }
        }
        "time" => {
            let field = match obj.get("field")?.as_str()? {
                "created" => FilterTimeField::Created,
                "modified" => FilterTimeField::Modified,
                _ => return None,
            };
            let op = match obj.get("op")?.as_str()? {
                "within" => FilterTimeOp::WithinDays,
                "older" => FilterTimeOp::OlderThanDays,
                _ => return None,
            };
            let days = obj.get("days")?.as_u64()?.min(u64::from(u32::MAX)) as u32;
            FilterCondition::Time { field, op, days }
        }
        "attr" => {
            let key = obj.get("key")?.as_str()?.to_string();
            let value = match obj.get("value") {
                None | Some(serde_json::Value::Null) => None,
                Some(v) => Some(v.as_str()?.to_string()),
            };
            FilterCondition::Attribute { key, value }
        }
        "text" => {
            let op = FilterCompareOp::from_json_tag(obj.get("op")?.as_str()?)?;
            let value = obj.get("value")?.as_str()?.to_string();
            let ignore_case = obj
                .get("ignore_case")
                .map(|v| v.as_bool())
                .unwrap_or(Some(false))?;
            FilterCondition::Text {
                op,
                value,
                ignore_case,
            }
        }
        "icon_not_contained" => FilterCondition::IconNotContained {
            icon: obj.get("icon")?.as_str()?.to_string(),
        },
        "attr_not_exists" => FilterCondition::AttributeNotExists {
            key: obj.get("key")?.as_str()?.to_string(),
        },
        "attr_compare" => {
            let op = FilterCompareOp::from_json_tag(obj.get("op")?.as_str()?)?;
            if !op.supports_attribute() {
                return None;
            }
            let key = obj.get("key")?.as_str()?.to_string();
            let value = obj.get("value")?.as_str()?.to_string();
            let ignore_case = obj
                .get("ignore_case")
                .map(|v| v.as_bool())
                .unwrap_or(Some(false))?;
            FilterCondition::AttributeCompare {
                key,
                op,
                value,
                ignore_case,
            }
        }
        "selected" => FilterCondition::Selected,
        "not" => FilterCondition::Not(Box::new(parse_condition_json(
            obj.get("inner")?,
            depth + 1,
        )?)),
        "group" => {
            let logic = match obj.get("logic")?.as_str()? {
                "and" => FilterLogic::And,
                "or" => FilterLogic::Or,
                _ => return None,
            };
            let raw = obj.get("conditions")?.as_array()?;
            if raw.len() > MAX_FILTER_CONDITIONS {
                return None;
            }
            let mut conditions = Vec::with_capacity(raw.len());
            for item in raw {
                conditions.push(parse_condition_json(item, depth + 1)?);
            }
            FilterCondition::Group { logic, conditions }
        }
        _ => return None,
    };
    Some(condition)
}

impl MindMap {
    /// 计算满足条件过滤的节点 id（先序文档顺序；T23）。
    ///
    /// - `logic = And`：所有条件都满足；`Or`：任一条件满足；
    /// - 条件为空返回空列表（由调用方提示添加条件）；
    /// - 只读取节点内容/时间/属性，不修改地图，也不受折叠或过滤隐藏标记影响。
    #[allow(dead_code)] // 兼容 T23 既有测试入口；运行时使用带选区/整体取反的选项入口
    pub fn filter_matches(
        &self,
        conditions: &[FilterCondition],
        logic: FilterLogic,
        now_ms: i64,
    ) -> Vec<NodeId> {
        self.filter_matches_with_options(conditions, logic, false, now_ms, &[])
    }

    /// 带整体取反与选区上下文的匹配（V-01）。
    ///
    /// - `conditions` 为空返回空列表（由调用方提示添加条件；即使 `negate` 为 true 也不把整图当命中）；
    /// - `logic` 应用于顶层条件，`negate` 对整个 AND/OR 结果取反；
    /// - `selected` 为应用过滤时的选区快照，供 `Selected` 条件使用；
    /// - 只读取节点内容/时间/属性/选区，不修改地图，也不受折叠或过滤隐藏标记影响。
    pub fn filter_matches_with_options(
        &self,
        conditions: &[FilterCondition],
        logic: FilterLogic,
        negate: bool,
        now_ms: i64,
        selected: &[NodeId],
    ) -> Vec<NodeId> {
        if conditions.is_empty() {
            return Vec::new();
        }
        let selected: HashSet<NodeId> = selected.iter().copied().collect();
        let mut matches = Vec::new();
        self.for_each(|node| {
            let base = match logic {
                FilterLogic::And => conditions
                    .iter()
                    .all(|c| c.matches_with_selection(node, now_ms, &selected)),
                FilterLogic::Or => conditions
                    .iter()
                    .any(|c| c.matches_with_selection(node, now_ms, &selected)),
            };
            let hit = if negate { !base } else { base };
            if hit {
                matches.push(node.id);
            }
        });
        matches
    }

    /// 应用过滤视图可见性（T23）：仅匹配节点及其全部祖先可见，其余节点临时隐藏。
    ///
    /// 根节点始终可见；无匹配时只保留根节点。仅设置运行期 `filter_hidden` 临时标记，
    /// 不修改文档内容、时间戳、折叠或撤销栈。返回可见节点数。
    #[allow(dead_code)] // 兼容 T23 既有测试入口；运行时使用带选项的可见性入口
    pub fn apply_filter_visibility(&mut self, matches: &[NodeId]) -> usize {
        self.apply_filter_visibility_with_options(matches, false, false)
    }

    /// 应用过滤视图可见性（T23/V-01）：
    ///
    /// - 匹配节点及其全部祖先始终可见；`show_descendants` 为 true 时匹配节点的后代也可见；
    /// - 根节点始终可见；无匹配时只保留根节点；
    /// - `unfold_ancestors` 只设置运行期 `filter_unfolded`（视图临时展开），不改文档折叠；
    /// - 不修改文档内容、时间戳、脏标记或撤销栈。返回可见节点数。
    pub fn apply_filter_visibility_with_options(
        &mut self,
        matches: &[NodeId],
        show_descendants: bool,
        unfold_ancestors: bool,
    ) -> usize {
        let matched: HashSet<NodeId> = matches.iter().copied().collect();
        fn rec(
            node: &mut Node,
            matched: &HashSet<NodeId>,
            is_root: bool,
            ancestor_matched: bool,
            show_descendants: bool,
            unfold_ancestors: bool,
        ) -> (bool, usize) {
            let is_match = matched.contains(&node.id);
            let mut has_match = is_match;
            let mut visible_children = 0usize;
            for child in &mut node.children {
                let (child_has, child_visible) = rec(
                    child,
                    matched,
                    false,
                    ancestor_matched || is_match,
                    show_descendants,
                    unfold_ancestors,
                );
                if child_has {
                    has_match = true;
                }
                visible_children += child_visible;
            }
            // 匹配项、匹配项祖先、根始终可见；开启“显示后代”时匹配项后代也可见。
            let visible =
                is_root || is_match || has_match || (show_descendants && ancestor_matched);
            node.filter_hidden = !visible;
            let has_visible_child = node.children.iter().any(|c| !c.filter_hidden);
            node.filter_unfolded = unfold_ancestors && visible && has_visible_child;
            (has_match, visible_children + usize::from(visible))
        }
        rec(
            &mut self.root,
            &matched,
            true,
            false,
            show_descendants,
            unfold_ancestors,
        )
        .1
    }

    /// 清除所有条件过滤临时隐藏/临时展开标记；返回此前是否存在任一标记（T23/V-01）。
    pub fn clear_filter_visibility(&mut self) -> bool {
        fn rec(node: &mut Node) -> bool {
            let mut had = node.filter_hidden || node.filter_unfolded;
            node.filter_hidden = false;
            node.filter_unfolded = false;
            for child in &mut node.children {
                if rec(child) {
                    had = true;
                }
            }
            had
        }
        rec(&mut self.root)
    }
}

// ---------------------------------------------------------------------------
// 条件表达式、FreeMind `.mmfilter` 兼容（V-01）
// ---------------------------------------------------------------------------

/// 把界面的扁平条件（`conditions` + `logic` + 整体 `negate`）组成条件表达式树。
/// 没有任何条件时返回 `None`。
pub fn build_filter_expression(
    conditions: &[FilterCondition],
    logic: FilterLogic,
    negate: bool,
) -> Option<FilterCondition> {
    if conditions.is_empty() {
        return None;
    }
    let mut expression = if conditions.len() == 1 {
        conditions[0].clone()
    } else {
        FilterCondition::Group {
            logic,
            conditions: conditions.to_vec(),
        }
    };
    if negate {
        expression = FilterCondition::Not(Box::new(expression));
    }
    Some(expression)
}

/// 把条件表达式树扁平化为界面/预设使用的 `(logic, conditions, negate)`。
///
/// 顶层 `Group` 会被展开；顶层 `Not(Group)` 映射为整体取反；其余表达式
/// （包括嵌套的 NOT/Group）作为单个条件保留，不改变语义。
pub fn flatten_filter_expression(
    expression: FilterCondition,
) -> (FilterLogic, Vec<FilterCondition>, bool) {
    match expression {
        FilterCondition::Not(inner) => match *inner {
            FilterCondition::Group { logic, conditions } if !conditions.is_empty() => {
                (logic, conditions, true)
            }
            other => (
                FilterLogic::And,
                vec![FilterCondition::Not(Box::new(other))],
                false,
            ),
        },
        FilterCondition::Group { logic, conditions } if !conditions.is_empty() => {
            (logic, conditions, false)
        }
        other => (FilterLogic::And, vec![other], false),
    }
}

fn filter_xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // 非 ASCII 与控制字符写成数字字符引用：整个 .mmfilter 保持纯 ASCII，
            // FreeMind 用平台默认编码的 FileReader 读取时也不会乱码。
            other if !other.is_ascii() || (other as u32) < 0x20 => {
                out.push_str(&format!("&#x{:X};", other as u32));
            }
            other => out.push(other),
        }
    }
    out
}

fn free_bool(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

/// 把一个条件写成 FreeMind 1.0.1 `.mmfilter` 条件元素（V-01）。
fn write_mmfilter_condition(
    out: &mut String,
    condition: &FilterCondition,
    depth: usize,
) -> Result<()> {
    if depth > MAX_FILTER_DEPTH {
        bail!("过滤条件嵌套过深");
    }
    let pad = "  ".repeat(depth);
    match condition {
        FilterCondition::Text {
            op,
            value,
            ignore_case,
        } => {
            let value = filter_xml_escape(value);
            if *op == FilterCompareOp::Contains {
                let tag = if *ignore_case {
                    "ignore_case_node_contains_condition"
                } else {
                    "node_contains_condition"
                };
                out.push_str(&format!("{pad}<{tag} value=\"{value}\"/>\n"));
            } else {
                let (comparison, succeed) = op
                    .to_free()
                    .ok_or_else(|| anyhow!("文字比较操作无法导出"))?;
                out.push_str(&format!(
                    "{pad}<node_compare_condition value=\"{value}\" comparation_result=\"{comparison}\" succeed=\"{}\" ignore_case=\"{}\"/>\n",
                    free_bool(succeed),
                    free_bool(*ignore_case),
                ));
            }
        }
        FilterCondition::Icon { icon } => {
            let icon = icon.trim();
            if icon.is_empty() || icon == "*" {
                bail!("“任意图标”条件无法导出为 .mmfilter（FreeMind 需要指定图标）");
            }
            out.push_str(&format!(
                "{pad}<icon_contained_condition icon=\"{}\"/>\n",
                filter_xml_escape(icon)
            ));
        }
        FilterCondition::IconNotContained { icon } => {
            let icon = icon.trim();
            if icon.is_empty() || icon == "*" {
                bail!("“不含任意图标”条件无法导出为 .mmfilter（FreeMind 需要指定图标）");
            }
            out.push_str(&format!(
                "{pad}<icon_not_contained_condition icon=\"{}\"/>\n",
                filter_xml_escape(icon)
            ));
        }
        FilterCondition::Attribute { key, value } => {
            let key = key.trim();
            if key.is_empty() {
                bail!("属性条件缺少属性名，无法导出为 .mmfilter");
            }
            match value {
                None => out.push_str(&format!(
                    "{pad}<attribute_exists_condition attribute=\"{}\"/>\n",
                    filter_xml_escape(key)
                )),
                Some(value) => out.push_str(&format!(
                    "{pad}<attribute_compare_condition attribute=\"{}\" comparation_result=\"0\" succeed=\"true\" ignore_case=\"false\" value=\"{}\"/>\n",
                    filter_xml_escape(key),
                    filter_xml_escape(value),
                )),
            }
        }
        FilterCondition::AttributeNotExists { key } => {
            let key = key.trim();
            if key.is_empty() {
                bail!("属性不存在条件缺少属性名，无法导出为 .mmfilter");
            }
            out.push_str(&format!(
                "{pad}<attribute_not_exists_condition attribute=\"{}\"/>\n",
                filter_xml_escape(key)
            ));
        }
        FilterCondition::AttributeCompare {
            key,
            op,
            value,
            ignore_case,
        } => {
            let key = key.trim();
            if key.is_empty() || !op.supports_attribute() {
                bail!("属性比较条件缺少属性名或操作不受支持，无法导出为 .mmfilter");
            }
            let (comparison, succeed) = op
                .to_free()
                .ok_or_else(|| anyhow!("属性比较操作无法导出"))?;
            out.push_str(&format!(
                "{pad}<attribute_compare_condition attribute=\"{}\" comparation_result=\"{comparison}\" succeed=\"{}\" ignore_case=\"{}\" value=\"{}\"/>\n",
                filter_xml_escape(key),
                free_bool(succeed),
                free_bool(*ignore_case),
                filter_xml_escape(value),
            ));
        }
        FilterCondition::Selected => {
            bail!("“当前选区/选中节点”条件依赖运行期选区，无法导出为 .mmfilter");
        }
        FilterCondition::Color { .. } => {
            bail!("颜色条件无法导出为 .mmfilter（请保存为本应用预设）");
        }
        FilterCondition::Time { .. } => {
            bail!("时间条件无法导出为 .mmfilter（请保存为本应用预设）");
        }
        FilterCondition::Not(inner) => {
            out.push_str(&format!("{pad}<negate_condition>\n"));
            write_mmfilter_condition(out, inner, depth + 1)?;
            out.push_str(&format!("{pad}</negate_condition>\n"));
        }
        FilterCondition::Group { logic, conditions } => {
            let tag = match logic {
                FilterLogic::And => "conjunct_condition",
                FilterLogic::Or => "disjunct_condition",
            };
            if conditions.is_empty() {
                out.push_str(&format!("{pad}<{tag}/>\n"));
            } else {
                out.push_str(&format!("{pad}<{tag}>\n"));
                for child in conditions {
                    write_mmfilter_condition(out, child, depth + 1)?;
                }
                out.push_str(&format!("{pad}</{tag}>\n"));
            }
        }
    }
    Ok(())
}

/// 把当前扁平过滤条件导出为 FreeMind 1.0.1 `.mmfilter` 文本（V-01）。
///
/// 顶层 AND/OR 写成一个 `conjunct_condition` / `disjunct_condition`，整体 NOT 写成
/// `negate_condition`，与 FreeMind 条件树语义一致；选区/颜色/时间/任意图标等在
/// FreeMind `.mmfilter` 中没有对应格式，会返回明确错误（这些使用本应用预设持久化）。
pub fn to_mmfilter(
    conditions: &[FilterCondition],
    logic: FilterLogic,
    negate: bool,
) -> Result<String> {
    let Some(expression) = build_filter_expression(conditions, logic, negate) else {
        bail!("没有可导出的过滤条件");
    };
    let mut body = String::new();
    write_mmfilter_condition(&mut body, &expression, 1)?;
    Ok(format!("<filter_conditions>\n{body}</filter_conditions>\n"))
}

#[derive(Debug)]
struct RawXml {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<RawXml>,
}

impl RawXml {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    fn required_attr(&self, key: &str) -> Result<&str> {
        self.attr(key)
            .ok_or_else(|| anyhow!("条件 <{}> 缺少属性 {key}", self.name))
    }
}

fn raw_from_start(element: &quick_xml::events::BytesStart<'_>) -> Result<RawXml> {
    let name = String::from_utf8_lossy(element.name().as_ref()).into_owned();
    let mut attrs = Vec::new();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|e| anyhow!("读取 XML 属性失败：{e}"))?;
        let key = String::from_utf8_lossy(attribute.key.as_ref()).into_owned();
        let value = attribute
            .unescape_value()
            .map_err(|e| anyhow!("读取 XML 属性失败：{e}"))?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(RawXml {
        name,
        attrs,
        children: Vec::new(),
    })
}

fn parse_xml_tree(text: &str) -> Result<RawXml> {
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut stack: Vec<RawXml> = Vec::new();
    let mut root: Option<RawXml> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                if stack.len() >= MAX_FILTER_DEPTH + 8 {
                    bail!("过滤文件 XML 嵌套过深");
                }
                stack.push(raw_from_start(&element)?);
            }
            Ok(Event::Empty(element)) => {
                let node = raw_from_start(&element)?;
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else if root.is_none() {
                    root = Some(node);
                } else {
                    bail!("过滤文件包含多个根元素");
                }
            }
            Ok(Event::End(_)) => {
                let node = stack
                    .pop()
                    .ok_or_else(|| anyhow!("过滤文件 XML 结束标签不匹配"))?;
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else if root.is_none() {
                    root = Some(node);
                } else {
                    bail!("过滤文件包含多个根元素");
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => bail!("过滤文件 XML 解析失败：{e}"),
        }
    }
    if !stack.is_empty() {
        bail!("过滤文件 XML 存在未闭合元素");
    }
    root.ok_or_else(|| anyhow!("过滤文件为空"))
}

fn xml_bool(raw: &RawXml, key: &str, default: bool) -> bool {
    raw.attr(key)
        .map(|v| v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(default)
}

fn parse_mmfilter_node(raw: &RawXml, depth: usize) -> Result<FilterCondition> {
    if depth > MAX_FILTER_DEPTH {
        bail!("过滤条件嵌套过深");
    }
    let tag = raw.name.to_ascii_lowercase();
    let condition = match tag.as_str() {
        "node_contains_condition" => FilterCondition::Text {
            op: FilterCompareOp::Contains,
            value: raw.required_attr("value")?.to_string(),
            ignore_case: false,
        },
        "ignore_case_node_contains_condition" => FilterCondition::Text {
            op: FilterCompareOp::Contains,
            value: raw.required_attr("value")?.to_string(),
            ignore_case: true,
        },
        "node_compare_condition" => {
            let value = raw.required_attr("value")?.to_string();
            let comparison: i32 = raw
                .required_attr("comparation_result")?
                .trim()
                .parse()
                .map_err(|_| anyhow!("node_compare_condition 的 comparation_result 无效"))?;
            let succeed = xml_bool(raw, "succeed", false);
            let op = FilterCompareOp::from_free(comparison, succeed)
                .ok_or_else(|| anyhow!("node_compare_condition 的比较结果无效"))?;
            FilterCondition::Text {
                op,
                value,
                ignore_case: xml_bool(raw, "ignore_case", false),
            }
        }
        "icon_contained_condition" => FilterCondition::Icon {
            icon: raw.required_attr("icon")?.to_string(),
        },
        "icon_not_contained_condition" => FilterCondition::IconNotContained {
            icon: raw.required_attr("icon")?.to_string(),
        },
        "attribute_exists_condition" => FilterCondition::Attribute {
            key: raw.required_attr("attribute")?.to_string(),
            value: None,
        },
        "attribute_not_exists_condition" => FilterCondition::AttributeNotExists {
            key: raw.required_attr("attribute")?.to_string(),
        },
        "attribute_compare_condition" => {
            let key = raw.required_attr("attribute")?.to_string();
            let value = raw.required_attr("value")?.to_string();
            let comparison: i32 = raw
                .required_attr("comparation_result")?
                .trim()
                .parse()
                .map_err(|_| anyhow!("attribute_compare_condition 的 comparation_result 无效"))?;
            let succeed = xml_bool(raw, "succeed", false);
            let op = FilterCompareOp::from_free(comparison, succeed)
                .ok_or_else(|| anyhow!("attribute_compare_condition 的比较结果无效"))?;
            FilterCondition::AttributeCompare {
                key,
                op,
                value,
                ignore_case: xml_bool(raw, "ignore_case", false),
            }
        }
        "negate_condition" => {
            let child = raw
                .children
                .first()
                .ok_or_else(|| anyhow!("negate_condition 缺少被取反的条件"))?;
            FilterCondition::Not(Box::new(parse_mmfilter_node(child, depth + 1)?))
        }
        "conjunct_condition" | "disjunct_condition" => {
            if raw.children.len() > MAX_FILTER_CONDITIONS {
                bail!("过滤条件数量过多");
            }
            let mut conditions = Vec::with_capacity(raw.children.len());
            for child in &raw.children {
                conditions.push(parse_mmfilter_node(child, depth + 1)?);
            }
            FilterCondition::Group {
                logic: if tag == "conjunct_condition" {
                    FilterLogic::And
                } else {
                    FilterLogic::Or
                },
                conditions,
            }
        }
        other => bail!("不支持的 FreeMind 过滤条件元素：{other}"),
    };
    Ok(condition)
}

/// 解析 FreeMind 1.0.1 `.mmfilter` 文本并映射为界面过滤状态（V-01）。
///
/// - 根元素必须为 `filter_conditions`；
/// - 单个顶层条件按其表达式树解析；多个顶层条件（FreeMind 条件列表，工具栏一次
///   选择一个）按顶层 OR 载入，保留文件中的全部条件并明确这是本应用的映射约定；
/// - 顶层 `conjunct_condition` / `disjunct_condition` 展开为 AND/OR；顶层
///   `negate_condition` 映射为整体 NOT；更深的嵌套原样保留为 `Group`/`Not`；
/// - 损坏 XML、未知元素、非法比较结果、嵌套过深均返回错误，调用方不应修改当前过滤。
pub fn parse_mmfilter(text: &str) -> Result<(FilterLogic, Vec<FilterCondition>, bool)> {
    let root = parse_xml_tree(text)?;
    if !root.name.eq_ignore_ascii_case("filter_conditions") {
        bail!("不是 FreeMind .mmfilter 文件：根元素应为 filter_conditions");
    }
    if root.children.is_empty() {
        bail!("过滤文件中没有条件");
    }
    if root.children.len() > MAX_FILTER_CONDITIONS {
        bail!("过滤文件条件数量过多");
    }
    let mut conditions = Vec::with_capacity(root.children.len());
    for child in &root.children {
        conditions.push(parse_mmfilter_node(child, 0)?);
    }
    let expression = if conditions.len() == 1 {
        conditions.remove(0)
    } else {
        FilterCondition::Group {
            logic: FilterLogic::Or,
            conditions,
        }
    };
    Ok(flatten_filter_expression(expression))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MindMap;
    use std::cmp::Ordering;

    fn text_contains(value: &str, ignore_case: bool) -> FilterCondition {
        FilterCondition::Text {
            op: FilterCompareOp::Contains,
            value: value.to_string(),
            ignore_case,
        }
    }

    fn attr_compare(
        key: &str,
        op: FilterCompareOp,
        value: &str,
        ignore_case: bool,
    ) -> FilterCondition {
        FilterCondition::AttributeCompare {
            key: key.to_string(),
            op,
            value: value.to_string(),
            ignore_case,
        }
    }

    /// V-01：节点文字包含/比较的大小写与数值/字符串语义、空值；图标“不包含”。
    #[test]
    fn v01_文字条件与图标不包含() {
        let mut map = MindMap::with_root_text("Root");
        let a = map.add_child(1, "ABC alpha", None).unwrap();
        let b = map.add_child(1, "abc beta", None).unwrap();
        let c = map.add_child(1, "10", None).unwrap();
        let d = map.add_child(1, "2", None).unwrap();
        let e = map.add_child(1, "2.0", None).unwrap();
        let f = map.add_child(1, "Hello", None).unwrap();
        let g = map.add_child(1, "hello", None).unwrap();
        let with_icon = map.add_child(1, "with idea", None).unwrap();
        map.find_mut(with_icon).unwrap().icons.push("idea".into());
        let no_icon = map.add_child(1, "no icons", None).unwrap();
        let now = 0;
        let matches =
            |condition: FilterCondition| map.filter_matches(&[condition], FilterLogic::And, now);

        // 大小写敏感/不敏感的子串（FreeMind NodeContains/IgnoreCaseNodeContains）
        assert_eq!(
            matches(FilterCondition::Text {
                op: FilterCompareOp::Contains,
                value: "abc".into(),
                ignore_case: false,
            }),
            vec![b]
        );
        assert_eq!(
            matches(FilterCondition::Text {
                op: FilterCompareOp::Contains,
                value: "abc".into(),
                ignore_case: true,
            }),
            vec![a, b]
        );
        // 空“包含”不作为条件命中（FreeMind 创建时会拒绝空值）
        assert!(matches(text_contains("", false)).is_empty());
        assert!(matches(text_contains("", true)).is_empty());

        // 等于：条件为字符串时按字符串规则，ignore_case 控制大小写
        assert_eq!(matches(text_contains("abc beta", true)), vec![b]);
        assert_eq!(
            matches(FilterCondition::Text {
                op: FilterCompareOp::Eq,
                value: "hello".into(),
                ignore_case: false,
            }),
            vec![g]
        );
        assert_eq!(
            matches(FilterCondition::Text {
                op: FilterCompareOp::Eq,
                value: "hello".into(),
                ignore_case: true,
            }),
            vec![f, g]
        );
        // FreeMind 数值语义：条件为数值时 "2" 与 "2.0" 相等，10 > 2
        assert_eq!(
            matches(FilterCondition::Text {
                op: FilterCompareOp::Eq,
                value: "2".into(),
                ignore_case: false,
            }),
            vec![d, e]
        );
        assert_eq!(
            matches(FilterCondition::Text {
                op: FilterCompareOp::Gt,
                value: "2".into(),
                ignore_case: false,
            }),
            vec![c]
        );
        // 直接验证比较器：数值/字符串/不可比较（数值条件 + 非数值实际值）
        assert_eq!(
            compare_condition_value("2", "2.0", false),
            Some(Ordering::Equal)
        );
        assert_eq!(
            compare_condition_value("2", "10", false),
            Some(Ordering::Greater)
        );
        assert_eq!(
            compare_condition_value("2", "abc", false),
            None,
            "数值条件遇到非数值实际值不可比较"
        );
        assert_eq!(
            compare_condition_value("B", "a", false),
            Some(Ordering::Greater),
            "非数值条件按字符串比较，a < B"
        );
        assert_eq!(
            compare_condition_value("B", "a", true),
            Some(Ordering::Less),
            "忽略大小写时 a < b"
        );

        // 图标“不包含”：指定图标与“无任何图标”
        let without_idea = map.filter_matches(
            &[FilterCondition::IconNotContained {
                icon: "idea".into(),
            }],
            FilterLogic::And,
            now,
        );
        assert!(!without_idea.contains(&with_icon));
        assert!(without_idea.contains(&no_icon));
        let no_icons = map.filter_matches(
            &[FilterCondition::IconNotContained { icon: "*".into() }],
            FilterLogic::And,
            now,
        );
        assert!(!no_icons.contains(&with_icon));
        assert!(no_icons.contains(&no_icon));
    }

    /// V-01：属性比较的 FreeMind 数值/字符串规则、缺失值不匹配、NOT 与选区。
    #[test]
    fn v01_属性比较_not_选区与嵌套组合() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "A", None).unwrap();
        let b = map.add_child(1, "B", None).unwrap();
        let c = map.add_child(1, "C", None).unwrap();
        let d = map.add_child(1, "D", None).unwrap();
        {
            let n = map.find_mut(a).unwrap();
            n.attributes = vec![
                ("n".into(), "10".into()),
                ("s".into(), "Beta".into()),
                ("dup".into(), "1".into()),
                ("dup".into(), "2".into()),
            ];
        }
        map.find_mut(b).unwrap().attributes =
            vec![("n".into(), "2.5".into()), ("s".into(), "alpha".into())];
        map.find_mut(d).unwrap().attributes = vec![("n".into(), "abc".into())];
        let root = map.root.id;
        let now = 0;
        let matches =
            |condition: FilterCondition| map.filter_matches(&[condition], FilterLogic::And, now);

        // 数值比较：10 > 2.5；2.5 不大于 2.5；缺失/非数值不匹配
        assert_eq!(
            matches(attr_compare("n", FilterCompareOp::Gt, "2.5", false)),
            vec![a]
        );
        assert_eq!(
            matches(attr_compare("n", FilterCompareOp::Eq, "2.50", false)),
            vec![b]
        );
        // 不等于：缺失属性的根/C、非数值的 D 不得匹配（FreeMind checkNode 只在匹配行上比较）
        assert_eq!(
            matches(attr_compare("n", FilterCompareOp::Ne, "2.5", false)),
            vec![a]
        );
        // 字符串比较：忽略大小写时 Beta > alpha；alpha 等于自身
        assert_eq!(
            matches(attr_compare("s", FilterCompareOp::Gt, "alpha", true)),
            vec![a]
        );
        assert_eq!(
            matches(attr_compare("s", FilterCompareOp::Eq, "BETA", true)),
            vec![a]
        );
        // 条件为数值时 D 的非数值属性不可比较 → 不匹配
        assert_eq!(
            matches(attr_compare("n", FilterCompareOp::Lt, "100", false)),
            vec![a, b]
        );

        // 属性不存在/存在与旧版属性相等行为保留
        let missing_n = map.filter_matches(
            &[FilterCondition::AttributeNotExists { key: "n".into() }],
            FilterLogic::And,
            now,
        );
        assert_eq!(missing_n, vec![root, c]);
        let has_dup = map.filter_matches(
            &[FilterCondition::Attribute {
                key: "dup".into(),
                value: Some("2".into()),
            }],
            FilterLogic::And,
            now,
        );
        assert_eq!(has_dup, vec![a]);
        assert!(map
            .filter_matches(
                &[FilterCondition::AttributeNotExists { key: " ".into() }],
                FilterLogic::And,
                now,
            )
            .is_empty());

        // NOT 包裹条件、NOT 包裹嵌套 OR 组合，以及顶层 AND/OR
        let not_a = FilterCondition::Not(Box::new(text_contains("A", false)));
        assert_eq!(
            map.filter_matches(&[not_a], FilterLogic::And, now),
            vec![root, b, c, d]
        );
        let nested = FilterCondition::Not(Box::new(FilterCondition::Group {
            logic: FilterLogic::Or,
            conditions: vec![
                text_contains("A", false),
                FilterCondition::Group {
                    logic: FilterLogic::And,
                    conditions: vec![text_contains("B", false)],
                },
            ],
        }));
        assert_eq!(
            map.filter_matches(&[nested], FilterLogic::And, now),
            vec![root, c, d],
            "NOT(OR(A, AND(B))) 的德摩根语义"
        );
        // 单个条件 NOT 与 AND 组合
        assert_eq!(
            map.filter_matches(
                &[
                    FilterCondition::Not(Box::new(text_contains("A", false))),
                    text_contains("C", false),
                ],
                FilterLogic::And,
                now,
            ),
            vec![c]
        );
        // 顶层整体取反：!(A OR B) = 根、C、D
        assert_eq!(
            map.filter_matches_with_options(
                &[text_contains("A", false), text_contains("B", false)],
                FilterLogic::Or,
                true,
                now,
                &[],
            ),
            vec![root, c, d]
        );

        // 选区条件：按应用时的选区快照；NOT/嵌套组合均可用
        let selected = [a, b];
        assert_eq!(
            map.filter_matches_with_options(
                &[FilterCondition::Selected],
                FilterLogic::And,
                false,
                now,
                &selected,
            ),
            vec![a, b]
        );
        assert!(map
            .filter_matches_with_options(
                &[FilterCondition::Selected],
                FilterLogic::And,
                false,
                now,
                &[],
            )
            .is_empty());
        assert_eq!(
            map.filter_matches_with_options(
                &[FilterCondition::Selected],
                FilterLogic::And,
                true,
                now,
                &selected,
            ),
            vec![root, c, d],
            "整体 NOT 对选区条件同样生效"
        );
        assert_eq!(
            map.filter_matches_with_options(
                &[
                    FilterCondition::Not(Box::new(FilterCondition::Selected)),
                    text_contains("C", false),
                ],
                FilterLogic::Or,
                false,
                now,
                &[a],
            ),
            vec![root, b, c, d]
        );
    }

    /// V-01：预设 JSON 新条件/NOT/选项往返、旧格式兼容与损坏输入安全（深度/数量限制）。
    #[test]
    fn v01_预设json新条件往返与损坏输入安全() {
        let conditions = vec![
            text_contains("中文", true),
            FilterCondition::IconNotContained {
                icon: "idea".into(),
            },
            FilterCondition::AttributeNotExists { key: "k".into() },
            attr_compare("n", FilterCompareOp::Ge, "2", false),
            FilterCondition::Selected,
            FilterCondition::Not(Box::new(FilterCondition::Group {
                logic: FilterLogic::Or,
                conditions: vec![
                    text_contains("a", false),
                    attr_compare("s", FilterCompareOp::Ne, "B", true),
                ],
            })),
        ];
        let mut preset = FilterPreset::new("V-01", FilterLogic::Or, conditions);
        preset.negate = true;
        preset.show_descendants = true;
        preset.unfold_ancestors = true;
        let json = preset.to_json();
        assert!(!json.contains('\n'));
        assert_eq!(FilterPreset::from_json(&json), Some(preset));

        // 旧版本 JSON（无新字段/新条件）仍可读取，新选项默认 false
        let legacy = r#"{"name":"旧","logic":"or","conditions":[{"kind":"icon","icon":"idea"},{"kind":"attr","key":"k","value":null}]}"#;
        let parsed = FilterPreset::from_json(legacy).unwrap();
        assert_eq!(parsed.name, "旧");
        assert_eq!(parsed.logic, FilterLogic::Or);
        assert_eq!(
            parsed.conditions,
            vec![
                FilterCondition::Icon {
                    icon: "idea".into()
                },
                FilterCondition::Attribute {
                    key: "k".into(),
                    value: None
                },
            ]
        );
        assert!(!parsed.negate && !parsed.show_descendants && !parsed.unfold_ancestors);

        // 损坏输入：未知类型/操作、类型不符、缺少字段、非法属性操作
        for bad in [
            "not-json",
            r#"{"name":"x","logic":"xor","conditions":[]}"#,
            r#"{"name":"x","logic":"and","conditions":[{"kind":"unknown"}]}"#,
            r#"{"name":"x","logic":"and","conditions":[{"kind":"text","op":"contains"}]}"#,
            r#"{"name":"x","logic":"and","conditions":[{"kind":"text","op":"bogus","value":"a"}]}"#,
            r#"{"name":"x","logic":"and","conditions":[{"kind":"text","op":"contains","value":"a","ignore_case":"yes"}]}"#,
            r#"{"name":"x","logic":"and","conditions":[{"kind":"attr_compare","key":"k","op":"contains","value":"a"}]}"#,
            r#"{"name":"x","logic":"and","conditions":[{"kind":"attr_compare","key":"k","op":"eq","value":1}]}"#,
            r#"{"name":"x","logic":"and","conditions":[{"kind":"not","inner":{"kind":"bogus"}}]}"#,
            r#"{"name":"x","logic":"and","conditions":[{"kind":"group","logic":"xor","conditions":[]}]}"#,
            r#"{"name":"x","logic":"and","conditions":[{"kind":"group","logic":"and","conditions":{}}]}"#,
            r#"{"name":"x","logic":"and","conditions":[],"negate":"true"}"#,
            r#"{"name":"x","logic":"and","conditions":[{"kind":"attr","key":"k","value":1}]}"#,
        ] {
            assert!(
                FilterPreset::from_json(bad).is_none(),
                "损坏输入应拒绝：{bad}"
            );
        }

        // 嵌套过深（> MAX_FILTER_DEPTH）安全返回 None
        let mut deep = String::new();
        for _ in 0..(MAX_FILTER_DEPTH + 4) {
            deep.push_str(r#"{"kind":"not","inner":"#);
        }
        deep.push_str(r#"{"kind":"selected"}"#);
        for _ in 0..(MAX_FILTER_DEPTH + 4) {
            deep.push('}');
        }
        let deep_json = format!(r#"{{"name":"深","logic":"and","conditions":[{deep}]}}"#);
        assert!(FilterPreset::from_json(&deep_json).is_none());
        // 条件数量过多安全返回 None
        let many = vec![r#"{"kind":"selected"}"#; MAX_FILTER_CONDITIONS + 1].join(",");
        let many_json = format!(r#"{{"name":"多","logic":"and","conditions":[{many}]}}"#);
        assert!(FilterPreset::from_json(&many_json).is_none());
    }

    /// V-01：FreeMind 1.0.1 `.mmfilter` 导入/导出（条件映射、嵌套、转义、错误）。
    #[test]
    fn v01_mmfilter_兼容往返与错误处理() {
        let conditions = vec![
            text_contains("中文", false),
            text_contains("MiXeD", true),
            FilterCondition::Text {
                op: FilterCompareOp::Eq,
                value: "2".into(),
                ignore_case: true,
            },
            FilterCondition::Icon {
                icon: "idea".into(),
            },
            FilterCondition::IconNotContained {
                icon: "star".into(),
            },
            FilterCondition::Attribute {
                key: "k".into(),
                value: None,
            },
            FilterCondition::AttributeNotExists {
                key: "missing".into(),
            },
            attr_compare("n", FilterCompareOp::Ge, "10.5", false),
            FilterCondition::Not(Box::new(text_contains("skip", false))),
            FilterCondition::Group {
                logic: FilterLogic::Or,
                conditions: vec![text_contains("a", false), text_contains("b", false)],
            },
        ];
        let xml = to_mmfilter(&conditions, FilterLogic::And, true).unwrap();
        assert!(
            xml.is_ascii(),
            "导出值为纯 ASCII 数字字符引用，FreeMind 平台编码可读"
        );
        assert!(xml.contains("<filter_conditions>"));
        assert!(xml.contains("<conjunct_condition>"));
        assert!(xml.contains("<disjunct_condition>"));
        assert!(xml.contains("<negate_condition>"));
        assert!(xml.contains("<node_contains_condition value=\""));
        assert!(
            xml.contains("&#x4E2D;&#x6587;"),
            "中文值应转义为数字字符引用"
        );
        assert!(xml.contains("<ignore_case_node_contains_condition value=\"MiXeD\"/>"));
        assert!(xml.contains("<attribute_exists_condition attribute=\"k\"/>"));
        assert!(xml.contains("<attribute_not_exists_condition attribute=\"missing\"/>"));
        assert!(
            xml.contains("comparation_result=\"-1\" succeed=\"false\""),
            "小于等于映射"
        );
        let (logic, roundtrip, negate) = parse_mmfilter(&xml).unwrap();
        assert_eq!(logic, FilterLogic::And);
        assert!(negate);
        assert_eq!(roundtrip, conditions);

        // 读取 FreeMind 保存的条件列表：多个顶层条件按 OR 映射（本应用约定）
        let free_xml = r#"<filter_conditions>
  <node_contains_condition value="abc"/>
  <attribute_not_exists_condition attribute="x"/>
  <attribute_compare_condition attribute="n" comparation_result="1" succeed="true" ignore_case="false" value="5"/>
  <icon_not_contained_condition icon="idea"/>
  <node_compare_condition value="2" comparation_result="1" succeed="false" ignore_case="true"/>
  <negate_condition><node_contains_condition value="skip"/></negate_condition>
</filter_conditions>"#;
        let (logic, parsed, negate) = parse_mmfilter(free_xml).unwrap();
        assert_eq!(logic, FilterLogic::Or);
        assert!(!negate);
        assert_eq!(parsed.len(), 6);
        assert_eq!(parsed[0], text_contains("abc", false));
        assert_eq!(
            parsed[1],
            FilterCondition::AttributeNotExists { key: "x".into() }
        );
        assert_eq!(
            parsed[2],
            attr_compare("n", FilterCompareOp::Gt, "5", false)
        );
        assert_eq!(
            parsed[3],
            FilterCondition::IconNotContained {
                icon: "idea".into()
            }
        );
        assert_eq!(
            parsed[4],
            FilterCondition::Text {
                op: FilterCompareOp::Le,
                value: "2".into(),
                ignore_case: true,
            }
        );
        assert_eq!(
            parsed[5],
            FilterCondition::Not(Box::new(text_contains("skip", false)))
        );

        // 顶层 NOT + AND 组合 → 扁平 negate；嵌套 OR 条件保留在条件列表中
        let nested_xml = r#"<filter_conditions><negate_condition><conjunct_condition>
  <icon_contained_condition icon="idea"/>
  <ignore_case_node_contains_condition value="abc"/>
  <disjunct_condition>
    <node_contains_condition value="x"/>
    <attribute_exists_condition attribute="y"/>
  </disjunct_condition>
</conjunct_condition></negate_condition></filter_conditions>"#;
        let (logic, parsed, negate) = parse_mmfilter(nested_xml).unwrap();
        assert_eq!(logic, FilterLogic::And);
        assert!(negate);
        assert_eq!(parsed.len(), 3);
        assert_eq!(
            parsed[0],
            FilterCondition::Icon {
                icon: "idea".into()
            }
        );
        assert_eq!(parsed[1], text_contains("abc", true));
        assert_eq!(
            parsed[2],
            FilterCondition::Group {
                logic: FilterLogic::Or,
                conditions: vec![
                    text_contains("x", false),
                    FilterCondition::Attribute {
                        key: "y".into(),
                        value: None
                    },
                ],
            }
        );

        // 导出不支持的扩展条件返回明确错误
        for (condition, hint) in [
            (FilterCondition::Selected, "选区"),
            (
                FilterCondition::Color {
                    field: FilterColorField::Text,
                    hex: "#ff0000".into(),
                },
                "颜色",
            ),
            (
                FilterCondition::Time {
                    field: FilterTimeField::Modified,
                    op: FilterTimeOp::WithinDays,
                    days: 7,
                },
                "时间",
            ),
            (FilterCondition::Icon { icon: "*".into() }, "任意图标"),
            (
                FilterCondition::IconNotContained { icon: "*".into() },
                "不含任意图标",
            ),
        ] {
            let err = to_mmfilter(&[condition], FilterLogic::And, false).unwrap_err();
            assert!(err.to_string().contains(hint), "错误应说明限制：{err}");
        }
        assert!(to_mmfilter(&[], FilterLogic::And, false).is_err());

        // 损坏/恶意文件安全拒绝
        for bad in [
            "",
            "<foo/>",
            "<filter_conditions></filter_conditions>",
            "<filter_conditions><node_contains_condition/></filter_conditions>",
            "<filter_conditions><unknown_condition/></filter_conditions>",
            "<filter_conditions><icon_contained_condition icon=\"idea\"",
            "<filter_conditions><node_compare_condition value=\"1\" comparation_result=\"2\" succeed=\"true\"/></filter_conditions>",
            "<filter_conditions><attribute_compare_condition attribute=\"a\"/></filter_conditions>",
            "<filter_conditions><negate_condition></negate_condition></filter_conditions>",
            "<filter_conditions><node_contains_condition value=\"a\"/></filter_conditions><filter_conditions/>",
        ] {
            assert!(parse_mmfilter(bad).is_err(), "损坏 .mmfilter 应拒绝：{bad}");
        }
        // 嵌套过深安全拒绝（不栈溢出）
        let mut nested = String::from("<filter_conditions>");
        for _ in 0..(MAX_FILTER_DEPTH + 4) {
            nested.push_str("<negate_condition>");
        }
        nested.push_str("<icon_contained_condition icon=\"idea\"/>");
        for _ in 0..(MAX_FILTER_DEPTH + 4) {
            nested.push_str("</negate_condition>");
        }
        nested.push_str("</filter_conditions>");
        assert!(parse_mmfilter(&nested).is_err());
    }

    /// V-01：显示后代/视图临时展开只改运行期视图标记，不改文档折叠。
    #[test]
    fn v01_显示后代与视图展开不改文档折叠() {
        let mut map = MindMap::with_root_text("Root");
        let a = map.add_child(1, "A", None).unwrap();
        let a1 = map.add_child(a, "A1", None).unwrap();
        let a2 = map.add_child(a, "A2", None).unwrap();
        let b = map.add_child(1, "B", None).unwrap();
        map.find_mut(1).unwrap().folded = true;
        map.find_mut(a).unwrap().folded = true;

        // 默认：仅匹配 A1 及祖先；B/A2 隐藏；折叠不变
        let visible = map.apply_filter_visibility_with_options(&[a1], false, false);
        assert_eq!(visible, 3);
        assert!(!map.root.filter_hidden && !map.find(a).unwrap().filter_hidden);
        assert!(!map.find(a1).unwrap().filter_hidden);
        assert!(map.find(a2).unwrap().filter_hidden && map.find(b).unwrap().filter_hidden);
        assert!(map.root.folded && map.find(a).unwrap().folded);
        assert!(!map.root.filter_unfolded && !map.find(a).unwrap().filter_unfolded);

        // 显示后代：A1 的兄弟 A2 不是 A1 的后代，仍隐藏；匹配 A 时 A 的后代可见
        let visible = map.apply_filter_visibility_with_options(&[a], true, false);
        assert_eq!(visible, 4);
        assert!(!map.find(a2).unwrap().filter_hidden);
        assert!(map.find(b).unwrap().filter_hidden);
        assert!(!map.find(a).unwrap().filter_unfolded);
        assert!(map.find(a).unwrap().folded, "显示后代不修改文档折叠");

        // 视图临时展开：过滤祖先/匹配节点在布局与显示中视为展开，但 folded 字段保持原值
        let visible = map.apply_filter_visibility_with_options(&[a1], false, true);
        assert_eq!(visible, 3);
        assert!(map.root.folded && map.find(a).unwrap().folded);
        assert!(map.root.filter_unfolded && map.find(a).unwrap().filter_unfolded);
        assert!(!map.root.is_folded_for_view() && !map.find(a).unwrap().is_folded_for_view());
        assert!(!map.find(a1).unwrap().filter_unfolded);
        let layout = crate::layout::layout(&map, &crate::layout::LayoutStyle::default(), |_, _| {
            eframe::egui::vec2(80.0, 24.0)
        });
        assert!(
            layout.boxes.contains_key(&a1),
            "视图展开后布局应包含被折叠隐藏的匹配后代（不写 folded）"
        );

        // 清除视图标记：折叠字段仍是原值，布局恢复为文档折叠状态
        assert!(map.clear_filter_visibility());
        assert!(map.root.folded && map.find(a).unwrap().folded);
        assert!(!map.root.filter_unfolded && !map.find(a).unwrap().filter_unfolded);
        assert!(map.root.is_folded_for_view() && map.find(a).unwrap().is_folded_for_view());
        let layout = crate::layout::layout(&map, &crate::layout::LayoutStyle::default(), |_, _| {
            eframe::egui::vec2(80.0, 24.0)
        });
        assert!(!layout.boxes.contains_key(&a1));
    }
}
