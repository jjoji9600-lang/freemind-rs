//! 思维导图核心数据模型。
//!
//! 结构尽量与 FreeMind `.mm` 文件中的 XML 一一对应，方便无损导入/导出：
//!
//! ```xml
//! <node TEXT="..." POSITION="left|right" FOLDED="true" COLOR="#123456"
//!       BACKGROUND_COLOR="#ffffcc" LINK="https://..." STYLE="bubble">
//!   <font NAME="SansSerif" SIZE="12" BOLD="true" ITALIC="true"/>
//!   <icon BUILTIN="idea"/>
//!   <cloud COLOR="#ff0000"/>
//!   <edge COLOR="#00ff00" STYLE="bezier" WIDTH="2"/>
//!   <richcontent TYPE="NOTE"><html><body><p>备注</p></body></html></richcontent>
//!   <attribute NAME="k" VALUE="v"/>
//!   <arrowlink DESTINATION="ID_123"/>
//!   <node .../>  <!-- 子节点 -->
//! </node>
//! ```
//!
//! 节点 `id` 仅用于运行期的选中、布局与拖拽引用，不依赖文件里的 `ID_xxx`。

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use regex::{Regex, RegexBuilder};

/// 运行期节点唯一 id（自增分配）。
pub type NodeId = u64;

/// 同级子节点排序方式（T19）：文字、自然数、日期。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildSort {
    Text,
    Natural,
    Date,
}

impl ChildSort {
    pub fn label(self) -> &'static str {
        match self {
            ChildSort::Text => "文字",
            ChildSort::Natural => "自然数",
            ChildSort::Date => "日期",
        }
    }
}

/// 搜索与替换范围（T06）：仅标题、仅备注，或两者。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchScope {
    Title,
    Note,
    #[default]
    Both,
}

/// 查找范围（T22）：整图，或以当前主选节点为根的当前分支。
///
/// “当前分支”包含主选节点自身及其全部后代（含被折叠隐藏的后代）；
/// 没有有效主选时由调用方回退到整图/根。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchRange {
    #[default]
    WholeMap,
    Branch,
}

impl SearchRange {
    /// 界面显示用的中文标签。
    pub fn label(self) -> &'static str {
        match self {
            SearchRange::WholeMap => "整图",
            SearchRange::Branch => "当前分支",
        }
    }
}

/// 高级查找选项（T22）：与 `SearchRange` 组合使用。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SearchOptions {
    /// 字段范围：仅标题、仅备注或两者（T06）
    pub scope: SearchScope,
    /// 区分大小写；默认不区分（保持 T06 行为）
    pub case_sensitive: bool,
    /// 按正则表达式匹配；默认按字面量（保持 T06 行为）
    pub regex: bool,
    /// T72：按拼音匹配（全拼 + 首字母）；仅字面量模式生效，需在界面/调用方显式开启
    pub pinyin: bool,
    /// T72：可选简繁匹配：两侧统一按简体比较，不修改原文
    pub traditional: bool,
    /// T72：结果按标题自然排序（拼音序 + 数字段按数值），默认保持文档顺序
    pub natural_sort: bool,
}

/// 高级查找结果（T22）：节点 id、总命中处数以及结果列表所需的展示信息。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResult {
    /// 命中节点，按深度优先（文档）顺序
    pub matches: Vec<NodeId>,
    /// 当前范围内所有字段的总命中处数（同一节点多处分别计数）
    pub occurrences: usize,
    /// 与 `matches` 等长：该节点是否仅备注命中（标题未命中）
    pub note_only: Vec<bool>,
    /// 与 `matches` 等长：结果列表标签（标题 + 祖先路径，已截断）
    pub labels: Vec<String>,
}

/// 已编译的查找模式（T22）：正则只编译一次，字面量预先准备。
pub enum SearchPattern {
    /// 字面量匹配；区分/不区分大小写
    Literal {
        needle: String,
        case_sensitive: bool,
    },
    /// 正则匹配（大小写由“区分大小写”选项控制）
    Regex(Regex),
}

impl SearchPattern {
    /// 编译查找模式；正则语法错误返回中文提示（不 panic）。
    pub fn compile(query: &str, case_sensitive: bool, regex: bool) -> Result<Self, String> {
        if regex {
            let compiled = RegexBuilder::new(query)
                .case_insensitive(!case_sensitive)
                .build()
                .map_err(|e| {
                    let detail = e.to_string();
                    // regex 的错误常为多行；优先取最后一行 “error: ...” 作为摘要。
                    let summary = detail
                        .lines()
                        .rev()
                        .find_map(|line| {
                            let trimmed = line.trim();
                            trimmed
                                .strip_prefix("error:")
                                .map(|rest| rest.trim().to_string())
                        })
                        .or_else(|| {
                            detail
                                .lines()
                                .find(|line| !line.trim().is_empty())
                                .map(|line| line.trim().to_string())
                        })
                        .unwrap_or_else(|| "语法错误".to_string());
                    format!("正则表达式无效：{summary}（请检查括号、转义与字符类）")
                })?;
            Ok(SearchPattern::Regex(compiled))
        } else {
            Ok(SearchPattern::Literal {
                needle: query.to_string(),
                case_sensitive,
            })
        }
    }

    /// 统计文本中的非重叠命中处数。
    pub fn count(&self, text: &str) -> usize {
        match self {
            SearchPattern::Regex(re) => re.find_iter(text).count(),
            SearchPattern::Literal {
                needle,
                case_sensitive: true,
            } => literal_ranges(text, needle).len(),
            SearchPattern::Literal {
                needle,
                case_sensitive: false,
            } => ci_match_ranges(text, needle).len(),
        }
    }
}

/// 截断字符串到指定字符数（超出时以省略号结尾），避免结果列表被长标题撑宽。
fn clamp_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// 生成结果列表中的节点标签（T22）：标题 + 祖先路径，并标注“仅备注命中”。
fn search_result_label(title: &str, ancestors: &[String], note_only: bool) -> String {
    let clean = |s: &str| s.replace(['\n', '\r'], " ").trim().to_string();
    let mut label = String::new();
    if note_only {
        label.push_str("〔备注〕");
    }
    let title = clean(title);
    if title.is_empty() {
        label.push_str("（无标题）");
    } else {
        label.push_str(&clamp_chars(&title, 32));
    }
    if !ancestors.is_empty() {
        let mut path: Vec<String> = Vec::with_capacity(ancestors.len());
        for ancestor in ancestors {
            let text = clean(ancestor);
            path.push(if text.is_empty() {
                "（无标题）".to_string()
            } else {
                clamp_chars(&text, 16)
            });
        }
        label.push_str("  ·  ");
        label.push_str(&clamp_chars(&path.join(" › "), 48));
    }
    clamp_chars(&label, 96)
}

/// 节点标题的显示纯文本：富文本节点以 `rich_html` 的显示内容为准（T02），
/// 普通节点使用 `text`；搜索、命中统计与替换共用这一个来源（T06）。
pub fn node_title_plain(node: &Node) -> String {
    node.rich_html
        .as_deref()
        .map(crate::rich::html_to_plain)
        .unwrap_or_else(|| node.text.clone())
}

/// 节点字体样式（对应 `<font>` 元素）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeFont {
    /// 字体名称，如 `SansSerif`
    pub name: Option<String>,
    /// 字号（FreeMind 以整数点存储）
    pub size: Option<f32>,
    pub bold: bool,
    pub italic: bool,
}

/// 分支连线样式（对应 `<edge>` 元素）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EdgeStyle {
    /// `#rrggbb` 形式的颜色
    pub color: Option<String>,
    /// `bezier` / `linear` 等
    pub style: Option<String>,
    /// 线宽
    pub width: Option<f32>,
    /// 虚线/点线样式（Freeplane `DASH`：`SOLID` / `DASHES` / `DISTANT_DOTS` 等）；
    /// 未知取值原样保留
    pub dash: Option<String>,
}

/// 箭头链接（对应 `<arrowlink>`，Freeplane/FreeMind 1.0 支持）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArrowLink {
    /// 目标节点的文件内 id，如 `ID_12345`（保存时写回）
    pub destination: String,
    /// 解析后解析出的运行期目标节点 id，用于删除节点时清理悬空链接
    pub target: Option<NodeId>,
    pub start_arrow: Option<String>,
    pub end_arrow: Option<String>,
    pub color: Option<String>,
    /// 不认识的 arrowlink 属性（如 FreeMind 的 ID、STARTINCLINATION、ENDINCLINATION）
    /// 原样保留，避免真实原版导图保存时丢失箭头控制点与箭头自身 ID。
    pub extra_attrs: Vec<(String, String)>,
}

/// 保存风险：解析时未能保留的内容，或无法解析目标的箭头链接。
/// 仅用于保存前提示用户，不代表当前文档内容本身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveRisk {
    /// 风险说明（同类风险按说明合并计数）
    pub what: String,
    /// 发生次数
    pub count: usize,
}

/// 节点上保留的未知子元素原文及其相对子节点顺序。
#[derive(Clone, Debug, PartialEq)]
pub struct ExtraXml {
    /// 解析到该元素时，之前已经出现的子节点数量；写回时放在对应子节点之后
    pub after_children: usize,
    /// 未知元素的原始 XML 片段
    pub raw: String,
}

/// 思维导图节点。
#[derive(Clone, Debug)]
pub struct Node {
    /// 运行期 id
    pub id: NodeId,
    /// 节点文字
    pub text: String,
    /// 子节点
    pub children: Vec<Node>,
    /// 是否折叠（`FOLDED="true"`）
    pub folded: bool,
    /// 创建时间属性原始值（`CREATED`；通常为 UTC 毫秒时间戳，旧文件秒级值原样保留；T41）
    pub created: Option<String>,
    /// 修改时间属性原始值（`MODIFIED`；通常为 UTC 毫秒时间戳，T41）
    pub modified: Option<String>,
    /// 条件过滤视图的临时隐藏标记（不写入文件、不参与时间/内容比较；T23）
    pub(crate) filter_hidden: bool,
    /// 根节点子节点的分支方向：`left` / `right`（`POSITION`）
    pub position: Option<String>,
    /// 文字颜色 `COLOR`
    pub color: Option<String>,
    /// 背景色 `BACKGROUND_COLOR`
    pub background: Option<String>,
    /// 超链接 `LINK`
    pub link: Option<String>,
    /// 节点样式 `STYLE`，如 `bubble`
    pub style: Option<String>,
    /// 节点最大宽度（Freeplane `MAX_WIDTH`，None 表示使用全局折行宽度；T32）
    pub max_width: Option<f32>,
    /// 节点折行开关（`FMR_WRAP`，None 跟随全局“长文本自动折行”；T32）
    pub wrap: Option<bool>,
    /// 节点水平内边距（Freeplane `SHAPE_HORIZONTAL_MARGIN`；T32）
    pub padding_x: Option<f32>,
    /// 节点垂直内边距（Freeplane `SHAPE_VERTICAL_MARGIN`；T32）
    pub padding_y: Option<f32>,
    /// 节点边框颜色（Freeplane `BORDER_COLOR`；T32）
    pub border_color: Option<String>,
    /// 节点边框宽度（Freeplane `BORDER_WIDTH`；T32）
    pub border_width: Option<f32>,
    /// 节点边框线型（Freeplane `BORDER_DASH`，如 `SOLID` / `DASHES`；T32/T35）
    pub border_dash: Option<String>,
    /// 字体设置
    pub font: Option<NodeFont>,
    /// 内置图标（`<icon BUILTIN="...">`），可多个
    pub icons: Vec<String>,
    /// 云框颜色（`<cloud COLOR="...">`）
    pub cloud: Option<String>,
    /// 云框形状（`<cloud SHAPE="...">`，Freeplane `ARC` / `STAR` / `RECT` /
    /// `ROUND_RECT`）；未知取值原样保留
    pub cloud_shape: Option<String>,
    /// 分支连线样式
    pub edge: Option<EdgeStyle>,
    /// 备注（`<richcontent TYPE="NOTE">` 中的纯文本）
    pub note: Option<String>,
    /// 备注的原始富文本 HTML（`<richcontent TYPE="NOTE">`）；未修改时原样写回
    pub note_html: Option<String>,
    /// 富文本节点内容（`<richcontent TYPE="NODE">` 中的 HTML 片段）
    pub rich_html: Option<String>,
    /// Freeplane 自定义属性 `<attribute NAME VALUE>`
    pub attributes: Vec<(String, String)>,
    /// 箭头链接
    pub arrowlinks: Vec<ArrowLink>,
    /// 文件里的节点 id（`ID_xxx`），用于恢复 arrowlink 目标
    pub file_id: Option<String>,
    /// 不认识的属性原样保留，保证往返不丢信息
    pub extra_attrs: Vec<(String, String)>,
    /// 不认识的子元素原始 XML，按相对子节点的位置保留
    pub extra_xml: Vec<ExtraXml>,
    /// 解析时未能保留的内容风险（会随节点删除而消失）
    pub save_risks: Vec<SaveRisk>,
}

impl Node {
    pub fn new(id: NodeId, text: impl Into<String>) -> Self {
        Self {
            id,
            text: text.into(),
            children: Vec::new(),
            folded: false,
            created: None,
            modified: None,
            filter_hidden: false,
            position: None,
            color: None,
            background: None,
            link: None,
            style: None,
            max_width: None,
            wrap: None,
            padding_x: None,
            padding_y: None,
            border_color: None,
            border_width: None,
            border_dash: None,
            font: None,
            icons: Vec::new(),
            cloud: None,
            cloud_shape: None,
            edge: None,
            note: None,
            note_html: None,
            rich_html: None,
            attributes: Vec::new(),
            arrowlinks: Vec::new(),
            file_id: None,
            extra_attrs: Vec::new(),
            extra_xml: Vec::new(),
            save_risks: Vec::new(),
        }
    }

    /// 记录一条内容风险；已有的同类风险只累加次数。
    pub fn add_save_risk(&mut self, what: impl Into<String>, count: usize) {
        if count == 0 {
            return;
        }
        let what = what.into();
        if let Some(risk) = self.save_risks.iter_mut().find(|r| r.what == what) {
            risk.count += count;
        } else {
            self.save_risks.push(SaveRisk { what, count });
        }
    }

