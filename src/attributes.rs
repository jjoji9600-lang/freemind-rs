//! 节点属性表显示与注册表辅助（N-03/N-04）。
//!
//! 布局、画布、SVG/PNG/PDF 导出共用本模块的显示规则与尺寸/配色计算，保证
//! “节点下方属性表”在各渲染路径中一致：
//! - 显示模式来自导图级 `<attribute_registry SHOW_ATTRIBUTES="...">`：
//!   `extended`（默认，显示节点全部属性）、`selected`（仅显示注册表中
//!   `VISIBLE="true"` 的属性名）、`hide`（隐藏全部属性表）；
//! - 表宽由节点 `<attribute_layout NAME_WIDTH VALUE_WIDTH>` 决定（默认两列 75px），
//!   一个字号的属性表行高为 `字号 × 1.35 + 4`，表高 = 行数 × 行高。

use crate::model::{AttributeRegistry, Node};
use crate::theme::MapPalette;
use egui::Color32;

/// 属性表默认字号（与 FreeMind `AttributeRegistry` 的 12 一致）。
pub(crate) const ATTR_DEFAULT_FONT_SIZE: f32 = 12.0;
/// 属性表字号下限/上限（避免异常文件把表格撑得不可用）。
pub(crate) const ATTR_FONT_MIN: f32 = 6.0;
pub(crate) const ATTR_FONT_MAX: f32 = 48.0;
/// 列宽下限/上限（像素）。
pub(crate) const ATTR_COLUMN_MIN: f32 = 20.0;
pub(crate) const ATTR_COLUMN_MAX: f32 = 600.0;
/// 单元格左右文字内边距。
pub(crate) const ATTR_CELL_PAD_X: f32 = 4.0;

/// 属性表显示模式（由注册表 `SHOW_ATTRIBUTES` 解析）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AttributeViewMode {
    /// 显示节点全部属性（FreeMind `SHOW_ALL = "extended"`）
    All,
    /// 仅显示注册表中标记 VISIBLE 的属性（`"selected"`）
    Selected,
    /// 隐藏全部属性表（`"hide"`）
    Hide,
}

impl AttributeViewMode {
    /// 用于写回注册表的稳定值。
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            AttributeViewMode::All => AttributeRegistry::SHOW_ALL,
            AttributeViewMode::Selected => AttributeRegistry::SHOW_SELECTED,
            AttributeViewMode::Hide => AttributeRegistry::SHOW_HIDE,
        }
    }
}

/// 解析注册表的显示模式；未知取值按 FreeMind 默认“全部”处理（保留原值写回）。
pub(crate) fn view_mode(registry: &AttributeRegistry) -> AttributeViewMode {
    match registry
        .show_attributes
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "selected" => AttributeViewMode::Selected,
        "hide" => AttributeViewMode::Hide,
        _ => AttributeViewMode::All,
    }
}

/// 节点当前应显示的属性行（保持节点上的原始顺序；重名行全部保留）。
pub(crate) fn visible_attributes<'a>(
    node: &'a Node,
    registry: &'a AttributeRegistry,
) -> Vec<(&'a str, &'a str)> {
    match view_mode(registry) {
        AttributeViewMode::Hide => Vec::new(),
        AttributeViewMode::All => node
            .attributes
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect(),
        AttributeViewMode::Selected => node
            .attributes
            .iter()
            .filter(|(k, _)| registry.is_visible(k))
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect(),
    }
}

/// 属性表尺寸与排版参数。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AttributeTableMetrics {
    /// 可见属性行数
    pub(crate) row_count: usize,
    /// 字号（逻辑像素）
    pub(crate) font_size: f32,
    /// 单行高度
    pub(crate) row_height: f32,
    /// 两列宽度（属性名、属性值）
    pub(crate) col_widths: [f32; 2],
    pub(crate) width: f32,
    pub(crate) height: f32,
}

/// 计算节点属性表排版；没有可见属性时返回 `None`（不占布局空间）。
pub(crate) fn table_metrics(
    node: &Node,
    registry: &AttributeRegistry,
) -> Option<AttributeTableMetrics> {
    let row_count = visible_attributes(node, registry).len();
    if row_count == 0 {
        return None;
    }
    let font_size = if registry.font_size > 0 {
        (registry.font_size as f32).clamp(ATTR_FONT_MIN, ATTR_FONT_MAX)
    } else {
        ATTR_DEFAULT_FONT_SIZE
    };
    let row_height = (font_size * 1.35 + 4.0).max(16.0);
    let col0 = (node.attribute_layout.name_width as f32).clamp(ATTR_COLUMN_MIN, ATTR_COLUMN_MAX);
    let col1 = (node.attribute_layout.value_width as f32).clamp(ATTR_COLUMN_MIN, ATTR_COLUMN_MAX);
    let width = col0 + col1;
    let height = row_height * row_count as f32;
    Some(AttributeTableMetrics {
        row_count,
        font_size,
        row_height,
        col_widths: [col0, col1],
        width,
        height,
    })
}

