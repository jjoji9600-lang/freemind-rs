//! T59 打印预览与 T60 系统打印。
//!
//! 设计要点：
//! - **同一份分页模型驱动预览与输出**：先用场景逻辑尺寸（与 T57 单页 PDF 相同的离屏布局几何）
//!   算出 [`PrintPlan`]，预览位图与多页 PDF 都只按照这份页面列表绘制，因此“预览页数 = 输出页数”；
//! - **单页适配**（[`PrintFit::SinglePage`]）把整张导图等比缩放并居中到一页，绝不裁切；
//! - **多页拼接**（[`PrintFit::Tile`]）按固定缩放把整张导图切成有重叠的页块，页面按行优先
//!   （从左到右、从上到下）排列；页块并集覆盖整个场景（含最右/最下边缘），边缘节点不会丢失；
//! - **系统打印**通过 [`PrintBackend`] 抽象：Windows 使用 winspool 枚举打印设备、把多页 PDF
//!   交给系统关联的 PDF 程序以 `printto` 动词提交；Linux/macOS 通过 CUPS 的 `lpstat` 枚举
//!   打印队列、`lp` 提交（见 `print_unix` 模块）；其它平台（如 Android）只提供“打印到文件”，
//!   如实标注；
//! - **虚拟打印与真实设备分开记录**：写出多页 PDF 文件不经过系统打印队列，测试可完整验证；
//!   真实设备提交在测试中注入假后端验证错误路径，不伪造真实打印机结果。
//! - 只读文档也可预览与输出：本模块只读取地图与样式，绝不修改文档状态或撤销栈。

use crate::layout::LayoutStyle;
use crate::model::MindMap;
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};

/// 1 毫米对应的 PDF 点（1 pt = 1/72 英寸）数。
pub(crate) const PT_PER_MM: f32 = 72.0 / 25.4;
/// 多页拼接时允许的最小缩放（1 场景单位 = 0.05 pt）；更小的请求会被钳制，避免页数爆炸。
pub(crate) const MIN_TILE_SCALE: f32 = 0.05;
/// 多页拼接时允许的最大缩放（1 场景单位 = 4 pt）。
pub(crate) const MAX_TILE_SCALE: f32 = 4.0;
/// 单次打印最多允许的页数；超过时给出明确错误而不是生成海量页面。
pub(crate) const MAX_PRINT_PAGES: usize = 400;
/// 内容区至少保留 12.7 mm（36 pt），避免边距把页面挤到无法绘制。
pub(crate) const MIN_CONTENT_PT: f32 = 36.0;
/// 页边距上限（毫米）；超过纸张可打印范围时 `plan_pages` 会返回错误。
pub(crate) const MAX_MARGIN_MM: f32 = 50.0;
/// 相邻页重叠上限（毫米）。
pub(crate) const MAX_OVERLAP_MM: f32 = 20.0;
/// 预览缩略图的目标像素宽度（按页宽等比缩放，高度随之确定）。
pub(crate) const PREVIEW_WIDTH_PX: f32 = 360.0;

/// 虚拟打印（输出多页 PDF 文件）被取消时的统一提示。
pub(crate) const PRINT_CANCELLED_MSG: &str = "打印已取消，未产生输出";
/// 系统没有任何可用打印设备时的提示。
pub(crate) const NO_PRINTER_MSG: &str = "未检测到可用的系统打印机";

/// 纸张规格（按纵向尺寸定义，横向由方向交换宽高）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaperSize {
    A4,
    A3,
}

impl PaperSize {
    /// 界面展示顺序。
    pub(crate) const ALL: [PaperSize; 2] = [PaperSize::A4, PaperSize::A3];

    /// 纸张名称（A4 / A3，无需翻译）。
    pub(crate) fn label(self) -> &'static str {
        match self {
            PaperSize::A4 => "A4",
            PaperSize::A3 => "A3",
        }
    }

    /// 纵向纸张尺寸（宽, 高），单位毫米。
    pub(crate) fn portrait_mm(self) -> (f32, f32) {
        match self {
            PaperSize::A4 => (210.0, 297.0),
            PaperSize::A3 => (297.0, 420.0),
        }
    }
}

/// 纸张方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PrintOrientation {
    Portrait,
    Landscape,
}

impl PrintOrientation {
    /// 界面展示顺序。
    pub(crate) const ALL: [PrintOrientation; 2] =
        [PrintOrientation::Portrait, PrintOrientation::Landscape];

    /// 中文界面标签（调用方用 `tr`/`trc` 翻译）。
    pub(crate) fn label(self) -> &'static str {
        match self {
            PrintOrientation::Portrait => "纵向",
            PrintOrientation::Landscape => "横向",
        }
    }

    /// 该方向下纸张尺寸（宽, 高），单位 pt。
    pub(crate) fn page_size_pt(self, paper: PaperSize) -> (f32, f32) {
        let (w_mm, h_mm) = paper.portrait_mm();
        let (w, h) = match self {
            PrintOrientation::Portrait => (w_mm, h_mm),
            PrintOrientation::Landscape => (h_mm, w_mm),
        };
        (w * PT_PER_MM, h * PT_PER_MM)
    }
}

/// 分页方式：单页适配，或按固定缩放拼接多页。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PrintFit {
    /// 整张导图等比缩放并居中到一页（始终 1 页，不裁切）。
    SinglePage,
    /// 按固定缩放切成多页，相邻页可重叠。
    Tile,
}

impl PrintFit {
    /// 界面展示顺序。
    pub(crate) const ALL: [PrintFit; 2] = [PrintFit::SinglePage, PrintFit::Tile];

    /// 中文界面标签（调用方用 `tr`/`trc` 翻译）。
    pub(crate) fn label(self) -> &'static str {
        match self {
            PrintFit::SinglePage => "单页适配",
            PrintFit::Tile => "多页拼接",
        }
    }
}

/// 打印设置（T59）：纸张、方向、边距与分页方式。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PrintOptions {
    pub(crate) paper: PaperSize,
    pub(crate) orientation: PrintOrientation,
    /// 四边统一的页边距（毫米）。
    pub(crate) margin_mm: f32,
    /// 单页适配或多页拼接。
    pub(crate) fit: PrintFit,
    /// 多页拼接时 1 个场景单位对应的 pt 数（单页适配时忽略）；默认 1.0（1 单位 = 1 pt）。
    pub(crate) scale: f32,
    /// 相邻页重叠宽度（毫米）；0 表示不重叠。
    pub(crate) overlap_mm: f32,
    /// 是否打印备注（含备注徽标与备注附录；与导出选项语义一致）。
    pub(crate) include_notes: bool,
}

impl Default for PrintOptions {
    /// 默认：A4 纵向、10 mm 边距、单页适配、包含备注。
    fn default() -> Self {
        Self {
            paper: PaperSize::A4,
            orientation: PrintOrientation::Portrait,
            margin_mm: 10.0,
            fit: PrintFit::SinglePage,
            scale: 1.0,
            overlap_mm: 0.0,
            include_notes: true,
        }
    }
}

/// 一页的排版几何：源场景矩形（逻辑坐标）→ 页面内容区的落点与缩放。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PageSpec {
    /// 页序号（从 0 开始；界面显示时 +1）。
    pub(crate) index: usize,
    /// 本页覆盖的场景源矩形（左上角与宽高，逻辑坐标，含页间重叠）。
    pub(crate) source_x: f32,
    pub(crate) source_y: f32,
    pub(crate) source_w: f32,
    pub(crate) source_h: f32,
    /// 源矩形左上角在页面上的位置（pt，自页面左上角向下）；单页适配时居中，拼接时等于边距。
    pub(crate) dest_x_pt: f32,
    pub(crate) dest_y_pt: f32,
    /// 场景单位 → pt 的缩放。
    pub(crate) scale: f32,
    /// 页面尺寸（pt）。
    pub(crate) page_w_pt: f32,
    pub(crate) page_h_pt: f32,
    /// 页边距与内容区尺寸（pt）。
    pub(crate) margin_pt: f32,
    pub(crate) content_w_pt: f32,
    pub(crate) content_h_pt: f32,
}