    // -----------------------------------------------------------------------
    // 自定义属性（`<attribute NAME VALUE>`；T40）
    // -----------------------------------------------------------------------

    /// 读取指定键的全部属性值（按原有顺序；旧文件可能有同名重复键，T40）。
    #[allow(dead_code)] // T40 模型便捷接口（app 侧用自由函数在预览副本上执行）
    pub fn attribute_values(&self, key: &str) -> Vec<&str> {
        self.attributes
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    /// 设置单个属性；重名处理见 `AttributeDuplicatePolicy`（T40）。
    #[allow(dead_code)]
    pub fn set_attribute(
        &mut self,
        key: &str,
        value: &str,
        policy: AttributeDuplicatePolicy,
    ) -> bool {
        apply_attribute_set(&mut self.attributes, key, value, policy)
    }

    /// 按行修改属性（不合并其它同名项；用于编辑旧文件中的重复键，T40）。
    #[allow(dead_code)]
    pub fn update_attribute_at(&mut self, index: usize, key: &str, value: &str) -> bool {
        apply_attribute_update_at(&mut self.attributes, index, key, value)
    }

    /// 调整属性行顺序（`delta < 0` 上移，`delta > 0` 下移；T40）。
    #[allow(dead_code)]
    pub fn move_attribute(&mut self, index: usize, delta: isize) -> bool {
        apply_attribute_move(&mut self.attributes, index, delta)
    }

    /// 删除指定行的属性；越界或失败返回 false（T40）。
    #[allow(dead_code)]
    pub fn remove_attribute_at(&mut self, index: usize) -> bool {
        apply_attribute_remove_at(&mut self.attributes, index)
    }

    /// 删除指定键的全部属性行，返回删除数量（T40）。
    #[allow(dead_code)]
    pub fn remove_attributes_by_key(&mut self, key: &str) -> usize {
        apply_attribute_remove_key(&mut self.attributes, key)
    }
}

/// 属性重名处理策略（T40）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AttributeDuplicatePolicy {
    /// 同名覆盖：保留首处同名项的位置并更新其值，移除其后同名重复项。
    #[default]
    Overwrite,
    /// 允许重名：在末尾追加一条新属性，不修改已有同名项。
    Append,
}

/// 在属性列表上应用“设置属性”（T40）；返回是否发生变化。
///
/// - `Overwrite`：更新首处同名项并移除其余同名项（首处位置不变）；
/// - `Append`：直接追加一条，允许同名键并存。
pub fn apply_attribute_set(
    attributes: &mut Vec<(String, String)>,
    key: &str,
    value: &str,
    policy: AttributeDuplicatePolicy,
) -> bool {
    match policy {
        AttributeDuplicatePolicy::Append => {
            attributes.push((key.to_string(), value.to_string()));
            true
        }
        AttributeDuplicatePolicy::Overwrite => {
            let mut seen = false;
            let mut changed = false;
            let mut index = 0usize;
            while index < attributes.len() {
                if attributes[index].0 == key {
                    if !seen {
                        seen = true;
                        if attributes[index].1 != value {
                            attributes[index].1 = value.to_string();
                            changed = true;
                        }
                        index += 1;
                    } else {
                        attributes.remove(index);
                        changed = true;
                    }
                } else {
                    index += 1;
                }
            }
            if !seen {
                attributes.push((key.to_string(), value.to_string()));
                true
            } else {
                changed
            }
        }
    }
}

/// 修改指定行的属性键值；不合并其它同名项（T40）。
pub fn apply_attribute_update_at(
    attributes: &mut [(String, String)],
    index: usize,
    key: &str,
    value: &str,
) -> bool {
    let Some(item) = attributes.get_mut(index) else {
        return false;
    };
    if item.0 == key && item.1 == value {
        return false;
    }
    item.0 = key.to_string();
    item.1 = value.to_string();
    true
}

/// 调整属性行顺序（T40）；越界、`delta == 0` 或目标越界时返回 false。
pub fn apply_attribute_move(
    attributes: &mut Vec<(String, String)>,
    index: usize,
    delta: isize,
) -> bool {
    if delta == 0 || index >= attributes.len() {
        return false;
    }
    let target = index as isize + delta;
    if target < 0 || target >= attributes.len() as isize {
        return false;
    }
    let item = attributes.remove(index);
    attributes.insert(target as usize, item);
    true
}

/// 删除指定行的属性（T40）。
pub fn apply_attribute_remove_at(attributes: &mut Vec<(String, String)>, index: usize) -> bool {
    if index >= attributes.len() {
        return false;
    }
    attributes.remove(index);
    true
}

/// 删除指定键的全部属性行，返回删除数量（T40）。
pub fn apply_attribute_remove_key(attributes: &mut Vec<(String, String)>, key: &str) -> usize {
    let before = attributes.len();
    attributes.retain(|(k, _)| k != key);
    before - attributes.len()
}

// ---------------------------------------------------------------------------
// 节点时间戳（T41）
// ---------------------------------------------------------------------------

/// 解析节点 `CREATED`/`MODIFIED` 属性为 UTC 毫秒时间戳（T41）。
///
/// Freeplane 使用毫秒级 Unix 时间戳（约 13 位）；为兼容旧文件，明显小于
/// 毫秒量级的正数（< 1000 亿）按秒级时间戳换算为毫秒。空值、非数字或非正数返回 `None`。
pub fn parse_node_timestamp(raw: &str) -> Option<i64> {
    let value = raw.trim().parse::<i64>().ok()?;
    if value <= 0 {
        return None;
    }
    if value < 100_000_000_000 {
        Some(value.saturating_mul(1000))
    } else {
        Some(value)
    }
}

impl Node {
    /// 节点创建时间的 UTC 毫秒值；未记录或无法解析返回 `None`（T41）。
    #[allow(dead_code)] // T41 模型读取接口（过滤/测试使用）
    pub fn created_millis(&self) -> Option<i64> {
        self.created.as_deref().and_then(parse_node_timestamp)
    }

    /// 节点修改时间的 UTC 毫秒值；未记录或无法解析返回 `None`（T41）。
    #[allow(dead_code)]
    pub fn modified_millis(&self) -> Option<i64> {
        self.modified.as_deref().and_then(parse_node_timestamp)
    }

    /// 节点自身内容是否一致（排除运行期 id、父子结构、折叠、文件 ID、保存风险与时间戳）。
    ///
    /// 用于 T41 判断一次编辑真正影响了哪些节点：子节点文字变化不会算到父节点头上，
    /// 单纯折叠/展开也不算内容编辑。
    pub fn same_own_content(&self, other: &Node) -> bool {
        self.text == other.text
            && self.position == other.position
            && self.color == other.color
            && self.background == other.background
            && self.link == other.link
            && self.style == other.style
            && self.max_width == other.max_width
            && self.wrap == other.wrap
            && self.padding_x == other.padding_x
            && self.padding_y == other.padding_y
            && self.border_color == other.border_color
            && self.border_width == other.border_width
            && self.border_dash == other.border_dash
            && self.font == other.font
            && self.icons == other.icons
            && self.cloud == other.cloud
            && self.cloud_shape == other.cloud_shape
            && self.edge == other.edge
            && self.note == other.note
            && self.note_html == other.note_html
            && self.rich_html == other.rich_html
            && self.attributes == other.attributes
            && self.arrowlinks == other.arrowlinks
            && self.extra_attrs == other.extra_attrs
            && self.extra_xml == other.extra_xml
    }
}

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
            FilterColorField::Text => "文字色",
            FilterColorField::Background => "背景色",
            FilterColorField::Any => "文字或背景色",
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
            FilterTimeField::Created => "创建时间",
            FilterTimeField::Modified => "修改时间",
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
            FilterTimeOp::WithinDays => "最近 N 天内",
            FilterTimeOp::OlderThanDays => "早于 N 天前",
        }
    }
}

/// 单个条件过滤的条件（T23）：图标、颜色、时间、属性。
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
}

impl FilterCondition {
    /// 条件类型的中文名（UI/状态提示）。
    pub fn kind_label(&self) -> &'static str {
        match self {
            FilterCondition::Icon { .. } => "图标",
            FilterCondition::Color { .. } => "颜色",
            FilterCondition::Time { .. } => "时间",
            FilterCondition::Attribute { .. } => "属性",
        }
    }

    /// 判断节点是否满足本条件；`now_ms` 为当前 UTC 毫秒（便于测试注入）。
    pub fn matches(&self, node: &Node, now_ms: i64) -> bool {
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
        }
    }

    /// 一行中文摘要（预设列表/状态显示）。
    pub fn summary(&self) -> String {
        match self {
            FilterCondition::Icon { icon } => {
                if icon.trim() == "*" {
                    "含任意图标".to_string()
                } else {
                    format!("图标 = {}", icon.trim())
                }
            }
            FilterCondition::Color { field, hex } => {
                format!("{} = {}", field.label(), hex.trim())
            }
            FilterCondition::Time { field, op, days } => {
                format!(
                    "{} {}",
                    field.label(),
                    op.label().replace('N', &days.to_string())
                )
            }
            FilterCondition::Attribute { key, value } => match value {
                Some(v) => format!("属性 {} = {v}", key.trim()),
                None => format!("存在属性 {}", key.trim()),
            },
        }
    }
}

/// 保存的过滤预设（T23）；JSON 单行用于偏好文件持久化。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterPreset {
    pub name: String,
    pub logic: FilterLogic,
    pub conditions: Vec<FilterCondition>,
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
        }
    }

    /// 序列化为单行 JSON（不包含换行；供偏好 `filter_preset=` 行使用；T23）。
    pub fn to_json(&self) -> String {
        let conditions: Vec<serde_json::Value> = self
            .conditions
            .iter()
            .map(|condition| match condition {
                FilterCondition::Icon { icon } => {
                    serde_json::json!({"kind": "icon", "icon": icon})
                }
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
            })
            .collect();
        serde_json::json!({
            "name": self.name,
            "logic": match self.logic {
                FilterLogic::And => "and",
                FilterLogic::Or => "or",
            },
            "conditions": conditions,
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
        let raw_conditions = object.get("conditions")?.as_array()?;
        let mut conditions = Vec::with_capacity(raw_conditions.len());
        for item in raw_conditions {
            let obj = item.as_object()?;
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
                _ => return None,
            };
            conditions.push(condition);
        }
        Some(FilterPreset {
            name,
            logic,
            conditions,
        })
    }
}

/// 整张思维导图。
#[derive(Clone, Debug)]
pub struct MindMap {
    /// 根节点（中心主题）
    pub root: Node,
    /// FreeMind 文件版本号，如 `1.0.1` 或 `freeplane 1.9.0`
    pub version: String,
    /// `<map>` 上的未知属性（保持原始名称与顺序）
    pub extra_attrs: Vec<(String, String)>,
    /// 根节点之前的未知 map 级子元素原文
    pub extra_xml_before: Vec<String>,
    /// 根节点之后的未知 map 级子元素原文
    pub extra_xml_after: Vec<String>,
    next_id: NodeId,
}

impl Default for MindMap {
    fn default() -> Self {
        Self::new()
    }
}

impl MindMap {
    /// 新建一张空地图（带一个中心主题）。
    pub fn new() -> Self {
        let mut map = Self {
            root: Node::new(1, "中心主题"),
            version: "1.0.1".to_string(),
            extra_attrs: Vec::new(),
            extra_xml_before: Vec::new(),
            extra_xml_after: Vec::new(),
            next_id: 2,
        };
        // 给一个可直接上手的初始结构，用户可随时删改
        map.add_child(1, "双击节点可编辑", None);
        map.add_child(1, "Tab 添加子节点，Enter 添加兄弟节点", None);
        map.add_child(1, "拖动节点可挂到别的节点下", None);
        map
    }

    /// 以指定文本创建全新地图（只有根节点）。测试与 "新建空白导图" 场景使用。
    #[cfg(test)]
    pub fn with_root_text(text: impl Into<String>) -> Self {
        Self {
            root: Node::new(1, text),
            version: "1.0.1".to_string(),
            extra_attrs: Vec::new(),
            extra_xml_before: Vec::new(),
            extra_xml_after: Vec::new(),
            next_id: 2,
        }
    }

    /// 用解析得到的根节点构造地图（会重新校正内部 id 计数器）。
    pub fn from_root(root: Node, version: impl Into<String>) -> Self {
        let mut map = Self {
            root,
            version: version.into(),
            extra_attrs: Vec::new(),
            extra_xml_before: Vec::new(),
            extra_xml_after: Vec::new(),
            next_id: 1,
        };
        map.refresh_next_id();
        map
    }

    /// 汇总保存风险：解析时未保留的内容（按节点保留）加上当前无法解析目标的箭头链接。
    pub fn save_risks(&self) -> Vec<SaveRisk> {
        let mut ids: HashSet<NodeId> = HashSet::new();
        self.for_each(|n| {
            ids.insert(n.id);
        });
        let mut merged: HashMap<String, usize> = HashMap::new();
        self.for_each(|n| {
            for r in &n.save_risks {
                *merged.entry(r.what.clone()).or_insert(0) += r.count;
            }
            for a in &n.arrowlinks {
                let unresolved = match a.target {
                    Some(t) => !ids.contains(&t),
                    None => true,
                };
                if unresolved {
                    let key = if a.destination.trim().is_empty() {
                        "缺少 DESTINATION 的 arrowlink".to_string()
                    } else {
                        "无法解析目标的 arrowlink（原样保留 DESTINATION）".to_string()
                    };
                    *merged.entry(key).or_insert(0) += 1;
                }
            }
        });
        let mut list: Vec<SaveRisk> = merged
            .into_iter()
            .map(|(what, count)| SaveRisk { what, count })
            .collect();
        list.sort_by(|a, b| a.what.cmp(&b.what));
        list
    }

    /// 成功保存后清空“解析时未保留内容”的提示；无法解析的箭头仍会在下次保存前继续提示。
    pub fn clear_save_risks(&mut self) {
        fn clear(n: &mut Node) {
            n.save_risks.clear();
            for c in &mut n.children {
                clear(c);
            }
        }
        clear(&mut self.root);
    }

