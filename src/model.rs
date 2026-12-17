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
            ChildSort::Text => crate::i18n::trc("文字"),
            ChildSort::Natural => crate::i18n::trc("自然数"),
            ChildSort::Date => crate::i18n::trc("日期"),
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
            SearchRange::WholeMap => crate::i18n::trc("整图"),
            SearchRange::Branch => crate::i18n::trc("当前分支"),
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
                        .unwrap_or_else(|| crate::i18n::trc("语法错误").to_string());
                    crate::ui_fmt!("正则表达式无效：{summary}（请检查括号、转义与字符类）")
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
        label.push_str(crate::i18n::trc("〔备注〕"));
    }
    let title = clean(title);
    if title.is_empty() {
        label.push_str(crate::i18n::trc("（无标题）"));
    } else {
        label.push_str(&clamp_chars(&title, 32));
    }
    if !ancestors.is_empty() {
        let mut path: Vec<String> = Vec::with_capacity(ancestors.len());
        for ancestor in ancestors {
            let text = clean(ancestor);
            path.push(if text.is_empty() {
                crate::i18n::trc("（无标题）").to_string()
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

/// 解析 FreeMind 箭头的倾斜/控制点属性（`STARTINCLINATION` / `ENDINCLINATION`）。
///
/// 原版格式为 `"x;y;"`（两个浮点数，分号分隔）；也接受缺少末尾分号的写法。
/// 非法或非有限数返回 `None`，调用方应保留原属性文本而不覆盖（T39/T05）。
pub fn parse_inclination(raw: &str) -> Option<(f32, f32)> {
    let mut parts = raw.split(';');
    let x = parts.next()?.trim().parse::<f32>().ok()?;
    let y = parts.next()?.trim().parse::<f32>().ok()?;
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    Some((x, y))
}

/// 把倾斜/控制点格式化为 FreeMind 使用的 `"x;y;"` 文本（T39）。
#[allow(dead_code)] // T39 测试与界面辅助：写回规范格式
pub fn format_inclination(point: (f32, f32)) -> String {
    fn fmt_num(v: f32) -> String {
        if v.abs() < 1_000_000_000.0 && (v - v.round()).abs() < 1e-4 {
            format!("{}", v.round() as i64)
        } else {
            let s = format!("{v:.3}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        }
    }
    format!("{};{};", fmt_num(point.0), fmt_num(point.1))
}

/// 箭头方向预设（T39）：用起止两端是否显示箭头来表达方向。
///
/// FreeMind 1.0 的 `STARTARROW` / `ENDARROW` 常用 `None` 与 `Default`；
/// 判定时对大小写不敏感，缺失起点箭头按 `None`、缺失终点箭头按 `Default` 处理，
/// 以保持旧文件（只写一个端点）的默认外观不变。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowDirection {
    /// 正向：只在目标端显示箭头
    Forward,
    /// 反向：只在起点端显示箭头
    Backward,
    /// 双向：两端都显示箭头
    Both,
    /// 无箭头：两端都不显示
    None,
}

impl ArrowDirection {
    /// 该方向对应的 `STARTARROW` 属性值。
    pub fn start_arrow(self) -> &'static str {
        match self {
            ArrowDirection::Forward | ArrowDirection::None => "None",
            ArrowDirection::Backward | ArrowDirection::Both => "Default",
        }
    }

    /// 该方向对应的 `ENDARROW` 属性值。
    pub fn end_arrow(self) -> &'static str {
        match self {
            ArrowDirection::Forward | ArrowDirection::Both => "Default",
            ArrowDirection::Backward | ArrowDirection::None => "None",
        }
    }

    /// 界面显示标签。
    pub fn label(self) -> &'static str {
        match self {
            ArrowDirection::Forward => crate::i18n::trc("正向（指向目标）"),
            ArrowDirection::Backward => crate::i18n::trc("反向（指向起点）"),
            ArrowDirection::Both => crate::i18n::trc("双向"),
            ArrowDirection::None => crate::i18n::trc("无箭头"),
        }
    }

    /// 全部方向预设（界面按此顺序展示）。
    pub fn all() -> [ArrowDirection; 4] {
        [
            ArrowDirection::Forward,
            ArrowDirection::Backward,
            ArrowDirection::Both,
            ArrowDirection::None,
        ]
    }

    /// 从现有箭头识别方向；自定义/未知的箭头类型返回 `None`（界面仍允许手工编辑）。
    pub fn from_link(link: &ArrowLink) -> Option<ArrowDirection> {
        // 仅识别 FreeMind 的 None/Default 组合；缺失起点按 None、缺失终点按 Default，
        // 其它自定义类型（如 Diamond/Forward）交回界面按原文编辑，不强行归类。
        fn kind(v: Option<&str>, default: &str) -> Option<&'static str> {
            let t = v
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(default);
            if t.eq_ignore_ascii_case("none") {
                Some("none")
            } else if t.eq_ignore_ascii_case("default") {
                Some("default")
            } else {
                None
            }
        }
        let start = kind(link.start_arrow.as_deref(), "None")?;
        let end = kind(link.end_arrow.as_deref(), "Default")?;
        match (start, end) {
            ("none", "default") => Some(ArrowDirection::Forward),
            ("default", "none") => Some(ArrowDirection::Backward),
            ("default", "default") => Some(ArrowDirection::Both),
            ("none", "none") => Some(ArrowDirection::None),
            _ => None,
        }
    }
}

impl ArrowLink {
    /// 读取不认识的 arrowlink 扩展属性（大小写不敏感；如 `ID`、`SHAPE`、倾斜控制点）。
    pub fn extra_value(&self, key: &str) -> Option<&str> {
        self.extra_attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    /// 设置或移除一个 arrowlink 扩展属性，保留其它未知属性的内容与顺序（T05/T39）。
    ///
    /// - `Some(v)`：已有同名属性时只更新值（保留原始键名大小写），否则追加到末尾；
    /// - `None`：删除全部同名属性；
    ///
    /// 返回是否实际发生变化。
    pub fn set_extra_value(&mut self, key: &str, value: Option<&str>) -> bool {
        match value {
            Some(v) => {
                if let Some((_, old)) = self
                    .extra_attrs
                    .iter_mut()
                    .find(|(k, _)| k.eq_ignore_ascii_case(key))
                {
                    if old == v {
                        return false;
                    }
                    *old = v.to_string();
                    true
                } else {
                    self.extra_attrs.push((key.to_string(), v.to_string()));
                    true
                }
            }
            None => {
                let before = self.extra_attrs.len();
                self.extra_attrs
                    .retain(|(k, _)| !k.eq_ignore_ascii_case(key));
                self.extra_attrs.len() != before
            }
        }
    }

    /// 起点倾斜/控制点（`STARTINCLINATION`）；缺失或格式不合法返回 `None`。
    pub fn start_inclination(&self) -> Option<(f32, f32)> {
        self.extra_value("STARTINCLINATION")
            .and_then(parse_inclination)
    }

    /// 终点倾斜/控制点（`ENDINCLINATION`）；缺失或格式不合法返回 `None`。
    pub fn end_inclination(&self) -> Option<(f32, f32)> {
        self.extra_value("ENDINCLINATION")
            .and_then(parse_inclination)
    }

    /// 箭头连线形状（`SHAPE` 扩展属性；未设置返回 `None`，默认曲线）。
    pub fn shape(&self) -> Option<&str> {
        self.extra_value("SHAPE").filter(|s| !s.trim().is_empty())
    }

    /// 起点端是否绘制箭头：缺失按不显示；显式 `None`/空串不显示，其它值显示。
    pub fn start_arrow_visible(&self) -> bool {
        match self.start_arrow.as_deref() {
            None => false,
            Some(s) => {
                let t = s.trim();
                !t.is_empty() && !t.eq_ignore_ascii_case("none")
            }
        }
    }

    /// 终点端是否绘制箭头：缺失按显示（FreeMind 默认终点箭头）；显式 `None` 不显示。
    pub fn end_arrow_visible(&self) -> bool {
        match self.end_arrow.as_deref() {
            None => true,
            Some(s) => {
                let t = s.trim();
                !t.is_empty() && !t.eq_ignore_ascii_case("none")
            }
        }
    }
}

/// 箭头编辑表单（T39）：只包含可编辑字段；`DESTINATION`、运行期目标与未知扩展属性
/// 由 [`ArrowLinkEdit::apply`] 原样保留，避免编辑时丢失 T05 兼容数据。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArrowLinkEdit {
    /// `STARTARROW`；`None` 表示移除该属性。
    pub start_arrow: Option<String>,
    /// `ENDARROW`；`None` 表示移除该属性。
    pub end_arrow: Option<String>,
    /// `COLOR`；`None` 表示恢复默认颜色。
    pub color: Option<String>,
    /// `SHAPE` 扩展属性；`None` 表示移除（恢复默认曲线）。
    pub shape: Option<String>,
    /// `STARTINCLINATION` 原文；`None` 表示移除（调用方先校验格式）。
    pub start_inclination: Option<String>,
    /// `ENDINCLINATION` 原文；`None` 表示移除（调用方先校验格式）。
    pub end_inclination: Option<String>,
}

impl ArrowLinkEdit {
    /// 把表单应用到现有箭头；返回是否发生变化。
    ///
    /// 只改可编辑字段与对应的已知扩展属性；`destination`、`target` 以及其余未知属性
    /// （如 FreeMind 的箭头 `ID`）保持不变（T05/T39）。
    pub fn apply(&self, arrow: &mut ArrowLink) -> bool {
        let mut changed = false;
        if arrow.start_arrow != self.start_arrow {
            arrow.start_arrow = self.start_arrow.clone();
            changed = true;
        }
        if arrow.end_arrow != self.end_arrow {
            arrow.end_arrow = self.end_arrow.clone();
            changed = true;
        }
        if arrow.color != self.color {
            arrow.color = self.color.clone();
            changed = true;
        }
        if arrow.set_extra_value("SHAPE", self.shape.as_deref()) {
            changed = true;
        }
        if arrow.set_extra_value("STARTINCLINATION", self.start_inclination.as_deref()) {
            changed = true;
        }
        if arrow.set_extra_value("ENDINCLINATION", self.end_inclination.as_deref()) {
            changed = true;
        }
        changed
    }
}

/// 箭头连线几何点（T39）：`cubic=false` 表示直线 `p0→p3`，否则为三次贝塞尔
/// `p0,c1,c2,p3`。画布与 SVG/位图导出共用同一套计算，保证箭头外观一致。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArrowCurvePoints {
    pub p0: (f32, f32),
    pub c1: (f32, f32),
    pub c2: (f32, f32),
    pub p3: (f32, f32),
    pub cubic: bool,
}