impl PageSpec {
    /// 页面显示序号（从 1 开始）。
    pub(crate) fn number(&self) -> usize {
        self.index + 1
    }

    /// 页面内容区（pt，自页面左上角向下）：(x, y, 宽, 高)。
    #[cfg(test)]
    pub(crate) fn content_box_pt(&self) -> (f32, f32, f32, f32) {
        (
            self.margin_pt,
            self.margin_pt,
            self.content_w_pt,
            self.content_h_pt,
        )
    }
}

/// 分页计划：预览与 PDF 输出共同依据的页面列表。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PrintPlan {
    pub(crate) pages: Vec<PageSpec>,
    /// 场景逻辑尺寸（逻辑坐标，含 T57 的 40 单位留白与备注附录）。
    pub(crate) logical_w: f32,
    pub(crate) logical_h: f32,
    /// 每页尺寸、边距与内容区（pt）。
    pub(crate) page_w_pt: f32,
    pub(crate) page_h_pt: f32,
    pub(crate) margin_pt: f32,
    pub(crate) content_w_pt: f32,
    pub(crate) content_h_pt: f32,
    /// 多页拼接的列数、行数；单页适配时均为 1。
    pub(crate) cols: usize,
    pub(crate) rows: usize,
}

impl PrintPlan {
    /// 总页数（预览显示与 PDF 输出的页数都以此为准）。
    pub(crate) fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// 某场景坐标是否落在至少一页的源矩形内（测试用：验证无死角、边缘节点不丢）。
    #[cfg(test)]
    pub(crate) fn covers_point(&self, x: f32, y: f32) -> bool {
        self.pages.iter().any(|p| {
            x >= p.source_x - 1e-3
                && x <= p.source_x + p.source_w + 1e-3
                && y >= p.source_y - 1e-3
                && y <= p.source_y + p.source_h + 1e-3
        })
    }

    /// 场景矩形是否完整落在某一页的源矩形内（单页适配时整图应完整落在第 1 页）。
    #[cfg(test)]
    pub(crate) fn contains_rect(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.pages.iter().any(|p| {
            x >= p.source_x - 1e-3
                && y >= p.source_y - 1e-3
                && x + w <= p.source_x + p.source_w + 1e-3
                && y + h <= p.source_y + p.source_h + 1e-3
        })
    }
}

/// 按场景逻辑尺寸与打印设置计算分页计划（纯函数，不涉及绘制）。
///
/// - `SinglePage`：等比缩放使整图落入内容区并居中，始终返回 1 页；
/// - `Tile`：缩放钳制到 [`MIN_TILE_SCALE`, `MAX_TILE_SCALE`]，页块步长为
///   `内容区 / 缩放 - 重叠`，列数/行数取能覆盖完整场景的最小值；页序按行优先。
pub(crate) fn plan_pages(
    logical_w: f32,
    logical_h: f32,
    options: &PrintOptions,
) -> Result<PrintPlan> {
    if !logical_w.is_finite() || !logical_h.is_finite() || logical_w <= 0.0 || logical_h <= 0.0 {
        bail!("没有可打印的内容（布局尺寸无效）");
    }
    if !options.margin_mm.is_finite() || options.margin_mm < 0.0 {
        bail!("页边距必须是不小于 0 的数值");
    }
    if !options.overlap_mm.is_finite() || options.overlap_mm < 0.0 {
        bail!("页间重叠必须是不小于 0 的数值");
    }
    let (page_w_pt, page_h_pt) = options.orientation.page_size_pt(options.paper);
    let margin_pt = options.margin_mm * PT_PER_MM;
    let content_w_pt = page_w_pt - margin_pt * 2.0;
    let content_h_pt = page_h_pt - margin_pt * 2.0;
    if content_w_pt < MIN_CONTENT_PT || content_h_pt < MIN_CONTENT_PT {
        bail!(
            "页边距过大：内容区仅剩 {:.1}×{:.1} pt，至少需要 {} pt（请减小页边距或改用更大的纸张）",
            content_w_pt.max(0.0),
            content_h_pt.max(0.0),
            MIN_CONTENT_PT
        );
    }

    let mut pages = Vec::new();
    let (cols, rows);
    match options.fit {
        PrintFit::SinglePage => {
            // 等比缩放：宽高都装得下；居中落点保证四边都不越过页边距。
            let scale = (content_w_pt / logical_w).min(content_h_pt / logical_h);
            if !scale.is_finite() || scale <= 0.0 {
                bail!("无法计算单页适配的缩放比例");
            }
            let dest_x_pt = margin_pt + (content_w_pt - logical_w * scale) * 0.5;
            let dest_y_pt = margin_pt + (content_h_pt - logical_h * scale) * 0.5;
            pages.push(PageSpec {
                index: 0,
                source_x: 0.0,
                source_y: 0.0,
                source_w: logical_w,
                source_h: logical_h,
                dest_x_pt,
                dest_y_pt,
                scale,
                page_w_pt,
                page_h_pt,
                margin_pt,
                content_w_pt,
                content_h_pt,
            });
            cols = 1;
            rows = 1;
        }
        PrintFit::Tile => {
            if !options.scale.is_finite() || options.scale <= 0.0 {
                bail!("拼接缩放必须是大于 0 的数值");
            }
            // 最小/最大缩放钳制：避免极小缩放下页数爆炸，也避免过大缩放产生无意义的空页。
            let scale = options.scale.clamp(MIN_TILE_SCALE, MAX_TILE_SCALE);
            let tile_w = content_w_pt / scale;
            let tile_h = content_h_pt / scale;
            let overlap = options.overlap_mm * PT_PER_MM / scale;
            if overlap >= tile_w.min(tile_h) {
                bail!("页间重叠过大：重叠不能超过内容区尺寸");
            }
            let step_w = tile_w - overlap;
            let step_h = tile_h - overlap;
            // 覆盖完整场景所需的最少列数/行数：n 页并集 = n*tile - (n-1)*overlap >= 逻辑尺寸。
            let cols_f = ((logical_w - overlap) / step_w).ceil().max(1.0);
            let rows_f = ((logical_h - overlap) / step_h).ceil().max(1.0);
            let cols_n = cols_f as usize;
            let rows_n = rows_f as usize;
            if cols_n.saturating_mul(rows_n) > MAX_PRINT_PAGES {
                bail!(
                    "页数过多：当前设置会生成 {} 页（上限 {} 页）；请增大拼接缩放、减小边距或改用单页适配",
                    cols_n.saturating_mul(rows_n),
                    MAX_PRINT_PAGES
                );
            }
            let mut index = 0usize;
            for row in 0..rows_n {
                for col in 0..cols_n {
                    // 最后一列/行回退到“场景末端 - 页块尺寸”，保证最后一页始终包含内容末端，
                    // 避免内容后的留白单独占满一整页（边缘节点所在页不丢内容）。
                    let source_x = (col as f32 * step_w).min((logical_w - tile_w).max(0.0));
                    let source_y = (row as f32 * step_h).min((logical_h - tile_h).max(0.0));
                    pages.push(PageSpec {
                        index,
                        source_x,
                        source_y,
                        source_w: tile_w,
                        source_h: tile_h,
                        dest_x_pt: margin_pt,
                        dest_y_pt: margin_pt,
                        scale,
                        page_w_pt,
                        page_h_pt,
                        margin_pt,
                        content_w_pt,
                        content_h_pt,
                    });
                    index += 1;
                }
            }
            cols = cols_n;
            rows = rows_n;
        }
    }

    Ok(PrintPlan {
        pages,
        logical_w,
        logical_h,
        page_w_pt,
        page_h_pt,
        margin_pt,
        content_w_pt,
        content_h_pt,
        cols,
        rows,
    })
}