    /// 分配一个运行期 id。
    pub fn alloc_id(&mut self) -> NodeId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// 保证 `next_id` 大于树中已有的所有 id（解析文件后调用）。
    pub fn refresh_next_id(&mut self) {
        fn max_id(n: &Node) -> NodeId {
            n.children.iter().map(max_id).fold(n.id, u64::max)
        }
        self.next_id = max_id(&self.root) + 1;
    }

    /// 节点总数（含被折叠隐藏的）。
    pub fn total_nodes(&self) -> usize {
        fn count(n: &Node) -> usize {
            1 + n.children.iter().map(count).sum::<usize>()
        }
        count(&self.root)
    }

    /// 当前可见节点数（处于折叠节点之下的不计入）。
    pub fn visible_nodes(&self) -> usize {
        fn count(n: &Node) -> usize {
            // T23：条件过滤视图隐藏的节点不计入可见数量。
            if n.filter_hidden {
                return 0;
            }
            if n.folded {
                1
            } else {
                1 + n.children.iter().map(count).sum::<usize>()
            }
        }
        count(&self.root)
    }

    /// 按 id 查找节点。
    pub fn find(&self, id: NodeId) -> Option<&Node> {
        find_in(&self.root, id)
    }

    /// 按 id 可变查找节点。
    pub fn find_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        find_in_mut(&mut self.root, id)
    }

    /// 查找父节点。
    pub fn parent_of(&self, id: NodeId) -> Option<NodeId> {
        fn rec(n: &Node, id: NodeId) -> Option<NodeId> {
            for c in &n.children {
                if c.id == id {
                    return Some(n.id);
                }
                if let Some(p) = rec(c, id) {
                    return Some(p);
                }
            }
            None
        }
        if self.root.id == id {
            None
        } else {
            rec(&self.root, id)
        }
    }

    /// 节点在父节点中的下标。
    pub fn index_of(&self, parent: NodeId, child: NodeId) -> Option<usize> {
        let p = self.find(parent)?;
        p.children.iter().position(|c| c.id == child)
    }

    /// 节点深度（根为 0）。
    pub fn depth_of(&self, id: NodeId) -> Option<usize> {
        fn rec(n: &Node, id: NodeId, d: usize) -> Option<usize> {
            if n.id == id {
                return Some(d);
            }
            for c in &n.children {
                if let Some(v) = rec(c, id, d + 1) {
                    return Some(v);
                }
            }
            None
        }
        rec(&self.root, id, 0)
    }

    pub fn is_root(&self, id: NodeId) -> bool {
        self.root.id == id
    }

    /// `id` 是否是 `ancestor` 的后代（用于阻止把节点拖到自己的子树里）。
    pub fn is_descendant_of(&self, id: NodeId, ancestor: NodeId) -> bool {
        fn contains(n: &Node, id: NodeId) -> bool {
            n.id == id || n.children.iter().any(|c| contains(c, id))
        }
        if id == ancestor {
            return false;
        }
        match self.find(ancestor) {
            Some(n) => contains(n, id),
            None => false,
        }
    }

    /// 在 `parent` 下插入一个新子节点，返回新节点 id。
    /// `index` 为插入位置（None 表示追加到末尾）。
    pub fn add_child(
        &mut self,
        parent: NodeId,
        text: impl Into<String>,
        index: Option<usize>,
    ) -> Option<NodeId> {
        let id = self.alloc_id();
        let node = Node::new(id, text);
        let p = self.find_mut(parent)?;
        match index {
            Some(i) => p.children.insert(i.min(p.children.len()), node),
            None => p.children.push(node),
        }
        if p.folded {
            p.folded = false; // 新增子节点时自动展开，避免"看不到"
        }
        Some(id)
    }

    /// 在 `id` 之后（或之前）插入兄弟节点，返回新节点 id。根节点没有兄弟，会自动变成子节点。
    pub fn add_sibling(
        &mut self,
        id: NodeId,
        text: impl Into<String>,
        after: bool,
    ) -> Option<NodeId> {
        if self.is_root(id) {
            return self.add_child(id, text, None);
        }
        let parent = self.parent_of(id)?;
        let idx = self.index_of(parent, id)?;
        let pos = if after { idx + 1 } else { idx };
        self.add_child(parent, text, Some(pos))
    }

    /// 是否可在 `id` 之上插入父节点（根节点不可）。
    pub fn can_insert_parent(&self, id: NodeId) -> bool {
        !self.is_root(id) && self.parent_of(id).is_some()
    }

    /// 是否可升一级（需要父节点存在且父节点不是根）。
    pub fn can_promote(&self, id: NodeId) -> bool {
        match self.parent_of(id) {
            Some(parent) => self.parent_of(parent).is_some(),
            None => false,
        }
    }

    /// 是否可降一级（需要存在前一个同级节点）。
    pub fn can_demote(&self, id: NodeId) -> bool {
        match self.parent_of(id) {
            Some(parent) => self.index_of(parent, id).map(|i| i > 0).unwrap_or(false),
            None => false,
        }
    }

    /// 在 `id` 与其父节点之间插入一个新父节点，返回新节点 id。
    ///
    /// 新父节点占据原节点在同级中的位置并接管其子树；原节点的内容、`file_id`、
    /// 箭头链接与子树保持不变。根节点或节点不存在时返回 `None`。
    /// 当原节点是根的直接子节点时，其 `POSITION`（左右分支）移交给新父节点，
    /// 保持分支所在侧不变。
    pub fn insert_parent(&mut self, id: NodeId, text: impl Into<String>) -> Option<NodeId> {
        if self.is_root(id) {
            return None;
        }
        let parent = self.parent_of(id)?;
        let idx = self.index_of(parent, id)?;
        let root_id = self.root.id;
        let new_id = self.alloc_id();
        let mut wrapper = Node::new(new_id, text);
        let mut child = {
            let p = self.find_mut(parent)?;
            p.children.remove(idx)
        };
        if parent == root_id {
            wrapper.position = child.position.take();
        }
        wrapper.children.push(child);
        let p = self.find_mut(parent)?;
        p.children.insert(idx.min(p.children.len()), wrapper);
        Some(new_id)
    }

    /// 将节点升一级：成为其父节点的兄弟，并排在其父节点之后。
    ///
    /// 根节点、根的直接子节点或节点不存在时返回 `false`。
    /// 子节点、顺序、`file_id` 与箭头链接均保持不变；升到根的直接子节点时
    /// 继承原父节点的 `POSITION`，保持分支所在侧不变。
    pub fn promote_node(&mut self, id: NodeId) -> bool {
        if self.is_root(id) {
            return false;
        }
        let Some(parent) = self.parent_of(id) else {
            return false;
        };
        let Some(grandparent) = self.parent_of(parent) else {
            return false;
        };
        let Some(parent_idx) = self.index_of(grandparent, parent) else {
            return false;
        };
        let root_id = self.root.id;
        let inherited_position = if grandparent == root_id {
            self.find(parent).and_then(|p| p.position.clone())
        } else {
            None
        };
        if !self.move_node(id, grandparent, parent_idx + 1) {
            return false;
        }
        if grandparent == root_id {
            if let Some(n) = self.find_mut(id) {
                n.position = inherited_position;
            }
        }
        true
    }

    /// 将节点降一级：成为前一个同级节点的最后一个子节点。
    ///
    /// 根节点、第一个同级节点或节点不存在时返回 `false`。子节点与顺序保持不变；
    /// 从根的直接子节点降为更深层时清除仅对根级分支有意义的 `POSITION`。
    pub fn demote_node(&mut self, id: NodeId) -> bool {
        if self.is_root(id) {
            return false;
        }
        let Some(parent) = self.parent_of(id) else {
            return false;
        };
        let Some(idx) = self.index_of(parent, id) else {
            return false;
        };
        if idx == 0 {
            return false;
        }
        let Some(prev_id) = self
            .find(parent)
            .and_then(|p| p.children.get(idx - 1))
            .map(|n| n.id)
        else {
            return false;
        };
        let target_index = self.find(prev_id).map(|n| n.children.len()).unwrap_or(0);
        let old_parent_is_root = parent == self.root.id;
        if !self.move_node(id, prev_id, target_index) {
            return false;
        }
        if old_parent_is_root {
            if let Some(n) = self.find_mut(id) {
                n.position = None;
            }
        }
        true
    }

    /// 删除节点及其子树，返回被删除的节点。根节点不可删除。
    pub fn remove_node(&mut self, id: NodeId) -> Option<Node> {
        if self.is_root(id) {
            return None;
        }
        let parent = self.parent_of(id)?;
        let idx = self.index_of(parent, id)?;
        let p = self.find_mut(parent)?;
        let removed = p.children.remove(idx);
        // 清理指向被删节点的箭头链接，避免产生悬空引用
        let ids: Vec<NodeId> = descend_ids(&removed);
        fn clean(n: &mut Node, gone: &[NodeId]) {
            n.arrowlinks
                .retain(|a| !a.target.map(|t| gone.contains(&t)).unwrap_or(false));
            for c in &mut n.children {
                clean(c, gone);
            }
        }
        clean(&mut self.root, &ids);
        Some(removed)
    }

    /// 删除 `id` 但保留其直接孩子：孩子按原顺序提升到该节点的位置（T18）。
    ///
    /// 根节点不可删除；返回被提升孩子的运行期 ID（原顺序，叶子返回空列表）。
    /// 被删节点自身的箭头链接随节点移除；其它节点指向它的箭头链接（运行期 target，
    /// 或未解析但 DESTINATION 等于其文件内 ID）会被清理。`LINK="#..."` 不在此方法中改写。
    /// 当 `id` 是根的直接子节点时，其直接孩子继承它的 `POSITION`，保持分支所在侧不变。
    pub fn remove_node_keep_children(&mut self, id: NodeId) -> Option<Vec<NodeId>> {
        if self.is_root(id) {
            return None;
        }
        let parent = self.parent_of(id)?;
        let idx = self.index_of(parent, id)?;
        let removed = {
            let p = self.find_mut(parent)?;
            p.children.remove(idx)
        };
        let parent_is_root = parent == self.root.id;
        let removed_position = removed.position.clone();
        let removed_file_id = removed.file_id.clone();
        let children = removed.children;
        let promoted_ids: Vec<NodeId> = children.iter().map(|c| c.id).collect();
        {
            let p = self.find_mut(parent)?;
            for (offset, mut child) in children.into_iter().enumerate() {
                if parent_is_root {
                    child.position = removed_position.clone();
                }
                p.children.insert(idx + offset, child);
            }
        }
        // 清理所有剩余节点（含被提升的孩子）指向被删节点的箭头链接。
        fn clean_incoming(n: &mut Node, removed_id: NodeId, removed_file: Option<&str>) {
            n.arrowlinks.retain(|a| {
                if a.target == Some(removed_id) {
                    return false;
                }
                if a.target.is_none() {
                    if let Some(file_id) = removed_file {
                        if !file_id.is_empty() && a.destination == file_id {
                            return false;
                        }
                    }
                }
                true
            });
            for c in &mut n.children {
                clean_incoming(c, removed_id, removed_file);
            }
        }
        clean_incoming(&mut self.root, id, removed_file_id.as_deref());
        Some(promoted_ids)
    }

    /// 展开从根到 `id` 路径上的所有祖先节点（搜索/大纲跳转时保证目标可见）。
    pub fn expand_ancestors(&mut self, id: NodeId) -> bool {
        fn rec(n: &mut Node, id: NodeId) -> (bool, bool) {
            if n.id == id {
                return (true, false);
            }
            for c in &mut n.children {
                let (found, mut changed) = rec(c, id);
                if found {
                    if n.folded {
                        n.folded = false;
                        changed = true;
                    }
                    return (true, changed);
                }
            }
            (false, false)
        }
        rec(&mut self.root, id).1
    }

    /// 返回从根到 `id` 的完整路径（含首尾）；节点不存在时返回 `None`（T47 面包屑/折叠）。
    pub fn path_to(&self, id: NodeId) -> Option<Vec<NodeId>> {
        fn rec(n: &Node, id: NodeId, path: &mut Vec<NodeId>) -> bool {
            path.push(n.id);
            if n.id == id {
                return true;
            }
            for c in &n.children {
                if rec(c, id, path) {
                    return true;
                }
            }
            path.pop();
            false
        }
        let mut path = Vec::new();
        if rec(&self.root, id, &mut path) {
            Some(path)
        } else {
            None
        }
    }

    /// 收集整棵树的折叠状态（按文档顺序，T46 恢复原状态/测试核对）。
    pub fn collect_fold_states(&self) -> Vec<(NodeId, bool)> {
        fn rec(n: &Node, out: &mut Vec<(NodeId, bool)>) {
            out.push((n.id, n.folded));
            for c in &n.children {
                rec(c, out);
            }
        }
        let mut out = Vec::new();
        rec(&self.root, &mut out);
        out
    }

    /// 按稳定节点 id 恢复折叠状态，返回实际改变的节点数；已不存在的节点忽略（T46）。
    pub fn apply_fold_states(&mut self, states: &[(NodeId, bool)]) -> usize {
        let mut changed = 0;
        for (id, folded) in states {
            if let Some(n) = self.find_mut(*id) {
                if n.folded != *folded {
                    n.folded = *folded;
                    changed += 1;
                }
            }
        }
        changed
    }

    /// 构造以 `id` 为临时根的只读视图副本（不修改原树，T47 专注模式）。
    ///
    /// 副本保留原节点及全部后代与运行期 id，临时根强制展开，便于在注意力视图里
    /// 直接看到其直接子节点；调用方只用于布局/绘制，编辑仍作用于原树。
    pub fn project_focus(&self, id: NodeId) -> Option<MindMap> {
        let mut sub = self.find(id)?.clone();
        sub.folded = false;
        let mut view = self.clone();
        view.root = sub;
        Some(view)
    }

    /// 构造只包含“根到 `target` 路径”的视图副本（隐藏节点仍保留在原树，T46 仅显示路径）。
    pub fn project_path_only(&self, target: NodeId) -> Option<MindMap> {
        let path = self.path_to(target)?;
        fn build(node: &Node, path: &[NodeId], idx: usize) -> Option<Node> {
            let mut out = node.clone();
            if let Some(next_id) = path.get(idx + 1).copied() {
                let child = out.children.iter().find(|c| c.id == next_id)?.clone();
                let built = build(&child, path, idx + 1)?;
                out.children = vec![built];
                out.folded = false;
            } else {
                // 路径终点只显示自身，隐藏其后代（原树不变）。
                out.children.clear();
                out.folded = false;
            }
            Some(out)
        }
        let root = build(&self.root, &path, 0)?;
        let mut view = self.clone();
        view.root = root;
        Some(view)
    }

    /// 展开包含 `id` 的子树并强制展开该子树的全部节点（T46 递归展开当前分支）。
    /// 返回实际改变的节点数；节点不存在返回 0。
    pub fn expand_subtree(&mut self, id: NodeId) -> usize {
        fn rec(n: &mut Node) -> usize {
            let mut changed = 0;
            if n.folded {
                n.folded = false;
                changed += 1;
            }
            for c in &mut n.children {
                changed += rec(c);
            }
            changed
        }
        match self.find_mut(id) {
            Some(n) => rec(n),
            None => 0,
        }
    }

    /// 按层级设置折叠状态（T46）：深度小于 `levels` 的节点展开，深度达到 `levels`
    /// 且有子节点的节点折叠；根始终展开。返回实际改变的节点数。
    pub fn fold_to_level(&mut self, levels: usize) -> usize {
        fn rec(n: &mut Node, depth: usize, levels: usize, changed: &mut usize) {
            if depth < levels {
                if n.folded {
                    n.folded = false;
                    *changed += 1;
                }
            } else if !n.children.is_empty() && !n.folded {
                n.folded = true;
                *changed += 1;
            }
            for c in &mut n.children {
                rec(c, depth + 1, levels, changed);
            }
        }
        let mut changed = 0;
        self.root.folded = false;
        rec(&mut self.root, 0, levels, &mut changed);
        changed
    }

    /// 折叠除 `keep` 路径及 `keep_root` 子树之外的所有分支（T46 折叠其他）。
    ///
    /// `path` 为根到当前节点的 id 链；路径上的节点展开，`keep_root` 及其全部后代展开，
    /// 其余有子节点的节点折叠。返回实际改变的节点数。
    pub fn fold_others_except(&mut self, path: &[NodeId], keep_root: NodeId) -> usize {
        let mut changed = 0;
        fn rec(
            n: &mut Node,
            path: &[NodeId],
            keep_root: NodeId,
            in_keep: bool,
            changed: &mut usize,
        ) {
            let on_path = path.contains(&n.id);
            let keep_subtree = in_keep || n.id == keep_root;
            if !n.children.is_empty() {
                let want_folded = !(on_path || keep_subtree);
                if n.folded != want_folded {
                    n.folded = want_folded;
                    *changed += 1;
                }
            }
            for c in &mut n.children {
                rec(c, path, keep_root, keep_subtree, changed);
            }
        }
        rec(&mut self.root, path, keep_root, false, &mut changed);
        self.root.folded = false;
        changed
    }

    /// 调整节点在同级兄弟中的上下顺序（`delta < 0` 上移，`delta > 0` 下移）。
    /// 对根节点的一级子节点，在同侧（`left` 或 `right`）兄弟内移动，使视觉顺序一致。
    pub fn move_sibling(&mut self, id: NodeId, delta: isize) -> bool {
        if delta == 0 || self.is_root(id) {
            return false;
        }
        let Some(parent) = self.parent_of(id) else {
            return false;
        };
        let is_root_child = parent == self.root.id;
        let Some(p) = self.find_mut(parent) else {
            return false;
        };
        let Some(cur_idx) = p.children.iter().position(|c| c.id == id) else {
            return false;
        };
        if is_root_child {
            let cur_left = p.children[cur_idx].position.as_deref() == Some("left");
            // 收集同侧下标列表
            let same_side: Vec<usize> = p
                .children
                .iter()
                .enumerate()
                .filter(|(_, c)| (c.position.as_deref() == Some("left")) == cur_left)
                .map(|(i, _)| i)
                .collect();
            let Some(pos_in_side) = same_side.iter().position(|&i| i == cur_idx) else {
                return false;
            };
            let target_side_pos = pos_in_side as isize + delta;
            if target_side_pos < 0 || target_side_pos >= same_side.len() as isize {
                return false;
            }
            let target_idx = same_side[target_side_pos as usize];
            let item = p.children.remove(cur_idx);
            p.children.insert(target_idx.min(p.children.len()), item);
            return true;
        }
        let target = cur_idx as isize + delta;
        if target < 0 || target >= p.children.len() as isize {
            return false;
        }
        let item = p.children.remove(cur_idx);
        p.children.insert(target as usize, item);
        true
    }

    /// 把一棵外部或剪贴板子树插入到 `parent` 下（自动重分配运行期 id 并清理外部失效关联）。
    pub fn insert_subtree(
        &mut self,
        parent: NodeId,
        mut subtree: Node,
        index: Option<usize>,
    ) -> Option<NodeId> {
        self.find(parent)?;
        let mut next = self.next_id;
        fn reassign(n: &mut Node, next: &mut NodeId) {
            n.id = *next;
            *next += 1;
            n.file_id = None;
            n.arrowlinks.clear();
            // 复制出的节点不应再提示原件解析时丢弃的内容
            n.save_risks.clear();
            for c in &mut n.children {
                reassign(c, next);
            }
        }
        reassign(&mut subtree, &mut next);
        self.next_id = next;
        let new_id = subtree.id;
        let p = self.find_mut(parent)?;
        match index {
            Some(i) => p.children.insert(i.min(p.children.len()), subtree),
            None => p.children.push(subtree),
        }
        if p.folded {
            p.folded = false;
        }
        Some(new_id)
    }

    /// 移动节点到 `new_parent` 的 `index` 位置（自动修正同父节点下标偏移）。
    pub fn move_node(&mut self, id: NodeId, new_parent: NodeId, index: usize) -> bool {
        if self.is_root(id) || id == new_parent {
            return false;
        }
        if self.is_descendant_of(new_parent, id) {
            return false;
        }
        if self.parent_of(new_parent).is_none() && new_parent != self.root.id {
            return false;
        }
        let old_parent = match self.parent_of(id) {
            Some(p) => p,
            None => return false,
        };
        let old_index = match self.index_of(old_parent, id) {
            Some(i) => i,
            None => return false,
        };
        let adjusted_index = if old_parent == new_parent && old_index < index {
            index.saturating_sub(1)
        } else {
            index
        };
        let node = {
            let p = match self.find_mut(old_parent) {
                Some(p) => p,
                None => return false,
            };
            p.children.remove(old_index)
        };
        // 移动后目标父节点自动展开，保证被移动的节点可见
        let p = match self.find_mut(new_parent) {
            Some(p) => p,
            None => {
                // 目标意外消失：回滚
                if let Some(op) = self.find_mut(old_parent) {
                    op.children.insert(old_index.min(op.children.len()), node);
                }
                return false;
            }
        };
        p.folded = false;
        let idx = adjusted_index.min(p.children.len());
        p.children.insert(idx, node);
        true
    }

    /// 稳定排序 `parent` 的直接孩子（T19）：文字、自然数或日期。
    ///
    /// 仅重排同级节点，不改变节点 ID、子树、`POSITION` 或折叠状态；键相等时保留
    /// 原相对顺序。日期模式从节点文字中查找 `YYYY-MM-DD` / `YYYY/MM/DD` /
    /// `YYYY.MM.DD` / `YYYY年M月D日` 形式的日期；缺日期的节点排在末尾。
    /// 返回顺序是否真的发生变化。
    pub fn sort_children(&mut self, parent: NodeId, mode: ChildSort) -> bool {
        let Some(p) = self.find_mut(parent) else {
            return false;
        };
        let before: Vec<NodeId> = p.children.iter().map(|c| c.id).collect();
        p.children.sort_by(|a, b| match mode {
            ChildSort::Text => a
                .text
                .trim()
                .to_lowercase()
                .cmp(&b.text.trim().to_lowercase()),
            ChildSort::Natural => natural_cmp(a.text.trim(), b.text.trim()),
            ChildSort::Date => match (node_date_key(&a.text), node_date_key(&b.text)) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            },
        });
        let after: Vec<NodeId> = p.children.iter().map(|c| c.id).collect();
        before != after
    }

    /// 按关键词搜索节点（匹配文字与备注，大小写不敏感），返回深度优先顺序的节点 id 列表。
    /// 按范围搜索，忽略大小写的字面量包含；富文本标题以显示纯文本匹配（T06）。
    #[allow(dead_code)] // T06 兼容接口；T22 高级查找统一走 search_advanced
    pub fn search_in_scope(&self, query: &str, scope: SearchScope) -> Vec<NodeId> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        self.for_each(|n| {
            let title_hit = matches!(scope, SearchScope::Title | SearchScope::Both)
                && node_title_plain(n).to_lowercase().contains(&q);
            let note_hit = matches!(scope, SearchScope::Note | SearchScope::Both)
                && n.note
                    .as_deref()
                    .map(|s| s.to_lowercase().contains(&q))
                    .unwrap_or(false);
            if title_hit || note_hit {
                hits.push(n.id);
            }
        });
        hits
    }

    /// 保持既有调用兼容：默认在标题与备注中搜索。
    #[allow(dead_code)] // T06 兼容接口（测试与旧调用使用）
    pub fn search(&self, query: &str) -> Vec<NodeId> {
        self.search_in_scope(query, SearchScope::Both)
    }

    /// 高级查找（T22）：在整图或 `branch_root` 子树（含折叠隐藏后代）内按选项搜索。
    ///
    /// - 返回匹配节点（深度优先文档顺序）、总命中处数、仅备注命中标记与结果标签；
    /// - 标题以 `node_title_plain`（富文本显示纯文本，T02）为准；
    /// - 空查询返回空结果；非法正则返回 `Err(中文提示)`，不 panic、不修改地图；
    /// - `branch_root` 无效时回退到整图（根）。
    pub fn search_advanced(
        &self,
        query: &str,
        options: SearchOptions,
        branch_root: Option<NodeId>,
    ) -> Result<SearchResult, String> {
        let query = query.trim();
        let mut result = SearchResult::default();
        if query.is_empty() {
            return Ok(result);
        }
        // 正则只在这里编译一次，整次搜索复用（T22 性能要求）。
        let pattern = SearchPattern::compile(query, options.case_sensitive, options.regex)?;
        // T72：简繁匹配在“原查询无命中”时回退到统一简体后的比较；不修改节点文本。
        let traditional_pattern = if options.traditional {
            let simplified = crate::zh::to_simplified(query);
            Some(SearchPattern::compile(
                &simplified,
                options.case_sensitive,
                options.regex,
            )?)
        } else {
            None
        };
        // T72：拼音只用于字面量模式的 ASCII 字母数字查询（全拼或首字母）。
        let pinyin_query = if options.pinyin && !options.regex && crate::zh::is_pinyin_query(query)
        {
            Some(query.to_ascii_lowercase())
        } else {
            None
        };
        let root = branch_root
            .and_then(|id| self.find(id))
            .unwrap_or(&self.root);

        /// 单个字段的命中处数：原文优先；无命中时依次尝试简繁归一会话与拼音。
        fn field_count(
            text: &str,
            pattern: &SearchPattern,
            traditional: Option<&SearchPattern>,
            pinyin: Option<&str>,
        ) -> usize {
            let mut count = pattern.count(text);
            if count == 0 {
                if let Some(trad) = traditional {
                    count = trad.count(&crate::zh::to_simplified(text));
                }
            }
            if count == 0 {
                if let Some(needle) = pinyin {
                    count = crate::zh::pinyin_match_count(text, needle);
                }
            }
            count
        }

        #[allow(clippy::too_many_arguments)]
        fn rec(
            n: &Node,
            pattern: &SearchPattern,
            traditional: Option<&SearchPattern>,
            pinyin: Option<&str>,
            options: SearchOptions,
            ancestors: &mut Vec<String>,
            result: &mut SearchResult,
            titles: &mut Vec<String>,
        ) {
            let title = node_title_plain(n);
            let mut title_hit = false;
            let mut note_hit = false;
            if matches!(options.scope, SearchScope::Title | SearchScope::Both) {
                let count = field_count(&title, pattern, traditional, pinyin);
                if count > 0 {
                    result.occurrences += count;
                    title_hit = true;
                }
            }
            if matches!(options.scope, SearchScope::Note | SearchScope::Both) {
                if let Some(note) = n.note.as_deref() {
                    let count = field_count(note, pattern, traditional, pinyin);
                    if count > 0 {
                        result.occurrences += count;
                        note_hit = true;
                    }
                }
            }
            if title_hit || note_hit {
                let note_only = !title_hit && note_hit;
                result.matches.push(n.id);
                result.note_only.push(note_only);
                result
                    .labels
                    .push(search_result_label(&title, ancestors, note_only));
                titles.push(title.clone());
            }
            ancestors.push(title);
            for child in &n.children {
                rec(
                    child,
                    pattern,
                    traditional,
                    pinyin,
                    options,
                    ancestors,
                    result,
                    titles,
                );
            }
            ancestors.pop();
        }

        let mut ancestors: Vec<String> = Vec::new();
        let mut titles: Vec<String> = Vec::new();
        rec(
            root,
            &pattern,
            traditional_pattern.as_ref(),
            pinyin_query.as_deref(),
            options,
            &mut ancestors,
            &mut result,
            &mut titles,
        );
        // T72：可选的标题自然排序（拼音序 + 数字段按数值）；稳定排序，同标题保持文档顺序。
        if options.natural_sort && result.matches.len() > 1 {
            let mut order: Vec<usize> = (0..result.matches.len()).collect();
            order.sort_by(|&a, &b| natural_title_cmp(&titles[a], &titles[b]));
            let mut matches = Vec::with_capacity(order.len());
            let mut note_only = Vec::with_capacity(order.len());
            let mut labels = Vec::with_capacity(order.len());
            for &index in &order {
                matches.push(result.matches[index]);
                note_only.push(result.note_only[index]);
                labels.push(result.labels[index].clone());
            }
            result.matches = matches;
            result.note_only = note_only;
            result.labels = labels;
        }
        Ok(result)
    }

    /// 返回从根到 `id` 的祖先节点 id 列表（不含 `id` 自身，根在前）；
    /// 节点不存在时返回空列表（T22 搜索临时展开/恢复）。
    pub fn ancestor_ids(&self, id: NodeId) -> Vec<NodeId> {
        fn rec(n: &Node, id: NodeId, path: &mut Vec<NodeId>) -> bool {
            if n.id == id {
                return true;
            }
            path.push(n.id);
            for child in &n.children {
                if rec(child, id, path) {
                    return true;
                }
            }
            path.pop();
            false
        }
        let mut path = Vec::new();
        if rec(&self.root, id, &mut path) {
            path
        } else {
            Vec::new()
        }
    }

    /// 计算满足条件过滤的节点 id（先序文档顺序；T23）。
    ///
    /// - `logic = And`：所有条件都满足；`Or`：任一条件满足；
    /// - 条件为空返回空列表（由调用方提示添加条件）；
    /// - 只读取节点内容/时间/属性，不修改地图，也不受折叠或过滤隐藏标记影响。
    pub fn filter_matches(
        &self,
        conditions: &[FilterCondition],
        logic: FilterLogic,
        now_ms: i64,
    ) -> Vec<NodeId> {
        if conditions.is_empty() {
            return Vec::new();
        }
        let mut matches = Vec::new();
        self.for_each(|node| {
            let hit = match logic {
                FilterLogic::And => conditions.iter().all(|c| c.matches(node, now_ms)),
                FilterLogic::Or => conditions.iter().any(|c| c.matches(node, now_ms)),
            };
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
    pub fn apply_filter_visibility(&mut self, matches: &[NodeId]) -> usize {
        let matched: HashSet<NodeId> = matches.iter().copied().collect();
        fn rec(node: &mut Node, matched: &HashSet<NodeId>, is_root: bool) -> (bool, usize) {
            let mut has_match = matched.contains(&node.id);
            let mut visible = 0usize;
            for child in &mut node.children {
                let (child_has, child_visible) = rec(child, matched, false);
                if child_has {
                    has_match = true;
                    visible += child_visible;
                }
            }
            node.filter_hidden = !has_match && !is_root;
            if !node.filter_hidden {
                visible += 1;
            }
            (has_match, visible)
        }
        rec(&mut self.root, &matched, true).1
    }

    /// 清除所有条件过滤临时隐藏标记；返回此前是否存在隐藏节点（T23）。
    pub fn clear_filter_visibility(&mut self) -> bool {
        fn rec(node: &mut Node) -> bool {
            let mut had = node.filter_hidden;
            node.filter_hidden = false;
            for child in &mut node.children {
                if rec(child) {
                    had = true;
                }
            }
            had
        }
        rec(&mut self.root)
    }

    /// 把单个节点及其子树格式化为缩进大纲文本（用于同步写入系统剪贴板）。
    pub fn subtree_to_indented_text(&self, id: NodeId) -> Option<String> {
        let node = self.find(id)?;
        let mut out = String::new();
        fn rec(n: &Node, depth: usize, out: &mut String) {
            let indent = "  ".repeat(depth);
            let line = n.text.replace('\n', " ");
            out.push_str(&format!("{indent}- {line}\n"));
            for c in &n.children {
                rec(c, depth + 1, out);
            }
        }
        rec(node, 0, &mut out);
        Some(out.trim_end().to_string())
    }

    /// 深度优先遍历所有节点。
    pub fn for_each(&self, mut f: impl FnMut(&Node)) {
        fn rec(n: &Node, f: &mut impl FnMut(&Node)) {
            f(n);
            for c in &n.children {
                rec(c, f);
            }
        }
        rec(&self.root, &mut f);
    }

    /// 建立"文件内 ID → 运行期 id"的映射（解析后调用，用于 arrowlink）。
    pub fn build_file_id_map(&self) -> HashMap<String, NodeId> {
        let mut m = HashMap::new();
        self.for_each(|n| {
            if let Some(fid) = &n.file_id {
                m.insert(fid.clone(), n.id);
            }
        });
        m
    }

    /// 把 arrowlink 的 DESTINATION 字符串解析为运行期目标 id。
    pub fn resolve_arrowlinks(&mut self) {
        let map = self.build_file_id_map();
        fn rec(n: &mut Node, map: &HashMap<String, NodeId>) {
            for a in &mut n.arrowlinks {
                if a.target.is_none() {
                    a.target = map.get(&a.destination).copied();
                }
            }
            for c in &mut n.children {
                rec(c, map);
            }
        }
        rec(&mut self.root, &map);
    }
}

fn find_in(n: &Node, id: NodeId) -> Option<&Node> {
    if n.id == id {
        return Some(n);
    }
    n.children.iter().find_map(|c| find_in(c, id))
}

fn find_in_mut(n: &mut Node, id: NodeId) -> Option<&mut Node> {
    if n.id == id {
        return Some(n);
    }
    n.children.iter_mut().find_map(|c| find_in_mut(c, id))
}

fn descend_ids(n: &Node) -> Vec<NodeId> {
    let mut v = vec![n.id];
    for c in &n.children {
        v.extend(descend_ids(c));
    }
    v
}

/// 自然数排序：大小写不敏感，数字段按数值比较；相等时保持稳定排序的原顺序（T19）。
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let mut i = 0usize;
    let mut j = 0usize;
    while i < a_chars.len() && j < b_chars.len() {
        if a_chars[i].is_ascii_digit() && b_chars[j].is_ascii_digit() {
            let a_start = i;
            while i < a_chars.len() && a_chars[i].is_ascii_digit() {
                i += 1;
            }
            let b_start = j;
            while j < b_chars.len() && b_chars[j].is_ascii_digit() {
                j += 1;
            }
            let a_digits: String = a_chars[a_start..i].iter().collect();
            let b_digits: String = b_chars[b_start..j].iter().collect();
            let a_num = a_digits.trim_start_matches('0');
            let b_num = b_digits.trim_start_matches('0');
            let ord = a_num.len().cmp(&b_num.len()).then_with(|| a_num.cmp(b_num));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            let ca = a_chars[i].to_lowercase().next().unwrap_or(a_chars[i]);
            let cb = b_chars[j].to_lowercase().next().unwrap_or(b_chars[j]);
            if ca != cb {
                return ca.cmp(&cb);
            }
            i += 1;
            j += 1;
        }
    }
    (a_chars.len() - i).cmp(&(b_chars.len() - j))
}

/// T72：标题自然排序键：优先按拼音全拼比较（中文可读顺序），
/// 再按原文字面自然序列消除同音歧义；数字段在两种比较中均按数值大小。
fn natural_title_cmp(a: &str, b: &str) -> Ordering {
    let pa = crate::zh::pinyin_full(a.trim());
    let pb = crate::zh::pinyin_full(b.trim());
    natural_cmp(&pa, &pb).then_with(|| natural_cmp(a.trim(), b.trim()))
}

/// 从节点文字中查找日期：`YYYY-MM-DD` / `YYYY/MM/DD` / `YYYY.MM.DD` / `YYYY年M月D日`（T19）。
fn node_date_key(text: &str) -> Option<(i32, u32, u32)> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i + 8 <= chars.len() {
        if !chars[i..i + 4].iter().all(|c| c.is_ascii_digit()) {
            i += 1;
            continue;
        }
        let year = chars[i..i + 4]
            .iter()
            .fold(0i32, |acc, c| acc * 10 + (*c as u32 - '0' as u32) as i32);
        if !matches!(chars[i + 4], '-' | '/' | '.' | '年') {
            i += 1;
            continue;
        }
        let mut p = i + 5;
        let mut month = 0u32;
        let mut month_digits = 0usize;
        while p < chars.len() && chars[p].is_ascii_digit() && month_digits < 2 {
            month = month * 10 + (chars[p] as u32 - '0' as u32);
            p += 1;
            month_digits += 1;
        }
        if month_digits == 0 || p >= chars.len() {
            i += 1;
            continue;
        }
        if !matches!(chars[p], '-' | '/' | '.' | '月') {
            i += 1;
            continue;
        }
        p += 1;
        let mut day = 0u32;
        let mut day_digits = 0usize;
        while p < chars.len() && chars[p].is_ascii_digit() && day_digits < 2 {
            day = day * 10 + (chars[p] as u32 - '0' as u32);
            p += 1;
            day_digits += 1;
        }
        if day_digits == 0 {
            i += 1;
            continue;
        }
        if p < chars.len() && chars[p].is_ascii_digit() {
            i += 1;
            continue;
        }
        if (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month) {
            return Some((year, month, day));
        }
        i += 1;
    }
    None
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// 查找 `needle` 的不区分大小写字面量出现区间（非重叠，原串字节下标）。
///
/// 使用逐字符小写映射保留原串下标，避免 Unicode 小写展开（例如 `İ`）时
/// 用 `to_lowercase()` 结果直接替换造成下标错位（T06/T22）。
pub(crate) fn ci_match_ranges(haystack: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let needle_lower = needle.to_lowercase();
    if needle_lower.is_empty() {
        return Vec::new();
    }
    let mut lower = String::with_capacity(haystack.len());
    let mut map: Vec<(usize, usize)> = Vec::with_capacity(haystack.len());
    for (orig_start, ch) in haystack.char_indices() {
        let orig_end = orig_start + ch.len_utf8();
        let low = ch.to_lowercase().to_string();
        lower.push_str(&low);
        for _ in 0..low.len() {
            map.push((orig_start, orig_end));
        }
    }
    let mut ranges = Vec::new();
    let mut from = 0usize;
    while from < lower.len() {
        let Some(rel) = lower[from..].find(&needle_lower) else {
            break;
        };
        let ls = from + rel;
        let le = ls + needle_lower.len();
        let (orig_start, _) = map[ls];
        let (_, orig_end) = map[le - 1];
        if let Some(&(_, prev_end)) = ranges.last() {
            if orig_start < prev_end {
                from = le;
                continue;
            }
        }
        ranges.push((orig_start, orig_end));
        from = le;
    }
    ranges
}

/// 查找 `needle` 的区分大小写字面量出现区间（非重叠，字节下标；T22）。
pub(crate) fn literal_ranges(haystack: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    haystack
        .match_indices(needle)
        .map(|(start, matched)| (start, start + matched.len()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 树操作基本行为() {
        let mut m = MindMap::with_root_text("根");
        let a = m.add_child(1, "A", None).unwrap();
        let b = m.add_child(1, "B", None).unwrap();
        assert_eq!(m.total_nodes(), 3);
        assert_eq!(m.parent_of(a), Some(1));
        assert_eq!(m.depth_of(b), Some(1));
        assert!(m.is_descendant_of(a, 1));
        assert!(!m.is_descendant_of(1, a));

        // 移动：B 挂到 A 下
        assert!(m.move_node(b, a, 0));
        assert_eq!(m.parent_of(b), Some(a));
        // 禁止把 A 拖进 B 的子树
        assert!(!m.move_node(a, b, 0));

        // 删除
        let removed = m.remove_node(a).unwrap();
        assert_eq!(removed.id, a);
        assert!(m.find(a).is_none());
        assert_eq!(m.total_nodes(), 1);
        assert!(m.remove_node(1).is_none());
    }

    #[test]
    fn 兄弟节点插入顺序() {
        let mut m = MindMap::with_root_text("根");
        let a = m.add_child(1, "A", None).unwrap();
        let b = m.add_sibling(a, "B", true).unwrap();
        m.add_sibling(a, "C", false).unwrap();
        let root = m.find(1).unwrap();
        let texts: Vec<&str> = root.children.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, vec!["C", "A", "B"]);
        assert_eq!(m.index_of(1, b), Some(2));
    }

    #[test]
    fn 节点数量统计() {
        let mut m = MindMap::with_root_text("根");
        let a = m.add_child(1, "A", None).unwrap();
        m.add_child(a, "A1", None);
        m.add_child(a, "A2", None);
        assert_eq!(m.total_nodes(), 4);
        assert_eq!(m.visible_nodes(), 4);
        m.find_mut(a).unwrap().folded = true;
        assert_eq!(m.total_nodes(), 4);
        assert_eq!(m.visible_nodes(), 2);
    }

    #[test]
    fn t07_插入父节点保持顺序分支侧与引用() {
        let xml = r##"<map version="1.0.1"><node TEXT="根" ID="ID_root"><node TEXT="右" POSITION="right" ID="ID_r"><node TEXT="右子" ID="ID_r1"/></node><node TEXT="左" POSITION="left" ID="ID_l"><node TEXT="左子" ID="ID_l1"/></node><node TEXT="左二" POSITION="left" ID="ID_l2"><node TEXT="引用者" LINK="#ID_l"/></node></node></map>"##;
        let mut map = crate::mm::parse(xml.as_bytes()).unwrap();
        let root = map.root.id;
        assert!(!map.can_insert_parent(root));
        assert!(map.insert_parent(root, "新父").is_none());
        let right = map.root.children[0].id;
        let left = map.root.children[1].id;
        let left_child = map.root.children[1].children[0].id;
        let left2 = map.root.children[2].id;
        let total = map.total_nodes();
        assert!(map.can_insert_parent(left));
        let wrapper = map.insert_parent(left, "新父").unwrap();
        assert_eq!(map.total_nodes(), total + 1);
        assert_eq!(
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["右", "新父", "左二"]
        );
        let w = map.find(wrapper).unwrap();
        assert_eq!(w.position.as_deref(), Some("left"));
        assert!(w.file_id.is_none());
        assert_eq!(w.children.len(), 1);
        assert_eq!(w.children[0].id, left);
        let l = map.find(left).unwrap();
        assert!(l.position.is_none());
        assert_eq!(l.file_id.as_deref(), Some("ID_l"));
        assert_eq!(l.children[0].id, left_child);
        assert_eq!(map.root.children[0].id, right);
        assert_eq!(map.root.children[2].id, left2);
        // 写回并重开：顺序、ID、分支侧与内部链接仍保持
        let out = crate::mm::to_xml(&map).unwrap();
        let again = crate::mm::parse(out.as_bytes()).unwrap();
        assert_eq!(
            again
                .root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["右", "新父", "左二"]
        );
        let w2 = &again.root.children[1];
        assert_eq!(w2.position.as_deref(), Some("left"));
        assert_eq!(w2.children[0].text, "左");
        assert_eq!(w2.children[0].file_id.as_deref(), Some("ID_l"));
        assert_eq!(w2.children[0].children[0].file_id.as_deref(), Some("ID_l1"));
        assert_eq!(
            again.root.children[2].children[0].link.as_deref(),
            Some("#ID_l")
        );
    }

    #[test]
    fn t07_升一级保留子树顺序id与引用() {
        let xml = r##"<map version="1.0.1"><node TEXT="根" ID="ID_root"><node TEXT="P" POSITION="left" ID="ID_p"><node TEXT="X" ID="ID_x"><node TEXT="X1" ID="ID_x1"/><arrowlink DESTINATION="ID_z"/></node><node TEXT="Y" ID="ID_y"/></node><node TEXT="Z" POSITION="left" ID="ID_z" LINK="#ID_x"/></node></map>"##;
        let mut map = crate::mm::parse(xml.as_bytes()).unwrap();
        let root = map.root.id;
        let p = map.root.children[0].id;
        let x = map.root.children[0].children[0].id;
        let y = map.root.children[0].children[1].id;
        let x1 = map.root.children[0].children[0].children[0].id;
        let z = map.root.children[1].id;
        assert!(!map.can_promote(root));
        assert!(!map.can_promote(p));
        assert!(map.can_promote(x));
        let total = map.total_nodes();
        assert!(map.promote_node(x));
        assert_eq!(map.total_nodes(), total);
        assert_eq!(
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["P", "X", "Z"]
        );
        let p_node = map.find(p).unwrap();
        assert_eq!(
            p_node.children.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![y]
        );
        let x_node = map.find(x).unwrap();
        assert_eq!(x_node.position.as_deref(), Some("left"));
        assert_eq!(x_node.file_id.as_deref(), Some("ID_x"));
        assert_eq!(
            x_node.children.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![x1]
        );
        assert_eq!(x_node.arrowlinks[0].target, Some(z));
        assert!(!map.can_promote(x));
        assert!(!map.promote_node(x));
        // 写回再解析：引用仍指向对应节点
        let out = crate::mm::to_xml(&map).unwrap();
        let again = crate::mm::parse(out.as_bytes()).unwrap();
        assert_eq!(
            again
                .root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["P", "X", "Z"]
        );
        let x2 = &again.root.children[1];
        assert_eq!(x2.file_id.as_deref(), Some("ID_x"));
        assert_eq!(x2.position.as_deref(), Some("left"));
        assert_eq!(x2.children[0].file_id.as_deref(), Some("ID_x1"));
        assert_eq!(x2.arrowlinks[0].target, Some(again.root.children[2].id));
        assert_eq!(again.root.children[2].link.as_deref(), Some("#ID_x"));
        assert_eq!(again.root.children[0].children.len(), 1);
        assert_eq!(again.root.children[0].children[0].text, "Y");
    }

    #[test]
    fn t07_降一级挂到前一个同级并保持引用() {
        let xml = r##"<map version="1.0.1"><node TEXT="根" ID="ID_root"><node TEXT="A" POSITION="right" ID="ID_a"><node TEXT="A1" ID="ID_a1"/></node><node TEXT="B" POSITION="left" ID="ID_b"><node TEXT="B1" ID="ID_b1"/><arrowlink DESTINATION="ID_a"/></node><node TEXT="C" POSITION="left" ID="ID_c" LINK="#ID_b"/></node></map>"##;
        let mut map = crate::mm::parse(xml.as_bytes()).unwrap();
        let root = map.root.id;
        let a = map.root.children[0].id;
        let b = map.root.children[1].id;
        let c = map.root.children[2].id;
        let a1 = map.root.children[0].children[0].id;
        let b1 = map.root.children[1].children[0].id;
        assert!(!map.can_demote(root));
        assert!(!map.can_demote(a));
        assert!(map.can_demote(b));
        let total = map.total_nodes();
        assert!(map.demote_node(b));
        assert_eq!(map.total_nodes(), total);
        assert_eq!(
            map.root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A", "C"]
        );
        let a_node = map.find(a).unwrap();
        assert_eq!(
            a_node.children.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![a1, b]
        );
        let b_node = map.find(b).unwrap();
        assert!(b_node.position.is_none());
        assert_eq!(b_node.file_id.as_deref(), Some("ID_b"));
        assert_eq!(
            b_node.children.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![b1]
        );
        assert_eq!(b_node.arrowlinks[0].target, Some(a));
        assert_eq!(map.find(c).unwrap().link.as_deref(), Some("#ID_b"));
        assert!(!map.demote_node(a)); // A 仍是第一个根分支
        assert!(!map.demote_node(root));
        // 写回再解析
        let out = crate::mm::to_xml(&map).unwrap();
        let again = crate::mm::parse(out.as_bytes()).unwrap();
        assert_eq!(
            again
                .root
                .children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A", "C"]
        );
        let a2 = &again.root.children[0];
        assert_eq!(
            a2.children
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>(),
            vec!["A1", "B"]
        );
        let b2 = &a2.children[1];
        assert_eq!(b2.file_id.as_deref(), Some("ID_b"));
        assert_eq!(b2.arrowlinks[0].target, Some(again.root.children[0].id));
        assert_eq!(b2.children[0].file_id.as_deref(), Some("ID_b1"));
        assert_eq!(again.root.children[1].link.as_deref(), Some("#ID_b"));
        assert!(b2.position.is_none());
    }

    #[test]
    fn t18_删除但保留孩子保持顺序位置与引用清理() {
        let xml = r##"<map version="1.0.1"><node TEXT="根" ID="ID_root"><node TEXT="P" POSITION="left" ID="ID_p"><arrowlink DESTINATION="ID_z"/><node TEXT="P1" ID="ID_p1"><arrowlink DESTINATION="ID_p"/><node TEXT="P11" ID="ID_p11"/></node><node TEXT="P2" ID="ID_p2"/></node><node TEXT="Q" ID="ID_q"><arrowlink DESTINATION="ID_p"/><arrowlink DESTINATION="ID_p1"/></node><node TEXT="R" ID="ID_r" LINK="#ID_p"><arrowlink DESTINATION="ID_p"/></node><node TEXT="S" ID="ID_s"><arrowlink DESTINATION="ID_p"/></node></node></map>"##;
        let mut map = crate::mm::parse(xml.as_bytes()).unwrap();
        let root = map.root.id;
        let p = map.root.children[0].id;
        let p1 = map.root.children[0].children[0].id;
        let p11 = map.root.children[0].children[0].children[0].id;
        let p2 = map.root.children[0].children[1].id;
        let q = map.root.children[1].id;
        let r = map.root.children[2].id;
        let s = map.root.children[3].id;
        // 追加两条解析失败的箭头：一条指向被删节点、一条指向被保留孩子
        {
            let q_node = map.find_mut(q).unwrap();
            q_node.arrowlinks.push(ArrowLink {
                destination: "ID_p".into(),
                target: None,
                ..Default::default()
            });
            q_node.arrowlinks.push(ArrowLink {
                destination: "ID_p1".into(),
                target: None,
                ..Default::default()
            });
        }
        assert!(map.remove_node_keep_children(root).is_none(), "根节点禁用");
        let promoted = map.remove_node_keep_children(p).unwrap();
        assert_eq!(promoted, vec![p1, p2]);
        assert!(map.find(p).is_none());
        assert_eq!(
            map.root.children.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![p1, p2, q, r, s]
        );
        assert_eq!(map.total_nodes(), 7, "原 8 个节点只移除 P");
        assert_eq!(
            map.find(p1).unwrap().position.as_deref(),
            Some("left"),
            "根级孩子继承被删节点的 POSITION"
        );
        assert_eq!(map.find(p2).unwrap().position.as_deref(), Some("left"));
        assert_eq!(map.find(p1).unwrap().children[0].id, p11);
        // P1 指向被删节点 P 的箭头被清理
        assert!(map.find(p1).unwrap().arrowlinks.is_empty());
        // Q 指向 P 的已解析/未解析箭头都清理；指向 P1 的保留
        let q_arrows = &map.find(q).unwrap().arrowlinks;
        assert_eq!(q_arrows.len(), 2);
        assert!(q_arrows.iter().all(|a| a.destination == "ID_p1"));
        assert_eq!(q_arrows[0].target, Some(p1));
        assert_eq!(q_arrows[1].target, None);
        // R/S 指向 P 的箭头清理；R 的本地 LINK 不自动改写
        assert!(map.find(r).unwrap().arrowlinks.is_empty());
        assert!(map.find(s).unwrap().arrowlinks.is_empty());
        assert_eq!(map.find(r).unwrap().link.as_deref(), Some("#ID_p"));
        // 叶子保留孩子等于普通删除，返回空列表
        assert_eq!(map.remove_node_keep_children(s), Some(vec![]));
        assert!(map.find(s).is_none());
    }

    #[test]
    fn t19_同级排序文字自然数与日期稳定() {
        // 文字：大小写不敏感，键相等保持原顺序
        let mut map = MindMap::with_root_text("根");
        let root = map.root.id;
        let b = map.add_child(root, "b", None).unwrap();
        let cap_a = map.add_child(root, "A", None).unwrap();
        let lower_a = map.add_child(root, "a", None).unwrap();
        let cap_b = map.add_child(root, "B", None).unwrap();
        let child = map.add_child(cap_a, "A-child", None).unwrap();
        assert!(map.sort_children(root, ChildSort::Text));
        assert_eq!(
            map.root.children.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![cap_a, lower_a, b, cap_b]
        );
        assert_eq!(map.find(cap_a).unwrap().children[0].id, child);
        assert!(
            !map.sort_children(root, ChildSort::Text),
            "已排序再排应无变化"
        );

        // 自然数：A1 < A2/A02 < A10，A2 与 A02 数值相等时保持原顺序
        let mut map = MindMap::with_root_text("根");
        let root = map.root.id;
        let a10 = map.add_child(root, "A10", None).unwrap();
        let a2 = map.add_child(root, "A2", None).unwrap();
        let a02 = map.add_child(root, "A02", None).unwrap();
        let a1 = map.add_child(root, "A1", None).unwrap();
        assert!(map.sort_children(root, ChildSort::Natural));
        assert_eq!(
            map.root.children.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![a1, a2, a02, a10]
        );

        // 日期：支持 ISO 与中文日期，同日保持原顺序，缺日期排末尾
        let mut map = MindMap::with_root_text("根");
        let root = map.root.id;
        let may2 = map.add_child(root, "项目 2024-05-02", None).unwrap();
        let missing = map.add_child(root, "无日期", None).unwrap();
        let apr30 = map.add_child(root, "会议 2024年4月30日", None).unwrap();
        let may1 = map.add_child(root, "2024/05/01 里程碑", None).unwrap();
        let may2b = map.add_child(root, "截止 2024.05.02", None).unwrap();
        assert!(map.sort_children(root, ChildSort::Date));
        assert_eq!(
            map.root.children.iter().map(|n| n.id).collect::<Vec<_>>(),
            vec![apr30, may1, may2, may2b, missing]
        );
        assert!(
            !map.sort_children(root, ChildSort::Date),
            "日期已排序无变化"
        );
    }

    fn collect_subtree_ids(node: &Node, out: &mut Vec<NodeId>) {
        out.push(node.id);
        for child in &node.children {
            collect_subtree_ids(child, out);
        }
    }

    /// T78：树结构不变量：ID 唯一、父子关系与索引一致、find 命中同一节点、节点计数一致。
    fn assert_tree_invariants(map: &MindMap) {
        fn walk(
            map: &MindMap,
            node: &Node,
            parent: Option<NodeId>,
            seen: &mut std::collections::HashSet<NodeId>,
            count: &mut usize,
        ) {
            assert!(seen.insert(node.id), "重复节点 ID：{}", node.id);
            *count += 1;
            assert_eq!(map.parent_of(node.id), parent, "父节点关系不一致");
            assert!(
                std::ptr::eq(map.find(node.id).expect("find 应命中"), node),
                "同 ID 节点不是同一对象"
            );
            for (index, child) in node.children.iter().enumerate() {
                assert_eq!(map.index_of(node.id, child.id), Some(index));
                walk(map, child, Some(node.id), seen, count);
            }
        }
        assert_eq!(map.root.id, 1);
        assert_eq!(map.parent_of(map.root.id), None);
        let mut seen = std::collections::HashSet::new();
        let mut count = 0;
        walk(map, &map.root, None, &mut seen, &mut count);
        assert_eq!(count, map.total_nodes());
        assert_eq!(seen.len(), count);
    }

    fn outline_texts(map: &MindMap) -> Vec<String> {
        fn walk(node: &Node, depth: usize, out: &mut Vec<String>) {
            out.push(format!("{depth}:{}", node.text));
            for child in &node.children {
                walk(child, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        walk(&map.root, 0, &mut out);
        out
    }

    /// T78：固定种子的随机操作序列后，树不变量与两次写回解析结果保持一致。
    #[test]
    fn t78_树操作不变量与往返稳定() {
        let mut map = MindMap::with_root_text("根");
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for step in 0..180 {
            let mut ids = Vec::new();
            collect_subtree_ids(&map.root, &mut ids);
            assert!(!ids.is_empty());
            let root = map.root.id;
            let r = next();
            let id = ids[(r as usize) % ids.len()];
            let pick = |value: u64, ids: &[NodeId]| ids[(value as usize) % ids.len()];
            match (step + (r as usize % 8)) % 12 {
                0 if map.total_nodes() < 160 => {
                    let _ = map.add_child(id, format!("新{step}"), None);
                }
                1 if map.total_nodes() < 160 => {
                    let _ = map.add_sibling(id, format!("兄弟{step}"), step % 2 == 0);
                }
                2 => {
                    if map.can_insert_parent(id) {
                        let _ = map.insert_parent(id, format!("父{step}"));
                    }
                }
                3 => {
                    if map.can_promote(id) {
                        let _ = map.promote_node(id);
                    }
                }
                4 => {
                    if map.can_demote(id) {
                        let _ = map.demote_node(id);
                    }
                }
                5 => {
                    let _ = map.move_sibling(id, if step % 2 == 0 { 1 } else { -1 });
                }
                6 if id != root => {
                    let target = pick(next(), &ids);
                    let len = map.find(target).map(|n| n.children.len()).unwrap_or(0);
                    let index = (next() as usize) % (len + 1);
                    let _ = map.move_node(id, target, index);
                }
                7 if id != root => {
                    let _ = map.remove_node(id);
                }
                8 if id != root => {
                    let _ = map.remove_node_keep_children(id);
                }
                9 => {
                    let mode = [ChildSort::Text, ChildSort::Natural, ChildSort::Date][step % 3];
                    let _ = map.sort_children(id, mode);
                }
                10 if map.total_nodes() < 140 => {
                    let parent = pick(next(), &ids);
                    if let Some(subtree) = map.find(id).cloned() {
                        let _ = map.insert_subtree(parent, subtree, Some(next() as usize));
                    }
                }
                11 if id != root => {
                    let _ = map.remove_node(id);
                }
                _ => {
                    let _ = map.expand_ancestors(id);
                }
            }
            assert_tree_invariants(&map);
            let xml = crate::mm::to_xml(&map).expect("序列化应成功");
            let again = crate::mm::parse(xml.as_bytes()).expect("序列化结果应可解析");
            assert_eq!(
                outline_texts(&again),
                outline_texts(&map),
                "步骤 {step} 写回后文字或层级变化"
            );
            assert!(
                again.save_risks().is_empty(),
                "步骤 {step} 产生保存风险：{:?}",
                again.save_risks()
            );
            let xml2 = crate::mm::to_xml(&again).expect("二次序列化应成功");
            let again2 = crate::mm::parse(xml2.as_bytes()).expect("二次结果应可解析");
            assert_eq!(outline_texts(&again2), outline_texts(&map));
        }
        assert_tree_invariants(&map);
    }

    /// T22：模型级高级查找——默认兼容、分支范围含折叠隐藏后代、无效分支回退整图。
    #[test]
    fn t22_模型高级查找_默认兼容与分支隐藏后代() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "Alpha 分支", None).unwrap();
        let a1 = map.add_child(a, "隐藏 alpha 后代", None).unwrap();
        let a2 = map.add_child(a1, "更深 alpha", None).unwrap();
        let b = map.add_child(1, "beta", None).unwrap();
        // 折叠 A：A1/A2 不可见，但分支范围仍应包含它们
        map.find_mut(a).unwrap().folded = true;

        let defaults = map
            .search_advanced("alpha", SearchOptions::default(), None)
            .unwrap();
        assert_eq!(defaults.matches, vec![a, a1, a2]);
        assert_eq!(defaults.occurrences, 3);
        assert_eq!(
            defaults.matches,
            map.search_in_scope("alpha", SearchScope::Both),
            "默认高级查找应与 T06 默认搜索一致"
        );
        // 当前分支：仅 A 子树（含折叠隐藏后代）
        let branch = map
            .search_advanced("alpha", SearchOptions::default(), Some(a))
            .unwrap();
        assert_eq!(branch.matches, vec![a, a1, a2]);
        assert_eq!(branch.occurrences, 3);
        let branch_b = map
            .search_advanced("alpha", SearchOptions::default(), Some(b))
            .unwrap();
        assert!(branch_b.matches.is_empty());
        // 无效分支根回退整图（根）
        let fallback = map
            .search_advanced("alpha", SearchOptions::default(), Some(999_999))
            .unwrap();
        assert_eq!(fallback.matches, vec![a, a1, a2]);
        // 祖先列表（根在前、不含自身）
        assert_eq!(map.ancestor_ids(a2), vec![1, a, a1]);
        assert_eq!(map.ancestor_ids(1), Vec::<NodeId>::new());
        assert!(map.ancestor_ids(999_999).is_empty());
    }

    /// T22：区分大小写、正则、非法表达式与空查询。
    #[test]
    fn t22_模型大小写正则与错误提示() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "Alpha alpha ALPHA", None).unwrap();
        map.find_mut(a).unwrap().note = Some("note Alpha".into());
        let _b = map.add_child(1, "beta 42", None).unwrap();
        let c = map.add_child(1, "报告2024", None).unwrap();

        // 区分大小写字面量：标题小写 alpha 1 处 + 备注小写 alpha 0 处
        let cs = map
            .search_advanced(
                "alpha",
                SearchOptions {
                    scope: SearchScope::Both,
                    case_sensitive: true,
                    regex: false,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(cs.matches, vec![a]);
        assert_eq!(cs.occurrences, 1);
        // 不区分大小写：标题 3 处 + 备注 1 处
        let ci = map
            .search_advanced("alpha", SearchOptions::default(), None)
            .unwrap();
        assert_eq!(ci.matches, vec![a]);
        assert_eq!(ci.occurrences, 4);
        // 正则：默认不区分大小写，因此 “alpha” 命中标题 3 处 + 备注 1 处
        let re_ci = map
            .search_advanced(
                "alpha",
                SearchOptions {
                    regex: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(re_ci.matches, vec![a]);
        assert_eq!(re_ci.occurrences, 4);
        // 正则 + 区分大小写
        let re_cs = map
            .search_advanced(
                "alpha",
                SearchOptions {
                    regex: true,
                    case_sensitive: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(re_cs.matches, vec![a]);
        assert_eq!(re_cs.occurrences, 1);
        // 数字/锚点正则
        let re_digits = map
            .search_advanced(
                r"^报告\d+$",
                SearchOptions {
                    regex: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(re_digits.matches, vec![c]);
        assert_eq!(re_digits.occurrences, 1);
        // 非法正则：返回中文错误，不 panic、不修改地图
        let before = crate::mm::to_xml(&map).unwrap();
        let err = map
            .search_advanced(
                "(",
                SearchOptions {
                    regex: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap_err();
        assert!(err.contains("正则表达式无效"), "{err}");
        assert_eq!(crate::mm::to_xml(&map).unwrap(), before);
        // 空查询不报错、不匹配（即使是正则模式）
        let empty = map
            .search_advanced(
                "   ",
                SearchOptions {
                    regex: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert!(empty.matches.is_empty());
        assert_eq!(empty.occurrences, 0);
    }

    /// T22：结果标签包含标题与祖先路径，仅备注命中带标记，同名节点可区分。
    #[test]
    fn t22_模型结果标签与仅备注命中() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "A", None).unwrap();
        let a1 = map.add_child(a, "同名", None).unwrap();
        map.find_mut(a1).unwrap().note = Some("含关键词 KEY".into());
        let b = map.add_child(1, "B", None).unwrap();
        let b1 = map.add_child(b, "同名", None).unwrap();

        let res = map
            .search_advanced("key", SearchOptions::default(), None)
            .unwrap();
        assert_eq!(res.matches, vec![a1]);
        assert_eq!(res.note_only, vec![true]);
        assert!(res.labels[0].starts_with("〔备注〕"), "{}", res.labels[0]);
        assert!(res.labels[0].contains("同名"), "{}", res.labels[0]);
        assert!(res.labels[0].contains("根 › A"), "{}", res.labels[0]);

        let res2 = map
            .search_advanced("同名", SearchOptions::default(), None)
            .unwrap();
        assert_eq!(res2.matches, vec![a1, b1]);
        assert_eq!(res2.note_only, vec![false, false]);
        assert!(res2.labels[0].contains("根 › A"), "{}", res2.labels[0]);
        assert!(res2.labels[1].contains("根 › B"), "{}", res2.labels[1]);
        assert_ne!(
            res2.labels[0], res2.labels[1],
            "同名节点应能通过祖先路径区分"
        );
    }

    /// T72：模型级拼音检索——全拼/首字母、标题与备注、可选开关、匹配不改原文。
    #[test]
    fn t72_模型拼音检索全拼首字母不改原文() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "项目管理", None).unwrap();
        let b = map.add_child(1, "FreeMind 项目管理", None).unwrap();
        let c = map.add_child(1, "会议纪要", None).unwrap();
        map.find_mut(c).unwrap().note = Some("项目里程碑与风险".into());
        let before = crate::mm::to_xml(&map).unwrap();

        let pinyin_opts = |scope: SearchScope| SearchOptions {
            scope,
            pinyin: true,
            ..Default::default()
        };
        // 首字母 xmgl：标题命中“项目管理”“FreeMind 项目管理”
        let title_hits = map
            .search_advanced("xmgl", pinyin_opts(SearchScope::Title), None)
            .unwrap();
        assert_eq!(title_hits.matches, vec![a, b]);
        assert_eq!(title_hits.occurrences, 2);
        // 全拼 xiangmu：同样命中标题，且不区分大小写
        let full = map
            .search_advanced("XIANGMU", pinyin_opts(SearchScope::Title), None)
            .unwrap();
        assert_eq!(full.matches, vec![a, b]);
        // 备注中的拼音也可命中；范围仅备注时只返回备注节点且标注仅备注
        let note_only = map
            .search_advanced("xmlc", pinyin_opts(SearchScope::Note), None)
            .unwrap();
        assert_eq!(note_only.matches, vec![c]);
        assert_eq!(note_only.note_only, vec![true]);
        assert!(note_only.labels[0].starts_with("〔备注〕"));
        // 默认关闭拼音：xmgl 不命中任何中文节点
        let off = map
            .search_advanced("xmgl", SearchOptions::default(), None)
            .unwrap();
        assert!(off.matches.is_empty());
        // 正则模式不做拼音转写（避免改变正则语义）
        let regex_off = map
            .search_advanced(
                "xmgl",
                SearchOptions {
                    regex: true,
                    pinyin: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert!(regex_off.matches.is_empty());
        // 单字母查询不触发拼音匹配，避免噪声
        let single = map
            .search_advanced("x", pinyin_opts(SearchScope::Both), None)
            .unwrap();
        assert!(single.matches.is_empty());
        // 匹配不修改原文（节点文字、备注与序列化结果保持一致）
        assert_eq!(map.find(a).unwrap().text, "项目管理");
        assert_eq!(
            map.find(c).unwrap().note.as_deref(),
            Some("项目里程碑与风险")
        );
        assert_eq!(crate::mm::to_xml(&map).unwrap(), before);
        // 与分支范围兼容：仅 c 分支
        let branch = map
            .search_advanced("xmgl", pinyin_opts(SearchScope::Title), Some(b))
            .unwrap();
        assert_eq!(branch.matches, vec![b]);
    }

    /// T72：可选简繁匹配（两侧统一转简体比较）；默认行为不变，原文不改。
    #[test]
    fn t72_模型可选简繁匹配不改原文() {
        let mut map = MindMap::with_root_text("根");
        let a = map.add_child(1, "项目管理", None).unwrap();
        let b = map.add_child(1, "項目管理", None).unwrap();
        let c = map.add_child(1, "這是繁體文檔", None).unwrap();
        let before = crate::mm::to_xml(&map).unwrap();

        // 默认不启用简繁：查询“項目”只命中原文含“項目”的节点
        let plain = map
            .search_advanced("項目", SearchOptions::default(), None)
            .unwrap();
        assert_eq!(plain.matches, vec![b]);
        // 开启简繁：查询“項目”同时命中简体“项目管理”与繁体“項目管理”
        let trad_opts = SearchOptions {
            traditional: true,
            ..Default::default()
        };
        let both = map.search_advanced("項目", trad_opts, None).unwrap();
        assert_eq!(both.matches, vec![a, b]);
        assert_eq!(both.occurrences, 2);
        // 反向：简体查询命中繁体节点；且只替换比较串，不写回原文
        let simplified_query = map.search_advanced("这是繁体", trad_opts, None).unwrap();
        assert_eq!(simplified_query.matches, vec![c]);
        assert_eq!(map.find(b).unwrap().text, "項目管理");
        assert_eq!(map.find(c).unwrap().text, "這是繁體文檔");
        assert_eq!(crate::mm::to_xml(&map).unwrap(), before);
        // 简繁 + 正则：统一简体后按正则匹配
        let regex = map
            .search_advanced(
                "^項目\\d+$",
                SearchOptions {
                    traditional: true,
                    regex: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert!(regex.matches.is_empty());
        let d = map.add_child(1, "項目2", None).unwrap();
        let regex_hit = map
            .search_advanced(
                "^項目\\d+$",
                SearchOptions {
                    traditional: true,
                    regex: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(regex_hit.matches, vec![d]);
    }

    /// T72：结果自然排序（数字段按数值、拼音序），默认保持文档顺序且同键稳定。
    #[test]
    fn t72_模型结果自然排序与文档顺序兼容() {
        let mut map = MindMap::with_root_text("根");
        let ten = map.add_child(1, "项目10", None).unwrap();
        let two = map.add_child(1, "项目2", None).unwrap();
        let one = map.add_child(1, "项目1", None).unwrap();
        let ten_a = map.add_child(1, "Alpha 10", None).unwrap();
        let two_a = map.add_child(1, "alpha 2", None).unwrap();

        // 默认文档顺序（T22 兼容）
        let doc_order = map
            .search_advanced(
                "项目",
                SearchOptions {
                    pinyin: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(doc_order.matches, vec![ten, two, one]);
        // 自然排序：项目1 < 项目2 < 项目10
        let sorted = map
            .search_advanced(
                "项目",
                SearchOptions {
                    pinyin: true,
                    natural_sort: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(sorted.matches, vec![one, two, ten]);
        assert_eq!(sorted.occurrences, 3);
        assert_eq!(sorted.labels.len(), 3);
        assert!(sorted.labels[0].contains("项目1"));
        // 英文大小写与数字段同样自然排序
        let sorted_ascii = map
            .search_advanced(
                "alpha",
                SearchOptions {
                    natural_sort: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(sorted_ascii.matches, vec![two_a, ten_a]);
        // 相同标题保持文档顺序（稳定排序）
        let mut stable = MindMap::with_root_text("根");
        let s1 = stable.add_child(1, "同名2", None).unwrap();
        let s2 = stable.add_child(1, "同名1", None).unwrap();
        let s3 = stable.add_child(1, "同名2", None).unwrap();
        let sorted_stable = stable
            .search_advanced(
                "同名",
                SearchOptions {
                    natural_sort: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(sorted_stable.matches, vec![s2, s1, s3]);
    }

    /// T40：属性键值增删改、顺序与重名策略（覆盖/追加）。
    #[test]
    fn t40_模型属性顺序与重名策略() {
        let mut node = Node::new(1, "节点");
        // 覆盖模式下首次添加
        assert!(node.set_attribute("优先级", "高", AttributeDuplicatePolicy::Overwrite));
        assert!(node.set_attribute("状态", "进行中", AttributeDuplicatePolicy::Overwrite));
        assert!(node.set_attribute("标签", "x", AttributeDuplicatePolicy::Append));
        // 已存在且值相同：不发生变化
        assert!(!node.set_attribute("优先级", "高", AttributeDuplicatePolicy::Overwrite));
        // 覆盖：保留首处位置，更新值
        assert!(node.set_attribute("优先级", "低", AttributeDuplicatePolicy::Overwrite));
        assert_eq!(
            node.attributes,
            vec![
                ("优先级".to_string(), "低".to_string()),
                ("状态".to_string(), "进行中".to_string()),
                ("标签".to_string(), "x".to_string()),
            ]
        );
        // 追加：允许重名
        assert!(node.set_attribute("标签", "y", AttributeDuplicatePolicy::Append));
        assert_eq!(node.attribute_values("标签"), vec!["x", "y"]);
        // 覆盖：合并重复项并保留首个位置
        assert!(node.set_attribute("标签", "z", AttributeDuplicatePolicy::Overwrite));
        assert_eq!(
            node.attributes,
            vec![
                ("优先级".to_string(), "低".to_string()),
                ("状态".to_string(), "进行中".to_string()),
                ("标签".to_string(), "z".to_string()),
            ]
        );
        // 行内编辑不合并其它同名项
        node.attributes
            .push(("标签".to_string(), "另一个".to_string()));
        assert!(node.update_attribute_at(2, "标签", "改"));
        assert_eq!(node.attribute_values("标签"), vec!["改", "另一个"]);
        assert!(
            !node.update_attribute_at(2, "标签", "改"),
            "无变化应返回 false"
        );
        assert!(!node.update_attribute_at(99, "x", "y"));
        // 顺序调整与删除
        assert!(node.move_attribute(2, -1));
        assert_eq!(node.attributes[1].0, "标签");
        assert_eq!(node.attributes[2].0, "状态");
        assert!(!node.move_attribute(0, -1));
        assert!(!node.move_attribute(0, 0));
        assert!(!node.move_attribute(99, 1));
        assert!(node.remove_attribute_at(1));
        assert_eq!(node.attribute_values("标签"), vec!["另一个"]);
        assert!(!node.remove_attribute_at(99));
        assert_eq!(node.remove_attributes_by_key("标签"), 1);
        assert!(node.attribute_values("标签").is_empty());
        assert_eq!(node.remove_attributes_by_key("不存在"), 0);
    }

    /// T41：时间戳解析（毫秒/旧秒级/非法）、节点自身内容比较与时间字段。
    #[test]
    fn t41_模型时间戳解析与自身内容比较() {
        // 毫秒级与旧秒级都归一化为 UTC 毫秒
        assert_eq!(
            parse_node_timestamp("1700000000000"),
            Some(1_700_000_000_000)
        );
        assert_eq!(parse_node_timestamp("1700000000"), Some(1_700_000_000_000));
        assert_eq!(
            parse_node_timestamp(" 1700000000123 "),
            Some(1_700_000_000_123)
        );
        assert_eq!(parse_node_timestamp(""), None);
        assert_eq!(parse_node_timestamp("abc"), None);
        assert_eq!(parse_node_timestamp("0"), None);
        assert_eq!(parse_node_timestamp("-5"), None);

        let mut node = Node::new(1, "A");
        node.created = Some("1700000000".into());
        node.modified = Some("1700000001000".into());
        assert_eq!(node.created_millis(), Some(1_700_000_000_000));
        assert_eq!(node.modified_millis(), Some(1_700_000_001_000));
        let mut same = node.clone();
        // 折叠、时间戳、运行期 id、文件 ID 不属于“自身内容编辑”
        same.folded = true;
        same.created = Some("1800000000000".into());
        same.modified = Some("1800000001000".into());
        same.id = 99;
        same.file_id = Some("ID_x".into());
        assert!(node.same_own_content(&same));
        // 文本、样式、属性、备注、子节点列表（仅自身内容不含孩子内容）
        let mut changed = same.clone();
        changed.text = "B".into();
        assert!(!node.same_own_content(&changed));
        let mut changed = same.clone();
        changed.background = Some("#ff0000".into());
        assert!(!node.same_own_content(&changed));
        let mut changed = same.clone();
        changed.attributes.push(("k".into(), "v".into()));
        assert!(!node.same_own_content(&changed));
        let mut changed = same.clone();
        changed.note = Some("备注".into());
        assert!(!node.same_own_content(&changed));
        // 子节点的内容/存在与否都不影响节点自身内容比较（T41 不波及父节点）
        let mut with_child = same.clone();
        with_child.children.push(Node::new(5, "子"));
        assert!(node.same_own_content(&with_child));
    }

    /// T23：图标/颜色/时间/属性条件、AND/OR、匹配项及祖先可见与清除还原。
    #[test]
    fn t23_模型过滤条件与and_or() {
        let now = 1_700_000_000_000i64;
        let day = 86_400_000i64;
        let mut map = MindMap::with_root_text("根");
        let root = map.root.id;
        {
            let n = map.find_mut(root).unwrap();
            n.icons.push("idea".into());
            n.color = Some("#FF0000".into());
            n.background = Some("#dbeafe".into());
            n.attributes.push(("优先级".into(), "高".into()));
            n.modified = Some((now - 2 * day).to_string());
        }
        let a = map.add_child(root, "A", None).unwrap();
        {
            let n = map.find_mut(a).unwrap();
            n.icons.push("warning".into());
            n.background = Some("#DBEAFE".into());
            n.modified = Some((now - 10 * day).to_string());
            // 旧文件秒级时间戳
            n.created = Some(((now - 10 * day) / 1000).to_string());
        }
        let a1 = map.add_child(a, "A1", None).unwrap();
        map.find_mut(a1)
            .unwrap()
            .attributes
            .push(("优先级".into(), "低".into()));
        let b = map.add_child(root, "B", None).unwrap();
        {
            let n = map.find_mut(b).unwrap();
            n.icons.push("star".into());
            n.created = Some((now - day).to_string());
            n.modified = Some(now.to_string());
        }

        let ids = |condition: FilterCondition| -> Vec<NodeId> {
            map.filter_matches(&[condition], FilterLogic::And, now)
        };
        // 图标：精确、任意图标、未知图标
        assert_eq!(
            ids(FilterCondition::Icon {
                icon: "idea".into()
            }),
            vec![root]
        );
        assert_eq!(
            ids(FilterCondition::Icon { icon: "*".into() }),
            vec![root, a, b]
        );
        assert_eq!(
            ids(FilterCondition::Icon {
                icon: "warning".into()
            }),
            vec![a]
        );
        assert!(ids(FilterCondition::Icon {
            icon: "missing".into()
        })
        .is_empty());
        // 颜色：不区分大小写；文字色/背景色/任一
        assert_eq!(
            ids(FilterCondition::Color {
                field: FilterColorField::Text,
                hex: "#ff0000".into(),
            }),
            vec![root]
        );
        assert_eq!(
            ids(FilterCondition::Color {
                field: FilterColorField::Background,
                hex: "#dbeafe".into(),
            }),
            vec![root, a]
        );
        assert_eq!(
            ids(FilterCondition::Color {
                field: FilterColorField::Any,
                hex: "#ff0000".into(),
            }),
            vec![root]
        );
        assert!(ids(FilterCondition::Color {
            field: FilterColorField::Background,
            hex: "   ".into(),
        })
        .is_empty());
        // 时间：毫秒/旧秒级均可比较；缺失时间戳不匹配
        assert_eq!(
            ids(FilterCondition::Time {
                field: FilterTimeField::Modified,
                op: FilterTimeOp::WithinDays,
                days: 7,
            }),
            vec![root, b]
        );
        assert_eq!(
            ids(FilterCondition::Time {
                field: FilterTimeField::Modified,
                op: FilterTimeOp::OlderThanDays,
                days: 7,
            }),
            vec![a]
        );
        assert_eq!(
            ids(FilterCondition::Time {
                field: FilterTimeField::Created,
                op: FilterTimeOp::WithinDays,
                days: 7,
            }),
            vec![b]
        );
        assert_eq!(
            ids(FilterCondition::Time {
                field: FilterTimeField::Created,
                op: FilterTimeOp::OlderThanDays,
                days: 7,
            }),
            vec![a]
        );
        // 属性：仅键存在 / 键值精确匹配
        assert_eq!(
            ids(FilterCondition::Attribute {
                key: "优先级".into(),
                value: None,
            }),
            vec![root, a1]
        );
        assert_eq!(
            ids(FilterCondition::Attribute {
                key: "优先级".into(),
                value: Some("高".into()),
            }),
            vec![root]
        );
        assert!(ids(FilterCondition::Attribute {
            key: "优先级".into(),
            value: Some("中".into()),
        })
        .is_empty());
        assert!(ids(FilterCondition::Attribute {
            key: " ".into(),
            value: None,
        })
        .is_empty());

        // AND / OR 组合
        let and = map.filter_matches(
            &[
                FilterCondition::Icon { icon: "*".into() },
                FilterCondition::Attribute {
                    key: "优先级".into(),
                    value: Some("高".into()),
                },
            ],
            FilterLogic::And,
            now,
        );
        assert_eq!(and, vec![root]);
        let or = map.filter_matches(
            &[
                FilterCondition::Icon {
                    icon: "idea".into(),
                },
                FilterCondition::Icon {
                    icon: "star".into(),
                },
            ],
            FilterLogic::Or,
            now,
        );
        assert_eq!(or, vec![root, b]);
        assert!(map.filter_matches(&[], FilterLogic::And, now).is_empty());

        // 显示匹配项及祖先：仅 A1 匹配时根、A、A1 可见，A2/B 隐藏
        let a2 = map.add_child(a, "A2", None).unwrap();
        let visible = map.apply_filter_visibility(&[a1]);
        assert_eq!(visible, 3);
        assert!(!map.find(root).unwrap().filter_hidden);
        assert!(!map.find(a).unwrap().filter_hidden);
        assert!(!map.find(a1).unwrap().filter_hidden);
        assert!(map.find(a2).unwrap().filter_hidden);
        assert!(map.find(b).unwrap().filter_hidden);
        assert_eq!(map.visible_nodes(), 3);
        assert_eq!(map.total_nodes(), 5, "隐藏不改变文档节点总数");

        // 无匹配：只保留根节点可见
        let visible = map.apply_filter_visibility(&[]);
        assert_eq!(visible, 1);
        assert!(!map.find(root).unwrap().filter_hidden);
        assert!(map.find(a).unwrap().filter_hidden);
        assert_eq!(map.visible_nodes(), 1);

        // 清除：全部恢复可见
        assert!(map.clear_filter_visibility());
        assert!(!map.clear_filter_visibility());
        assert_eq!(map.visible_nodes(), map.total_nodes());
        assert!(map.root.children.iter().all(|c| !c.filter_hidden));
    }

    /// T23：过滤条件摘要与预设 JSON 往返/非法输入容错。
    #[test]
    fn t23_模型过滤预设json往返() {
        let preset = FilterPreset::new(
            "我的 \"预设\"\n第二行",
            FilterLogic::Or,
            vec![
                FilterCondition::Icon { icon: "*".into() },
                FilterCondition::Color {
                    field: FilterColorField::Any,
                    hex: "#ff0000".into(),
                },
                FilterCondition::Time {
                    field: FilterTimeField::Created,
                    op: FilterTimeOp::OlderThanDays,
                    days: 30,
                },
                FilterCondition::Attribute {
                    key: "优先级".into(),
                    value: Some("高".into()),
                },
                FilterCondition::Attribute {
                    key: "标签".into(),
                    value: None,
                },
            ],
        );
        let json = preset.to_json();
        assert!(!json.contains('\n'), "预设必须为单行 JSON");
        assert_eq!(FilterPreset::from_json(&json), Some(preset.clone()));
        assert_eq!(FilterPreset::from_json("not json"), None);
        assert_eq!(
            FilterPreset::from_json(r#"{"name":"x","logic":"xor","conditions":[]}"#),
            None
        );
        assert_eq!(
            FilterPreset::from_json(r#"{"name":"x","logic":"and","conditions":[{"kind":"icon"}]}"#),
            None
        );
        assert_eq!(
            FilterPreset::from_json(r#"{"name":"x","logic":"and"}"#),
            None
        );
        let empty = FilterPreset::new("空条件", FilterLogic::And, Vec::new());
        assert_eq!(FilterPreset::from_json(&empty.to_json()), Some(empty));
        // 摘要与类型标签
        assert_eq!(
            FilterCondition::Icon { icon: "*".into() }.summary(),
            "含任意图标"
        );
        assert!(FilterCondition::Time {
            field: FilterTimeField::Modified,
            op: FilterTimeOp::WithinDays,
            days: 7,
        }
        .summary()
        .contains('7'));
        assert_eq!(
            FilterCondition::Attribute {
                key: "k".into(),
                value: None,
            }
            .kind_label(),
            "属性"
        );
    }
}