/// 计算箭头曲线控制点（T39；画布与导出共用）。
///
/// - `LINE`：直线（忽略倾斜控制点）；
/// - `FLOW`：水平流动三次曲线；
/// - 其它/缺省（`CUBIC_CURVE`）：默认弯曲弧度，存在 `STARTINCLINATION` /
///   `ENDINCLINATION` 时对应控制点取“端点 + 倾斜向量 × zoom”。
pub fn arrow_curve_points(
    link: &ArrowLink,
    p0: (f32, f32),
    p3: (f32, f32),
    zoom: f32,
) -> ArrowCurvePoints {
    let shape = link
        .shape()
        .unwrap_or("CUBIC_CURVE")
        .trim()
        .to_ascii_uppercase();
    match shape.as_str() {
        "LINE" => ArrowCurvePoints {
            p0,
            c1: p0,
            c2: p3,
            p3,
            cubic: false,
        },
        "FLOW" => {
            let dx = p3.0 - p0.0;
            ArrowCurvePoints {
                p0,
                c1: (p0.0 + dx * 0.45, p0.1),
                c2: (p3.0 - dx * 0.45, p3.1),
                p3,
                cubic: true,
            }
        }
        _ => {
            let dx = p3.0 - p0.0;
            let dy = p3.1 - p0.1;
            let len = (dx * dx + dy * dy).sqrt().max(1.0);
            let bend = (len * 0.18).clamp(24.0 * zoom, 90.0 * zoom);
            let ctrl = (
                (p0.0 + p3.0) * 0.5 - (dy / len) * bend,
                (p0.1 + p3.1) * 0.5 + (dx / len) * bend,
            );
            // 二次贝塞尔控制点转换为等价三次贝塞尔控制点。
            let mut c1 = (
                p0.0 + (ctrl.0 - p0.0) * (2.0 / 3.0),
                p0.1 + (ctrl.1 - p0.1) * (2.0 / 3.0),
            );
            let mut c2 = (
                p3.0 + (ctrl.0 - p3.0) * (2.0 / 3.0),
                p3.1 + (ctrl.1 - p3.1) * (2.0 / 3.0),
            );
            if let Some((x, y)) = link.start_inclination() {
                c1 = (p0.0 + x * zoom, p0.1 + y * zoom);
            }
            if let Some((x, y)) = link.end_inclination() {
                c2 = (p3.0 + x * zoom, p3.1 + y * zoom);
            }
            ArrowCurvePoints {
                p0,
                c1,
                c2,
                p3,
                cubic: true,
            }
        }
    }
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

/// 节点属性表列布局（FreeMind `<attribute_layout NAME_WIDTH="" VALUE_WIDTH=""/>`）。
///
/// 默认两列各 75 像素（与 FreeMind `AttributeTableLayoutModel.DEFAULT_COLUMN_WIDTH` 一致）。
/// 未识别的属性/子元素原样保留，避免改写旧文件时丢失扩展信息。
#[derive(Clone, Debug, PartialEq)]
pub struct AttributeLayout {
    /// 属性名列宽（像素）
    pub name_width: i32,
    /// 属性值列宽（像素）
    pub value_width: i32,
    /// `<attribute_layout>` 上的未知属性
    pub extra_attrs: Vec<(String, String)>,
    /// `<attribute_layout>` 内的未知子元素原文
    pub extra_xml: Vec<String>,
}

impl Default for AttributeLayout {
    fn default() -> Self {
        Self {
            name_width: Self::DEFAULT_COLUMN_WIDTH,
            value_width: Self::DEFAULT_COLUMN_WIDTH,
            extra_attrs: Vec::new(),
            extra_xml: Vec::new(),
        }
    }
}

impl AttributeLayout {
    /// FreeMind 默认列宽。
    pub const DEFAULT_COLUMN_WIDTH: i32 = 75;

    /// 是否与默认布局完全一致（默认布局按 FreeMind 习惯不写出元素）。
    pub fn is_default(&self) -> bool {
        self.name_width == Self::DEFAULT_COLUMN_WIDTH
            && self.value_width == Self::DEFAULT_COLUMN_WIDTH
            && self.extra_attrs.is_empty()
            && self.extra_xml.is_empty()
    }
}

/// 属性注册表中的单个属性名条目（FreeMind `<attribute_name>`）。
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AttributeRegistryEntry {
    /// 属性名（NAME）
    pub name: String,
    /// 在“仅显示可见属性”模式下是否显示（VISIBLE="true"）
    pub visible: bool,
    /// 是否限制该属性的取值集合（RESTRICTED="true"）
    pub restricted: bool,
    /// 允许值（RESTRICTED 时由 `<attribute_value VALUE=""/>` 保存）
    pub values: Vec<String>,
    /// `<attribute_name>` 上的未知属性
    pub extra_attrs: Vec<(String, String)>,
    /// `<attribute_name>` 内的未知子元素原文
    pub extra_xml: Vec<String>,
}

/// FreeMind 属性注册表（`<attribute_registry>`）。
///
/// 保存在导图级（根节点之前），控制节点属性表的显示模式、字号以及属性名/允许值限制。
#[derive(Clone, Debug, PartialEq)]
pub struct AttributeRegistry {
    /// 全局限制属性名集合（RESTRICTED="true"）
    pub restricted: bool,
    /// 属性表显示模式：`extended`（全部）/ `selected`（仅可见）/ `hide`
    pub show_attributes: String,
    /// 属性表字号（FONT_SIZE，默认 12）
    pub font_size: i32,
    /// 已登记属性名条目
    pub entries: Vec<AttributeRegistryEntry>,
    /// `<attribute_registry>` 上的未知属性
    pub extra_attrs: Vec<(String, String)>,
    /// `<attribute_registry>` 内的未知子元素原文
    pub extra_xml: Vec<String>,
}

impl Default for AttributeRegistry {
    fn default() -> Self {
        Self {
            restricted: false,
            show_attributes: Self::SHOW_ALL.to_string(),
            font_size: Self::DEFAULT_FONT_SIZE,
            entries: Vec::new(),
            extra_attrs: Vec::new(),
            extra_xml: Vec::new(),
        }
    }
}

impl AttributeRegistry {
    /// 默认属性字号。
    pub const DEFAULT_FONT_SIZE: i32 = 12;
    /// 显示节点全部属性（FreeMind `AttributeTableLayoutModel.SHOW_ALL`）。
    pub const SHOW_ALL: &'static str = "extended";
    /// 仅显示注册表标记为可见的属性。
    pub const SHOW_SELECTED: &'static str = "selected";
    /// 隐藏全部属性表。
    pub const SHOW_HIDE: &'static str = "hide";

    /// 是否与默认注册表完全一致（默认不写出元素）。
    pub fn is_default(&self) -> bool {
        !self.restricted
            && self.show_attributes == Self::SHOW_ALL
            && self.font_size == Self::DEFAULT_FONT_SIZE
            && self.entries.is_empty()
            && self.extra_attrs.is_empty()
            && self.extra_xml.is_empty()
    }

    /// 按名称查找条目。
    pub fn entry(&self, name: &str) -> Option<&AttributeRegistryEntry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// 按名称可变查找条目。
    pub fn entry_mut(&mut self, name: &str) -> Option<&mut AttributeRegistryEntry> {
        self.entries.iter_mut().find(|e| e.name == name)
    }

    /// 确保条目存在（不存在时追加），返回可变引用。
    pub fn ensure_entry(&mut self, name: &str) -> &mut AttributeRegistryEntry {
        if let Some(pos) = self.entries.iter().position(|e| e.name == name) {
            return &mut self.entries[pos];
        }
        self.entries.push(AttributeRegistryEntry {
            name: name.to_string(),
            ..Default::default()
        });
        self.entries.last_mut().expect("刚追加的条目必然存在")
    }

    /// 属性名是否在注册表中登记为“可见”。
    pub fn is_visible(&self, name: &str) -> bool {
        self.entry(name).map(|e| e.visible).unwrap_or(false)
    }

    /// 受限属性的允许值列表；未限制取值时返回 `None`。
    pub fn allowed_values(&self, name: &str) -> Option<&[String]> {
        self.entry(name)
            .filter(|e| e.restricted)
            .map(|e| e.values.as_slice())
    }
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
    /// 额外链接（T38；FreeMind 1.0 的 `LINK` 只能保存一条，主链接写回 `LINK`，
    /// 其余链接由 `mm` 模块写入 freemind-rs 扩展 `<freemind-rs-links>` 以免丢失）
    pub extra_links: Vec<String>,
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
    /// 节点属性表列宽布局（`<attribute_layout>`）
    pub attribute_layout: AttributeLayout,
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
            extra_links: Vec::new(),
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
            attribute_layout: AttributeLayout::default(),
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

    // -----------------------------------------------------------------------
    // 节点链接（T38）：主链接 + 额外链接
    // -----------------------------------------------------------------------

    /// 节点全部链接（主链接在最前，随后是额外链接；忽略空白项）。
    pub fn all_links(&self) -> Vec<&str> {
        self.link
            .as_deref()
            .into_iter()
            .chain(self.extra_links.iter().map(String::as_str))
            .filter(|s| !s.trim().is_empty())
            .collect()
    }

    /// 首选打开/显示的链接：主链接为空时退回第一条额外链接。
    pub fn primary_link(&self) -> Option<&str> {
        self.all_links().into_iter().next()
    }

    /// 添加一条链接（去重；主链接为空时写入 `LINK`，否则追加为额外链接）。
    /// 返回是否发生了变化。
    pub fn add_link_value(&mut self, link: &str) -> bool {
        let link = link.trim();
        if link.is_empty() || self.all_links().iter().any(|l| l.trim() == link) {
            return false;
        }
        match self.link.as_deref().map(str::trim) {
            None | Some("") => self.link = Some(link.to_string()),
            Some(_) => self.extra_links.push(link.to_string()),
        }
        true
    }

    /// 移除指定链接（`0` 为主链接）。主链接被移除时提升第一条额外链接，
    /// 避免出现“主链接为空但仍有额外链接”的显示缺口。越界返回 false。
    pub fn remove_link_at(&mut self, index: usize) -> bool {
        let mut links: Vec<String> = self.all_links().into_iter().map(str::to_string).collect();
        if index >= links.len() {
            return false;
        }
        links.remove(index);
        // 重建主链接/额外链接：第一条写回 LINK，其余进入扩展。
        let mut iter = links.into_iter();
        self.link = iter.next();
        self.extra_links = iter.collect();
        true
    }

    /// 把指定链接提升为主链接（`LINK`）；其余链接顺序不变。越界或已是主链接返回 false。
    pub fn promote_link(&mut self, index: usize) -> bool {
        let links: Vec<String> = self.all_links().into_iter().map(str::to_string).collect();
        if index == 0 || index >= links.len() {
            return false;
        }
        let mut reordered = Vec::with_capacity(links.len());
        reordered.push(links[index].clone());
        for (i, l) in links.into_iter().enumerate() {
            if i != index {
                reordered.push(l);
            }
        }
        let mut iter = reordered.into_iter();
        self.link = iter.next();
        self.extra_links = iter.collect();
        true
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
            && self.extra_links == other.extra_links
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
            && self.attribute_layout == other.attribute_layout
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
            FilterCondition::Icon { .. } => crate::i18n::trc("图标"),
            FilterCondition::Color { .. } => crate::i18n::trc("颜色"),
            FilterCondition::Time { .. } => crate::i18n::trc("时间"),
            FilterCondition::Attribute { .. } => crate::i18n::trc("属性"),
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

/// 克隆组（T42 / N-02）：多个成员根节点保持完整子树内容同步。
///
/// 运行期由 `clone_node_after` 或加载 FreeMind 完整克隆 hook 建立；保存 `.mm` 时每个
/// 成员写出 FreeMind 兼容的 `<hook NAME="accessories/plugins/ClonePlugin.properties">`
/// （`CLONE_ITSELF="true"` 完整克隆），重开后恢复同步。`clone_id` 对应 hook 的
/// `CLONE_ID`，在解除/删除成员时保持不变，供剩余成员继续共用。
#[derive(Clone, Debug, PartialEq)]
pub struct CloneGroup {
    /// 运行期组编号
    pub id: u64,
    /// 成员根节点运行期 ID（第一个成员为创建克隆时的源节点）
    pub members: Vec<NodeId>,
    /// 上次同步完成时各成员子树的规范化签名（与 `members` 同序）
    pub signatures: Vec<String>,
    /// FreeMind 持久化 `CLONE_ID`（完整克隆组共用）
    pub clone_id: String,
}

/// 无法在 freemind-rs 中完整维持的 FreeMind 克隆 hook 原因（N-02）。
///
/// 这些关系会保留原始 `<hook>` XML 不被改写，并在加载/保存时提示、保护相关节点；
/// 不会被静默转换成可编辑的运行期克隆组。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum CloneUnsupportedReason {
    /// `CLONE_ITSELF="false"`（children-only，仅同步子节点）
    ChildrenOnly,
    /// 多个克隆组嵌套/子树重叠，或克隆 hook 位于其它克隆成员子树内
    NestedOrOverlap,
    /// 根节点参与克隆
    RootMember,
    /// 同一节点出现在多个克隆组/多个 hook 中
    MemberConflict,
    /// `CLONE_IDS` 引用缺失/重复/无效成员
    MissingMember,
    /// 克隆 hook 结构/属性无法识别
    MalformedHook,
    /// 缺少 `CLONE_ID` 或 hook 所在节点缺少文件内 ID 等无效关系
    InvalidHook,
}

impl CloneUnsupportedReason {
    /// 中文原因标签（用于中文提示/保存风险说明；英文提示模板使用固定措辞，不拼接这些片段）。
    pub(crate) fn label(self) -> &'static str {
        match self {
            CloneUnsupportedReason::ChildrenOnly => "children-only 仅同步子节点",
            CloneUnsupportedReason::NestedOrOverlap => "嵌套或重叠克隆",
            CloneUnsupportedReason::RootMember => "根节点参与克隆",
            CloneUnsupportedReason::MemberConflict => "同一节点属于多个克隆组",
            CloneUnsupportedReason::MissingMember => "引用的成员缺失或 ID 无效",
            CloneUnsupportedReason::MalformedHook => "克隆 hook 结构无法识别",
            CloneUnsupportedReason::InvalidHook => "缺少 CLONE_ID 或节点缺少 ID",
        }
    }
}

/// 文件中原样保留但不被运行期同步的 FreeMind 克隆关系（N-02）。
///
/// `hook_nodes` 是仍携带原始 `<hook>` 的节点；`members` 还包含 `CLONE_IDS` 可解析到的
/// 成员（含 hook 所在节点），用于保护判断与警告计数。原始 XML 保留在节点的 `extra_xml`，
/// 因此保存不会丢数据；复制/粘贴/分支导出时会被清理。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UnsupportedCloneHook {
    pub(crate) hook_nodes: Vec<NodeId>,
    pub(crate) members: Vec<NodeId>,
    pub(crate) clone_id: Option<String>,
    pub(crate) reasons: Vec<CloneUnsupportedReason>,
}