/// 属性表在浅色/深色导图主题下的配色（画布与导出共用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AttributeTableColors {
    pub(crate) cell: Color32,
    pub(crate) cell_alt: Color32,
    pub(crate) border: Color32,
    pub(crate) text: Color32,
}

/// 按导图主题调色板取属性表配色。
pub(crate) fn table_colors(pal: &MapPalette) -> AttributeTableColors {
    if pal.dark {
        AttributeTableColors {
            cell: Color32::from_rgb(0x1B, 0x21, 0x2C),
            cell_alt: Color32::from_rgb(0x22, 0x29, 0x36),
            border: Color32::from_rgb(0x4B, 0x5A, 0x70),
            text: Color32::from_rgb(0xE2, 0xE8, 0xF0),
        }
    } else {
        AttributeTableColors {
            cell: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            cell_alt: Color32::from_rgb(0xF1, 0xF5, 0xF9),
            border: Color32::from_rgb(0x94, 0xA3, 0xB8),
            text: Color32::from_rgb(0x1F, 0x29, 0x37),
        }
    }
}

/// 按近似字宽把属性单元格文本截成单行（超宽时加省略号）。
///
/// 画布、SVG、PNG 与 PDF 共用，避免不同导出路径对长属性值的截断不一致。
pub(crate) fn fit_cell_text(text: &str, font_size: f32, col_width: f32) -> String {
    let max_w = (col_width - 2.0 * ATTR_CELL_PAD_X).max(4.0);
    let first = text.lines().next().unwrap_or("");
    let has_more = first.len() < text.len() || text.contains('\n');
    let wrapped = crate::text::wrap_text_approx(first, font_size.max(1.0), Some(max_w));
    if wrapped.len() <= 1 && !has_more {
        return first.to_string();
    }
    let with_ellipsis = format!("{first}…");
    crate::text::wrap_text_approx(&with_ellipsis, font_size.max(1.0), Some(max_w))
        .into_iter()
        .next()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(show: &str) -> AttributeRegistry {
        AttributeRegistry {
            show_attributes: show.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn 显示模式与可见属性筛选() {
        let mut node = Node::new(1, "n");
        node.attributes = vec![
            ("优先级".into(), "高".into()),
            ("负责人".into(), "甲".into()),
            ("优先级".into(), "低".into()),
        ];
        // 默认 extended：全部属性（含重复键）
        let all = reg(AttributeRegistry::SHOW_ALL);
        assert_eq!(
            visible_attributes(&node, &all),
            vec![("优先级", "高"), ("负责人", "甲"), ("优先级", "低")]
        );
        // selected：仅注册表 VISIBLE=true 的属性名
        let mut selected = reg(AttributeRegistry::SHOW_SELECTED);
        selected.ensure_entry("优先级").visible = true;
        assert_eq!(
            visible_attributes(&node, &selected),
            vec![("优先级", "高"), ("优先级", "低")]
        );
        // hide：不显示
        let hide = reg(AttributeRegistry::SHOW_HIDE);
        assert!(visible_attributes(&node, &hide).is_empty());
        assert!(table_metrics(&node, &hide).is_none());
        // 未登记属性名在 selected 模式下不显示
        selected.entries.clear();
        assert!(visible_attributes(&node, &selected).is_empty());
    }

    #[test]
    fn 属性表尺寸随行数字号与列宽变化() {
        let mut node = Node::new(1, "n");
        node.attributes = vec![("k".into(), "v".into())];
        let registry = reg(AttributeRegistry::SHOW_ALL);
        let m = table_metrics(&node, &registry).unwrap();
        assert_eq!(m.row_count, 1);
        assert_eq!(m.font_size, 12.0);
        assert_eq!(m.col_widths, [75.0, 75.0]);
        assert_eq!(m.width, 150.0);
        assert_eq!(m.height, m.row_height);

        node.attributes.push(("k2".into(), "v2".into()));
        let m2 = table_metrics(&node, &registry).unwrap();
        assert_eq!(m2.height, m.row_height * 2.0);

        let mut bigger = registry.clone();
        bigger.font_size = 18;
        node.attribute_layout.name_width = 120;
        node.attribute_layout.value_width = 200;
        let m3 = table_metrics(&node, &bigger).unwrap();
        assert!(m3.height > m2.height);
        assert_eq!(m3.col_widths, [120.0, 200.0]);
        assert_eq!(m3.width, 320.0);
    }

    #[test]
    fn 单元格文本溢出时截断加省略号() {
        let long = "这是一个很长的属性值需要被截断";
        let out = fit_cell_text(long, 12.0, 75.0);
        assert_ne!(out, long);
        assert!(out.ends_with('…') || out.chars().count() < long.chars().count());
        // 短文本原样保留，换行只保留首行
        assert_eq!(fit_cell_text("短", 12.0, 75.0), "短");
        assert_eq!(fit_cell_text("第一行\n第二行", 12.0, 200.0), "第一行…");
    }
}