/// 解析页码范围（T60）：1 起始的页码，支持 `1-3,5` 形式，空字符串或 `全部`/`all` 表示全部页。
///
/// 返回按页面顺序升序排列、去重后的 0 起始下标列表。错误信息为中文，界面显示时按当前
/// 界面语言翻译（未登记翻译时回退中文原文）。
pub(crate) fn parse_page_range(spec: &str, page_count: usize) -> Result<Vec<usize>, String> {
    if page_count == 0 {
        return Err("没有可打印的页面".to_string());
    }
    let text = spec.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("all") || text == "全部" {
        return Ok((0..page_count).collect());
    }
    let bad_format = || format!("页码范围格式无法识别：{spec}");
    let parse_number = |raw: &str| -> Result<usize, String> {
        let t = raw.trim();
        if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit()) {
            return Err(bad_format());
        }
        t.parse::<usize>().map_err(|_| bad_format())
    };
    let mut pages = Vec::new();
    for raw in text.split([',', '，', ';', '；']) {
        let token = raw.trim();
        if token.is_empty() {
            return Err(bad_format());
        }
        if let Some((start_raw, end_raw)) = token.split_once('-') {
            let start = parse_number(start_raw)?;
            let end = parse_number(end_raw)?;
            if start == 0 || end == 0 {
                return Err(format!("页码必须从 1 开始：{token}"));
            }
            if start > end {
                return Err(format!("页码范围起点大于终点：{token}"));
            }
            if end > page_count {
                return Err(format!("页码超出范围：{end}（共 {page_count} 页）"));
            }
            pages.extend(start - 1..=end - 1);
        } else {
            let page = parse_number(token)?;
            if page == 0 {
                return Err(format!("页码必须从 1 开始：{token}"));
            }
            if page > page_count {
                return Err(format!("页码超出范围：{page}（共 {page_count} 页）"));
            }
            pages.push(page - 1);
        }
    }
    pages.sort_unstable();
    pages.dedup();
    if pages.is_empty() {
        return Err(format!("页码范围为空：{spec}"));
    }
    Ok(pages)
}

/// 打印任务目标（T60）：虚拟打印到文件，或发送到系统打印机。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PrintJobKind {
    /// 虚拟打印：直接写出多页 PDF 文件，不经过系统打印队列。
    File { path: PathBuf },
    /// 发送到系统打印设备（设备名来自 [`PrintBackend::printers`]）。
    Printer { device: String },
}

/// 打印任务结果：页数，以及输出文件路径或设备名（二者恰有一个）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PrintJobOutcome {
    pub(crate) pages: usize,
    pub(crate) path: Option<PathBuf>,
    pub(crate) device: Option<String>,
}

/// 系统打印后端抽象（T60）。
///
/// 真实实现由 [`SystemPrintBackend`] 提供；测试注入内存假后端，验证无打印机、设备不存在、
/// 提交失败与成功提交等路径，不需要真实打印机或驱动。
pub(crate) trait PrintBackend {
    /// 列出可用打印设备名（顺序稳定）。
    fn printers(&self) -> Vec<String>;

    /// 默认打印设备名（可能不在 `printers` 中或为 None）。
    ///
    /// 对话框改用含诊断的 [`system_printers_report`]；此方法保留为后端接口与既有测试使用。
    #[allow(dead_code)]
    fn default_printer(&self) -> Option<String>;

    /// 把已经生成好的 PDF 字节提交到指定设备；失败时返回可读的原因（中文）。
    fn submit_pdf(&self, device: &str, pdf: &[u8], job_name: &str) -> Result<(), String>;

    /// 设备列表为空时返回可读原因（例如 Unix 上未安装 CUPS 命令 `lpstat`）。
    ///
    /// 默认无特殊原因，由调用方回退为 [`NO_PRINTER_MSG`]；Windows 与测试假后端保持既有行为。
    fn printer_issue(&self) -> Option<String> {
        None
    }

    /// 提交已经按页码范围筛选好的 PDF；`page_count` 是这份 PDF 的页数（≥1，全部选中）。
    ///
    /// 默认实现忽略页数并调用 [`Self::submit_pdf`]，保持 Windows 与测试假后端的既有行为；
    /// Unix CUPS 后端覆盖它，把页数转换为 `lp -P 1` / `lp -P 1-N` 分页参数。
    fn submit_pdf_pages(
        &self,
        device: &str,
        pdf: &[u8],
        job_name: &str,
        page_count: usize,
    ) -> Result<(), String> {
        let _ = page_count;
        self.submit_pdf(device, pdf, job_name)
    }
}

/// 系统打印后端：Windows 使用 winspool 枚举设备、用系统 PDF 关联程序提交；
/// Linux/macOS 使用 CUPS 的 `lpstat`/`lp`；其它平台不提供真实设备（只保留“打印到文件”）。
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SystemPrintBackend;

impl PrintBackend for SystemPrintBackend {
    fn printers(&self) -> Vec<String> {
        platform_printers()
    }

    fn default_printer(&self) -> Option<String> {
        platform_default_printer()
    }

    fn submit_pdf(&self, device: &str, pdf: &[u8], job_name: &str) -> Result<(), String> {
        platform_submit_pdf(device, pdf, job_name)
    }

    fn printer_issue(&self) -> Option<String> {
        platform_printer_issue()
    }

    fn submit_pdf_pages(
        &self,
        device: &str,
        pdf: &[u8],
        job_name: &str,
        page_count: usize,
    ) -> Result<(), String> {
        platform_submit_pdf_pages(device, pdf, job_name, page_count)
    }
}

/// 系统打印设备枚举报告（T60）：设备、默认设备与可读诊断。
///
/// Windows 的 `issue` 恒为 None（保持既有行为）；Linux/macOS 在没有 CUPS 命令、没有队列或
/// 没有默认队列时给出明确提示，“打印到文件（虚拟打印）”始终不受影响。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PrinterReport {
    pub(crate) printers: Vec<String>,
    pub(crate) default: Option<String>,
    pub(crate) issue: Option<String>,
}

/// 枚举系统打印设备与默认设备（既有接口；对话框改用带诊断的 [`system_printers_report`]）。
#[allow(dead_code)] // 保留给既有测试与旧调用方
pub(crate) fn system_printers() -> (Vec<String>, Option<String>) {
    let backend = SystemPrintBackend;
    let printers = backend.printers();
    let default = backend
        .default_printer()
        .filter(|name| printers.iter().any(|p| p == name));
    (printers, default)
}

/// 枚举系统打印设备、默认设备与诊断说明（打印对话框打开/刷新设备时使用）。
pub(crate) fn system_printers_report() -> PrinterReport {
    platform_printer_report()
}

/// 为一次打印任务生成所选页的多页 PDF（只读取地图与样式）。
fn render_job_pdf(
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    options: &PrintOptions,
    pages: &[usize],
) -> Result<Vec<u8>, String> {
    crate::export::export_print_pdf(map, style, base_dir, options, pages)
        .map_err(|e| format!("生成打印 PDF 失败：{e}"))
}

/// 执行打印任务（T60）：校验页码范围 → 取消检查 → 按 T59 分页模型生成多页 PDF →
/// 虚拟打印写文件，或校验设备后提交系统打印。
///
/// `cancel` 是协作式取消检查：在生成前、生成后写盘/提交前各检查一次；提交系统打印后
/// 任务归操作系统管理，本函数不再能在取消时撤回已交给系统的作业（如实标注）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_print_job<B: PrintBackend>(
    map: &MindMap,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    options: &PrintOptions,
    range: &str,
    kind: &PrintJobKind,
    backend: &B,
    cancel: &dyn Fn() -> bool,
) -> Result<PrintJobOutcome, String> {
    let plan = crate::export::print_plan(map, style, base_dir, options)
        .map_err(|e| format!("生成打印页面失败：{e}"))?;
    let pages = parse_page_range(range, plan.page_count())?;
    if cancel() {
        return Err(PRINT_CANCELLED_MSG.to_string());
    }
    let pdf = render_job_pdf(map, style, base_dir, options, &pages)?;
    if cancel() {
        return Err(PRINT_CANCELLED_MSG.to_string());
    }
    match kind {
        PrintJobKind::File { path } => {
            // 虚拟打印：原子写出（先写临时文件再改名），失败不留下半个 PDF。
            crate::app::write_file_atomic(path, &pdf)
                .map_err(|e| format!("写出打印文件失败：{e}"))?;
            Ok(PrintJobOutcome {
                pages: pages.len(),
                path: Some(path.clone()),
                device: None,
            })
        }
        PrintJobKind::Printer { device } => {
            let available = backend.printers();
            if available.is_empty() {
                // Unix 等平台可给出具体原因（如未安装 CUPS 命令）；默认仍为通用无设备提示。
                return Err(backend
                    .printer_issue()
                    .unwrap_or_else(|| NO_PRINTER_MSG.to_string()));
            }
            if !available.iter().any(|name| name == device) {
                return Err(format!("未找到打印设备：{device}"));
            }
            if cancel() {
                return Err(PRINT_CANCELLED_MSG.to_string());
            }
            backend
                .submit_pdf_pages(device, &pdf, "freemind-rs", pages.len())
                .map_err(|e| format!("系统打印失败：{e}"))?;
            Ok(PrintJobOutcome {
                pages: pages.len(),
                path: None,
                device: Some(device.clone()),
            })
        }
    }
}