/// 可写入 FreeMind hook 的完整克隆组（N-02；`mm` 序列化使用）。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PersistableCloneGroup {
    pub(crate) clone_id: String,
    pub(crate) members: Vec<NodeId>,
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
    /// FreeMind 属性注册表（`<attribute_registry>`）
    pub attribute_registry: AttributeRegistry,
    /// 克隆组（T42 / N-02；保存时生成 FreeMind 完整克隆 hook）
    clone_groups: Vec<CloneGroup>,
    /// 原样保留但不被本应用同步的 FreeMind 克隆 hook（N-02：children-only/嵌套/无效）
    unsupported_clone_hooks: Vec<UnsupportedCloneHook>,
    /// 下一个克隆组编号
    next_clone_group: u64,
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
            attribute_registry: AttributeRegistry::default(),
            clone_groups: Vec::new(),
            unsupported_clone_hooks: Vec::new(),
            next_clone_group: 0,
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
            attribute_registry: AttributeRegistry::default(),
            clone_groups: Vec::new(),
            unsupported_clone_hooks: Vec::new(),
            next_clone_group: 0,
            next_id: 2,
        }
    }

    /// T70：仅复制导图级元数据（版本、未知属性/map 级元素、克隆组关系、下一次节点与克隆组编号），
    /// 根节点用占位节点代替。
    ///
    /// 供增量撤销历史保存每个快照的元数据，避免为历史快照复制整棵节点树；T42 的克隆组
    /// 属于运行期导图状态，必须随快照一起保存，才能保证撤销/重做后克隆关系与旧快照一致。
    pub(crate) fn metadata_with_placeholder_root(&self) -> Self {
        Self {
            root: Node::new(0, String::new()),
            version: self.version.clone(),
            extra_attrs: self.extra_attrs.clone(),
            extra_xml_before: self.extra_xml_before.clone(),
            extra_xml_after: self.extra_xml_after.clone(),
            attribute_registry: self.attribute_registry.clone(),
            clone_groups: self.clone_groups.clone(),
            unsupported_clone_hooks: self.unsupported_clone_hooks.clone(),
            next_clone_group: self.next_clone_group,
            next_id: self.next_id,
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
            attribute_registry: AttributeRegistry::default(),
            clone_groups: Vec::new(),
            unsupported_clone_hooks: Vec::new(),
            next_clone_group: 0,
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
                        crate::i18n::trc("缺少 DESTINATION 的 arrowlink").to_string()
                    } else {
                        crate::i18n::trc("无法解析目标的 arrowlink（原样保留 DESTINATION）")
                            .to_string()
                    };
                    *merged.entry(key).or_insert(0) += 1;
                }
            }
        });
        if !self.unsupported_clone_hooks.is_empty() {
            let count = self.unsupported_clone_hooks.len();
            let what = crate::ui_fmt!(
                "文件含 {} 个无法完整支持的 FreeMind 克隆 hook（children-only/嵌套/无效）：原样保留但不会同步；编辑后保存可能影响 FreeMind 克隆关系",
                count
            );
            *merged.entry(what).or_insert(0) += count;
        }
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
            // N-02：复制/粘贴/插入/跨图拖放不继承 FreeMind 克隆 hook 或克隆关系。
            crate::clone_persist::strip_clone_hooks_from_node(n);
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

    /// 按文件内 ID（`ID_xxx`）查找节点（T38 内部链接/跨图跳转使用）。
    pub fn find_by_file_id(&self, file_id: &str) -> Option<NodeId> {
        let file_id = file_id.trim();
        if file_id.is_empty() {
            return None;
        }
        let mut found = None;
        self.for_each(|n| {
            if found.is_none() && n.file_id.as_deref() == Some(file_id) {
                found = Some(n.id);
            }
        });
        found
    }

    /// 确保节点具有文件内 ID（用于内部/跨图链接目标，T38）。
    ///
    /// 已有 ID 原样返回；否则分配不与现有 ID 冲突的 `ID_<运行期 id>` 并写入 `file_id`。
    /// 节点不存在返回 `None`。只有“被链接/箭头引用”的节点才会通过本方法补 ID，
    /// 不改变 T01“不为无 ID 且未被引用的节点批量补 ID”的保存规则。
    pub fn ensure_file_id(&mut self, id: NodeId) -> Option<String> {
        if let Some(existing) = self
            .find(id)
            .and_then(|n| n.file_id.clone())
            .filter(|s| !s.trim().is_empty())
        {
            return Some(existing);
        }
        let mut used: HashSet<String> = self.build_file_id_map().into_keys().collect();
        let base = format!("ID_{id}");
        let mut candidate = base.clone();
        let mut i = 1;
        while !used.insert(candidate.clone()) {
            candidate = format!("{base}_{i}");
            i += 1;
        }
        let node = self.find_mut(id)?;
        node.file_id = Some(candidate.clone());
        Some(candidate)
    }

    // -----------------------------------------------------------------------
    // 克隆节点（T42）
    // -----------------------------------------------------------------------

    /// 当前克隆组数量（界面与测试状态）。
    #[allow(dead_code)] // T42 测试/界面状态查询
    pub fn clone_group_count(&self) -> usize {
        self.clone_groups.len()
    }

    /// 节点作为成员所属的克隆组：返回全部成员根节点（含自身）；不是成员返回 `None`。
    pub fn clone_members_of(&self, id: NodeId) -> Option<Vec<NodeId>> {
        self.clone_groups
            .iter()
            .find(|g| g.members.contains(&id))
            .map(|g| g.members.clone())
    }

    /// 节点是否处于克隆关系中：是成员返回该成员根；位于某成员子树内返回该成员根。
    pub fn clone_involvement(&self, id: NodeId) -> Option<NodeId> {
        for g in &self.clone_groups {
            for &m in &g.members {
                if m == id || self.is_descendant_of(id, m) {
                    return Some(m);
                }
            }
        }
        None
    }

    /// 节点是否为某个克隆组的成员根节点。
    pub fn is_clone_member(&self, id: NodeId) -> bool {
        self.clone_groups.iter().any(|g| g.members.contains(&id))
    }

    /// 是否保留了无法完整支持的 FreeMind 克隆 hook（N-02）。
    pub(crate) fn has_unsupported_clone_hooks(&self) -> bool {
        !self.unsupported_clone_hooks.is_empty()
    }

    /// 不支持克隆 hook 的记录数量（测试与警告用）。
    #[allow(dead_code)] // 生产警告只显示文案；测试/调试需要数量
    pub(crate) fn unsupported_clone_hook_count(&self) -> usize {
        self.unsupported_clone_hooks.len()
    }

    /// 节点是否与不支持的 FreeMind 克隆关系相关：本身是成员/hook 节点、位于其子树内，
    /// 或是包含这些成员的祖先（克隆副本/移动/改结构会带上或破坏原关系）。
    pub(crate) fn unsupported_clone_affects(&self, id: NodeId) -> bool {
        if self.unsupported_clone_hooks.is_empty() {
            return false;
        }
        for rec in &self.unsupported_clone_hooks {
            for &m in &rec.members {
                if m == id || self.is_descendant_of(id, m) || self.is_descendant_of(m, id) {
                    return true;
                }
            }
            for &h in &rec.hook_nodes {
                if h == id || self.is_descendant_of(id, h) || self.is_descendant_of(h, id) {
                    return true;
                }
            }
        }
        false
    }

    /// 不支持克隆 hook 的持久化警告（加载/编辑时显示；N-02）。
    pub(crate) fn clone_compat_warning(&self) -> Option<String> {
        if self.unsupported_clone_hooks.is_empty() {
            return None;
        }
        let mut labels: Vec<&'static str> = Vec::new();
        for rec in &self.unsupported_clone_hooks {
            for reason in &rec.reasons {
                let label = reason.label();
                if !labels.contains(&label) {
                    labels.push(label);
                }
            }
        }
        let count = self.unsupported_clone_hooks.len();
        Some(crate::ui_fmt!(
            "文件包含 {} 个无法完整支持的 FreeMind 克隆组（{}）：已原样保留克隆 hook，本应用不会维持其同步；修改后保存将再次提示风险",
            count,
            labels.join("、")
        ))
    }

    /// 清理已随节点删除而消失的不支持克隆 hook 记录（保留仍带原始 hook 的节点）。
    fn prune_unsupported_clone_hooks(&mut self) {
        if self.unsupported_clone_hooks.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.unsupported_clone_hooks);
        for mut rec in old {
            rec.hook_nodes.retain(|&id| {
                self.find(id)
                    .map(|n| {
                        n.extra_xml
                            .iter()
                            .any(|x| crate::clone_persist::is_clone_plugin_hook(&x.raw))
                    })
                    .unwrap_or(false)
            });
            if !rec.hook_nodes.is_empty() {
                if rec.members.is_empty() {
                    rec.members = rec.hook_nodes.clone();
                }
                self.unsupported_clone_hooks.push(rec);
            }
        }
    }

    /// 从节点 `extra_xml` 中识别 FreeMind 克隆插件 hook（N-02）。
    ///
    /// - 完整克隆（`CLONE_ITSELF="true"`）且成员 ≥2、无根节点、组内与跨组互不嵌套/
    ///   重叠、没有损坏或归属冲突：消费这些 hook 原文，恢复运行期 `CloneGroup`；
    /// - children-only、嵌套/重叠、成员缺失、同一节点多个 hook、结构损坏等：不建立
    ///   运行期同步，原始 hook 留在 `extra_xml` 中原样保存，并记录到
    ///   `unsupported_clone_hooks`，用于加载/保存提示、复制清理与克隆保护。
    ///
    /// 仅在解析 `.mm` 后（运行期克隆组应为空）调用。
    pub(crate) fn restore_freemind_clone_hooks(&mut self) {
        use crate::clone_persist::{parse_clone_hook, CloneHookParse, FreeMindCloneHook};

        self.clone_groups.clear();
        self.unsupported_clone_hooks.clear();

        let mut order: Vec<NodeId> = Vec::new();
        let mut file_ids: HashMap<String, Vec<NodeId>> = HashMap::new();
        let mut standards: Vec<(NodeId, usize, FreeMindCloneHook)> = Vec::new();
        let mut malformed: Vec<(NodeId, usize)> = Vec::new();
        fn scan(
            n: &Node,
            order: &mut Vec<NodeId>,
            file_ids: &mut HashMap<String, Vec<NodeId>>,
            standards: &mut Vec<(NodeId, usize, FreeMindCloneHook)>,
            malformed: &mut Vec<(NodeId, usize)>,
        ) {
            order.push(n.id);
            if let Some(fid) = n
                .file_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                file_ids.entry(fid.to_string()).or_default().push(n.id);
            }
            for (idx, x) in n.extra_xml.iter().enumerate() {
                match parse_clone_hook(&x.raw) {
                    CloneHookParse::NotCloneHook => {}
                    CloneHookParse::Standard(h) => standards.push((n.id, idx, h)),
                    CloneHookParse::Malformed => malformed.push((n.id, idx)),
                }
            }
            for c in &n.children {
                scan(c, order, file_ids, standards, malformed);
            }
        }
        scan(
            &self.root,
            &mut order,
            &mut file_ids,
            &mut standards,
            &mut malformed,
        );
        if standards.is_empty() && malformed.is_empty() {
            return;
        }
        let order_pos: HashMap<NodeId, usize> =
            order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let mut hook_counts: HashMap<NodeId, usize> = HashMap::new();
        for (node, _, _) in &standards {
            *hook_counts.entry(*node).or_insert(0) += 1;
        }
        for (node, _) in &malformed {
            *hook_counts.entry(*node).or_insert(0) += 1;
        }

        struct Candidate {
            clone_id: String,
            hook_entries: Vec<(NodeId, usize)>,
            hook_nodes: Vec<NodeId>,
            members: Vec<NodeId>,
            reasons: Vec<CloneUnsupportedReason>,
        }
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut cand_by_id: HashMap<String, usize> = HashMap::new();
        let mut singles: Vec<UnsupportedCloneHook> = Vec::new();

        for (node, extra_index, h) in &standards {
            let mut reasons: Vec<CloneUnsupportedReason> = Vec::new();
            let mut members: Vec<NodeId> = vec![*node];
            let own_fid = self
                .find(*node)
                .and_then(|n| n.file_id.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            match own_fid.as_deref() {
                None => reasons.push(CloneUnsupportedReason::InvalidHook),
                Some(fid) => {
                    if file_ids.get(fid).map(|v| v.len()).unwrap_or(0) != 1 {
                        reasons.push(CloneUnsupportedReason::InvalidHook);
                    }
                }
            }
            for token in &h.clone_ids {
                match file_ids.get(token) {
                    Some(list) if list.len() == 1 => {
                        let m = list[0];
                        if !members.contains(&m) {
                            members.push(m);
                        }
                    }
                    _ => reasons.push(CloneUnsupportedReason::MissingMember),
                }
            }
            if !h.clone_itself {
                reasons.push(CloneUnsupportedReason::ChildrenOnly);
            }
            let Some(clone_id) = h
                .clone_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
            else {
                if reasons.is_empty() {
                    reasons.push(CloneUnsupportedReason::InvalidHook);
                }
                members.sort_by_key(|id| order_pos.get(id).copied().unwrap_or(usize::MAX));
                singles.push(UnsupportedCloneHook {
                    hook_nodes: vec![*node],
                    members,
                    clone_id: None,
                    reasons: dedup_clone_reasons(reasons),
                });
                continue;
            };
            let idx = match cand_by_id.get(&clone_id) {
                Some(&i) => i,
                None => {
                    let i = candidates.len();
                    cand_by_id.insert(clone_id.clone(), i);
                    candidates.push(Candidate {
                        clone_id,
                        hook_entries: Vec::new(),
                        hook_nodes: Vec::new(),
                        members: Vec::new(),
                        reasons: Vec::new(),
                    });
                    i
                }
            };
            let c = &mut candidates[idx];
            c.hook_entries.push((*node, *extra_index));
            if !c.hook_nodes.contains(node) {
                c.hook_nodes.push(*node);
            } else {
                c.reasons.push(CloneUnsupportedReason::MemberConflict);
            }
            for m in members {
                if !c.members.contains(&m) {
                    c.members.push(m);
                }
            }
            c.reasons.extend(reasons);
        }

        // 所有克隆插件 hook 所在节点（含 malformed/无 CLONE_ID 的单条），用于发现嵌套。
        let mut all_hook_nodes: Vec<NodeId> = standards.iter().map(|(n, _, _)| *n).collect();
        all_hook_nodes.extend(malformed.iter().map(|(n, _)| *n));
        let mut dedup_hook_nodes: Vec<NodeId> = Vec::new();
        for n in all_hook_nodes {
            if !dedup_hook_nodes.contains(&n) {
                dedup_hook_nodes.push(n);
            }
        }
        let all_hook_nodes = dedup_hook_nodes;

        for c in &mut candidates {
            for &hn in &c.hook_nodes {
                if hook_counts.get(&hn).copied().unwrap_or(0) > 1 {
                    c.reasons.push(CloneUnsupportedReason::MemberConflict);
                }
            }
            for &m in &c.members {
                if self.is_root(m) {
                    c.reasons.push(CloneUnsupportedReason::RootMember);
                }
            }
            for a in 0..c.members.len() {
                for b in (a + 1)..c.members.len() {
                    let (ma, mb) = (c.members[a], c.members[b]);
                    if ma == mb || self.is_descendant_of(ma, mb) || self.is_descendant_of(mb, ma) {
                        c.reasons.push(CloneUnsupportedReason::NestedOrOverlap);
                    }
                }
            }
            for &hn in &all_hook_nodes {
                if c.hook_nodes.contains(&hn) {
                    continue;
                }
                for &m in &c.members {
                    if hn == m || self.is_descendant_of(hn, m) || self.is_descendant_of(m, hn) {
                        c.reasons.push(CloneUnsupportedReason::NestedOrOverlap);
                        break;
                    }
                }
            }
        }
        for i in 0..candidates.len() {
            for j in (i + 1)..candidates.len() {
                let mut conflict = false;
                for &a in &candidates[i].members {
                    for &b in &candidates[j].members {
                        if a == b || self.is_descendant_of(a, b) || self.is_descendant_of(b, a) {
                            conflict = true;
                            break;
                        }
                    }
                    if conflict {
                        break;
                    }
                }
                if !conflict {
                    'outer: for (ci, other) in [(i, j), (j, i)] {
                        for &hn in &candidates[ci].hook_nodes {
                            for &m in &candidates[other].members {
                                if hn == m
                                    || self.is_descendant_of(hn, m)
                                    || self.is_descendant_of(m, hn)
                                {
                                    conflict = true;
                                    break 'outer;
                                }
                            }
                        }
                    }
                }
                if conflict {
                    candidates[i]
                        .reasons
                        .push(CloneUnsupportedReason::NestedOrOverlap);
                    candidates[j]
                        .reasons
                        .push(CloneUnsupportedReason::NestedOrOverlap);
                }
            }
        }
        for s in &mut singles {
            if s.hook_nodes
                .iter()
                .any(|n| hook_counts.get(n).copied().unwrap_or(0) > 1)
            {
                s.reasons.push(CloneUnsupportedReason::MemberConflict);
                s.reasons = dedup_clone_reasons(std::mem::take(&mut s.reasons));
            }
        }

        let mut consumed: Vec<(NodeId, usize)> = Vec::new();
        for mut c in candidates {
            c.reasons = dedup_clone_reasons(c.reasons);
            c.hook_nodes
                .sort_by_key(|id| order_pos.get(id).copied().unwrap_or(usize::MAX));
            c.members
                .sort_by_key(|id| order_pos.get(id).copied().unwrap_or(usize::MAX));
            if c.reasons.is_empty() && c.members.len() >= 2 && !c.hook_entries.is_empty() {
                let members = c.members.clone();
                self.next_clone_group += 1;
                let group_id = self.next_clone_group;
                self.clone_groups.push(CloneGroup {
                    id: group_id,
                    members,
                    signatures: Vec::new(),
                    clone_id: c.clone_id.clone(),
                });
                consumed.extend(c.hook_entries.iter().copied());
            } else {
                if c.reasons.is_empty() {
                    c.reasons.push(CloneUnsupportedReason::MissingMember);
                }
                self.unsupported_clone_hooks.push(UnsupportedCloneHook {
                    hook_nodes: c.hook_nodes,
                    members: c.members,
                    clone_id: Some(c.clone_id),
                    reasons: c.reasons,
                });
            }
        }
        for (node, _extra_index) in malformed {
            self.unsupported_clone_hooks.push(UnsupportedCloneHook {
                hook_nodes: vec![node],
                members: vec![node],
                clone_id: None,
                reasons: vec![CloneUnsupportedReason::MalformedHook],
            });
        }
        self.unsupported_clone_hooks.extend(singles);

        consumed.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        for (node, extra_index) in consumed {
            if let Some(n) = self.find_mut(node) {
                if extra_index < n.extra_xml.len()
                    && crate::clone_persist::is_clone_plugin_hook(&n.extra_xml[extra_index].raw)
                {
                    n.extra_xml.remove(extra_index);
                }
            }
        }
        // 签名在移除已消费的克隆 hook 之后再计算：hook 原文不属于节点内容，
        // 否则首次同步会把“hook 被消费”误判成成员内容变化。
        let signatures: Vec<Vec<String>> = self
            .clone_groups
            .iter()
            .map(|g| {
                g.members
                    .iter()
                    .map(|m| self.find(*m).map(clone_signature).unwrap_or_default())
                    .collect()
            })
            .collect();
        for (g, sigs) in self.clone_groups.iter_mut().zip(signatures) {
            g.signatures = sigs;
        }
    }

    /// 可写出 FreeMind 克隆 hook 的完整克隆组（N-02；`mm` 序列化与 `emitted_ids` 使用）。
    ///
    /// 运行期组若因直接修改地图而失效（成员缺失、根节点、组内/跨组嵌套等）则不写出 hook，
    /// 避免保存出破坏 FreeMind 克隆不变量的悬空关系。
    pub(crate) fn persistable_clone_groups(&self) -> Vec<PersistableCloneGroup> {
        let mut out: Vec<PersistableCloneGroup> = Vec::new();
        for g in &self.clone_groups {
            let clone_id = g.clone_id.trim();
            if clone_id.is_empty() || g.members.len() < 2 {
                continue;
            }
            let mut members: Vec<NodeId> = Vec::new();
            let mut ok = true;
            for &m in &g.members {
                if self.find(m).is_none() || self.is_root(m) || members.contains(&m) {
                    ok = false;
                    break;
                }
                members.push(m);
            }
            if !ok {
                continue;
            }
            'pair: for a in 0..members.len() {
                for b in (a + 1)..members.len() {
                    if self.is_descendant_of(members[a], members[b])
                        || self.is_descendant_of(members[b], members[a])
                    {
                        ok = false;
                        break 'pair;
                    }
                }
            }
            if !ok {
                continue;
            }
            let overlaps = out.iter().any(|og: &PersistableCloneGroup| {
                og.clone_id == clone_id
                    || og.members.iter().any(|&a| {
                        members.iter().any(|&b| {
                            a == b || self.is_descendant_of(a, b) || self.is_descendant_of(b, a)
                        })
                    })
            });
            if overlaps {
                continue;
            }
            out.push(PersistableCloneGroup {
                clone_id: clone_id.to_string(),
                members,
            });
        }
        out
    }

    fn next_clone_persist_id(&self, mut n: u64) -> String {
        loop {
            let candidate = format!("CLONE_{n}");
            let used = self.clone_groups.iter().any(|g| g.clone_id == candidate)
                || self
                    .unsupported_clone_hooks
                    .iter()
                    .any(|u| u.clone_id.as_deref() == Some(candidate.as_str()));
            if !used {
                return candidate;
            }
            n += 1;
        }
    }

    /// 解除指定节点的克隆关系；其余成员继续同步，组内不足两个成员时移除整组。
    /// 只对成员根节点有效；返回是否发生变化。
    pub fn detach_clone(&mut self, id: NodeId) -> bool {
        let mut changed = false;
        let mut i = 0;
        while i < self.clone_groups.len() {
            let group = &mut self.clone_groups[i];
            if let Some(pos) = group.members.iter().position(|m| *m == id) {
                group.members.remove(pos);
                if pos < group.signatures.len() {
                    group.signatures.remove(pos);
                }
                changed = true;
                if group.members.len() < 2 {
                    self.clone_groups.remove(i);
                    continue;
                }
            }
            i += 1;
        }
        changed
    }

    /// 在 `source` 之后插入一个克隆兄弟节点（T42，与普通复制分开）。
    ///
    /// 克隆得到源子树的完整独立副本（新的运行期 ID、新的唯一文件内 ID；子树内部
    /// `LINK="#ID"`、额外链接与 `arrowlink` 目标改指副本中的对应节点），并在当前会话
    /// 建立双向同步关系。非根节点且不与已有克隆组发生嵌套/重叠时才会成功；
    /// 失败不修改任何数据。关系保存在运行期 [`CloneGroup`]，保存 `.mm` 时生成
    /// FreeMind 完整克隆 hook（N-02；`CLONE_ITSELF="true"`）。
    /// 预检源节点能否创建克隆（不修改文档，T42）。
    ///
    /// 根节点、不存在的节点、位于已有克隆组内或包含已有克隆成员的分支都会被拒绝；
    /// 界面在压入撤销记录前调用，避免失败操作清空重做栈。
    pub fn can_clone_node(&self, source: NodeId) -> Result<(), String> {
        if self.is_root(source) {
            return Err(crate::i18n::trc("根节点不能创建克隆节点").into());
        }
        if self.find(source).is_none() {
            return Err(crate::i18n::trc("源节点已不存在").into());
        }
        // N-02：不支持的 FreeMind 克隆关系（children-only/嵌套/损坏）不能用本应用的
        // 完整克隆组表达；在相关节点或其祖先/子树内创建新克隆会破坏原关系，明确拒绝。
        if self.unsupported_clone_affects(source) {
            return Err(crate::i18n::trc(
                "源节点位于或包含不支持的 FreeMind 克隆组（children-only/嵌套），无法创建新克隆",
            )
            .into());
        }
        // 禁止嵌套/重叠克隆：源节点位于已有克隆组内，或源子树包含已有克隆成员，
        // 都会让两个克隆组互相包含，形成无法安全同步的循环关系。
        for g in &self.clone_groups {
            for &m in &g.members {
                if m == source
                    || self.is_descendant_of(source, m)
                    || self.is_descendant_of(m, source)
                {
                    return Err(crate::i18n::trc(
                        "源节点位于已有克隆组内（或包含克隆成员），暂不支持嵌套克隆",
                    )
                    .into());
                }
            }
        }
        let Some(parent) = self.parent_of(source) else {
            return Err(crate::i18n::trc("源节点没有父节点").into());
        };
        if self.index_of(parent, source).is_none() {
            return Err(crate::i18n::trc("源节点位置已变化").into());
        }
        Ok(())
    }

    pub fn clone_node_after(&mut self, source: NodeId) -> Result<NodeId, String> {
        self.can_clone_node(source)?;
        let Some(source_node) = self.find(source).cloned() else {
            return Err(crate::i18n::trc("源节点已不存在").into());
        };
        let Some(parent) = self.parent_of(source) else {
            return Err(crate::i18n::trc("源节点没有父节点").into());
        };
        let Some(index) = self.index_of(parent, source) else {
            return Err(crate::i18n::trc("源节点位置已变化").into());
        };
        let mut used: HashSet<String> = self.build_file_id_map().into_keys().collect();
        let mut next_id = self.next_id;
        let copy = build_clone_copy(&source_node, &mut next_id, &mut used);
        let new_id = copy.id;
        self.next_id = next_id;
        {
            let Some(p) = self.find_mut(parent) else {
                return Err(crate::i18n::trc("父节点已不存在").into());
            };
            p.children.insert((index + 1).min(p.children.len()), copy);
        }
        self.next_clone_group += 1;
        let group_id = self.next_clone_group;
        let clone_id = self.next_clone_persist_id(group_id);
        let src_sig = self.find(source).map(clone_signature).unwrap_or_default();
        let new_sig = self.find(new_id).map(clone_signature).unwrap_or_default();
        self.clone_groups.push(CloneGroup {
            id: group_id,
            members: vec![source, new_id],
            signatures: vec![src_sig, new_sig],
            clone_id,
        });
        Ok(new_id)
    }

    /// 同步所有克隆组，返回需要告知用户的提示（例如因冲突/失效而解除克隆关系）。
    ///
    /// 规则：
    /// - 成员子树内容一致：无操作；
    /// - 仅一个成员相对上次基线改变：把它的子树镜像到其余成员（内部引用按对应节点
    ///   重映射，保留各成员自身的运行期 ID、文件内 ID、位置与折叠状态）；
    /// - 多个成员同时改为**相同**内容：接受为基线；
    /// - 多个成员改为不同内容、成员丢失、成员子树重叠/成环、或镜像后校验不一致：
    ///   不猜测、不覆盖，解除克隆组并保留各成员当前数据，同时返回中文提示。
    pub fn sync_clones(&mut self) -> Vec<String> {
        self.prune_unsupported_clone_hooks();
        let mut notices: Vec<String> = Vec::new();
        if self.clone_groups.is_empty() {
            return notices;
        }
        // N-02：先剔除已删除的成员；剩余成员仍 ≥2 时继续同组同步并保留 CLONE_ID
        //（与 FreeMind ClonePlugin.removeClone 一致，仅剩 <2 个时由下轮解除整组）。
        let existing: Vec<Vec<bool>> = self
            .clone_groups
            .iter()
            .map(|g| g.members.iter().map(|m| self.find(*m).is_some()).collect())
            .collect();
        for (g, flags) in self.clone_groups.iter_mut().zip(existing.iter()) {
            let alive = flags.iter().filter(|b| **b).count();
            if alive >= 2 && alive < g.members.len() {
                let old_members = std::mem::take(&mut g.members);
                let old_signatures = std::mem::take(&mut g.signatures);
                let aligned = old_signatures.len() == old_members.len();
                let mut members = Vec::new();
                let mut signatures = Vec::new();
                for (i, (m, keep)) in old_members.into_iter().zip(flags.iter()).enumerate() {
                    if *keep {
                        members.push(m);
                        if aligned {
                            signatures.push(old_signatures[i].clone());
                        }
                    }
                }
                g.members = members;
                g.signatures = signatures;
            }
        }
        // 第一轮：校验组成员有效性；无效组直接解除（保留当前数据）。
        let mut invalid_reasons: HashMap<usize, String> = HashMap::new();
        for (i, g) in self.clone_groups.iter().enumerate() {
            if g.members.len() < 2 {
                invalid_reasons.insert(i, crate::i18n::trc("成员不足两个").to_string());
                continue;
            }
            if g.members.iter().any(|m| self.find(*m).is_none()) {
                invalid_reasons.insert(i, crate::i18n::trc("成员节点已不存在").to_string());
                continue;
            }
            let mut overlap = false;
            for a in 0..g.members.len() {
                for b in (a + 1)..g.members.len() {
                    let (ma, mb) = (g.members[a], g.members[b]);
                    if ma == mb || self.is_descendant_of(ma, mb) || self.is_descendant_of(mb, ma) {
                        overlap = true;
                    }
                }
            }
            if overlap {
                invalid_reasons.insert(
                    i,
                    crate::i18n::trc("成员子树相互重叠（可能形成了循环）").to_string(),
                );
            }
        }
        for i in 0..self.clone_groups.len() {
            for j in (i + 1)..self.clone_groups.len() {
                let mut overlap = false;
                'pairs: for &a in &self.clone_groups[i].members {
                    for &b in &self.clone_groups[j].members {
                        if a == b || self.is_descendant_of(a, b) || self.is_descendant_of(b, a) {
                            overlap = true;
                            break 'pairs;
                        }
                    }
                }
                if overlap {
                    invalid_reasons
                        .entry(i)
                        .or_insert_with(|| crate::i18n::trc("与另一克隆组子树重叠").to_string());
                    invalid_reasons
                        .entry(j)
                        .or_insert_with(|| crate::i18n::trc("与另一克隆组子树重叠").to_string());
                }
            }
        }
        if !invalid_reasons.is_empty() {
            let old = std::mem::take(&mut self.clone_groups);
            let mut removed = 0usize;
            let mut reasons: Vec<String> = Vec::new();
            for (idx, group) in old.into_iter().enumerate() {
                if let Some(reason) = invalid_reasons.get(&idx) {
                    removed += 1;
                    if !reasons.contains(reason) {
                        reasons.push(reason.clone());
                    }
                } else {
                    self.clone_groups.push(group);
                }
            }
            notices.push(crate::ui_fmt!(
                "有 {removed} 个克隆组已解除（{}），各节点保留当前数据，不再自动同步",
                reasons.join("、")
            ));
        }
        // 第二轮：逐组检测并同步。
        let mut i = 0usize;
        while i < self.clone_groups.len() {
            let members = self.clone_groups[i].members.clone();
            let stored = self.clone_groups[i].signatures.clone();
            let current: Vec<String> = members
                .iter()
                .map(|m| self.find(*m).map(clone_signature).unwrap_or_default())
                .collect();
            if stored.len() != members.len() {
                // 基线缺失/损坏时只重建基线，不擅自覆盖成员数据。
                self.clone_groups[i].signatures = current;
                i += 1;
                continue;
            }
            let changed: Vec<usize> = current
                .iter()
                .enumerate()
                .filter(|(j, s)| stored.get(*j) != Some(*s))
                .map(|(j, _)| j)
                .collect();
            if changed.is_empty() {
                i += 1;
                continue;
            }
            if current.iter().all(|s| *s == current[0]) {
                // 所有成员内容一致（含多成员被同时改为相同内容）：更新基线即可。
                self.clone_groups[i].signatures = current;
                i += 1;
                continue;
            }
            if changed.len() != 1 {
                notices.push(
                    crate::i18n::trc(
                        "克隆组多个成员同时被改为不同内容，无法自动合并；已解除克隆关系并保留各成员当前数据",
                    )
                    .to_string(),
                );
                self.clone_groups.remove(i);
                continue;
            }
            let src_idx = changed[0];
            let source = members[src_idx];
            let targets: Vec<NodeId> = members
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != src_idx)
                .map(|(_, m)| *m)
                .collect();
            // 先备份目标子树：镜像失败或结果校验不一致时恢复原数据，绝不伪装同步成功。
            let backups: Vec<(NodeId, Node)> = targets
                .iter()
                .filter_map(|t| self.find(*t).cloned().map(|n| (*t, n)))
                .collect();
            let mut ok = backups.len() == targets.len();
            if ok {
                for t in &targets {
                    if !self.apply_clone_from(source, *t) {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                let after: Vec<String> = members
                    .iter()
                    .map(|m| self.find(*m).map(clone_signature).unwrap_or_default())
                    .collect();
                if after.iter().all(|s| s == &after[0]) {
                    self.clone_groups[i].signatures = after;
                    i += 1;
                    continue;
                }
            }
            for (t, old) in backups {
                let mut opt = Some(old);
                let _ = replace_node_in_place(&mut self.root, t, &mut opt);
            }
            notices.push(
                crate::i18n::trc("克隆同步无法兼容当前结构；已保留各成员原数据并解除克隆关系")
                    .to_string(),
            );
            self.clone_groups.remove(i);
        }
        notices
    }

    /// 把 `source` 成员子树镜像到 `target` 成员（内部引用按位置对应重映射）。
    ///
    /// 目标成员保留自身的运行期 ID、文件内 ID、位置与折叠状态；源/目标成员必须存在
    /// 且子树互不包含。任何前置校验失败返回 `false` 且不修改地图。
    fn apply_clone_from(&mut self, source: NodeId, target: NodeId) -> bool {
        if source == target {
            return false;
        }
        if self.find(source).is_none() || self.find(target).is_none() {
            return false;
        }
        if self.is_descendant_of(target, source) || self.is_descendant_of(source, target) {
            return false;
        }
        let Some(source_root) = self.find(source).cloned() else {
            return false;
        };
        let Some(target_root) = self.find(target).cloned() else {
            return false;
        };
        let src_paths = collect_subtree_paths(&source_root);
        let src_by_path: HashMap<Vec<usize>, Node> = src_paths.iter().cloned().collect();
        let tgt_by_path: HashMap<Vec<usize>, Node> =
            collect_subtree_paths(&target_root).into_iter().collect();
        let mut used: HashSet<String> = self.build_file_id_map().into_keys().collect();
        let mut next_id = self.next_id;
        // 目标节点标识：已有路径复用目标原有 ID（保持外部引用有效），新路径分配新 ID。
        let mut target_ids: HashMap<Vec<usize>, NodeId> = HashMap::new();
        for (path, _) in &src_paths {
            let id = match tgt_by_path.get(path) {
                Some(tn) => tn.id,
                None => {
                    let id = next_id;
                    next_id += 1;
                    id
                }
            };
            target_ids.insert(path.clone(), id);
        }
        // 源子树内部 `LINK="#ID"` 引用的目标文件内 ID（镜像后目标成员也必须可解析）。
        let mut needed: HashSet<String> = HashSet::new();
        for (_, n) in &src_paths {
            for l in n.all_links() {
                if let Some(rest) = l.trim().strip_prefix('#') {
                    let id = rest.trim();
                    if !id.is_empty() {
                        needed.insert(id.to_string());
                    }
                }
            }
        }
        // 每个路径对应的目标文件内 ID：保留已有目标的 ID；新节点按需分配新的唯一 ID。
        let mut target_file_ids: HashMap<Vec<usize>, Option<String>> = HashMap::new();
        for (path, src_n) in &src_paths {
            let existing = tgt_by_path
                .get(path)
                .and_then(|n| n.file_id.clone())
                .filter(|s| !s.trim().is_empty());
            let src_fid = src_n.file_id.clone().filter(|s| !s.trim().is_empty());
            let needs_id = src_fid.is_some()
                || src_fid
                    .as_deref()
                    .map(|f| needed.contains(f))
                    .unwrap_or(false);
            let tfid = match existing {
                Some(f) => Some(f),
                None if needs_id => {
                    let tid = target_ids.get(path).copied().unwrap_or(0);
                    Some(alloc_clone_file_id(tid, &mut used))
                }
                None => None,
            };
            target_file_ids.insert(path.clone(), tfid);
        }
        let mut node_map: HashMap<NodeId, NodeId> = HashMap::new();
        let mut file_map: HashMap<String, String> = HashMap::new();
        let mut target_runtime_file: HashMap<NodeId, String> = HashMap::new();
        for (path, src_n) in &src_paths {
            let tid = target_ids[path];
            node_map.insert(src_n.id, tid);
            if let Some(tf) = target_file_ids.get(path).and_then(|x| x.as_ref()) {
                target_runtime_file.insert(tid, tf.clone());
            }
            if let (Some(sf), Some(tf)) = (
                src_n.file_id.as_deref(),
                target_file_ids.get(path).and_then(|x| x.as_deref()),
            ) {
                if !sf.trim().is_empty() {
                    file_map.insert(sf.to_string(), tf.to_string());
                }
            }
        }
        let mirror = MirrorData {
            src_by_path,
            tgt_by_path,
            target_ids,
            target_file_ids,
            node_map,
            file_map,
            target_runtime_file,
        };
        let mut new_root = mirror.build(&[], &source_root);
        // 目标成员自身的位置、折叠状态与解析风险提示不随内容同步。
        new_root.position = target_root.position.clone();
        new_root.folded = target_root.folded;
        new_root.save_risks = target_root.save_risks.clone();
        self.next_id = next_id;
        let mut replacement = Some(new_root);
        replace_node_in_place(&mut self.root, target, &mut replacement)
    }
}

/// 去重并排序克隆不支持原因，保证警告/保存风险文案稳定（N-02）。
fn dedup_clone_reasons(mut reasons: Vec<CloneUnsupportedReason>) -> Vec<CloneUnsupportedReason> {
    reasons.sort();
    reasons.dedup();
    reasons
}

/// 克隆镜像所需的路径对应关系与引用映射（T42）。
struct MirrorData {
    src_by_path: HashMap<Vec<usize>, Node>,
    tgt_by_path: HashMap<Vec<usize>, Node>,
    target_ids: HashMap<Vec<usize>, NodeId>,
    target_file_ids: HashMap<Vec<usize>, Option<String>>,
    node_map: HashMap<NodeId, NodeId>,
    file_map: HashMap<String, String>,
    target_runtime_file: HashMap<NodeId, String>,
}

impl MirrorData {
    /// 按源子树结构递归构造目标成员子树（保留已有目标节点的运行期/文件内 ID）。
    fn build(&self, path: &[usize], src_n: &Node) -> Node {
        let key = path.to_vec();
        let mut n = src_n.clone();
        // N-02：镜像副本不携带 FreeMind 克隆 hook 原文（关系由运行期 CloneGroup/保存生成）。
        crate::clone_persist::strip_clone_hooks_from_node(&mut n);
        if let Some(&id) = self.target_ids.get(&key) {
            n.id = id;
        }
        n.file_id = self.target_file_ids.get(&key).cloned().flatten();
        // 折叠/时间戳/过滤隐藏属于各成员自身的运行期状态：已有目标保持自己的值，
        // 新节点默认展开并由应用按 T41 补记时间戳（不把源节点的时间戳复制过去）。
        match self.tgt_by_path.get(&key) {
            Some(t) => {
                n.folded = t.folded;
                n.created = t.created.clone();
                n.modified = t.modified.clone();
            }
            None => {
                n.folded = false;
                n.created = None;
                n.modified = None;
            }
        }
        n.filter_hidden = false;
        n.position = None;
        n.save_risks.clear();
        if let Some(link) = n.link.as_mut() {
            *link = remap_clone_link(link, &self.file_map);
        }
        for l in &mut n.extra_links {
            *l = remap_clone_link(l, &self.file_map);
        }
        for a in &mut n.arrowlinks {
            if let Some(t) = a.target {
                if let Some(&nt) = self.node_map.get(&t) {
                    a.target = Some(nt);
                    if let Some(tf) = self.target_runtime_file.get(&nt) {
                        a.destination = tf.clone();
                    }
                }
            }
        }
        let child_count = src_n.children.len();
        n.children = Vec::with_capacity(child_count);
        for i in 0..child_count {
            let mut child_path = path.to_vec();
            child_path.push(i);
            let Some(child_src) = self.src_by_path.get(&child_path) else {
                continue;
            };
            n.children.push(self.build(&child_path, child_src));
        }
        n
    }
}