// ---------------------------------------------------------------------------
// 平台设备枚举与提交
// ---------------------------------------------------------------------------

/// Windows：使用 winspool 的 `EnumPrintersW` 枚举本机打印机与已连接打印机。
#[cfg(windows)]
fn platform_printers() -> Vec<String> {
    windows_print::list_printers()
}

/// Linux/macOS（非 Android）：通过 CUPS `lpstat -a` 枚举打印队列。
#[cfg(all(unix, not(target_os = "android")))]
fn platform_printers() -> Vec<String> {
    crate::print_unix::list_printers(&crate::print_unix::SystemCommandRunner)
}

/// 其它平台（如 Android）：没有系统打印设备枚举，返回空列表（界面会提示未检测到打印机，
/// 用户仍可使用“打印到文件”）。
#[cfg(not(any(windows, all(unix, not(target_os = "android")))))]
fn platform_printers() -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
fn platform_default_printer() -> Option<String> {
    windows_print::default_printer()
}

/// Linux/macOS：通过 CUPS `lpstat -d` 读取默认队列。
#[cfg(all(unix, not(target_os = "android")))]
fn platform_default_printer() -> Option<String> {
    crate::print_unix::default_printer(&crate::print_unix::SystemCommandRunner)
}

#[cfg(not(any(windows, all(unix, not(target_os = "android")))))]
fn platform_default_printer() -> Option<String> {
    None
}

#[cfg(windows)]
fn platform_submit_pdf(device: &str, pdf: &[u8], job_name: &str) -> Result<(), String> {
    windows_print::submit_pdf(device, pdf, job_name)
}

/// Linux/macOS：提交整份 PDF（不附加分页参数；正常打印任务走 `platform_submit_pdf_pages`）。
#[cfg(all(unix, not(target_os = "android")))]
fn platform_submit_pdf(device: &str, pdf: &[u8], job_name: &str) -> Result<(), String> {
    crate::print_unix::submit_pdf(
        &crate::print_unix::SystemCommandRunner,
        device,
        pdf,
        job_name,
        None,
    )
}

/// 其它平台：明确说明当前平台只支持虚拟打印，不伪造系统打印成功。
#[cfg(not(any(windows, all(unix, not(target_os = "android")))))]
fn platform_submit_pdf(_device: &str, _pdf: &[u8], _job_name: &str) -> Result<(), String> {
    Err("当前平台暂不支持直接发送到系统打印机，请使用“打印到文件”".to_string())
}

/// 提交已按页码范围筛选好的 PDF：Windows 忽略页数（PDF 本身已筛选）；Unix 交给 CUPS `-P`。
#[cfg(windows)]
fn platform_submit_pdf_pages(
    device: &str,
    pdf: &[u8],
    job_name: &str,
    _page_count: usize,
) -> Result<(), String> {
    platform_submit_pdf(device, pdf, job_name)
}

#[cfg(all(unix, not(target_os = "android")))]
fn platform_submit_pdf_pages(
    device: &str,
    pdf: &[u8],
    job_name: &str,
    page_count: usize,
) -> Result<(), String> {
    crate::print_unix::submit_pdf(
        &crate::print_unix::SystemCommandRunner,
        device,
        pdf,
        job_name,
        Some(page_count),
    )
}

#[cfg(not(any(windows, all(unix, not(target_os = "android")))))]
fn platform_submit_pdf_pages(
    _device: &str,
    _pdf: &[u8],
    _job_name: &str,
    _page_count: usize,
) -> Result<(), String> {
    Err("当前平台暂不支持直接发送到系统打印机，请使用“打印到文件”".to_string())
}

/// 设备列表为空时的可读原因：Windows 保持通用提示；Unix 返回 CUPS 诊断。
#[cfg(windows)]
fn platform_printer_issue() -> Option<String> {
    None
}

#[cfg(all(unix, not(target_os = "android")))]
fn platform_printer_issue() -> Option<String> {
    crate::print_unix::printer_issue(&crate::print_unix::SystemCommandRunner)
}

#[cfg(not(any(windows, all(unix, not(target_os = "android")))))]
fn platform_printer_issue() -> Option<String> {
    None
}

/// 设备/默认/诊断报告：Windows 与既有 `system_printers` 行为一致（issue = None）。
#[cfg(windows)]
fn platform_printer_report() -> PrinterReport {
    let backend = SystemPrintBackend;
    let printers = backend.printers();
    let default = backend
        .default_printer()
        .filter(|name| printers.iter().any(|p| p == name));
    PrinterReport {
        printers,
        default,
        issue: None,
    }
}

/// Linux/macOS：经统一后端取设备/默认；无设备时用 CUPS 诊断说明原因，无默认队列时给出提示。
#[cfg(all(unix, not(target_os = "android")))]
fn platform_printer_report() -> PrinterReport {
    let backend = SystemPrintBackend;
    let printers = backend.printers();
    let default = backend
        .default_printer()
        .filter(|name| printers.iter().any(|p| p == name));
    let issue = if printers.is_empty() {
        // 重新查询原因（无 CUPS 命令 / 无队列 / lpstat 失败），给出明确可读提示。
        backend.printer_issue()
    } else if default.is_none() {
        Some(crate::print_unix::CUPS_NO_DEFAULT_MSG.to_string())
    } else {
        None
    };
    PrinterReport {
        printers,
        default,
        issue,
    }
}

/// 其它平台：明确说明不支持系统打印，不影响“打印到文件”。
#[cfg(not(any(windows, all(unix, not(target_os = "android")))))]
fn platform_printer_report() -> PrinterReport {
    PrinterReport {
        printers: Vec::new(),
        default: None,
        issue: Some("当前平台暂不支持直接发送到系统打印机，请使用“打印到文件”".to_string()),
    }
}

/// 构造 Windows `ShellExecuteW("printto")` 的打印机参数：拒绝含双引号或控制字符的异常名称，
/// 避免破坏命令行参数引号边界。
#[cfg(any(windows, test))]
fn format_windows_printto_params(device: &str) -> Result<String, String> {
    if device.trim().is_empty() {
        return Err("打印设备名称为空".to_string());
    }
    if device.chars().any(|c| c == '"' || c.is_control()) {
        return Err(format!("打印设备名称包含非法字符：{device}"));
    }
    Ok(format!("\"{device}\""))
}