/// 收集子树全部节点及其相对路径（先序；路径为从根开始的下标序列，T42）。
fn collect_subtree_paths(root: &Node) -> Vec<(Vec<usize>, Node)> {
    fn rec(n: &Node, path: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, Node)>) {
        out.push((path.clone(), n.clone()));
        for (i, c) in n.children.iter().enumerate() {
            path.push(i);
            rec(c, path, out);
            path.pop();
        }
    }
    let mut out = Vec::new();
    let mut path = Vec::new();
    rec(root, &mut path, &mut out);
    out
}

/// 分配一个不与现有 ID 冲突的克隆文件内 ID（T42）。
fn alloc_clone_file_id(runtime: NodeId, used: &mut HashSet<String>) -> String {
    let base = format!("ID_{runtime}");
    let mut candidate = base.clone();
    let mut i = 1;
    while !used.insert(candidate.clone()) {
        candidate = format!("{base}_{i}");
        i += 1;
    }
    candidate
}

/// 按原则替换树中指定运行期 ID 的节点（保留其所在位置，T42 回滚/镜像）。
fn replace_node_in_place(node: &mut Node, id: NodeId, replacement: &mut Option<Node>) -> bool {
    if node.id == id {
        if let Some(r) = replacement.take() {
            *node = r;
            return true;
        }
        return false;
    }
    for c in &mut node.children {
        if replace_node_in_place(c, id, replacement) {
            return true;
        }
    }
    false
}

/// 重量化克隆复制链接：`#文件内ID` 指向副本中对应节点时改成新的文件内 ID（T42）。
fn remap_clone_link(link: &str, file_map: &HashMap<String, String>) -> String {
    if let Some(rest) = link.trim().strip_prefix('#') {
        if let Some(new_id) = file_map.get(rest.trim()) {
            return format!("#{new_id}");
        }
    }
    link.to_string()
}

/// 构造克隆节点的完整副本（新的运行期 ID 与唯一文件内 ID；内部链接/箭头改指副本对应节点）。
///
/// 与普通复制（`insert_subtree` 清除文件 ID 与箭头）分开：克隆副本必须保留可解析的
/// 内部引用，才能与源节点保持同样的内容语义。
fn build_clone_copy(
    original: &Node,
    next_id: &mut NodeId,
    used_file_ids: &mut HashSet<String>,
) -> Node {
    let mut node_map: HashMap<NodeId, NodeId> = HashMap::new();
    let mut file_map: HashMap<String, String> = HashMap::new();
    let mut runtime_file: HashMap<NodeId, String> = HashMap::new();
    fn allocate(
        src: &Node,
        next_id: &mut NodeId,
        used: &mut HashSet<String>,
        node_map: &mut HashMap<NodeId, NodeId>,
        file_map: &mut HashMap<String, String>,
        runtime_file: &mut HashMap<NodeId, String>,
    ) -> Node {
        let mut dst = src.clone();
        dst.id = *next_id;
        *next_id += 1;
        // N-02：克隆副本不携带原始 FreeMind 克隆 hook（避免复制出错误的关系引用）。
        crate::clone_persist::strip_clone_hooks_from_node(&mut dst);
        // 过滤隐藏是当前文档的临时视图状态，不复制到克隆。
        dst.filter_hidden = false;
        node_map.insert(src.id, dst.id);
        dst.save_risks.clear();
        dst.file_id = None;
        if let Some(old_fid) = src.file_id.as_deref().filter(|s| !s.trim().is_empty()) {
            let new_fid = alloc_clone_file_id(dst.id, used);
            dst.file_id = Some(new_fid.clone());
            file_map.insert(old_fid.to_string(), new_fid.clone());
            runtime_file.insert(dst.id, new_fid);
        }
        dst.children = src
            .children
            .iter()
            .map(|c| allocate(c, next_id, used, node_map, file_map, runtime_file))
            .collect();
        dst
    }
    let mut copy = allocate(
        original,
        next_id,
        used_file_ids,
        &mut node_map,
        &mut file_map,
        &mut runtime_file,
    );
    fn remap(
        n: &mut Node,
        node_map: &HashMap<NodeId, NodeId>,
        file_map: &HashMap<String, String>,
        runtime_file: &HashMap<NodeId, String>,
    ) {
        if let Some(link) = n.link.as_mut() {
            *link = remap_clone_link(link, file_map);
        }
        for l in &mut n.extra_links {
            *l = remap_clone_link(l, file_map);
        }
        for a in &mut n.arrowlinks {
            if let Some(t) = a.target {
                if let Some(&nt) = node_map.get(&t) {
                    a.target = Some(nt);
                    if let Some(tf) = runtime_file.get(&nt) {
                        a.destination = tf.clone();
                    }
                }
            }
        }
        for c in &mut n.children {
            remap(c, node_map, file_map, runtime_file);
        }
    }
    remap(&mut copy, &node_map, &file_map, &runtime_file);
    copy
}

/// 克隆子树规范化签名（T42）：忽略运行期 ID、文件内 ID 具体值、折叠、位置、时间戳与
/// 解析风险，把子树内部的 `LINK="#ID"` 与箭头解析目标规范化为相对路径，便于比较
/// 多个成员的内容是否一致（即使它们各自拥有不同的文件内 ID）。
fn clone_signature(root: &Node) -> String {
    use std::fmt::Write as _;
    let mut id_paths: HashMap<NodeId, String> = HashMap::new();
    let mut file_paths: HashMap<String, String> = HashMap::new();
    fn collect(
        n: &Node,
        path: &str,
        ids: &mut HashMap<NodeId, String>,
        files: &mut HashMap<String, String>,
    ) {
        ids.insert(n.id, path.to_string());
        if let Some(f) = n.file_id.as_deref().filter(|s| !s.trim().is_empty()) {
            files.insert(f.to_string(), path.to_string());
        }
        for (i, c) in n.children.iter().enumerate() {
            collect(c, &format!("{path}/{i}"), ids, files);
        }
    }
    collect(root, "", &mut id_paths, &mut file_paths);
    fn normalize_link(link: &str, files: &HashMap<String, String>) -> String {
        if let Some(rest) = link.trim().strip_prefix('#') {
            if let Some(p) = files.get(rest.trim()) {
                return format!("in:{p}");
            }
        }
        format!("raw:{link:?}")
    }
    fn write(
        n: &Node,
        path: &str,
        ids: &HashMap<NodeId, String>,
        files: &HashMap<String, String>,
        out: &mut String,
    ) {
        let _ = writeln!(out, "node@{path}");
        let _ = writeln!(out, "text={:?}", n.text);
        let _ = writeln!(out, "color={:?}", n.color);
        let _ = writeln!(out, "background={:?}", n.background);
        let _ = writeln!(out, "style={:?}", n.style);
        // T32/T35：外观、连线与云框字段同样参与克隆同步比较。
        let _ = writeln!(out, "max_width={:?}", n.max_width);
        let _ = writeln!(out, "wrap={:?}", n.wrap);
        let _ = writeln!(out, "padding_x={:?}", n.padding_x);
        let _ = writeln!(out, "padding_y={:?}", n.padding_y);
        let _ = writeln!(out, "border_color={:?}", n.border_color);
        let _ = writeln!(out, "border_width={:?}", n.border_width);
        let _ = writeln!(out, "border_dash={:?}", n.border_dash);
        let _ = writeln!(out, "font={:?}", n.font);
        let _ = writeln!(out, "icons={:?}", n.icons);
        let _ = writeln!(out, "cloud={:?}", n.cloud);
        let _ = writeln!(out, "cloud_shape={:?}", n.cloud_shape);
        let _ = writeln!(out, "edge={:?}", n.edge);
        let _ = writeln!(out, "note={:?}", n.note);
        let _ = writeln!(out, "note_html={:?}", n.note_html);
        let _ = writeln!(out, "rich_html={:?}", n.rich_html);
        let _ = writeln!(out, "attributes={:?}", n.attributes);
        let _ = writeln!(out, "extra_attrs={:?}", n.extra_attrs);
        let _ = writeln!(out, "extra_xml={:?}", n.extra_xml);
        for l in n.all_links() {
            let _ = writeln!(out, "link={}", normalize_link(l, files));
        }
        for a in &n.arrowlinks {
            let target = match a.target {
                Some(t) => ids
                    .get(&t)
                    .map(|p| format!("in:{p}"))
                    .unwrap_or_else(|| format!("out:{t}")),
                None => "unresolved".to_string(),
            };
            let destination = if a.target.is_some() && a.target.and_then(|t| ids.get(&t)).is_some()
            {
                String::new()
            } else {
                a.destination.clone()
            };
            let _ = writeln!(
                out,
                "arrow={target}|{:?}|{:?}|{:?}|{:?}|{:?}",
                destination, a.start_arrow, a.end_arrow, a.color, a.extra_attrs
            );
        }
        for (i, c) in n.children.iter().enumerate() {
            write(c, &format!("{path}/{i}"), ids, files, out);
        }
    }
    let mut out = String::new();
    write(root, "", &id_paths, &file_paths, &mut out);
    out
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

    // -----------------------------------------------------------------------
    // T38 多链接 / T39 箭头编辑 / T42 克隆节点
    // -----------------------------------------------------------------------

    #[test]
    fn t39_箭头编辑保留未知属性并规范化控制点() {
        assert_eq!(parse_inclination("677;0;"), Some((677.0, 0.0)));
        assert_eq!(parse_inclination("-12.5; 3.25"), Some((-12.5, 3.25)));
        assert!(parse_inclination("abc;1").is_none());
        assert!(parse_inclination("NaN;0").is_none());
        assert!(parse_inclination("1").is_none());
        assert_eq!(format_inclination((677.0, 0.0)), "677;0;");
        assert_eq!(format_inclination((-12.5, 3.25)), "-12.5;3.25;");

        let mut arrow = ArrowLink {
            destination: "ID_target".into(),
            target: Some(7),
            start_arrow: Some("None".into()),
            end_arrow: Some("Default".into()),
            color: None,
            extra_attrs: vec![
                ("ID".into(), "Arrow_ID_1".into()),
                ("SHAPE".into(), "LINE".into()),
                ("STARTINCLINATION".into(), "10;0;".into()),
                ("ENDINCLINATION".into(), "20;0;".into()),
                ("CUSTOM".into(), "keep".into()),
            ],
        };
        assert_eq!(
            ArrowDirection::from_link(&arrow),
            Some(ArrowDirection::Forward)
        );
        assert!(!arrow.start_arrow_visible());
        assert!(arrow.end_arrow_visible());

        let edit = ArrowLinkEdit {
            start_arrow: Some("Default".into()),
            end_arrow: Some("Default".into()),
            color: Some("#ff0000".into()),
            shape: Some("CUBIC_CURVE".into()),
            start_inclination: Some(format_inclination((-30.0, 12.0))),
            end_inclination: Some(format_inclination((40.0, -8.0))),
        };
        assert!(edit.apply(&mut arrow));
        assert_eq!(
            ArrowDirection::from_link(&arrow),
            Some(ArrowDirection::Both)
        );
        assert_eq!(arrow.color.as_deref(), Some("#ff0000"));
        assert_eq!(arrow.shape(), Some("CUBIC_CURVE"));
        assert_eq!(arrow.start_inclination(), Some((-30.0, 12.0)));
        assert_eq!(arrow.end_inclination(), Some((40.0, -8.0)));
        assert_eq!(arrow.destination, "ID_target");
        assert_eq!(arrow.target, Some(7));
        assert_eq!(arrow.extra_value("ID"), Some("Arrow_ID_1"));
        assert_eq!(arrow.extra_value("CUSTOM"), Some("keep"));
        assert!(arrow.extra_attrs.iter().any(|(k, _)| k == "ID"));
        // 相同内容再次应用不发生变化
        assert!(!edit.apply(&mut arrow));
        // 未知属性顺序与内容保持；只改指定扩展属性
        let keys: Vec<&str> = arrow.extra_attrs.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "ID",
                "SHAPE",
                "STARTINCLINATION",
                "ENDINCLINATION",
                "CUSTOM"
            ]
        );
        // 清空可编辑字段：恢复默认/移除，但未知属性原样保留
        let clear = ArrowLinkEdit::default();
        assert!(clear.apply(&mut arrow));
        assert!(arrow.color.is_none());
        assert!(arrow.shape().is_none());
        assert_eq!(arrow.start_inclination(), None);
        assert_eq!(arrow.end_inclination(), None);
        assert_eq!(arrow.start_arrow, None);
        assert_eq!(arrow.end_arrow, None);
        assert_eq!(arrow.extra_value("ID"), Some("Arrow_ID_1"));
        assert_eq!(arrow.extra_value("CUSTOM"), Some("keep"));
        assert_eq!(arrow.destination, "ID_target");

        // 方向预设与默认箭头显示规则
        assert_eq!(ArrowDirection::Backward.start_arrow(), "Default");
        assert_eq!(ArrowDirection::Backward.end_arrow(), "None");
        let mut none_arrow = ArrowLink {
            start_arrow: Some("None".into()),
            end_arrow: Some("None".into()),
            ..Default::default()
        };
        assert_eq!(
            ArrowDirection::from_link(&none_arrow),
            Some(ArrowDirection::None)
        );
        assert!(!none_arrow.end_arrow_visible());
        // 缺失终点箭头属性按 FreeMind 默认显示箭头；缺失起点不显示
        none_arrow.end_arrow = None;
        assert!(none_arrow.end_arrow_visible());
        assert!(!none_arrow.start_arrow_visible());
        // Freeplane 大写的 NONE 同样视为不显示
        let upper = ArrowLink {
            start_arrow: Some("NONE".into()),
            end_arrow: Some("NONE".into()),
            ..Default::default()
        };
        assert!(!upper.start_arrow_visible() && !upper.end_arrow_visible());
        // 自定义箭头类型（如 Forward/Diamond）视为显示，不参与四预设识别
        let custom = ArrowLink {
            start_arrow: Some("Diamond".into()),
            end_arrow: Some("Forward".into()),
            ..Default::default()
        };
        assert!(custom.start_arrow_visible() && custom.end_arrow_visible());
        assert_eq!(ArrowDirection::from_link(&custom), None);
    }

    #[test]
    fn t38_节点多链接模型操作() {
        let mut node = Node::new(1, "n");
        assert!(node.add_link_value("https://a"));
        assert_eq!(node.link.as_deref(), Some("https://a"));
        assert!(node.add_link_value("#ID_b"));
        assert_eq!(node.extra_links, vec!["#ID_b".to_string()]);
        assert!(!node.add_link_value("https://a"));
        assert!(!node.add_link_value("   "));
        assert_eq!(node.all_links(), vec!["https://a", "#ID_b"]);
        assert_eq!(node.primary_link(), Some("https://a"));
        // 提升第二条为主链接
        assert!(node.promote_link(1));
        assert_eq!(node.link.as_deref(), Some("#ID_b"));
        assert_eq!(node.extra_links, vec!["https://a".to_string()]);
        assert!(!node.promote_link(0));
        assert!(!node.promote_link(9));
        // 删除主链接后自动提升额外链接
        assert!(node.remove_link_at(0));
        assert_eq!(node.link.as_deref(), Some("https://a"));
        assert!(node.extra_links.is_empty());
        assert!(node.remove_link_at(0));
        assert!(node.link.is_none());
        assert!(!node.remove_link_at(0));
        // 额外链接参与节点内容比较（T41 时间戳更新依据）
        let mut a = Node::new(1, "同");
        let mut b = Node::new(2, "同");
        a.extra_links = vec!["x".into()];
        assert!(!a.same_own_content(&b));
        b.extra_links = vec!["x".into()];
        assert!(a.same_own_content(&b));
    }

    #[test]
    fn t42_克隆节点创建双向同步与内部引用重映射() {
        let mut map = MindMap::with_root_text("根");
        let root = map.root.id;
        let a = map.add_child(root, "源分支", None).unwrap();
        let a1 = map.add_child(a, "源子", None).unwrap();
        let external = map.add_child(root, "外部", None).unwrap();
        map.find_mut(a).unwrap().file_id = Some("ID_A".into());
        map.find_mut(a1).unwrap().file_id = Some("ID_A1".into());
        map.find_mut(external).unwrap().file_id = Some("ID_EXT".into());
        map.find_mut(a1).unwrap().note = Some("备注".into());
        map.find_mut(a).unwrap().link = Some("#ID_A1".into());
        map.find_mut(a1).unwrap().extra_links = vec!["https://example.com".into()];
        map.find_mut(a1).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_EXT".into(),
            target: Some(external),
            start_arrow: Some("None".into()),
            end_arrow: Some("Default".into()),
            color: Some("#00ff00".into()),
            extra_attrs: vec![
                ("ID".into(), "Arrow_ID_1".into()),
                ("STARTINCLINATION".into(), "10;0;".into()),
            ],
        });
        map.find_mut(a).unwrap().arrowlinks.push(ArrowLink {
            destination: "ID_A1".into(),
            target: Some(a1),
            start_arrow: Some("None".into()),
            end_arrow: Some("Default".into()),
            color: None,
            extra_attrs: Vec::new(),
        });

        let clone_id = map.clone_node_after(a).unwrap();
        assert_ne!(clone_id, a);
        assert_eq!(map.clone_group_count(), 1);
        assert_eq!(map.clone_members_of(a).unwrap(), vec![a, clone_id]);
        assert_eq!(map.clone_members_of(clone_id).unwrap(), vec![a, clone_id]);
        assert!(!map.is_clone_member(a1), "成员后代不是成员根");
        assert_eq!(map.clone_involvement(a1), Some(a));
        // 克隆插在源节点之后
        let root_children = &map.root.children;
        let pos_src = root_children.iter().position(|n| n.id == a).unwrap();
        assert_eq!(root_children[pos_src + 1].id, clone_id);
        let clone = map.find(clone_id).unwrap().clone();
        let source = map.find(a).unwrap().clone();
        assert_eq!(clone.text, "源分支");
        assert!(clone.file_id.is_some());
        assert_ne!(
            clone.file_id, source.file_id,
            "克隆必须获得新的唯一文件内 ID"
        );
        assert_eq!(clone.children.len(), 1);
        let clone_child = clone.children[0].clone();
        assert_eq!(clone_child.text, "源子");
        assert_eq!(clone_child.note.as_deref(), Some("备注"));
        assert_ne!(clone_child.id, a1);
        assert_ne!(clone_child.file_id, map.find(a1).unwrap().file_id);
        // 内部 LINK 改指克隆子树中的对应节点；外部额外链接不变
        assert_eq!(
            clone.link.as_deref(),
            Some(format!("#{}", clone_child.file_id.clone().unwrap()).as_str())
        );
        assert_eq!(
            clone_child.extra_links,
            vec!["https://example.com".to_string()]
        );
        // 外部箭头保持目标；内部箭头改指克隆子节点；未知扩展属性保留
        assert_eq!(clone_child.arrowlinks[0].target, Some(external));
        assert_eq!(
            clone_child.arrowlinks[0].extra_value("ID"),
            Some("Arrow_ID_1")
        );
        assert_eq!(
            clone_child.arrowlinks[0].extra_value("STARTINCLINATION"),
            Some("10;0;")
        );
        assert_eq!(clone.arrowlinks[0].target, Some(clone_child.id));
        assert_eq!(
            map.find(a).unwrap().arrowlinks[0].target,
            Some(a1),
            "源节点自身引用不应被克隆改写"
        );
        assert_eq!(
            map.find(a).unwrap().children[0].id,
            a1,
            "源子树节点未被替换"
        );
        // 成员内容一致时同步无操作
        assert!(map.sync_clones().is_empty());
        assert_eq!(map.find(clone_id).unwrap().text, "源分支");
        let clone_fid = clone.file_id.clone();
        let clone_child_id = clone_child.id;
        let clone_child_fid = clone_child.file_id.clone();

        // 1) 编辑源子树 -> 同步到克隆
        map.find_mut(a).unwrap().text = "源分支改".into();
        map.find_mut(a1).unwrap().text = "源子改".into();
        let notes = map.sync_clones();
        assert!(notes.is_empty(), "notes={notes:?}");
        assert_eq!(map.find(clone_id).unwrap().text, "源分支改");
        assert_eq!(map.find(clone_id).unwrap().children[0].text, "源子改");
        assert_eq!(map.find(clone_id).unwrap().file_id, clone_fid);
        assert_eq!(map.find(clone_id).unwrap().children[0].id, clone_child_id);
        assert_eq!(
            map.find(clone_id).unwrap().children[0].file_id,
            clone_child_fid
        );
        assert_eq!(
            map.find(clone_id).unwrap().children[0].arrowlinks[0].target,
            Some(external)
        );

        // 2) 在克隆子树新增子节点并编辑 -> 反向同步回源（源原有子节点 ID 不变）
        let clone_new = map.add_child(clone_id, "克隆新增", None).unwrap();
        let notes = map.sync_clones();
        assert!(notes.is_empty(), "notes={notes:?}");
        assert_eq!(map.find(a).unwrap().children.len(), 2);
        assert_eq!(map.find(a).unwrap().children[1].text, "克隆新增");
        assert_eq!(map.find(a).unwrap().children[0].id, a1);
        assert_ne!(map.find(a).unwrap().children[1].id, clone_new);
        map.find_mut(clone_new).unwrap().text = "克隆新增改".into();
        let notes = map.sync_clones();
        assert!(notes.is_empty(), "notes={notes:?}");
        assert_eq!(map.find(a).unwrap().children[1].text, "克隆新增改");
        // 源一侧再改，克隆仍跟随
        map.find_mut(a).unwrap().children[1].text = "源新增改".into();
        assert!(map.sync_clones().is_empty());
        assert_eq!(map.find(clone_id).unwrap().children[1].text, "源新增改");
    }

    #[test]
    fn t42_克隆解除独立禁止嵌套与冲突保留原数据() {
        let mut map = MindMap::with_root_text("根");
        let root = map.root.id;
        let a = map.add_child(root, "A", None).unwrap();
        let a1 = map.add_child(a, "A1", None).unwrap();
        map.find_mut(a).unwrap().file_id = Some("ID_A".into());
        map.find_mut(a1).unwrap().file_id = Some("ID_A1".into());
        let c = map.clone_node_after(a).unwrap();
        assert_eq!(map.clone_members_of(a).unwrap().len(), 2);

        // 禁止嵌套/循环：成员、成员后代、包含成员的分支都拒绝，失败不修改文档
        let before = map.total_nodes();
        assert!(map.clone_node_after(c).is_err());
        assert!(map.clone_node_after(a1).is_err());
        assert!(map.clone_node_after(root).is_err());
        // 新建一个包裹源节点的父节点后，再克隆该父节点也会因包含成员而被拒绝
        let wrapper = map.insert_parent(a, "包裹").unwrap();
        assert!(map.clone_node_after(wrapper).is_err());
        assert_eq!(map.total_nodes(), before + 1);
        assert_eq!(map.clone_group_count(), 1);

        // 解除克隆：克隆成为独立节点，双向修改不再同步
        assert!(map.detach_clone(c));
        assert_eq!(map.clone_group_count(), 0);
        assert!(!map.is_clone_member(c));
        map.find_mut(c).unwrap().text = "独立改".into();
        assert!(map.sync_clones().is_empty());
        assert_eq!(map.find(a).unwrap().text, "A");
        assert_eq!(map.find(c).unwrap().text, "独立改");
        map.find_mut(a).unwrap().text = "A改".into();
        assert!(map.sync_clones().is_empty());
        assert_eq!(map.find(c).unwrap().text, "独立改");

        // 重新克隆后，从组内移除源节点（只剩一个成员）时整组移除
        let d = map.clone_node_after(a).unwrap();
        assert!(map.is_clone_member(a) && map.is_clone_member(d));
        assert!(map.detach_clone(a));
        assert_eq!(map.clone_group_count(), 0);
        assert!(!map.is_clone_member(d));

        // 多个成员同时改为不同内容：不猜测、不覆盖，解除并保留各自数据
        let mut m2 = MindMap::with_root_text("根");
        let r2 = m2.root.id;
        let x = m2.add_child(r2, "X", None).unwrap();
        let y = m2.clone_node_after(x).unwrap();
        m2.find_mut(x).unwrap().text = "X改".into();
        m2.find_mut(y).unwrap().text = "Y改".into();
        let notes = m2.sync_clones();
        assert!(!notes.is_empty());
        assert!(notes[0].contains("解除"), "notes={notes:?}");
        assert_eq!(m2.clone_group_count(), 0);
        assert_eq!(m2.find(x).unwrap().text, "X改");
        assert_eq!(m2.find(y).unwrap().text, "Y改");

        // 成员被删除：同步时解除克隆组，保留其余成员当前数据（不伪装同步成功）
        let mut m3 = MindMap::with_root_text("根");
        let r3 = m3.root.id;
        let p = m3.add_child(r3, "P", None).unwrap();
        let q = m3.clone_node_after(p).unwrap();
        m3.find_mut(p).unwrap().text = "P改".into();
        assert!(m3.remove_node(q).is_some());
        let notes = m3.sync_clones();
        assert!(!notes.is_empty());
        assert_eq!(m3.clone_group_count(), 0);
        assert_eq!(m3.find(p).unwrap().text, "P改");
        assert!(!m3.is_clone_member(p));

        // 成员子树重叠（把克隆移入源子树形成循环）：解除并保留各节点数据
        let mut m4 = MindMap::with_root_text("根");
        let r4 = m4.root.id;
        let u = m4.add_child(r4, "U", None).unwrap();
        let v = m4.clone_node_after(u).unwrap();
        m4.find_mut(u).unwrap().text = "U改".into();
        m4.find_mut(v).unwrap().text = "V改".into();
        assert!(m4.move_node(v, u, 0));
        let notes = m4.sync_clones();
        assert!(!notes.is_empty());
        assert_eq!(m4.clone_group_count(), 0);
        assert_eq!(m4.find(u).unwrap().text, "U改");
        assert_eq!(m4.find(v).unwrap().text, "V改");
        assert_eq!(m4.parent_of(v), Some(u), "同步失败不改动已有结构");
    }

    #[test]
    fn t42_克隆关系持久化并在重开后同步() {
        let mut map = MindMap::with_root_text("根");
        let root = map.root.id;
        let a = map.add_child(root, "源", None).unwrap();
        let _a1 = map.add_child(a, "子", None).unwrap();
        map.find_mut(a).unwrap().file_id = Some("ID_SRC".into());
        let c = map.clone_node_after(a).unwrap();
        map.find_mut(a).unwrap().text = "源改".into();
        assert!(map.sync_clones().is_empty());
        assert_eq!(map.find(c).unwrap().text, "源改");
        let clone_id = map.clone_groups[0].clone_id.clone();
        assert_eq!(clone_id, "CLONE_1");
        // N-02：保存时写出 FreeMind 完整克隆 hook（每个成员一个，共享 CLONE_ID/CLONE_IDS）
        let xml = crate::mm::to_xml(&map).unwrap();
        assert_eq!(
            xml.matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
                .count(),
            2,
            "{xml}"
        );
        assert_eq!(xml.matches("CLONE_IDS=\"").count(), 2, "{xml}");
        assert_eq!(xml.matches("CLONE_ITSELF=\"true\"").count(), 2, "{xml}");
        assert_eq!(xml.matches(&format!("CLONE_ID=\"{clone_id}\"")).count(), 2);
        let mut again = crate::mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(again.clone_group_count(), 1);
        assert!(again.unsupported_clone_hooks.is_empty());
        assert_eq!(again.clone_groups[0].clone_id, clone_id);
        let src = again.find_by_file_id("ID_SRC").expect("源节点 ID 保留");
        assert_eq!(again.root.children[0].id, src);
        assert_eq!(again.root.children[0].text, "源改");
        assert_eq!(again.root.children[0].children[0].text, "子");
        let sib_id = again.root.children[1].id;
        assert_eq!(again.root.children[1].text, "源改");
        assert_eq!(again.root.children[1].children.len(), 1);
        assert_eq!(again.root.children[1].children[0].text, "子");
        assert!(again.root.children[1].file_id.is_some());
        assert_ne!(again.root.children[1].file_id.as_deref(), Some("ID_SRC"));
        assert_eq!(again.clone_members_of(src).unwrap(), vec![src, sib_id]);
        // 重开后仍双向同步
        again.find_mut(src).unwrap().text = "重开改".into();
        assert!(again.sync_clones().is_empty());
        assert_eq!(again.find(sib_id).unwrap().text, "重开改");
        again.find_mut(sib_id).unwrap().text = "克隆改".into();
        assert!(again.sync_clones().is_empty());
        assert_eq!(again.find(src).unwrap().text, "克隆改");
        // 再次保存保持同一 CLONE_ID 与更新后的成员列表
        let xml2 = crate::mm::to_xml(&again).unwrap();
        assert_eq!(xml2.matches(&format!("CLONE_ID=\"{clone_id}\"")).count(), 2);
        assert_eq!(
            xml2.matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
                .count(),
            2
        );
        let reopened2 = crate::mm::parse(xml2.as_bytes()).unwrap();
        assert_eq!(reopened2.clone_group_count(), 1);
        assert_eq!(reopened2.clone_groups[0].clone_id, clone_id);

        // 新建克隆且源节点原本没有文件内 ID：保存时为两个成员补 ID 并写 hook，重开后恢复。
        let mut fresh = MindMap::with_root_text("新根");
        let fr = fresh.root.id;
        let x = fresh.add_child(fr, "新源", None).unwrap();
        let y = fresh.clone_node_after(x).unwrap();
        assert!(fresh.find(x).unwrap().file_id.is_none());
        let xml = crate::mm::to_xml(&fresh).unwrap();
        assert_eq!(
            xml.matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
                .count(),
            2,
            "{xml}"
        );
        let mut again = crate::mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(again.clone_group_count(), 1);
        let members = again
            .clone_members_of(again.root.children[0].id)
            .expect("源节点应恢复为克隆成员");
        assert_eq!(members.len(), 2);
        again.find_mut(members[0]).unwrap().text = "新源改".into();
        assert!(again.sync_clones().is_empty());
        assert_eq!(again.find(members[1]).unwrap().text, "新源改");
        assert!(again.find_by_file_id(&format!("ID_{y}")).is_some());
    }

    #[test]
    fn t42_克隆同步覆盖富文本备注图片引用与外观字段() {
        let mut map = MindMap::with_root_text("根");
        let root = map.root.id;
        let a = map.add_child(root, "源", None).unwrap();
        let _child = map.add_child(a, "子", None).unwrap();
        {
            let n = map.find_mut(a).unwrap();
            n.file_id = Some("ID_RICH".into());
            n.rich_html = Some(
                "<html><body><p><b>标题</b></p><table><tr><td>格</td></tr></table><img src=\"images/pic.png\"/></body></html>".into(),
            );
            n.note = Some("旧备注".into());
            n.note_html = Some(
                "<html><body><p>旧备注</p><table><tr><td>甲</td></tr></table></body></html>".into(),
            );
            n.max_width = Some(320.0);
            n.wrap = Some(false);
            n.padding_x = Some(12.0);
            n.padding_y = Some(6.0);
            n.border_color = Some("#112233".into());
            n.border_width = Some(2.0);
            n.border_dash = Some("DASHES".into());
            n.cloud_shape = Some("STAR".into());
            n.link = Some("https://example.com".into());
            n.extra_links = vec!["#ID_EXT".into()];
            n.arrowlinks.push(ArrowLink {
                destination: "ID_EXT".into(),
                target: None,
                start_arrow: Some("Default".into()),
                end_arrow: Some("None".into()),
                color: Some("#00ff00".into()),
                extra_attrs: vec![
                    ("ID".into(), "Arrow_ID_rich".into()),
                    ("SHAPE".into(), "LINE".into()),
                    ("STARTINCLINATION".into(), "5;6;".into()),
                ],
            });
        }
        let clone = map.clone_node_after(a).unwrap();
        assert_eq!(
            map.find(clone).unwrap().rich_html,
            map.find(a).unwrap().rich_html
        );
        assert_eq!(
            map.find(clone).unwrap().note_html,
            map.find(a).unwrap().note_html
        );
        // 标题/备注（含表格与图片引用）与 T32/T35 外观字段变化同步到克隆
        {
            let n = map.find_mut(a).unwrap();
            n.rich_html = Some(
                "<html><body><p><b>新标题</b></p><table><tr><td>新格</td></tr></table><img src=\"images/new.png\"/></body></html>".into(),
            );
            n.note = Some("新备注".into());
            n.note_html = Some(
                "<html><body><p>新备注</p><table><tr><td>乙</td></tr></table></body></html>".into(),
            );
            n.max_width = Some(400.0);
            n.wrap = Some(true);
            n.padding_x = Some(20.0);
            n.border_color = Some("#abcdef".into());
            n.border_width = Some(3.0);
            n.border_dash = Some("SOLID".into());
            n.cloud_shape = Some("ARC".into());
            n.extra_links = vec!["#ID_EXT".into(), "docs/说明.md".into()];
        }
        let notes = map.sync_clones();
        assert!(notes.is_empty(), "notes={notes:?}");
        let c = map.find(clone).unwrap();
        assert_eq!(
            c.rich_html.as_deref(),
            Some("<html><body><p><b>新标题</b></p><table><tr><td>新格</td></tr></table><img src=\"images/new.png\"/></body></html>")
        );
        assert_eq!(c.note.as_deref(), Some("新备注"));
        assert_eq!(
            c.note_html.as_deref(),
            Some("<html><body><p>新备注</p><table><tr><td>乙</td></tr></table></body></html>")
        );
        assert_eq!(c.max_width, Some(400.0));
        assert_eq!(c.wrap, Some(true));
        assert_eq!(c.padding_x, Some(20.0));
        assert_eq!(c.border_color.as_deref(), Some("#abcdef"));
        assert_eq!(c.border_width, Some(3.0));
        assert_eq!(c.border_dash.as_deref(), Some("SOLID"));
        assert_eq!(c.cloud_shape.as_deref(), Some("ARC"));
        assert_eq!(
            c.extra_links,
            vec!["#ID_EXT".to_string(), "docs/说明.md".to_string()]
        );
        // 箭头未知属性、形状与控制点倾斜也随克隆同步保持一致
        let arrow = &c.arrowlinks[0];
        assert_eq!(arrow.extra_value("ID"), Some("Arrow_ID_rich"));
        assert_eq!(arrow.shape(), Some("LINE"));
        assert_eq!(arrow.start_inclination(), Some((5.0, 6.0)));
        assert_eq!(arrow.start_arrow.as_deref(), Some("Default"));
        assert_eq!(arrow.end_arrow.as_deref(), Some("None"));
        assert!(map.sync_clones().is_empty());
    }

    const FREEMIND_CLONE_3: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<map version="1.0.1">
  <node TEXT="根" ID="ID_ROOT">
    <node TEXT="节点" ID="ID_A">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_ABC" CLONE_IDS="ID_A,ID_B,ID_C," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="子" ID="ID_A1"/>
    </node>
    <node TEXT="节点" ID="ID_B">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_ABC" CLONE_IDS="ID_A,ID_B,ID_C," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="子" ID="ID_B1"/>
    </node>
    <node TEXT="节点" ID="ID_C">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_ABC" CLONE_IDS="ID_A,ID_B,ID_C," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="子" ID="ID_C1"/>
    </node>
  </node>