/// 清理 `%TEMP%\freemind-rs-print` 中超过保留期的历史临时 PDF（尽力清理，删除失败不影响当前打印）。
#[cfg(any(windows, test))]
fn cleanup_stale_print_pdfs(
    dir: &std::path::Path,
    now: std::time::SystemTime,
    max_age: std::time::Duration,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_pdf = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
        if !is_pdf {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if let Ok(age) = now.duration_since(modified) {
            if age >= max_age {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

/// Windows 系统打印：winspool 设备枚举 + ShellExecuteW `printto` 提交。
///
/// 只使用系统 DLL（winspool.drv / shell32.dll），不引入任何新依赖。
#[cfg(windows)]
mod windows_print {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// PRINTER_INFO_4W：Level 4 只需要打印机名、服务器名与属性。
    #[repr(C)]
    struct PrinterInfo4W {
        printer_name: *mut u16,
        server_name: *mut u16,
        attributes: u32,
    }

    // SAFETY 说明：以下两个函数签名与 Win32 头文件 winspool.h 一致：
    // BOOL EnumPrintersW(DWORD, LPWSTR, DWORD, LPBYTE, DWORD, LPDWORD, LPDWORD)；
    // BOOL GetDefaultPrinterW(LPWSTR, LPDWORD)。
    #[link(name = "winspool")]
    extern "system" {
        fn EnumPrintersW(
            flags: u32,
            name: *mut u16,
            level: u32,
            printer_enum: *mut u8,
            cb_buf: u32,
            needed: *mut u32,
            returned: *mut u32,
        ) -> i32;
        fn GetDefaultPrinterW(buffer: *mut u16, size: *mut u32) -> i32;
    }

    // ShellExecuteW(HWND, LPCWSTR, LPCWSTR, LPCWSTR, LPCWSTR, INT) → HINSTANCE。
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> *mut core::ffi::c_void;
    }

    const PRINTER_ENUM_LOCAL: u32 = 0x0000_0002;
    const PRINTER_ENUM_CONNECTIONS: u32 = 0x0000_0004;
    /// ShellExecuteW 返回值大于 32 才算成功（其余为 SE_ERR_* 错误码）。
    const SHELL_EXECUTE_OK: isize = 32;

    /// 转为以 NUL 结尾的 UTF-16 字符串。
    fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// 读取以 NUL 结尾的宽字符串指针。
    ///
    /// SAFETY：调用方保证 `ptr` 指向有效的 NUL 结尾 UTF-16 字符串（由 winspool 返回）。
    unsafe fn wide_ptr_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        // SAFETY：Win32 返回的字符串以 NUL 结尾，逐字符读取直到终止符。
        while *ptr.add(len) != 0 {
            len += 1;
        }
        // SAFETY：`len` 已按 NUL 终止符限定范围。
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }

    /// 枚举本机与已连接的打印设备名。
    pub(super) fn list_printers() -> Vec<String> {
        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let mut needed = 0u32;
        let mut returned = 0u32;
        // SAFETY：第一次调用只查询所需缓冲区大小（传入空指针与 0 长度）。
        unsafe {
            EnumPrintersW(
                flags,
                std::ptr::null_mut(),
                4,
                std::ptr::null_mut(),
                0,
                &mut needed,
                &mut returned,
            );
        }
        if needed == 0 {
            return Vec::new();
        }
        // 用 u64 数组保证缓冲区对齐；多留 64 字节余量应对两次调用之间的设备变化。
        let mut buffer = vec![0u64; (needed as usize + 64).div_ceil(8)];
        let mut needed2 = 0u32;
        let mut returned2 = 0u32;
        // SAFETY：`buffer` 有效且长度至少为 `needed + 64` 字节；EnumPrintersW 写入
        // PRINTER_INFO_4W 数组与字符串数据。
        let ok = unsafe {
            EnumPrintersW(
                flags,
                std::ptr::null_mut(),
                4,
                buffer.as_mut_ptr() as *mut u8,
                (buffer.len() * 8) as u32,
                &mut needed2,
                &mut returned2,
            )
        };
        if ok == 0 || returned2 == 0 {
            return Vec::new();
        }
        let count = returned2 as usize;
        let mut names = Vec::with_capacity(count);
        // SAFETY：EnumPrintersW 返回 `count` 个 PRINTER_INFO_4W 结构，起始地址即缓冲区起始。
        let infos =
            unsafe { std::slice::from_raw_parts(buffer.as_ptr() as *const PrinterInfo4W, count) };
        for info in infos {
            // SAFETY：printer_name 由 winspool 指向缓冲区内的 NUL 结尾字符串。
            let name = unsafe { wide_ptr_to_string(info.printer_name) };
            if !name.is_empty() && !names.iter().any(|n| n == &name) {
                names.push(name);
            }
        }
        names
    }

    /// 读取默认打印设备名；没有默认设备时返回 None。
    pub(super) fn default_printer() -> Option<String> {
        let mut size = 0u32;
        // SAFETY：第一次调用查询所需字符数（缓冲区为空）。
        unsafe {
            GetDefaultPrinterW(std::ptr::null_mut(), &mut size);
        }
        if size == 0 {
            return None;
        }
        let mut buffer = vec![0u16; size as usize];
        // SAFETY：`buffer` 长度为 `size` 个 u16，由系统写入设备名。
        let ok = unsafe { GetDefaultPrinterW(buffer.as_mut_ptr(), &mut size) };
        if ok == 0 {
            return None;
        }
        let len = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
        let name = String::from_utf16_lossy(&buffer[..len]);
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    }

    /// 把多页 PDF 交给系统：先写临时文件，再调用关联 PDF 程序的 `printto` 动词。
    ///
    /// 说明：这一步依赖系统为 `.pdf` 注册的打印动词（本机默认关联的 PDF 程序需支持
    /// `printto`）；某些阅读器可能弹出打印/保存对话框，也可能不支持而返回错误码。
    /// 提交后作业归操作系统/打印驱动管理，应用无法再取消或获知最终纸张结果。
    pub(super) fn submit_pdf(device: &str, pdf: &[u8], job_name: &str) -> Result<(), String> {
        let param_str = super::format_windows_printto_params(device)?;
        let dir = std::env::temp_dir().join("freemind-rs-print");
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建临时打印目录失败：{e}"))?;
        let now = SystemTime::now();
        // 清理 24 小时前的历史临时打印 PDF，避免临时目录无限堆积（正在被阅读器占用的文件会被安全跳过）。
        super::cleanup_stale_print_pdfs(&dir, now, std::time::Duration::from_secs(24 * 60 * 60));
        let stamp = now
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let safe_job: String = job_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let path: PathBuf = dir.join(format!(
            "{}-{}-{}.pdf",
            if safe_job.is_empty() {
                "print"
            } else {
                &safe_job
            },
            std::process::id(),
            stamp
        ));
        std::fs::write(&path, pdf).map_err(|e| format!("写出临时打印文件失败：{e}"))?;
        let op = wide(OsStr::new("printto"));
        let file = wide(path.as_os_str());
        let params = wide(OsStr::new(&param_str));
        // SAFETY：三个字符串指针均指向以 NUL 结尾的 UTF-16 字符串，生命周期覆盖调用期间。
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                0, // SW_HIDE
            )
        };
        let code = result as isize;
        if code > SHELL_EXECUTE_OK {
            Ok(())
        } else {
            Err(format!(
                "系统未能启动打印（ShellExecute 错误码 {code}）；请确认系统已安装可打印 PDF 的程序，或改用“打印到文件”"
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// 测试用假打印后端：记录提交的 PDF 与设备，并可配置设备列表与失败信息。
    struct FakeBackend {
        printers: Vec<String>,
        default: Option<String>,
        fail: Option<String>,
        submitted: RefCell<Vec<(String, Vec<u8>)>>,
    }

    impl FakeBackend {
        fn new(printers: &[&str], fail: Option<&str>) -> Self {
            Self {
                printers: printers.iter().map(|s| s.to_string()).collect(),
                default: printers.first().map(|s| s.to_string()),
                fail: fail.map(|s| s.to_string()),
                submitted: RefCell::new(Vec::new()),
            }
        }
    }

    impl PrintBackend for FakeBackend {
        fn printers(&self) -> Vec<String> {
            self.printers.clone()
        }

        fn default_printer(&self) -> Option<String> {
            self.default.clone()
        }

        fn submit_pdf(&self, device: &str, pdf: &[u8], _job_name: &str) -> Result<(), String> {
            if let Some(reason) = &self.fail {
                return Err(reason.clone());
            }
            self.submitted
                .borrow_mut()
                .push((device.to_string(), pdf.to_vec()));
            Ok(())
        }
    }

    /// 构造一棵较宽的测试导图：根节点 + 多行多列子节点，并带两个“边缘”标记节点。
    fn wide_map() -> MindMap {
        let mut map = MindMap::with_root_text("打印根节点");
        for i in 0..60 {
            map.add_child(1, format!("打印子节点 {i:02} 用于分页测试"), None)
                .unwrap();
        }
        map.add_child(1, "最右边缘节点XYZ", None).unwrap();
        map.add_child(1, "最下边缘节点XYZ", None).unwrap();
        map
    }

    /// 测试输出目录放在 target 下（与既有测试一致，避免系统临时目录权限差异）。
    fn test_dir(name: &str) -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("print-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// T59：纸张尺寸、纵横方向与单页适配（任意大小都只输出 1 页且不越界）。
    #[test]
    fn t59_纸张方向与单页适配() {
        let a4 = PrintOptions::default();
        let (w, h) = a4.orientation.page_size_pt(a4.paper);
        assert!(
            (w - 595.276).abs() < 0.01 && (h - 841.89).abs() < 0.01,
            "A4 = 210×297mm"
        );
        let land = PrintOptions {
            orientation: PrintOrientation::Landscape,
            ..PrintOptions::default()
        };
        let (lw, lh) = land.orientation.page_size_pt(land.paper);
        assert!(
            (lw - 841.89).abs() < 0.01 && (lh - 595.276).abs() < 0.01,
            "横向交换宽高"
        );
        let a3 = PrintOptions {
            paper: PaperSize::A3,
            ..PrintOptions::default()
        };
        let (aw, ah) = a3.orientation.page_size_pt(a3.paper);
        assert!(
            (aw - 841.89).abs() < 0.01 && (ah - 1190.55).abs() < 0.01,
            "A3 = 297×420mm"
        );

        // 单页适配：无论场景多大，始终 1 页，整图完全落入内容区且居中。
        for (lw, lh) in [(800.0f32, 600.0f32), (5000.0, 3000.0), (120.0, 4000.0)] {
            let plan = plan_pages(lw, lh, &PrintOptions::default()).unwrap();
            assert_eq!(plan.page_count(), 1, "单页适配始终 1 页");
            let p = &plan.pages[0];
            assert!(
                plan.contains_rect(0.0, 0.0, lw, lh),
                "整图应完全落在第 1 页源矩形内"
            );
            let (cx, cy, cw, ch) = p.content_box_pt();
            assert_eq!((cx, cy), (p.margin_pt, p.margin_pt), "内容区从页边距开始");
            assert!((cw - p.content_w_pt).abs() < 1e-4 && (ch - p.content_h_pt).abs() < 1e-4);
            // 落点与缩放：四边不越过页边距，且在内容区内居中。
            assert!(p.dest_x_pt >= p.margin_pt - 1e-3);
            assert!(p.dest_y_pt >= p.margin_pt - 1e-3);
            assert!(p.dest_x_pt + lw * p.scale <= p.page_w_pt - p.margin_pt + 1e-3);
            assert!(p.dest_y_pt + lh * p.scale <= p.page_h_pt - p.margin_pt + 1e-3);
            let center_x = p.dest_x_pt + lw * p.scale * 0.5;
            let center_y = p.dest_y_pt + lh * p.scale * 0.5;
            assert!((center_x - p.page_w_pt * 0.5).abs() < 0.01, "水平居中");
            assert!((center_y - p.page_h_pt * 0.5).abs() < 0.01, "垂直居中");
        }
    }

    /// T59：边距生效（内容区随边距缩小），非法边距/重叠给出明确错误。
    #[test]
    fn t59_边距校验() {
        let narrow = PrintOptions {
            margin_mm: 0.0,
            ..PrintOptions::default()
        };
        let wide = PrintOptions {
            margin_mm: 25.0,
            ..PrintOptions::default()
        };
        let p1 = plan_pages(800.0, 600.0, &narrow).unwrap();
        let p2 = plan_pages(800.0, 600.0, &wide).unwrap();
        assert!(p2.content_w_pt < p1.content_w_pt && p2.content_h_pt < p1.content_h_pt);
        assert!((p2.margin_pt - 25.0 * PT_PER_MM).abs() < 1e-3);
        assert!((p2.content_w_pt - (p2.page_w_pt - 2.0 * p2.margin_pt)).abs() < 1e-3);
        // 边距过大：内容区不足最小尺寸，报错说明原因。
        let huge = PrintOptions {
            margin_mm: 100.0,
            ..PrintOptions::default()
        };
        let err = plan_pages(800.0, 600.0, &huge).unwrap_err().to_string();
        assert!(err.contains("页边距过大"), "{err}");
        let negative = PrintOptions {
            margin_mm: -1.0,
            ..PrintOptions::default()
        };
        assert!(plan_pages(800.0, 600.0, &negative).is_err());
        let nan = PrintOptions {
            margin_mm: f32::NAN,
            ..PrintOptions::default()
        };
        assert!(plan_pages(800.0, 600.0, &nan).is_err());
        // 重叠不能超过内容区（A4 内容区宽约 538 pt ≈ 190 mm，重叠 200 mm 必然超限）。
        let overlap = PrintOptions {
            fit: PrintFit::Tile,
            overlap_mm: 200.0,
            ..PrintOptions::default()
        };
        let err = plan_pages(800.0, 600.0, &overlap).unwrap_err().to_string();
        assert!(err.contains("页间重叠过大"), "{err}");
        // 布局尺寸无效。
        assert!(plan_pages(0.0, 100.0, &PrintOptions::default()).is_err());
        assert!(plan_pages(f32::NAN, 100.0, &PrintOptions::default()).is_err());
    }

    /// T59：多页拼接覆盖完整场景、页序行优先、边缘点不丢；缩放钳制与页数上限。
    #[test]
    fn t59_多页拼接覆盖全图与边缘() {
        let opts = PrintOptions {
            fit: PrintFit::Tile,
            scale: 1.0,
            margin_mm: 10.0,
            ..PrintOptions::default()
        };
        // 2000×1500 逻辑单位：A4 内容区约 538.6×785.2 pt，1:1 拼接为 4 列 × 2 行。
        let plan = plan_pages(2000.0, 1500.0, &opts).unwrap();
        assert_eq!((plan.cols, plan.rows), (4, 2));
        assert_eq!(plan.page_count(), 8);
        // 行优先：第 1 页左上、第 4 页本行最右、第 5 页下一行最左。
        assert_eq!((plan.pages[0].source_x, plan.pages[0].source_y), (0.0, 0.0));
        assert!(plan.pages[3].source_x > plan.pages[2].source_x);
        assert_eq!(plan.pages[3].source_y, 0.0);
        assert_eq!(plan.pages[4].source_x, 0.0);
        assert!(plan.pages[4].source_y > 0.0);
        // 逐页检查：占满内容区、页框与边距正确。
        for (i, p) in plan.pages.iter().enumerate() {
            assert_eq!(p.index, i);
            assert_eq!(p.number(), i + 1);
            assert!((p.source_w * p.scale - p.content_w_pt).abs() < 0.01);
            assert!((p.source_h * p.scale - p.content_h_pt).abs() < 0.01);
            assert!((p.dest_x_pt - p.margin_pt).abs() < 1e-4);
            assert!((p.dest_y_pt - p.margin_pt).abs() < 1e-4);
        }
        // 覆盖：四角、最右/最下边缘的中点以及任意采样点都落在至少一页内。
        for (x, y) in [
            (0.0, 0.0),
            (2000.0, 0.0),
            (0.0, 1500.0),
            (2000.0, 1500.0),
            (1999.0, 750.0),
            (1000.0, 1499.0),
            (1980.0, 1480.0),
        ] {
            assert!(plan.covers_point(x, y), "场景点 ({x},{y}) 未被任何页覆盖");
        }
        for i in 0..=20 {
            for j in 0..=20 {
                let x = 2000.0 * i as f32 / 20.0;
                let y = 1500.0 * j as f32 / 20.0;
                assert!(plan.covers_point(x, y), "采样点 ({x},{y}) 未被覆盖");
            }
        }

        // 重叠：相邻列源矩形重叠 overlap，仍覆盖全图；重叠更大时页数不减少。
        let overlap = PrintOptions {
            overlap_mm: 10.0,
            ..opts.clone()
        };
        let oplan = plan_pages(2000.0, 1500.0, &overlap).unwrap();
        assert!(oplan.page_count() >= plan.page_count());
        assert!(
            oplan.pages[1].source_x < oplan.pages[0].source_w,
            "相邻页应有重叠"
        );
        for (x, y) in [(2000.0, 1500.0), (0.0, 0.0), (1999.0, 0.0), (0.0, 1499.0)] {
            assert!(oplan.covers_point(x, y));
        }

        // 缩放钳制：过小钳到 MIN_TILE_SCALE，过大钳到 MAX_TILE_SCALE。
        let tiny = PrintOptions {
            scale: 1e-9,
            ..opts.clone()
        };
        let clamped = plan_pages(2000.0, 1500.0, &tiny).unwrap();
        assert_eq!(clamped.pages[0].scale, MIN_TILE_SCALE, "低于下限应钳制");
        assert_eq!(clamped.page_count(), 1, "钳制后单页即可容纳 2000×1500");
        // 超大场景在最小缩放下仍会超过页数上限：给出明确错误而不是生成海量页面。
        let err = plan_pages(300_000.0, 300_000.0, &tiny)
            .unwrap_err()
            .to_string();
        assert!(err.contains("页数过多"), "超大场景应触发页数上限：{err}");
        // 极小但非零缩放同样被钳制，不产生海量页。
        let small = PrintOptions {
            scale: 0.001,
            ..opts.clone()
        };
        let clamped = plan_pages(50.0, 40.0, &small).unwrap();
        assert_eq!(clamped.pages[0].scale, MIN_TILE_SCALE);
        let huge = PrintOptions {
            scale: 100.0,
            ..opts.clone()
        };
        let clamped = plan_pages(50.0, 40.0, &huge).unwrap();
        assert_eq!(clamped.pages[0].scale, MAX_TILE_SCALE, "高于上限应钳制");
        assert_eq!(clamped.page_count(), 1, "大缩放下小场景只需 1 页");
        // 小场景在 1:1 拼接时恰好 1 页。
        assert_eq!(plan_pages(200.0, 200.0, &opts).unwrap().page_count(), 1);
    }

    /// T59：预览缩略图真实显示每页内容（非空白、页间不同），页数与 PDF 输出一致。
    #[test]
    fn t59_预览缩略图显示每页真实内容且页数与输出一致() {
        let map = wide_map();
        let style = LayoutStyle::default();
        let tile = PrintOptions {
            fit: PrintFit::Tile,
            scale: 1.0,
            margin_mm: 10.0,
            ..PrintOptions::default()
        };
        let (plan, bitmaps) =
            crate::export::render_print_preview(&map, &style, None, &tile, 240.0).unwrap();
        assert_eq!(bitmaps.len(), plan.page_count());
        assert!(
            plan.page_count() >= 2,
            "宽导图应生成多页：{}",
            plan.page_count()
        );
        let mut hashes = Vec::new();
        for (i, bmp) in bitmaps.iter().enumerate() {
            let page = &plan.pages[i];
            let zoom = 240.0 / plan.page_w_pt;
            assert_eq!(bmp.width, (page.page_w_pt * zoom).round() as u32);
            assert_eq!(bmp.height, (page.page_h_pt * zoom).round() as u32);
            let content_px = bmp
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] < 245 || p[1] < 245 || p[2] < 245)
                .count();
            assert!(
                content_px > 40,
                "第 {} 页应显示真实内容（非背景像素 {}）",
                i + 1,
                content_px
            );
            // FNV-1a 哈希整页像素，用于比较页间内容。
            let mut hash = 0xcbf29ce484222325u64;
            for byte in &bmp.rgba {
                hash ^= *byte as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
            hashes.push(hash);
        }
        // 相邻页内容不同：每页缩略图是对应页块的真实内容，而不是同一张整图重复。
        assert!(
            hashes.windows(2).all(|w| w[0] != w[1]),
            "每页缩略图应显示不同内容"
        );
        // 全量输出页数 = 预览页数。
        let all: Vec<usize> = (0..plan.page_count()).collect();
        let pdf = crate::export::export_print_pdf(&map, &style, None, &tile, &all).unwrap();
        assert_eq!(crate::export_pdf::debug_page_count(&pdf), bitmaps.len());
        // 单页适配：1 页缩略图且显示整图真实内容。
        let single = PrintOptions::default();
        let (splan, sbitmaps) =
            crate::export::render_print_preview(&map, &style, None, &single, 240.0).unwrap();
        assert_eq!((splan.page_count(), sbitmaps.len()), (1, 1));
        let content_px = sbitmaps[0]
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] < 245 || p[1] < 245 || p[2] < 245)
            .count();
        assert!(
            content_px > 200,
            "单页适配预览应显示整图内容（{content_px}）"
        );
        let single_pdf =
            crate::export::export_print_pdf(&map, &style, None, &single, &[0]).unwrap();
        assert_eq!(crate::export_pdf::debug_page_count(&single_pdf), 1);
        // 横向与纵向页面像素尺寸随之交换。
        let landscape = PrintOptions {
            orientation: PrintOrientation::Landscape,
            ..single.clone()
        };
        let (lplan, lbitmaps) =
            crate::export::render_print_preview(&map, &style, None, &landscape, 240.0).unwrap();
        assert!(lplan.page_w_pt > lplan.page_h_pt);
        assert!(
            lbitmaps[0].width > lbitmaps[0].height,
            "横向缩略图宽应大于高"
        );
    }

    /// T60：页码范围解析（全部、区间、单个、去重排序与各类非法输入）。
    #[test]
    fn t60_页码范围解析() {
        assert_eq!(parse_page_range("", 5).unwrap(), vec![0, 1, 2, 3, 4]);
        assert_eq!(parse_page_range("  ", 3).unwrap(), vec![0, 1, 2]);
        assert_eq!(parse_page_range("全部", 3).unwrap(), vec![0, 1, 2]);
        assert_eq!(parse_page_range("ALL", 3).unwrap(), vec![0, 1, 2]);
        assert_eq!(parse_page_range("1-3,5", 5).unwrap(), vec![0, 1, 2, 4]);
        assert_eq!(parse_page_range("2", 5).unwrap(), vec![1]);
        assert_eq!(
            parse_page_range("5,1,3,1", 5).unwrap(),
            vec![0, 2, 4],
            "去重并按页序排列"
        );
        assert_eq!(
            parse_page_range("1，3；4-4", 5).unwrap(),
            vec![0, 2, 3],
            "支持中文逗号/分号"
        );
        assert_eq!(parse_page_range("2-3", 3).unwrap(), vec![1, 2]);
        for (spec, needle) in [
            ("0", "从 1 开始"),
            ("6", "超出范围"),
            ("2-6", "超出范围"),
            ("3-1", "起点大于终点"),
            ("1-", "格式"),
            ("-2", "格式"),
            ("abc", "格式"),
            ("1,,2", "格式"),
            ("1-2-3", "格式"),
        ] {
            let err = parse_page_range(spec, 5).unwrap_err();
            assert!(
                err.contains(needle),
                "范围 {spec:?} 错误应包含 {needle}：{err}"
            );
        }
        assert!(parse_page_range("1", 0).is_err(), "无页面时应拒绝");
    }

    /// T60：虚拟打印（写多页 PDF 文件）与设备提交成功路径：页数、页码范围、只读地图。
    #[test]
    fn t60_虚拟打印文件与设备提交() {
        let dir = test_dir("virtual");
        let map = wide_map();
        let style = LayoutStyle::default();
        let opts = PrintOptions {
            fit: PrintFit::Tile,
            scale: 1.0,
            margin_mm: 10.0,
            include_notes: true,
            ..PrintOptions::default()
        };
        let plan = crate::export::print_plan(&map, &style, None, &opts).unwrap();
        assert!(
            plan.page_count() >= 2,
            "宽导图应拼成多页：{}",
            plan.page_count()
        );

        // 全部页：输出页数 = 预览/分页计划页数。
        let backend = FakeBackend::new(&["测试打印机"], None);
        let never_cancel = || false;
        let path = dir.join("全部.pdf");
        let out = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "",
            &PrintJobKind::File { path: path.clone() },
            &backend,
            &never_cancel,
        )
        .unwrap();
        assert_eq!(out.pages, plan.page_count());
        assert_eq!(out.path.as_deref(), Some(path.as_path()));
        let pdf = std::fs::read(&path).expect("虚拟打印文件应写出");
        assert_eq!(&pdf[..8], b"%PDF-1.7");
        assert_eq!(
            crate::export_pdf::debug_page_count(&pdf),
            plan.page_count(),
            "PDF 页数应等于分页计划页数"
        );
        let boxes = crate::export_pdf::debug_media_boxes(&pdf);
        assert_eq!(boxes.len(), plan.page_count());
        for (w, h) in &boxes {
            assert!((*w - plan.page_w_pt).abs() < 0.01 && (*h - plan.page_h_pt).abs() < 0.01);
        }
        let text = crate::export_pdf::debug_extract_text_all(&pdf);
        for needle in [
            "打印根节点",
            "打印子节点 00",
            "最右边缘节点XYZ",
            "最下边缘节点XYZ",
        ] {
            assert!(text.contains(needle), "PDF 应包含节点文字 {needle}");
        }
        assert!(
            backend.submitted.borrow().is_empty(),
            "虚拟打印不应提交到系统打印机"
        );

        // 页码范围：只输出第 1–2 页。
        let selected = dir.join("范围.pdf");
        let out = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "1-2",
            &PrintJobKind::File {
                path: selected.clone(),
            },
            &backend,
            &never_cancel,
        )
        .unwrap();
        assert_eq!(out.pages, 2);
        let spdf = std::fs::read(&selected).unwrap();
        assert_eq!(
            crate::export_pdf::debug_page_count(&spdf),
            2,
            "页码范围决定输出页数"
        );

        // 系统设备提交：假后端收到 PDF 字节与设备名，页数一致。
        let printer = PrintJobKind::Printer {
            device: "测试打印机".to_string(),
        };
        let out = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "2",
            &printer,
            &backend,
            &never_cancel,
        )
        .unwrap();
        assert_eq!(out.pages, 1);
        assert_eq!(out.device.as_deref(), Some("测试打印机"));
        assert!(out.path.is_none());
        let submitted = backend.submitted.borrow();
        assert_eq!(submitted.len(), 1);
        assert_eq!(submitted[0].0, "测试打印机");
        assert_eq!(&submitted[0].1[..8], b"%PDF-1.7");
        assert_eq!(crate::export_pdf::debug_page_count(&submitted[0].1), 1);
        drop(submitted);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T60：错误与取消路径 —— 无打印机、设备不存在、提交失败、取消不产生输出。
    #[test]
    fn t60_无打印机失败与取消路径() {
        let map = MindMap::with_root_text("根");
        let style = LayoutStyle::default();
        let opts = PrintOptions::default();
        let never_cancel = || false;
        let printer = PrintJobKind::Printer {
            device: "测试打印机".to_string(),
        };

        // 无打印机：空设备列表 → 明确提示，绝不静默成功。
        let no_printers = FakeBackend::new(&[], None);
        let err = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "",
            &printer,
            &no_printers,
            &never_cancel,
        )
        .unwrap_err();
        assert_eq!(err, NO_PRINTER_MSG);
        assert!(no_printers.submitted.borrow().is_empty());

        // 设备不存在：列出了设备但目标不在其中 → 明确错误。
        let other = FakeBackend::new(&["另一台打印机"], None);
        let err = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "",
            &printer,
            &other,
            &never_cancel,
        )
        .unwrap_err();
        assert!(
            err.contains("未找到打印设备") && err.contains("测试打印机"),
            "{err}"
        );
        assert!(other.submitted.borrow().is_empty());

        // 提交失败：后端返回错误 → 包装为“系统打印失败”。
        let failing = FakeBackend::new(&["测试打印机"], Some("驱动拒绝作业"));
        let err = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "",
            &printer,
            &failing,
            &never_cancel,
        )
        .unwrap_err();
        assert!(
            err.contains("系统打印失败") && err.contains("驱动拒绝作业"),
            "{err}"
        );
        assert!(failing.submitted.borrow().is_empty());

        // 非法页码范围：在校验阶段报错，不生成文件也不提交设备。
        let dir = test_dir("errors");
        let path = dir.join("不应写出.pdf");
        let backend = FakeBackend::new(&["测试打印机"], None);
        let err = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "9-12",
            &PrintJobKind::File { path: path.clone() },
            &backend,
            &never_cancel,
        )
        .unwrap_err();
        assert!(err.contains("超出范围"), "{err}");
        assert!(!path.exists(), "非法范围不得写出文件");

        // 写盘失败：目标目录不存在 → 明确包装为“写出打印文件失败”，不留下半个文件。
        let missing_dir = dir.join("不存在的目录").join("不应写出.pdf");
        let err = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "",
            &PrintJobKind::File {
                path: missing_dir.clone(),
            },
            &backend,
            &never_cancel,
        )
        .unwrap_err();
        assert!(err.contains("写出打印文件失败"), "{err}");
        assert!(!missing_dir.exists());

        // 取消：在生成前已取消 → 统一取消提示，不写文件、不提交。
        let cancelled = || true;
        let err = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "",
            &PrintJobKind::File { path: path.clone() },
            &backend,
            &cancelled,
        )
        .unwrap_err();
        assert_eq!(err, PRINT_CANCELLED_MSG);
        assert!(!path.exists(), "已取消的任务不得写出文件");
        let err = run_print_job(
            &map, &style, None, &opts, "", &printer, &backend, &cancelled,
        )
        .unwrap_err();
        assert_eq!(err, PRINT_CANCELLED_MSG);
        assert!(
            backend.submitted.borrow().is_empty(),
            "已取消的任务不得提交打印机"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T60：真实系统设备枚举在本机不崩溃（不提交任何打印作业，不弹窗）。
    ///
    /// 测试只读取设备列表以确认真实平台 API 可用；真实设备打印结果不在自动测试中伪造。
    #[test]
    fn t60_系统打印机枚举() {
        let (printers, default) = system_printers();
        for name in &printers {
            assert!(!name.is_empty(), "设备名不应为空");
        }
        if let Some(d) = &default {
            assert!(printers.contains(d), "默认设备应在设备列表中");
        }
        // 仅打印到测试输出，作为本机设备枚举证据（--nocapture 可见）。
        eprintln!("本机打印设备：{:?}；默认：{:?}", printers, default);
    }

    #[test]
    fn t60_windows打印参数校验与过期临时pdf清理() {
        assert_eq!(
            format_windows_printto_params("Microsoft Print to PDF").unwrap(),
            "\"Microsoft Print to PDF\""
        );
        assert!(format_windows_printto_params("   ").is_err());
        assert!(format_windows_printto_params("Bad\"Printer").is_err());
        assert!(format_windows_printto_params("Bad\nPrinter").is_err());

        let dir = test_dir("stale-pdf");
        let pdf_path = dir.join("old-job.pdf");
        let txt_path = dir.join("keep.txt");
        std::fs::write(&pdf_path, b"%PDF-1.7").unwrap();
        std::fs::write(&txt_path, b"keep").unwrap();

        // 当前时间未超过 24 小时：不应删除。
        let now = std::time::SystemTime::now();
        cleanup_stale_print_pdfs(&dir, now, std::time::Duration::from_secs(24 * 60 * 60));
        assert!(pdf_path.exists());
        assert!(txt_path.exists());

        // 模拟 48 小时后：过期 PDF 应被清理，非 PDF 文件应保留。
        let future = now + std::time::Duration::from_secs(48 * 60 * 60);
        cleanup_stale_print_pdfs(&dir, future, std::time::Duration::from_secs(24 * 60 * 60));
        assert!(!pdf_path.exists(), "过期临时 PDF 应被清理");
        assert!(txt_path.exists(), "非 PDF 文件不应被清理");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