</map>
"##;

    #[test]
    fn t42_克隆hook三成员恢复解除删除与hook维护() {
        let mut map = crate::mm::parse(FREEMIND_CLONE_3.as_bytes()).unwrap();
        assert_eq!(map.clone_group_count(), 1);
        assert!(map.unsupported_clone_hooks.is_empty());
        let a = map.find_by_file_id("ID_A").unwrap();
        let b = map.find_by_file_id("ID_B").unwrap();
        let c = map.find_by_file_id("ID_C").unwrap();
        assert_eq!(map.clone_members_of(a).unwrap(), vec![a, b, c]);
        assert_eq!(map.clone_groups[0].clone_id, "CLONE_ABC");
        // 重开后编辑任一成员子节点 → 三成员同步；修改一个成员根文本 → 全组同步
        let b_child = map.find(b).unwrap().children[0].id;
        map.find_mut(b_child).unwrap().text = "子改".into();
        assert!(map.sync_clones().is_empty());
        for id in [a, b, c] {
            assert_eq!(map.find(id).unwrap().children[0].text, "子改");
        }
        map.find_mut(b).unwrap().text = "乙改".into();
        assert!(map.sync_clones().is_empty());
        assert_eq!(map.find(a).unwrap().text, "乙改");
        assert_eq!(map.find(c).unwrap().text, "乙改");
        // 解除一个成员：剩余成员继续同组同步并保留 CLONE_ID；hook 只写剩余成员
        assert!(map.detach_clone(b));
        assert_eq!(map.clone_groups[0].clone_id, "CLONE_ABC");
        assert_eq!(map.clone_members_of(a).unwrap(), vec![a, c]);
        assert!(map.clone_members_of(b).is_none());
        map.find_mut(a).unwrap().text = "甲改".into();
        assert!(map.sync_clones().is_empty());
        assert_eq!(map.find(c).unwrap().text, "甲改");
        assert_eq!(map.find(b).unwrap().text, "乙改", "解除的成员不再同步");
        let xml = crate::mm::to_xml(&map).unwrap();
        assert_eq!(
            xml.matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
                .count(),
            2,
            "{xml}"
        );
        assert!(xml.contains("CLONE_ID=\"CLONE_ABC\""), "{xml}");
        assert!(xml.contains("CLONE_IDS=\"ID_A,ID_C,\""), "{xml}");
        assert!(
            !xml.contains("ID_B,"),
            "解除成员的 ID 不应仍在 CLONE_IDS 中"
        );
        let again = crate::mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(again.clone_group_count(), 1);
        assert_eq!(again.clone_groups[0].clone_id, "CLONE_ABC");
        let aa = again.find_by_file_id("ID_A").unwrap();
        let cc = again.find_by_file_id("ID_C").unwrap();
        assert_eq!(again.clone_members_of(aa).unwrap(), vec![aa, cc]);
        assert!(again.find_by_file_id("ID_B").is_some());
        assert!(!again.is_clone_member(again.find_by_file_id("ID_B").unwrap()));

        // 三成员中直接删除一个成员：sync_clones 保留其余两个成员的组与 CLONE_ID
        let mut map = crate::mm::parse(FREEMIND_CLONE_3.as_bytes()).unwrap();
        let a = map.find_by_file_id("ID_A").unwrap();
        let b = map.find_by_file_id("ID_B").unwrap();
        let c = map.find_by_file_id("ID_C").unwrap();
        assert!(map.remove_node(b).is_some());
        assert!(
            map.sync_clones().is_empty(),
            "删除一个成员不应解散剩余 2 成员组"
        );
        assert_eq!(map.clone_group_count(), 1);
        assert_eq!(map.clone_groups[0].clone_id, "CLONE_ABC");
        assert_eq!(map.clone_members_of(a).unwrap(), vec![a, c]);
        map.find_mut(c).unwrap().text = "丙改".into();
        assert!(map.sync_clones().is_empty());
        assert_eq!(map.find(a).unwrap().text, "丙改");
        let xml = crate::mm::to_xml(&map).unwrap();
        assert_eq!(
            xml.matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
                .count(),
            2
        );
        assert!(xml.contains("CLONE_IDS=\"ID_A,ID_C,\""));
    }

    fn freemind_clone_fixture(body: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<map version=\"1.0.1\">\n  <node TEXT=\"根\" ID=\"ID_ROOT\">\n{body}  </node>\n</map>\n"
        )
    }

    #[test]
    fn t42_不支持的克隆hook保护保存风险复制清理与共存() {
        // children-only：不建立运行期同步，原 hook 保留，发出警告与保存风险
        let fixture = freemind_clone_fixture(
            r##"    <node TEXT="甲" ID="ID_CA">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_CH" CLONE_IDS="ID_CA,ID_CB," CLONE_ITSELF="false"/>
      </hook>
      <node TEXT="子" ID="ID_CA1"/>
    </node>
    <node TEXT="乙" ID="ID_CB">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_CH" CLONE_IDS="ID_CA,ID_CB," CLONE_ITSELF="false"/>
      </hook>
    </node>
    <node TEXT="普通" ID="ID_PLAIN"/>
"##,
        );
        let map = crate::mm::parse(fixture.as_bytes()).unwrap();
        assert_eq!(map.clone_group_count(), 0);
        assert_eq!(map.unsupported_clone_hook_count(), 1);
        assert!(map.has_unsupported_clone_hooks());
        assert_eq!(
            map.unsupported_clone_hooks[0].reasons,
            vec![CloneUnsupportedReason::ChildrenOnly]
        );
        let warning = map.clone_compat_warning().expect("应产生保护警告");
        assert!(warning.contains("children-only"), "{warning}");
        let risks = map.save_risks();
        assert!(
            risks.iter().any(|r| r.what.contains("FreeMind")),
            "保存风险应提示不支持的克隆 hook：{risks:?}"
        );
        let ca = map.find_by_file_id("ID_CA").unwrap();
        let plain = map.find_by_file_id("ID_PLAIN").unwrap();
        assert!(map.unsupported_clone_affects(ca));
        assert!(map.unsupported_clone_affects(ca_child(&map, ca)));
        assert!(!map.unsupported_clone_affects(plain));
        let err = map.can_clone_node(ca).unwrap_err();
        assert!(err.contains("FreeMind"), "{err}");
        assert!(map
            .can_clone_node(ca_child(&map, ca))
            .unwrap_err()
            .contains("FreeMind"));
        // 保存原样保留 hook（包括 CLONE_ITSELF=false）
        let xml = crate::mm::to_xml(&map).unwrap();
        assert_eq!(xml.matches("ClonePlugin.properties").count(), 2, "{xml}");
        assert!(xml.contains("CLONE_ITSELF=\"false\""));
        let again = crate::mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(again.clone_group_count(), 0);
        assert_eq!(again.unsupported_clone_hook_count(), 1);
        // 复制/分支导出/插入子树不携带克隆 hook（不伪造关系）
        let copied = map.find(ca).unwrap().clone();
        let mut target = MindMap::with_root_text("目标");
        let tid = target.root.id;
        target.insert_subtree(tid, copied, None).unwrap();
        assert!(!crate::mm::to_xml(&target).unwrap().contains("ClonePlugin"));
        let branch = crate::export::branch_to_mm(&map, ca).unwrap();
        assert!(!branch.contains("ClonePlugin"), "{branch}");

        // 嵌套（outer 成员子树内含 inner 成员）与独立的完整克隆共存：
        // 嵌套组保留原 hook 并保护，外部完整组仍恢复同步。
        let nested = freemind_clone_fixture(
            r##"    <node TEXT="外一" ID="ID_N1">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_OUT" CLONE_IDS="ID_N1,ID_N2," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="内一" ID="ID_I1">
        <hook NAME="accessories/plugins/ClonePlugin.properties">
          <Parameters CLONE_ID="CLONE_IN" CLONE_IDS="ID_I1,ID_I2," CLONE_ITSELF="true"/>
        </hook>
      </node>
    </node>
    <node TEXT="外二" ID="ID_N2">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_OUT" CLONE_IDS="ID_N1,ID_N2," CLONE_ITSELF="true"/>
      </hook>
    </node>
    <node TEXT="内二" ID="ID_I2">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_IN" CLONE_IDS="ID_I1,ID_I2," CLONE_ITSELF="true"/>
      </hook>
    </node>
    <node TEXT="可克隆" ID="ID_S1">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_OK" CLONE_IDS="ID_S1,ID_S2," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="子" ID="ID_S1C"/>
    </node>
    <node TEXT="可克隆" ID="ID_S2">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_OK" CLONE_IDS="ID_S1,ID_S2," CLONE_ITSELF="true"/>
      </hook>
      <node TEXT="子" ID="ID_S2C"/>
    </node>
"##,
        );
        let mut map = crate::mm::parse(nested.as_bytes()).unwrap();
        assert_eq!(map.clone_group_count(), 1, "外部完整组应恢复");
        assert_eq!(map.unsupported_clone_hook_count(), 2, "嵌套两组被保护");
        let s1 = map.find_by_file_id("ID_S1").unwrap();
        let s2 = map.find_by_file_id("ID_S2").unwrap();
        assert_eq!(map.clone_members_of(s1).unwrap(), vec![s1, s2]);
        assert_eq!(map.clone_groups[0].clone_id, "CLONE_OK");
        assert!(map.clone_compat_warning().is_some());
        assert!(map
            .unsupported_clone_hooks
            .iter()
            .all(|u| u.reasons.contains(&CloneUnsupportedReason::NestedOrOverlap)));
        // 完整组同步仍工作
        map.find_mut(s1).unwrap().children[0].text = "子改".into();
        assert!(map.sync_clones().is_empty());
        assert_eq!(map.find(s2).unwrap().children[0].text, "子改");
        let xml = crate::mm::to_xml(&map).unwrap();
        assert_eq!(
            xml.matches("<hook NAME=\"accessories/plugins/ClonePlugin.properties\">")
                .count(),
            6,
            "4 个嵌套原始 hook 保留 + 2 个完整组 hook 生成\n{xml}"
        );
        let again = crate::mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(again.clone_group_count(), 1);
        assert_eq!(again.unsupported_clone_hook_count(), 2);

        // 损坏/缺成员的克隆 hook：原样保留、保护并计入保存风险
        let bad = freemind_clone_fixture(
            r##"    <node TEXT="坏" ID="ID_BAD">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_BAD" CLONE_IDS="ID_BAD," CLONE_ITSELF="maybe"/>
      </hook>
    </node>
    <node TEXT="缺" ID="ID_MISS">
      <hook NAME="accessories/plugins/ClonePlugin.properties">
        <Parameters CLONE_ID="CLONE_MISS" CLONE_IDS="ID_MISS,ID_NOPE," CLONE_ITSELF="true"/>
      </hook>
    </node>
"##,
        );
        let map = crate::mm::parse(bad.as_bytes()).unwrap();
        assert_eq!(map.clone_group_count(), 0);
        assert_eq!(map.unsupported_clone_hook_count(), 2);
        assert!(map
            .unsupported_clone_hooks
            .iter()
            .any(|u| u.reasons.contains(&CloneUnsupportedReason::MalformedHook)));
        assert!(map
            .unsupported_clone_hooks
            .iter()
            .any(|u| u.reasons.contains(&CloneUnsupportedReason::MissingMember)));
        let xml = crate::mm::to_xml(&map).unwrap();
        assert!(xml.contains("CLONE_ITSELF=\"maybe\""), "{xml}");
        assert!(xml.contains("ID_NOPE,"), "{xml}");
        let again = crate::mm::parse(xml.as_bytes()).unwrap();
        assert_eq!(again.clone_group_count(), 0);
        assert_eq!(again.unsupported_clone_hook_count(), 2);
        assert!(again
            .save_risks()
            .iter()
            .any(|r| r.what.contains("FreeMind")));
    }

    fn ca_child(map: &MindMap, id: NodeId) -> NodeId {
        map.find(id).unwrap().children[0].id
    }
}
