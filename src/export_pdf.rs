//! T57 矢量 PDF 导出。
//!
//! 设计要点：
//! - 场景坐标、绘制顺序与 SVG 导出（`export::to_svg_document`）一致：树边 → 节点（云框、
//!   主体、图标、文字/富文本、徽标、折叠标记）→ 箭头链接 → 备注附录；因此与现有
//!   主题、范围/折叠/备注选项、隐藏过滤契约为同一套语义。
//! - 边、云框、节点形状、内置图标和箭头全部写入 PDF 路径运算符（矢量，可无损放大）；
//!   只有富文本图片和自定义图标是位图对象（XObject Image）。
//! - 文字使用 Type0/CIDFontType2 + Identity-H 写入，并附 ToUnicode CMap，阅读器可选中/复制；
//!   字体按导出实际用到的字形子集化后嵌入（`subsetter`），放大后仍为矢量轮廓。
//! - 字体：随包 Noto Sans SC（OFL 1.1，GB2312 子集，见 `assets/fonts/README.md`）；
//!   缺字时按 `OS/2.fsType` 检查嵌入许可后回退到系统 TrueType CJK 字体。
//! - 不修改地图/布局/布局缓存；页面尺寸为内容包围盒 + 40pt 留白（与 SVG 一致），单页；
//!   内容超过 PDF 阅读器 14400pt 限值时整体等比缩小而不是裁切。

use crate::export::{
    build_note_rows, note_entries, note_rows_added_height, NoteRow, NOTES_GAP, NOTES_NOTE_FS,
    NOTES_NOTE_LH, NOTES_PAD, NOTES_PATH_FS, NOTES_PATH_LH, NOTES_TITLE_H,
};
use crate::layout::{Layout, LayoutStyle, NodeBox, Side};
use crate::model::{MindMap, Node};
use crate::print::PrintPlan;
use crate::theme;
use anyhow::{anyhow, bail, Context, Result};
use egui::{Color32, Rect};
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Filter, Name, Pdf, Rect as PdfRect, Ref, Str};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use subsetter::GlyphRemapper;
use ttf_parser::Face;

/// 随包字体：Noto Sans SC wght=400，GB2312 + 常用符号子集（gzip）。
/// 来源、许可、校验和与子集策略见 `assets/fonts/README.md`。
static BUNDLED_FONT_GZ: &[u8] = include_bytes!("../assets/fonts/NotoSansSC-Regular-gb2312.ttf.gz");

/// 解压随包字体（进程内只解压一次）。解压失败返回空切片，调用方给出错误。
fn bundled_font() -> &'static [u8] {
    static FONT: OnceLock<Vec<u8>> = OnceLock::new();
    FONT.get_or_init(|| {
        use std::io::Read as _;
        let mut out = Vec::new();
        let mut decoder = flate2::read::GzDecoder::new(BUNDLED_FONT_GZ);
        if decoder.read_to_end(&mut out).is_err() {
            out.clear();
        }
        out
    })
}

/// PDF 页面单边上限（Acrobat 限值 200 英寸 = 14400pt）；超过时整体缩小。
const PDF_MAX_PAGE_SIDE: f32 = 14_400.0;
/// 位图对象（自定义图标/富文本图片）最长边像素上限；更大的图片等比缩小后再嵌入，避免 PDF 过大。
const PDF_MAX_IMAGE_PX: u32 = 4096;

// ---------------------------------------------------------------------------
// 字体：字形映射、子集化与回退
// ---------------------------------------------------------------------------

/// 一个将被嵌入 PDF 的字体面（随包字体或已获许可的系统回退字体）。
struct PdfFontFace {
    /// 原始 OpenType/TrueType 字节（系统 TTC 时为整个集合）
    data: Arc<Vec<u8>>,
    /// TTC 内字体面索引；单面字体为 0
    index: u32,
    upem: f32,
    ascender: f32,
    descender: f32,
    /// 字体包围盒（1000 单位 em）
    bbox: [f32; 4],
    /// PostScript 名（用于 BaseFont；子集前缀在写出时拼接）
    ps_name: String,
    /// 旧 GID → 新 CID（新 CID 即子集字体中的 GID）
    remapper: GlyphRemapper,
    /// 每个 CID 的字符宽度（em 比例，索引即 CID）
    widths: Vec<f32>,
    /// 每个 CID 对应的 Unicode 字符（用于 ToUnicode；一个字形只记录首次出现的字符）
    unicode: Vec<Option<char>>,
    /// 是否实际用到（未用到的字体不写入 PDF）
    used: bool,
}

impl PdfFontFace {
    /// 从字体字节解析一个字体面并初始化映射（包含 GID 0 = .notdef）。
    fn new(data: Arc<Vec<u8>>, index: u32) -> Option<Self> {
        let face = Face::parse(&data, index).ok()?;
        let upem = face.units_per_em().max(1) as f32;
        let gid0 = face.glyph_hor_advance(ttf_parser::GlyphId(0)).unwrap_or(0) as f32 / upem;
        let bb = face.global_bounding_box();
        let scale = 1000.0 / upem;
        let ps_name = face
            .names()
            .into_iter()
            .find(|n| n.name_id == 6)
            .and_then(|n| n.to_string())
            .map(|s| {
                s.chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "FMPdfFont".to_string());
        let ascender = face.ascender() as f32 / upem;
        let descender = face.descender() as f32 / upem;
        Some(Self {
            data,
            index,
            upem,
            ascender,
            descender,
            bbox: [
                bb.x_min as f32 * scale,
                bb.y_min as f32 * scale,
                bb.x_max as f32 * scale,
                bb.y_max as f32 * scale,
            ],
            ps_name,
            remapper: GlyphRemapper::new(),
            widths: vec![gid0],
            unicode: vec![None],
            used: false,
        })
    }

    /// 把字符映射为（新）CID；已映射则复用。缺字形或映射到 .notdef 时返回 None。
    fn glyph_cid(&mut self, ch: char) -> Option<u16> {
        let gid = {
            let face = Face::parse(&self.data, self.index).ok()?;
            let gid = face.glyph_index(ch)?.0;
            if gid == 0 {
                return None;
            }
            gid
        };
        if let Some(cid) = self.remapper.get(gid) {
            if let Some(slot) = self.unicode.get_mut(cid as usize) {
                if slot.is_none() {
                    *slot = Some(ch);
                }
            }
            self.used = true;
            return Some(cid);
        }
        let advance = {
            let face = Face::parse(&self.data, self.index).ok()?;
            face.glyph_hor_advance(ttf_parser::GlyphId(gid))
                .unwrap_or(0) as f32
                / self.upem
        };
        let cid = self.remapper.remap(gid);
        debug_assert_eq!(cid as usize, self.widths.len());
        self.widths.push(advance);
        self.unicode.push(Some(ch));
        self.used = true;
        Some(cid)
    }

    /// 检查系统字体是否允许以子集方式嵌入：非 Restricted、允许子集化、允许轮廓嵌入且为
    /// TrueType 轮廓（`glyf`，对应 PDF 的 FontFile2 / CIDFontType2）。
    fn embeddable(face: &Face<'_>) -> bool {
        if face.tables().glyf.is_none() {
            return false;
        }
        match face.permissions() {
            Some(ttf_parser::Permissions::Restricted) | None => false,
            Some(_) => face.is_subsetting_allowed() && face.is_outline_embedding_allowed(),
        }
    }
}

/// 一次导出使用的字体集合与编码器。
struct PdfFonts {
    faces: Vec<PdfFontFace>,
    /// 系统回退候选路径（按优先级），首次缺字时再读取
    fallback_paths: Vec<&'static str>,
    /// 与 `fallback_paths` 对应的已读取字节（None 表示尚未读取或读取失败）
    fallback_data: Vec<Option<Arc<Vec<u8>>>>,
    /// 未能映射（所有字体都缺字形）的字符数，供诊断/测试
    missing_chars: usize,
}

impl PdfFonts {
    /// 加载随包字体；内置资产损坏时返回错误（正常构建不会发生）。
    fn new() -> Result<Self> {
        let data = bundled_font();
        let face = PdfFontFace::new(Arc::new(data.to_vec()), 0)
            .ok_or_else(|| anyhow!("内置 PDF 字体损坏，无法导出 PDF"))?;
        Ok(Self {
            faces: vec![face],
            fallback_paths: crate::text::pdf_fallback_font_paths(),
            fallback_data: Vec::new(),
            missing_chars: 0,
        })
    }

    /// 在已加载的字体面中查找字符；找到时记录使用并返回 (字体面索引, CID)。
    fn find_in_loaded(&mut self, ch: char) -> Option<(usize, u16)> {
        for i in 0..self.faces.len() {
            if let Some(cid) = self.faces[i].glyph_cid(ch) {
                return Some((i, cid));
            }
        }
        None
    }

    /// 字符 → (字体面索引, CID)，必要时懒加载并校验系统回退字体。
    ///
    /// 回退字体的 `fsType` 必须允许子集嵌入（Windows 常见中文字体为 0x0008 Editable
    /// embedding）；禁止嵌入或只允许位图嵌入的字体不会被读取进 PDF。
    fn resolve(&mut self, ch: char) -> Option<(usize, u16)> {
        if let Some(hit) = self.find_in_loaded(ch) {
            return Some(hit);
        }
        if self.fallback_data.len() != self.fallback_paths.len() {
            self.fallback_data = vec![None; self.fallback_paths.len()];
        }
        for pi in 0..self.fallback_paths.len() {
            if self.fallback_data[pi].is_none() {
                self.fallback_data[pi] = std::fs::read(self.fallback_paths[pi]).ok().map(Arc::new);
            }
            let Some(data) = self.fallback_data[pi].clone() else {
                continue;
            };
            let n_faces = ttf_parser::fonts_in_collection(&data).unwrap_or(1);
            let mut added = false;
            for index in 0..n_faces {
                let usable = {
                    let Some(face) = Face::parse(&data, index).ok() else {
                        continue;
                    };
                    PdfFontFace::embeddable(&face) && face.glyph_index(ch).is_some()
                };
                if !usable {
                    continue;
                }
                let already = self
                    .faces
                    .iter()
                    .any(|f| f.index == index && Arc::ptr_eq(&f.data, &data));
                if !already {
                    if let Some(face) = PdfFontFace::new(data.clone(), index) {
                        self.faces.push(face);
                        added = true;
                    }
                }
            }
            if added {
                if let Some(hit) = self.find_in_loaded(ch) {
                    return Some(hit);
                }
            }
        }
        None
    }

    /// 把字符串编码为按字体面分组的 CID 序列（跳过无法映射的控制符/缺字形字符）。
    /// 控制字符（换行/制表等）按空格处理，零宽/格式字符直接跳过。
    fn encode_runs(&mut self, text: &str) -> Vec<(usize, Vec<u16>)> {
        let mut runs: Vec<(usize, Vec<u16>)> = Vec::new();
        for raw in text.chars() {
            let ch = match raw {
                '\n' | '\r' | '\t' => ' ',
                c if c.is_control() => continue,
                '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}' => continue,
                c if ('\u{FE00}'..='\u{FE0F}').contains(&c) => continue,
                c => c,
            };
            let Some((fi, cid)) = self.resolve(ch) else {
                self.missing_chars += 1;
                continue;
            };
            match runs.last_mut() {
                Some((f, cids)) if *f == fi => cids.push(cid),
                _ => runs.push((fi, vec![cid])),
            }
        }
        runs
    }

    /// 按已映射的字宽计算文字宽度（逻辑单位）。
    fn runs_width(&self, runs: &[(usize, Vec<u16>)], size: f32) -> f32 {
        runs.iter()
            .map(|(fi, cids)| {
                let face = &self.faces[*fi];
                cids.iter()
                    .map(|&cid| face.widths.get(cid as usize).copied().unwrap_or(0.0))
                    .sum::<f32>()
                    * size
            })
            .sum()
    }
}

// ---------------------------------------------------------------------------
// 位图对象（富文本图片与自定义图标）
// ---------------------------------------------------------------------------

/// 一个待写入 PDF 的图片对象。`rgb`/`alpha` 为未压缩像素，写文件时再 Flate 压缩；
/// `jpeg` 为可直接用 DCTDecode 嵌入的 JPEG 原始字节（仅不透明 RGB/灰度图）。
struct PdfImage {
    key: String,
    width: u32,
    height: u32,
    rgb: Vec<u8>,
    alpha: Option<Vec<u8>>,
    jpeg: Option<Vec<u8>>,
    gray: bool,
}

#[derive(Default)]
struct ImageRegistry {
    entries: Vec<PdfImage>,
}

impl ImageRegistry {
    /// 按内容去重后登记图片；无法解码返回 None（调用方画占位符/回退图标）。
    fn register_encoded(&mut self, bytes: &[u8], mime: &str) -> Option<usize> {
        let key = format!("{}:{:016x}:{}", mime, fnv1a(bytes), bytes.len());
        if let Some(pos) = self.entries.iter().position(|e| e.key == key) {
            return Some(pos);
        }
        let decoded = image::load_from_memory(bytes).ok()?;
        let color = decoded.color();
        let (w, h) = (decoded.width(), decoded.height());
        if w == 0 || h == 0 {
            return None;
        }
        // JPEG 直通：仅在尺寸不超上限且为不透明 RGB/灰度时；其余情况解码后重压。
        if mime == "image/jpeg"
            && w <= PDF_MAX_IMAGE_PX
            && h <= PDF_MAX_IMAGE_PX
            && matches!(color, image::ColorType::Rgb8 | image::ColorType::L8)
        {
            self.entries.push(PdfImage {
                key,
                width: w,
                height: h,
                rgb: Vec::new(),
                alpha: None,
                jpeg: Some(bytes.to_vec()),
                gray: color == image::ColorType::L8,
            });
            return Some(self.entries.len() - 1);
        }
        let rgba = decoded.to_rgba8();
        self.register_rgba(key, rgba.width(), rgba.height(), rgba.as_raw())
    }

    fn register_rgba(
        &mut self,
        key: String,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Option<usize> {
        let img = if width > PDF_MAX_IMAGE_PX || height > PDF_MAX_IMAGE_PX {
            let buf = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
            let scale = PDF_MAX_IMAGE_PX as f32 / width.max(height) as f32;
            let nw = ((width as f32 * scale).round() as u32).max(1);
            let nh = ((height as f32 * scale).round() as u32).max(1);
            image::imageops::thumbnail(&buf, nw, nh)
        } else {
            image::RgbaImage::from_raw(width, height, rgba.to_vec())?
        };
        let (w, h) = (img.width(), img.height());
        let raw = img.into_raw();
        let has_alpha = raw.as_chunks::<4>().0.iter().any(|p| p[3] != 255);
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        let mut alpha = if has_alpha {
            Vec::with_capacity((w * h) as usize)
        } else {
            Vec::new()
        };
        for px in raw.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[..3]);
            if has_alpha {
                alpha.push(px[3]);
            }
        }
        self.entries.push(PdfImage {
            key,
            width: w,
            height: h,
            rgb,
            alpha: has_alpha.then_some(alpha),
            jpeg: None,
            gray: false,
        });
        Some(self.entries.len() - 1)
    }
}

// ---------------------------------------------------------------------------
// 内容流画布
// ---------------------------------------------------------------------------

/// 文字对齐方式（与 SVG `text-anchor` 对应）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum TextAlign {
    Left,
    Center,
}

/// 数字格式：最多 3 位小数并去掉尾随 0，保证内容流紧凑且可读。
fn n(v: f32) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let mut s = format!("{v:.3}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s.is_empty() || s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

/// 颜色分量格式（0..1，4 位小数）。
fn c(v: f32) -> String {
    let v = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut s = format!("{v:.4}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s.is_empty() || s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

/// FNV-1a 64 位哈希（仅用于图片内容去重）。
fn fnv1a(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// zlib/Deflate 压缩（写入 PDF 的 FlateDecode 流）。
fn deflate(data: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    if encoder.write_all(data).is_err() {
        return Vec::new();
    }
    encoder.finish().unwrap_or_default()
}

/// PDF 共享资源：字体子集、图片对象与填充透明度状态。
///
/// T59 多页输出时由所有页共享（字体与图片只嵌入一次），资源字典在每页重复引用同一批对象。
struct PdfResources {
    fonts: PdfFonts,
    images: ImageRegistry,
    /// 使用过的填充透明度（ExtGState /ca），索引对应 /GS{i}
    gs_alphas: Vec<f32>,
}

impl PdfResources {
    fn new() -> Result<Self> {
        Ok(Self {
            fonts: PdfFonts::new()?,
            images: ImageRegistry::default(),
            gs_alphas: Vec::new(),
        })
    }
}

/// 内容流生成器：负责坐标映射（场景 y 向下 → PDF y 向上）、颜色、路径、文字与图片。
///
/// 场景坐标先减去页源矩形原点（`origin_x`/`origin_y`，逻辑坐标），再乘以缩放并落到页面
/// 内容区；T57 单页输出时原点恒为 (0, 0)，与旧版坐标完全一致。
struct PdfCanvas<'a> {
    out: String,
    /// 场景单位 → PDF pt 的比例（仅在页面超限时小于 1）
    scale: f32,
    /// 页面高度（pt）
    page_h: f32,
    /// 页源矩形左上角在场景中的坐标（逻辑单位）
    origin_x: f32,
    origin_y: f32,
    /// 跨页共享的字体、图片与透明度资源
    res: &'a mut PdfResources,
}

impl<'a> PdfCanvas<'a> {
    fn new(
        scale: f32,
        page_h: f32,
        origin_x: f32,
        origin_y: f32,
        res: &'a mut PdfResources,
    ) -> Result<Self> {
        Ok(Self {
            out: String::with_capacity(16 * 1024),
            scale,
            page_h,
            origin_x,
            origin_y,
            res,
        })
    }

    /// 场景 x → PDF x。
    fn px(&self, x: f32) -> f32 {
        (x - self.origin_x) * self.scale
    }

    /// 场景 y（向下）→ PDF y（向上）。
    fn py(&self, y: f32) -> f32 {
        self.page_h - (y - self.origin_y) * self.scale
    }

    /// 取走内容流文本（结束本页绘制）。
    fn into_content(self) -> String {
        self.out
    }

    /// 以 PDF 页面坐标填充整页背景（不受场景变换影响；p 为页面左上角原点、y 向下）。
    fn fill_page_rect_pt(&mut self, y_top_pt: f32, w_pt: f32, h_pt: f32, color: Color32) {
        writeln!(
            self.out,
            "{} {} {} rg",
            c(color.r() as f32 / 255.0),
            c(color.g() as f32 / 255.0),
            c(color.b() as f32 / 255.0)
        )
        .expect("写入字符串不会失败");
        writeln!(
            self.out,
            "0 {} {} {} re\nf",
            n(self.page_h - y_top_pt - h_pt),
            n(w_pt),
            n(h_pt)
        )
        .expect("写入字符串不会失败");
    }

    /// 开始裁剪到页面内容区（PDF 页面坐标，y 自页面顶部向下量取）；需与 [`Self::end_clip`] 成对。
    fn begin_clip_pt(&mut self, y_top_pt: f32, w_pt: f32, h_pt: f32) {
        writeln!(
            self.out,
            "q\n0 {} {} {} re\nW n",
            n(self.page_h - y_top_pt - h_pt),
            n(w_pt),
            n(h_pt)
        )
        .expect("写入字符串不会失败");
    }

    /// 结束内容区裁剪。
    fn end_clip(&mut self) {
        self.out.push_str("Q\n");
    }

    fn fill_color(&mut self, color: Color32) {
        writeln!(
            self.out,
            "{} {} {} rg",
            c(color.r() as f32 / 255.0),
            c(color.g() as f32 / 255.0),
            c(color.b() as f32 / 255.0)
        )
        .expect("写入字符串不会失败");
    }

    fn stroke_color(&mut self, color: Color32) {
        writeln!(
            self.out,
            "{} {} {} RG",
            c(color.r() as f32 / 255.0),
            c(color.g() as f32 / 255.0),
            c(color.b() as f32 / 255.0)
        )
        .expect("写入字符串不会失败");
    }

    fn line_width(&mut self, width: f32) {
        writeln!(self.out, "{} w", n(width * self.scale)).expect("写入字符串不会失败");
    }

    /// 设置线型：`pattern` 为空表示实线；`round` 控制圆头/圆角。
    fn set_dash(&mut self, pattern: &[f32], round: bool) {
        if pattern.is_empty() {
            self.out.push_str("[] 0 d\n");
        } else {
            let values: Vec<String> = pattern.iter().map(|v| n(v * self.scale)).collect();
            writeln!(self.out, "[{}] 0 d", values.join(" ")).expect("写入字符串不会失败");
        }
        if round {
            self.out.push_str("1 J\n1 j\n");
        } else {
            self.out.push_str("0 J\n0 j\n");
        }
    }

    /// 登记/复用填充透明度 ExtGState，返回资源序号。
    fn alpha_gs(&mut self, alpha: f32) -> usize {
        if let Some(pos) = self
            .res
            .gs_alphas
            .iter()
            .position(|a| (a - alpha).abs() < 1e-4)
        {
            return pos;
        }
        self.res.gs_alphas.push(alpha);
        self.res.gs_alphas.len() - 1
    }

    // ---- 路径 ----

    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = (self.px(x), self.py(y));
        writeln!(self.out, "{} {} m", n(x), n(y)).expect("写入字符串不会失败");
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = (self.px(x), self.py(y));
        writeln!(self.out, "{} {} l", n(x), n(y)).expect("写入字符串不会失败");
    }

    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32) {
        let (x1, y1) = (self.px(x1), self.py(y1));
        let (x2, y2) = (self.px(x2), self.py(y2));
        let (x3, y3) = (self.px(x3), self.py(y3));
        writeln!(
            self.out,
            "{} {} {} {} {} {} c",
            n(x1),
            n(y1),
            n(x2),
            n(y2),
            n(x3),
            n(y3)
        )
        .expect("写入字符串不会失败");
    }

    fn close_path(&mut self) {
        self.out.push_str("h\n");
    }

    fn rect_path(&mut self, x: f32, y: f32, w: f32, h: f32) {
        // PDF `re` 使用左下角；场景坐标 y 向下，因此下边为 y + h。
        let px = self.px(x);
        let py = self.py(y + h);
        writeln!(
            self.out,
            "{} {} {} {} re",
            n(px),
            n(py),
            n(w * self.scale),
            n(h * self.scale)
        )
        .expect("写入字符串不会失败");
    }

    /// 圆角矩形路径（与 SVG `<rect rx>` 相同的圆角几何）。
    fn rounded_rect_path(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        let r = radius.clamp(0.0, w.min(h) * 0.5);
        if r <= 0.01 {
            self.rect_path(x, y, w, h);
            return;
        }
        const K: f32 = 0.552_284_8;
        let k = K * r;
        self.move_to(x + r, y);
        self.line_to(x + w - r, y);
        self.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
        self.line_to(x + w, y + h - r);
        self.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
        self.line_to(x + r, y + h);
        self.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
        self.line_to(x, y + r);
        self.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        self.close_path();
    }

    fn circle_path(&mut self, cx: f32, cy: f32, r: f32) {
        const K: f32 = 0.552_284_8;
        let k = K * r;
        self.move_to(cx + r, cy);
        self.cubic_to(cx + r, cy + k, cx + k, cy + r, cx, cy + r);
        self.cubic_to(cx - k, cy + r, cx - r, cy + k, cx - r, cy);
        self.cubic_to(cx - r, cy - k, cx - k, cy - r, cx, cy - r);
        self.cubic_to(cx + k, cy - r, cx + r, cy - k, cx + r, cy);
        self.close_path();
    }

    fn polyline_path(&mut self, points: &[(f32, f32)], close: bool) {
        if points.is_empty() {
            return;
        }
        self.move_to(points[0].0, points[0].1);
        for &(x, y) in &points[1..] {
            self.line_to(x, y);
        }
        if close {
            self.close_path();
        }
    }

    fn fill_path(&mut self) {
        self.out.push_str("f\n");
    }

    fn stroke_path(&mut self) {
        self.out.push_str("S\n");
    }

    fn fill_stroke_path(&mut self) {
        self.out.push_str("B\n");
    }

    // ---- 文字 ----

    /// 写入一段文字（场景 x / 基线 y），返回实际宽度（逻辑单位）。
    ///
    /// 同一字符串按字体面切成若干 run，每个 run 用各自嵌入的 Type0 字体写出；粗体用
    /// 「填充+描边」合成，斜体用文本矩阵倾斜合成（不依赖额外粗体/斜体字体文件）。
    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color32,
        bold: bool,
        italic: bool,
        align: TextAlign,
        text: &str,
    ) -> f32 {
        if text.is_empty() || size <= 0.0 {
            return 0.0;
        }
        let runs = self.res.fonts.encode_runs(text);
        if runs.is_empty() {
            return 0.0;
        }
        let width = self.res.fonts.runs_width(&runs, size);
        let mut cx = match align {
            TextAlign::Left => x,
            TextAlign::Center => x - width * 0.5,
        };
        let size_pt = size * self.scale;
        let skew = if italic { 0.21 } else { 0.0 };
        let (r, g, b) = (
            c(color.r() as f32 / 255.0),
            c(color.g() as f32 / 255.0),
            c(color.b() as f32 / 255.0),
        );
        for (fi, cids) in &runs {
            let run_w = cids
                .iter()
                .map(|&cid| {
                    self.res.fonts.faces[*fi]
                        .widths
                        .get(cid as usize)
                        .copied()
                        .unwrap_or(0.0)
                })
                .sum::<f32>()
                * size;
            let x_pt = self.px(cx);
            let y_pt = self.py(baseline);
            if bold {
                // 合成粗体：线宽约为字号的 3%，描边色与填充色一致。
                write!(
                    self.out,
                    "{r} {g} {b} rg\n{r} {g} {b} RG\n{} w\n",
                    n(size_pt * 0.03)
                )
                .expect("写入字符串不会失败");
            } else {
                writeln!(self.out, "{r} {g} {b} rg").expect("写入字符串不会失败");
            }
            write!(
                self.out,
                "BT\n/F{fi} {} Tf\n1 0 {} 1 {} {} Tm\n{} Tr\n<",
                n(size_pt),
                n(skew),
                n(x_pt),
                n(y_pt),
                if bold { 2 } else { 0 }
            )
            .expect("写入字符串不会失败");
            for &cid in cids {
                write!(self.out, "{cid:04X}").expect("写入字符串不会失败");
            }
            self.out.push_str("> Tj\nET\n");
            cx += run_w;
        }
        width
    }

    // ---- 图片 ----

    fn draw_image(&mut self, x: f32, y: f32, w: f32, h: f32, index: usize) {
        let x_pt = self.px(x);
        let y_pt = self.py(y + h);
        write!(
            self.out,
            "q\n{} 0 0 {} {} {} cm\n/Im{} Do\nQ\n",
            n(w * self.scale),
            n(h * self.scale),
            n(x_pt),
            n(y_pt),
            index
        )
        .expect("写入字符串不会失败");
    }

    /// 画一条普通线段（备注分隔线、富文本下划线/删除线）。
    fn stroke_line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, color: Color32, width: f32) {
        self.move_to(x1, y1);
        self.line_to(x2, y2);
        self.stroke_color(color);
        self.line_width(width);
        self.set_dash(&[], false);
        self.stroke_path();
    }
}

// ---------------------------------------------------------------------------
// 场景绘制（与 SVG 导出一致）
// ---------------------------------------------------------------------------

/// 树边：端点、形状（直线/折线/贝塞尔）、虚线、线宽与配色均与 SVG `draw_edges` 一致。
fn draw_edges(
    canvas: &mut PdfCanvas,
    map: &MindMap,
    layout: &Layout,
    style: &LayoutStyle,
    ox: f32,
    oy: f32,
) {
    fn walk(
        canvas: &mut PdfCanvas,
        node: &Node,
        layout: &Layout,
        pal: &theme::MapPalette,
        ox: f32,
        oy: f32,
    ) {
        let Some(nb) = layout.boxes.get(&node.id) else {
            return;
        };
        for c in &node.children {
            let Some(cb) = layout.boxes.get(&c.id) else {
                continue;
            };
            let (x1, y1, x2, y2) = if cb.side == Side::Left {
                (
                    nb.rect.left() + ox,
                    nb.rect.center().y + oy,
                    cb.rect.right() + ox,
                    cb.rect.center().y + oy,
                )
            } else {
                (
                    nb.rect.right() + ox,
                    nb.rect.center().y + oy,
                    cb.rect.left() + ox,
                    cb.rect.center().y + oy,
                )
            };
            let shape = theme::edge_shape(c);
            if shape != theme::EdgeShape::Hidden {
                let color = theme::edge_color_for_palette(c, cb.branch, pal);
                let width = theme::edge_width_for(c);
                let pattern = theme::edge_dash(c).pattern();
                canvas.stroke_color(color);
                canvas.line_width(width);
                canvas.set_dash(pattern, true);
                match shape {
                    theme::EdgeShape::Straight => {
                        canvas.move_to(x1, y1);
                        canvas.line_to(x2, y2);
                        canvas.stroke_path();
                    }
                    theme::EdgeShape::Elbow => {
                        // 与 SVG 相同：父节点水平伸出、垂直转折、水平连到子节点。
                        let mx = (x1 + x2) / 2.0;
                        canvas.move_to(x1, y1);
                        canvas.line_to(mx, y1);
                        canvas.line_to(mx, y2);
                        canvas.line_to(x2, y2);
                        canvas.stroke_path();
                    }
                    _ => {
                        // 曲线、未知样式与 summary 都按贝塞尔曲线绘制。
                        let cx = (x1 + x2) / 2.0;
                        canvas.move_to(x1, y1);
                        canvas.cubic_to(cx, y1, cx, y2, x2, y2);
                        canvas.stroke_path();
                    }
                }
            }
        }
        for c in &node.children {
            if layout.boxes.contains_key(&c.id) {
                walk(canvas, c, layout, pal, ox, oy);
            }
        }
    }
    let pal = style.map_palette();
    walk(canvas, &map.root, layout, &pal, ox, oy);
}

/// 箭头链接（`<arrowlink>`）：曲线/直线、虚线、起止箭头与 SVG 相同。
fn draw_arrowlinks(canvas: &mut PdfCanvas, map: &MindMap, layout: &Layout, ox: f32, oy: f32) {
    map.for_each(|node| {
        let Some(src) = layout.boxes.get(&node.id) else {
            return;
        };
        for a in &node.arrowlinks {
            let Some(dst) = a.target.and_then(|t| layout.boxes.get(&t)) else {
                continue;
            };
            let x1 = src.rect.center().x + ox;
            let y1 = src.rect.center().y + oy;
            let x2 = dst.rect.center().x + ox;
            let y2 = dst.rect.center().y + oy;
            let curve = crate::model::arrow_curve_points(a, (x1, y1), (x2, y2), 1.0);
            let color = a
                .color
                .as_deref()
                .and_then(theme::parse_hex)
                .unwrap_or(theme::DEFAULT_ARROW);
            canvas.stroke_color(color);
            canvas.line_width(1.5);
            canvas.set_dash(&[5.0, 3.0], true);
            if curve.cubic {
                canvas.move_to(curve.p0.0, curve.p0.1);
                canvas.cubic_to(
                    curve.c1.0, curve.c1.1, curve.c2.0, curve.c2.1, curve.p3.0, curve.p3.1,
                );
            } else {
                canvas.move_to(curve.p0.0, curve.p0.1);
                canvas.line_to(curve.p3.0, curve.p3.1);
            }
            canvas.stroke_path();
            let (end_dir, start_dir) = if curve.cubic {
                (
                    (curve.p3.0 - curve.c2.0, curve.p3.1 - curve.c2.1),
                    (curve.p0.0 - curve.c1.0, curve.p0.1 - curve.c1.1),
                )
            } else {
                (
                    (curve.p3.0 - curve.p0.0, curve.p3.1 - curve.p0.1),
                    (curve.p0.0 - curve.p3.0, curve.p0.1 - curve.p3.1),
                )
            };
            if a.end_arrow_visible() {
                draw_arrowhead(canvas, curve.p3, end_dir, color);
            }
            if a.start_arrow_visible() {
                draw_arrowhead(canvas, curve.p0, start_dir, color);
            }
        }
    });
}

/// 实心三角箭头（与 SVG `push_svg_arrowhead` 相同尺寸：长 8、半宽 4.5）。
fn draw_arrowhead(canvas: &mut PdfCanvas, tip: (f32, f32), dir: (f32, f32), color: Color32) {
    let len = (dir.0 * dir.0 + dir.1 * dir.1).sqrt();
    let (ux, uy) = if len.is_finite() && len > 1e-4 {
        (dir.0 / len, dir.1 / len)
    } else {
        (1.0, 0.0)
    };
    let head = 8.0;
    let wing = 4.5;
    let bx = tip.0 - ux * head;
    let by = tip.1 - uy * head;
    let p1 = (bx - uy * wing, by + ux * wing);
    let p2 = (bx + uy * wing, by - ux * wing);
    canvas.fill_color(color);
    canvas.polyline_path(&[tip, p1, p2], true);
    canvas.fill_path();
}

/// 云框：填充 18% 透明度、描边不透明（与 SVG `cloud_svg` 一致）。
fn draw_cloud(canvas: &mut PdfCanvas, rect: Rect, color: Color32, shape: theme::CloudShape) {
    let gs = canvas.alpha_gs(0.18);
    write!(canvas.out, "q\n/GS{gs} gs\n").expect("写入字符串不会失败");
    canvas.fill_color(color);
    canvas.stroke_color(color);
    canvas.line_width(theme::CLOUD_STROKE_WIDTH);
    canvas.set_dash(&[], false);
    match shape {
        theme::CloudShape::Star => {
            let pts =
                theme::star_points(rect.center(), rect.width() * 0.5, rect.height() * 0.5, 10);
            let points: Vec<(f32, f32)> = pts.iter().map(|p| (p.x, p.y)).collect();
            canvas.polyline_path(&points, true);
            canvas.fill_stroke_path();
        }
        other => {
            let rx = match other {
                theme::CloudShape::RoundRect => 8.0,
                theme::CloudShape::Rect => 2.0,
                _ => 14.0,
            };
            canvas.rounded_rect_path(rect.left(), rect.top(), rect.width(), rect.height(), rx);
            canvas.fill_stroke_path();
        }
    }
    canvas.out.push_str("Q\n");
}

/// 内置图标的一个矢量图元（坐标原点为图标中心，半径 1.0；与 `icons::svg` 一致）。
fn draw_icon_piece(
    canvas: &mut PdfCanvas,
    piece: &crate::icons::Piece,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let half = (size * 0.5).max(1.0);
    let color = piece.color;
    match &piece.prim {
        crate::icons::Prim::Circle { cx: x, cy: y, r } => {
            canvas.circle_path(cx + x * half, cy + y * half, r * half);
            canvas.fill_color(color);
            canvas.fill_path();
        }
        crate::icons::Prim::Ring { cx: x, cy: y, r, w } => {
            canvas.circle_path(cx + x * half, cy + y * half, r * half);
            canvas.stroke_color(color);
            canvas.line_width((w * half).max(0.8));
            canvas.set_dash(&[], false);
            canvas.stroke_path();
        }
        crate::icons::Prim::Rect {
            cx: x,
            cy: y,
            w,
            h,
            round,
        } => {
            canvas.rounded_rect_path(
                cx + (x - w * 0.5) * half,
                cy + (y - h * 0.5) * half,
                w * half,
                h * half,
                round * half,
            );
            canvas.fill_color(color);
            canvas.fill_path();
        }
        crate::icons::Prim::RectStroke {
            cx: x,
            cy: y,
            w,
            h,
            round,
            w2,
        } => {
            canvas.rounded_rect_path(
                cx + (x - w * 0.5) * half,
                cy + (y - h * 0.5) * half,
                w * half,
                h * half,
                round * half,
            );
            canvas.stroke_color(color);
            canvas.line_width((w2 * half).max(0.8));
            canvas.set_dash(&[], false);
            canvas.stroke_path();
        }
        crate::icons::Prim::Poly(pts) => {
            let points: Vec<(f32, f32)> = pts
                .iter()
                .map(|(x, y)| (cx + x * half, cy + y * half))
                .collect();
            canvas.polyline_path(&points, true);
            canvas.fill_color(color);
            canvas.fill_path();
        }
        crate::icons::Prim::Line { pts, w } => {
            let points: Vec<(f32, f32)> = pts
                .iter()
                .map(|(x, y)| (cx + x * half, cy + y * half))
                .collect();
            canvas.polyline_path(&points, false);
            canvas.stroke_color(color);
            canvas.line_width((w * half).max(0.8));
            canvas.set_dash(&[], true);
            canvas.stroke_path();
        }
        crate::icons::Prim::Text {
            cx: x,
            cy: y,
            text,
            size: tsize,
        } => {
            let font_size = (size * tsize).max(6.0);
            let bx = cx + x * half;
            let by = cy + y * half;
            // SVG 使用 dominant-baseline="central"；这里按字号 0.35 倍偏移近似居中。
            canvas.draw_text(
                bx,
                by + font_size * 0.35,
                font_size,
                color,
                true,
                false,
                TextAlign::Center,
                text,
            );
        }
    }
}

/// 节点图标：内置图标走矢量图元，自定义图标嵌入位图（缺失/损坏时回退通用矢量图形）。
fn draw_node_icon(
    canvas: &mut PdfCanvas,
    code: &str,
    cx: f32,
    cy: f32,
    size: f32,
    base_dir: Option<&Path>,
) {
    if !crate::icons::is_custom_icon(code) {
        for piece in crate::icons::pieces(code) {
            draw_icon_piece(canvas, &piece, cx, cy, size);
        }
        return;
    }
    if let Some((bytes, mime)) = crate::icons::pdf_custom_icon(code, base_dir) {
        if let Some(idx) = canvas.res.images.register_encoded(&bytes, mime) {
            // 与 SVG preserveAspectRatio="xMidYMid meet" 一致：等比缩放后居中放入方框。
            let img = &canvas.res.images.entries[idx];
            let (w, h) = (img.width.max(1) as f32, img.height.max(1) as f32);
            let scale = (size / w).min(size / h);
            let dw = (w * scale).max(1.0);
            let dh = (h * scale).max(1.0);
            canvas.draw_image(cx - dw * 0.5, cy - dh * 0.5, dw, dh, idx);
            return;
        }
    }
    // 缺失/损坏：回退通用矢量图形（与 SVG `svg_node_icon` 一致，不额外画提示点）。
    for piece in crate::icons::pieces("generic") {
        draw_icon_piece(canvas, &piece, cx, cy, size);
    }
}

/// 画一个折叠标记（白底圆 + 分支色描边 + 隐藏子节点数）。
fn draw_fold_marker(canvas: &mut PdfCanvas, cx: f32, cy: f32, hidden: usize, color: Color32) {
    canvas.circle_path(cx, cy, 7.0);
    canvas.fill_color(Color32::WHITE);
    canvas.fill_path();
    canvas.circle_path(cx, cy, 7.0);
    canvas.stroke_color(color);
    canvas.line_width(1.2);
    canvas.set_dash(&[], false);
    canvas.stroke_path();
    let label = hidden.to_string();
    canvas.draw_text(
        cx,
        cy + 3.2,
        9.0,
        color,
        false,
        false,
        TextAlign::Center,
        &label,
    );
}

/// 单个节点：云框 → 主体 → 图标 → 文字/富文本 → 徽标 → 折叠标记（与 SVG `draw_svg_node` 一致）。
#[allow(clippy::too_many_arguments)]
fn draw_node(
    canvas: &mut PdfCanvas,
    node: &Node,
    nb: &NodeBox,
    style: &LayoutStyle,
    registry: &crate::model::AttributeRegistry,
    ox: f32,
    oy: f32,
    base_dir: Option<&Path>,
) {
    let pal = style.map_palette();
    let vis = theme::node_visual_with_palette(node, nb.branch, nb.depth, &pal);
    let r = nb.rect;
    let (x, y, w, h) = (r.left() + ox, r.top() + oy, r.width(), r.height());

    // 云框画在节点主体之下（半透明填充不遮盖节点背景色）。
    if let Some(cloud) = &node.cloud {
        let color = theme::cloud_color(cloud);
        let shape = theme::cloud_shape(node);
        let cloud_rect =
            Rect::from_min_size(egui::pos2(x - 6.0, y - 6.0), egui::vec2(w + 12.0, h + 12.0));
        draw_cloud(canvas, cloud_rect, color, shape);
    }

    // 节点主体：圆角/胶囊/叉形下划线；边框颜色、宽度与线型。
    let radius = theme::node_corner_radius(vis.shape, h);
    match vis.shape {
        theme::NodeShape::Fork => {
            let by = y + h - 0.5;
            canvas.move_to(x + 2.0, by);
            canvas.line_to(x + w - 2.0, by);
            canvas.stroke_color(vis.border.color);
            canvas.line_width(vis.border.width);
            canvas.set_dash(vis.border_dash.pattern(), true);
            canvas.stroke_path();
        }
        _ => {
            canvas.rounded_rect_path(x, y, w, h, radius);
            canvas.fill_color(vis.fill);
            if vis.border.width > 0.0 {
                canvas.stroke_color(vis.border.color);
                canvas.line_width(vis.border.width);
                canvas.set_dash(vis.border_dash.pattern(), false);
                canvas.fill_stroke_path();
            } else {
                canvas.fill_path();
            }
        }
    }

    // 图标统一位于节点左侧（与 SVG 坐标一致）。
    let font_size = style.node_font_size(node, nb.depth);
    let (pad_x, _pad_y) = style.node_pad(node);
    let wrap_w = style.node_wrap_width(node);
    let icon_gap = if node.icons.is_empty() { 0.0 } else { 3.0 };
    let icons_w = style.icons_width(node.icons.len()) + icon_gap;
    for (i, icon) in node.icons.iter().enumerate() {
        let cx = r.left() + ox + pad_x + i as f32 * style.icon_w + 7.0;
        let cy = r.center().y + oy;
        draw_node_icon(canvas, icon, cx, cy, 14.0, base_dir);
    }

    // 文字：普通节点按近似折行结果绘制；富文本节点复用与 SVG 相同的块/行布局。
    let tx = r.left() + ox + pad_x + icons_w;
    if let Some(html) = node.rich_html.as_deref() {
        if !html.trim().is_empty() {
            let doc = crate::rich::parse_html(html);
            draw_rich_doc(
                canvas,
                &doc,
                tx,
                r.center().y + oy,
                font_size,
                wrap_w,
                vis.text,
                base_dir,
            );
        }
    } else {
        let lines = crate::text::wrap_text_approx(&node.text, font_size, wrap_w);
        let line_h = font_size * 1.25;
        let total_h = line_h * lines.len() as f32;
        let mut ty = r.center().y + oy - total_h * 0.5 + line_h * 0.5 + font_size * 0.35;
        let bold = crate::text::node_is_bold(node, nb.depth);
        let italic = node.font.as_ref().map(|f| f.italic).unwrap_or(false);
        for line in &lines {
            canvas.draw_text(
                tx,
                ty,
                font_size,
                vis.text,
                bold,
                italic,
                TextAlign::Left,
                line,
            );
            ty += line_h;
        }
    }

    // 右侧备注 / 链接小徽标（白字 L / N）。
    let has_note = node
        .note
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let has_link = node
        .link
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let mut badge_right = r.right() + ox - pad_x - 5.0;
    let cy = r.center().y + oy;
    if has_link {
        canvas.circle_path(badge_right, cy, 5.0);
        canvas.fill_color(theme::LINK_BADGE);
        canvas.fill_path();
        canvas.draw_text(
            badge_right,
            cy + 2.6,
            7.5,
            Color32::WHITE,
            false,
            false,
            TextAlign::Center,
            "L",
        );
        badge_right -= 13.0;
    }
    if has_note {
        canvas.circle_path(badge_right, cy, 5.0);
        canvas.fill_color(theme::NOTE_BADGE);
        canvas.fill_path();
        canvas.draw_text(
            badge_right,
            cy + 2.6,
            7.5,
            Color32::WHITE,
            false,
            false,
            TextAlign::Center,
            "N",
        );
    }

    // 折叠标记（统一导出选项会清除折叠标记，保留以兼容直接传入含折叠的布局）。
    if nb.hidden_children > 0 {
        let cx = if nb.side == Side::Left {
            r.left() + ox - 9.0
        } else {
            r.right() + ox + 9.0
        };
        draw_fold_marker(
            canvas,
            cx,
            cy,
            nb.hidden_children,
            pal.branch_color(nb.branch),
        );
    }

    // N-03：节点下方属性表（与画布/SVG/PNG 一致）
    if let Some(attr_rect) = nb.attr_rect {
        draw_attribute_table(canvas, node, attr_rect, registry, ox, oy, &pal);
    }
}

/// 绘制节点属性表（N-03 PDF 矢量绘制：单元格底色/边框为矢量，文字可选中复制）。
#[allow(clippy::too_many_arguments)]
fn draw_attribute_table(
    canvas: &mut PdfCanvas,
    node: &Node,
    attr_rect: Rect,
    registry: &crate::model::AttributeRegistry,
    ox: f32,
    oy: f32,
    pal: &crate::theme::MapPalette,
) {
    let Some(metrics) = crate::attributes::table_metrics(node, registry) else {
        return;
    };
    let rows = crate::attributes::visible_attributes(node, registry);
    let colors = crate::attributes::table_colors(pal);
    let x = attr_rect.left() + ox;
    let y = attr_rect.top() + oy;
    let w = attr_rect.width();
    let h = attr_rect.height();
    let col0 = metrics.col_widths[0];
    let row_h = metrics.row_height;
    for (i, (name, value)) in rows.iter().enumerate() {
        let top = y + i as f32 * row_h;
        canvas.fill_color(if i % 2 == 0 {
            colors.cell
        } else {
            colors.cell_alt
        });
        canvas.rect_path(x, top, w, row_h);
        canvas.fill_path();
        canvas.stroke_line(x + col0, top, x + col0, top + row_h, colors.border, 1.0);
        canvas.stroke_line(x, top + row_h, x + w, top + row_h, colors.border, 1.0);
        let baseline = top + row_h / 2.0 + metrics.font_size * 0.35;
        for (ci, cell) in [(0usize, *name), (1usize, *value)] {
            let cell_x = if ci == 0 { x } else { x + col0 };
            let fitted =
                crate::attributes::fit_cell_text(cell, metrics.font_size, metrics.col_widths[ci]);
            if fitted.is_empty() {
                continue;
            }
            canvas.draw_text(
                cell_x + crate::attributes::ATTR_CELL_PAD_X,
                baseline,
                metrics.font_size,
                colors.text,
                false,
                false,
                TextAlign::Left,
                &fitted,
            );
        }
    }
    canvas.rect_path(x, y, w, h);
    canvas.stroke_color(colors.border);
    canvas.line_width(1.0);
    canvas.set_dash(&[], false);
    canvas.stroke_path();
}

/// 富文本行：逐段写出文字并补下划线/删除线；返回结束 y（逻辑单位）。
fn draw_rich_lines(
    canvas: &mut PdfCanvas,
    lines: &[crate::rich::SvgLine],
    x: f32,
    y_start: f32,
    default_color: Color32,
) -> f32 {
    let mut y = y_start;
    for line in lines {
        let baseline = y + line.height * 0.8;
        let mut cx = x;
        for seg in &line.segs {
            let style = &seg.style;
            let color = style.color.unwrap_or(default_color);
            let width = canvas.draw_text(
                cx,
                baseline,
                seg.size,
                color,
                style.bold,
                style.italic,
                TextAlign::Left,
                &seg.text,
            );
            let deco_w = (seg.size * 0.07).max(0.8);
            if style.underline || style.link.is_some() {
                canvas.stroke_line(
                    cx,
                    baseline + seg.size * 0.12,
                    cx + width,
                    baseline + seg.size * 0.12,
                    color,
                    deco_w,
                );
            }
            if style.strike {
                canvas.stroke_line(
                    cx,
                    baseline - seg.size * 0.3,
                    cx + width,
                    baseline - seg.size * 0.3,
                    color,
                    deco_w,
                );
            }
            cx += width;
        }
        y += line.height;
    }
    y
}

/// 富文本文档：块切分、纵向居中、表格与图片占位与 `rich::to_svg_doc` 保持一致。
#[allow(clippy::too_many_arguments)]
fn draw_rich_doc(
    canvas: &mut PdfCanvas,
    doc: &crate::rich::RichDoc,
    x: f32,
    center_y: f32,
    base_font: f32,
    max_width: Option<f32>,
    default_color: Color32,
    base_dir: Option<&Path>,
) {
    use crate::rich::{SvgBlock, BLOCK_GAP};
    let mut blocks: Vec<SvgBlock> = Vec::new();
    for block in &doc.blocks {
        match block {
            crate::rich::RichBlock::Text {
                runs,
                bullet,
                number,
                indent,
            } => {
                let lines = crate::rich::svg_text_blocks(
                    runs, *bullet, *number, *indent, base_font, max_width,
                );
                blocks.push(SvgBlock::Text(lines));
            }
            crate::rich::RichBlock::Image { src, width, height } => {
                let (w, h) =
                    crate::rich::image_display_size(src, base_dir, *width, *height, max_width, 1.0);
                blocks.push(SvgBlock::Image {
                    src: src.clone(),
                    w,
                    h,
                });
            }
            crate::rich::RichBlock::Table { rows, .. } => {
                let (cells, col_widths, row_heights) =
                    crate::rich::svg_table_layout(rows, base_font, max_width);
                blocks.push(SvgBlock::Table {
                    cells,
                    col_widths,
                    row_heights,
                });
            }
        }
    }
    let mut total = 0.0f32;
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            total += BLOCK_GAP;
        }
        total += match block {
            SvgBlock::Text(lines) => lines.iter().map(|l| l.height).sum::<f32>(),
            SvgBlock::Image { h, .. } => *h,
            SvgBlock::Table { row_heights, .. } => row_heights.iter().sum::<f32>(),
        };
    }
    let mut y = center_y - total * 0.5;
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            y += BLOCK_GAP;
        }
        match block {
            SvgBlock::Text(lines) => {
                y = draw_rich_lines(canvas, lines, x, y, default_color);
            }
            SvgBlock::Image { src, w, h } => {
                let mut drawn = false;
                if let Some((bytes, mime)) = crate::rich::pdf_image_source(src, base_dir) {
                    if let Some(idx) = canvas.res.images.register_encoded(&bytes, &mime) {
                        canvas.draw_image(x, y, *w, *h, idx);
                        drawn = true;
                    }
                }
                if !drawn {
                    // 与 SVG 的占位一致：浅灰底 + 细边框 + “图片无法加载”。
                    canvas.rounded_rect_path(x, y, *w, *h, 4.0);
                    canvas.fill_color(Color32::from_rgb(0xE5, 0xE7, 0xEB));
                    canvas.stroke_color(Color32::from_rgb(0x94, 0xA3, 0xB8));
                    canvas.line_width(1.0);
                    canvas.set_dash(&[], false);
                    canvas.fill_stroke_path();
                    canvas.draw_text(
                        x + *w * 0.5,
                        y + *h * 0.5 + 4.0,
                        12.0,
                        Color32::from_rgb(0x47, 0x55, 0x69),
                        false,
                        false,
                        TextAlign::Center,
                        "图片无法加载",
                    );
                }
                y += *h;
            }
            SvgBlock::Table {
                cells,
                col_widths,
                row_heights,
            } => {
                let total_h: f32 = row_heights.iter().sum();
                let total_w: f32 = col_widths.iter().sum();
                // 网格线
                let grid = Color32::from_rgb(0x94, 0xA3, 0xB8);
                let mut gx = x;
                canvas.stroke_line(gx, y, gx, y + total_h, grid, 0.8);
                for cw in col_widths {
                    gx += cw;
                    canvas.stroke_line(gx, y, gx, y + total_h, grid, 0.8);
                }
                let mut gy = y;
                canvas.stroke_line(x, gy, x + total_w, gy, grid, 0.8);
                for rh in row_heights {
                    gy += rh;
                    canvas.stroke_line(x, gy, x + total_w, gy, grid, 0.8);
                }
                // 单元格文字
                let mut cy = y;
                for (ri, row) in cells.iter().enumerate() {
                    let mut cx = x;
                    for (ci, cell_lines) in row.iter().enumerate() {
                        let cw = col_widths.get(ci).copied().unwrap_or(0.0);
                        draw_rich_lines(canvas, cell_lines, cx + 5.0, cy + 5.0, default_color);
                        cx += cw;
                    }
                    cy += row_heights.get(ri).copied().unwrap_or(0.0);
                }
                y += total_h;
            }
        }
    }
}

/// 备注附录：标题“备注”、分隔线与条目（行模型与 SVG/位图共用）。
fn draw_notes_appendix(canvas: &mut PdfCanvas, rows: &[NoteRow], width: f32, top: f32) {
    canvas.stroke_line(
        NOTES_PAD,
        top,
        (width - NOTES_PAD).max(NOTES_PAD),
        top,
        Color32::from_rgb(0xCB, 0xD5, 0xE1),
        1.0,
    );
    canvas.draw_text(
        NOTES_PAD,
        top + 4.0 + 16.0,
        14.0,
        Color32::from_rgb(0x33, 0x41, 0x55),
        true,
        false,
        TextAlign::Left,
        "备注",
    );
    let mut y = top + 4.0 + NOTES_TITLE_H;
    for row in rows {
        match row {
            NoteRow::Path(text) => {
                y += NOTES_PATH_LH;
                canvas.draw_text(
                    NOTES_PAD,
                    y - 4.0,
                    NOTES_PATH_FS,
                    Color32::from_rgb(0x64, 0x74, 0x8B),
                    false,
                    false,
                    TextAlign::Left,
                    text,
                );
            }
            NoteRow::Note(text) => {
                y += NOTES_NOTE_LH;
                canvas.draw_text(
                    NOTES_PAD,
                    y - 4.0,
                    NOTES_NOTE_FS,
                    Color32::from_rgb(0x1F, 0x29, 0x37),
                    false,
                    false,
                    TextAlign::Left,
                    text,
                );
            }
            NoteRow::Blank => y += NOTES_GAP,
        }
    }
}

// ---------------------------------------------------------------------------
// 写出 PDF
// ---------------------------------------------------------------------------

/// 生成 PDF 对象编号（从 1 开始）。
fn alloc_ref(next: &mut i32) -> Ref {
    let r = Ref::new(*next);
    *next += 1;
    r
}

/// 每个子集字体唯一的 6 位大写前缀（PDF 规范建议子集字体名带 6 字母标签）。
fn subset_tag(face: &PdfFontFace) -> String {
    const ALPHABET: &[u8; 26] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut h = 0xcbf29ce484222325u64 ^ (face.ps_name.len() as u64);
    for g in face.remapper.remapped_gids() {
        h ^= g as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let mut tag = String::with_capacity(6);
    for i in 0..6 {
        let idx = ((h >> (i * 5)) % 26) as usize;
        tag.push(ALPHABET[idx] as char);
    }
    tag
}

/// 生成 ToUnicode CMap（CID → Unicode，供阅读器选中/复制与搜索）。
fn build_to_unicode(face: &PdfFontFace) -> Vec<u8> {
    let mut cmap = UnicodeCmap::<u16>::new(
        Name(b"FMRS-Identity-UCS"),
        SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"UCS"),
            supplement: 0,
        },
    );
    for (cid, ch) in face.unicode.iter().enumerate() {
        if cid == 0 {
            continue;
        }
        if let Some(ch) = ch {
            cmap.pair(cid as u16, *ch);
        }
    }
    cmap.finish().into_vec()
}

/// 一页的内容流与页面尺寸（多页 PDF 写出使用）。
struct PdfPageContent {
    width: f32,
    height: f32,
    content: String,
}

/// 把一页或多页内容流写成完整 PDF 字节。
///
/// 字体子集、图片对象与透明度状态跨页共享：对象只写一次，每页的资源字典都引用同一批对象。
/// 单页时对象的写出顺序与 T57 旧实现一致，保证既有 PDF 输出不变。
fn finish_pdf_pages(res: PdfResources, pages: &[PdfPageContent]) -> Result<Vec<u8>> {
    if pages.is_empty() {
        bail!("PDF 至少需要一页");
    }
    let PdfResources {
        fonts,
        images,
        gs_alphas,
    } = res;

    let mut pdf = Pdf::new();
    let mut next = 1i32;
    let catalog_id = alloc_ref(&mut next);
    let pages_id = alloc_ref(&mut next);
    let mut page_ids: Vec<Ref> = Vec::with_capacity(pages.len());
    let mut content_ids: Vec<Ref> = Vec::with_capacity(pages.len());
    for _ in pages {
        page_ids.push(alloc_ref(&mut next));
        content_ids.push(alloc_ref(&mut next));
    }

    // 每个已用字体 5 个对象：Type0、CIDFont、FontDescriptor、FontFile2、ToUnicode。
    let mut font_ids: Vec<(Ref, Ref, Ref, Ref, Ref)> = Vec::new();
    for face in &fonts.faces {
        if face.used {
            font_ids.push((
                alloc_ref(&mut next),
                alloc_ref(&mut next),
                alloc_ref(&mut next),
                alloc_ref(&mut next),
                alloc_ref(&mut next),
            ));
        } else {
            // 未使用字体不注册到资源字典，但索引仍需与字体面数组对齐；
            // pdf_writer 不接受 Ref(0)，分配未写入对象的合法编号占位（PDF 允许对象编号不连续）。
            font_ids.push((
                alloc_ref(&mut next),
                alloc_ref(&mut next),
                alloc_ref(&mut next),
                alloc_ref(&mut next),
                alloc_ref(&mut next),
            ));
        }
    }
    let mut image_ids: Vec<(Ref, Option<Ref>)> = Vec::new();
    for img in &images.entries {
        let id = alloc_ref(&mut next);
        let smask = img.alpha.as_ref().map(|_| alloc_ref(&mut next));
        image_ids.push((id, smask));
    }
    let gs_ids: Vec<Ref> = (0..gs_alphas.len()).map(|_| alloc_ref(&mut next)).collect();

    pdf.catalog(catalog_id).pages(pages_id);
    pdf.pages(pages_id)
        .kids(page_ids.iter().copied())
        .count(page_ids.len() as i32);

    for (page_index, page_content) in pages.iter().enumerate() {
        let mut page = pdf.page(page_ids[page_index]);
        page.parent(pages_id)
            .media_box(PdfRect::new(
                0.0,
                0.0,
                page_content.width,
                page_content.height,
            ))
            .contents(content_ids[page_index]);
        let mut resources = page.resources();
        if font_ids
            .iter()
            .enumerate()
            .any(|(i, _)| fonts.faces[i].used)
        {
            let mut font_dict = resources.fonts();
            for (i, ids) in font_ids.iter().enumerate() {
                if fonts.faces[i].used {
                    let name = format!("F{i}");
                    font_dict.pair(Name(name.as_bytes()), ids.0);
                }
            }
        }
        if !image_ids.is_empty() {
            let mut xobjects = resources.x_objects();
            for (i, (id, _)) in image_ids.iter().enumerate() {
                let name = format!("Im{i}");
                xobjects.pair(Name(name.as_bytes()), *id);
            }
        }
        if !gs_ids.is_empty() {
            let mut gs_dict = resources.ext_g_states();
            for (i, id) in gs_ids.iter().enumerate() {
                let name = format!("GS{i}");
                gs_dict.pair(Name(name.as_bytes()), *id);
            }
        }
    }

    // 内容流：压缩后更小则用 FlateDecode。
    for (page_index, page_content) in pages.iter().enumerate() {
        let content = &page_content.content;
        let compressed = deflate(content.as_bytes());
        if !compressed.is_empty() && compressed.len() < content.len() {
            pdf.stream(content_ids[page_index], &compressed)
                .filter(Filter::FlateDecode);
        } else {
            pdf.stream(content_ids[page_index], content.as_bytes());
        }
    }
    // 字体对象
    for (i, face) in fonts.faces.iter().enumerate() {
        if !face.used {
            continue;
        }
        let (type0_id, cid_id, desc_id, file_id, cmap_id) = font_ids[i];
        let base_name = format!("{}+{}", subset_tag(face), face.ps_name);

        // 子集化并嵌入字体文件（Flate 压缩，/Length1 记录解压后长度）。
        let subset = subsetter::subset(face.data.as_slice(), face.index, &face.remapper)
            .map_err(|e| anyhow!("PDF 字体子集化失败（{}）：{e}", face.ps_name))?;
        let compressed_font = deflate(&subset);
        {
            let mut stream = pdf.stream(file_id, &compressed_font);
            stream.pair(Name(b"Length1"), subset.len() as i32);
            stream.filter(Filter::FlateDecode);
        }

        // 字体描述符
        {
            let mut desc = pdf.font_descriptor(desc_id);
            desc.name(Name(base_name.as_bytes()))
                .flags(FontFlags::SYMBOLIC)
                .bbox(PdfRect::new(
                    face.bbox[0],
                    face.bbox[1],
                    face.bbox[2],
                    face.bbox[3],
                ))
                .italic_angle(0.0)
                .ascent(face.ascender * 1000.0)
                .descent(face.descender * 1000.0)
                .cap_height(face.ascender * 1000.0 * 0.7)
                .stem_v(80.0)
                .font_file2(file_id);
        }

        // CIDFontType2：Identity-H 的 CID 即子集字体 GID。
        {
            let mut cid = pdf.cid_font(cid_id);
            cid.subtype(CidFontType::Type2)
                .base_font(Name(base_name.as_bytes()))
                .system_info(SystemInfo {
                    registry: Str(b"Adobe"),
                    ordering: Str(b"Identity"),
                    supplement: 0,
                })
                .font_descriptor(desc_id)
                .default_width(1000.0)
                .cid_to_gid_map_predefined(Name(b"Identity"));
            cid.widths()
                .consecutive(0, face.widths.iter().map(|w| w * 1000.0));
        }

        // ToUnicode CMap
        let cmap = build_to_unicode(face);
        pdf.stream(cmap_id, &cmap);

        // Type0 字体
        {
            let mut type0 = pdf.type0_font(type0_id);
            type0
                .base_font(Name(base_name.as_bytes()))
                .encoding_predefined(Name(b"Identity-H"))
                .descendant_font(cid_id)
                .to_unicode(cmap_id);
        }
    }

    // 图片对象
    for (i, img) in images.entries.iter().enumerate() {
        let (id, smask_id) = image_ids[i];
        let write_image = |pdf: &mut Pdf, id: Ref, data: &[u8], alpha: Option<&[u8]>| {
            let mut obj = pdf.image_xobject(id, data);
            obj.width(img.width as i32)
                .height(img.height as i32)
                .bits_per_component(8);
            if img.jpeg.is_some() {
                obj.filter(Filter::DctDecode);
            } else {
                obj.filter(Filter::FlateDecode);
            }
            if img.gray {
                obj.color_space().device_gray();
            } else {
                obj.color_space().device_rgb();
            }
            if let Some(mask_id) = smask_id {
                obj.s_mask(mask_id);
            }
            let _ = alpha;
        };
        if let Some(jpeg) = &img.jpeg {
            write_image(&mut pdf, id, jpeg, None);
        } else {
            let rgb = deflate(&img.rgb);
            write_image(&mut pdf, id, &rgb, None);
        }
        if let (Some(mask_id), Some(alpha)) = (smask_id, &img.alpha) {
            let mask = deflate(alpha);
            let mut obj = pdf.image_xobject(mask_id, &mask);
            obj.width(img.width as i32)
                .height(img.height as i32)
                .bits_per_component(8)
                .filter(Filter::FlateDecode);
            obj.color_space().device_gray();
        }
    }

    // 填充透明度状态（云框 18%）
    for (i, alpha) in gs_alphas.iter().enumerate() {
        pdf.ext_graphics(gs_ids[i]).non_stroking_alpha(*alpha);
    }

    Ok(pdf.finish())
}

// ---------------------------------------------------------------------------
// 入口
// ---------------------------------------------------------------------------

/// 把布局后的地图渲染为单页矢量 PDF（不修改 `map` / `layout`）。
///
/// `include_notes` 为 true 时在地图下方追加备注附录（仅布局中可见的节点）。
pub(crate) fn export_pdf_bytes(
    map: &MindMap,
    layout: &Layout,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    include_notes: bool,
) -> Result<Vec<u8>> {
    const PAD: f32 = 40.0;
    let b = layout.bounds;
    if !b.is_finite() || b.width() <= 0.0 || b.height() <= 0.0 {
        bail!("导图为空或布局无效，无法导出 PDF");
    }
    let width = b.width() + PAD * 2.0;
    let height = b.height() + PAD * 2.0;
    let ox = PAD - b.left();
    let oy = PAD - b.top();

    // 备注附录（与 SVG `to_svg_document` 相同的行模型与高度计算）。
    let rows = if include_notes {
        let entries = note_entries(map, layout);
        if entries.is_empty() {
            Vec::new()
        } else {
            let wrap_w = (width - NOTES_PAD * 2.0).max(160.0);
            build_note_rows(&entries, wrap_w)
        }
    } else {
        Vec::new()
    };
    let appendix_h = if rows.is_empty() {
        0.0
    } else {
        note_rows_added_height(&rows)
    };
    let logical_w = width.ceil();
    let logical_h = (height + appendix_h).ceil();

    // 页面超过 PDF 实现上限时整体等比缩小（不裁切任何内容），否则 1:1。
    let max_side = logical_w.max(logical_h);
    let scale = if max_side > PDF_MAX_PAGE_SIDE {
        PDF_MAX_PAGE_SIDE / max_side
    } else {
        1.0
    };
    let page_w = logical_w * scale;
    let page_h = logical_h * scale;

    let mut resources = PdfResources::new()?;
    let mut canvas = PdfCanvas::new(scale, page_h, 0.0, 0.0, &mut resources)?;
    // 背景：经典主题白底，其余主题跟随导图主题画布色（与 SVG 一致）。
    let pal = style.map_palette();
    let background = if style.map_theme == theme::MapTheme::Classic {
        Color32::WHITE
    } else {
        pal.canvas_bg
    };
    canvas.fill_color(background);
    canvas.rect_path(0.0, 0.0, logical_w, logical_h);
    canvas.fill_path();

    // 绘制顺序与 SVG 一致：边 → 节点 → 箭头链接 → 备注附录。
    draw_edges(&mut canvas, map, layout, style, ox, oy);
    map.for_each(|node| {
        if let Some(nb) = layout.boxes.get(&node.id) {
            draw_node(
                &mut canvas,
                node,
                nb,
                style,
                &map.attribute_registry,
                ox,
                oy,
                base_dir,
            );
        }
    });
    draw_arrowlinks(&mut canvas, map, layout, ox, oy);
    if !rows.is_empty() {
        draw_notes_appendix(&mut canvas, &rows, width, height);
    }

    let content = canvas.into_content();
    let pages = [PdfPageContent {
        width: page_w,
        height: page_h,
        content,
    }];
    finish_pdf_pages(resources, &pages).context("PDF 写出失败")
}

/// T59：按分页计划把所选页写成多页矢量 PDF（不修改 `map` / `layout`）。
///
/// - 每页 MediaBox 为纸张尺寸（pt，随横纵方向变化），内容区按页边距裁剪；
/// - 页面绘制复用 T57 的矢量绘制函数（边、云框、图标、文字、富文本、备注附录），
///   字体子集/图片/透明度资源跨页共享，字体与文字仍可选中复制；
/// - `page_indices` 为 0 起始页下标（来自 [`PrintPlan::pages`]），输出页序与下标顺序一致；
/// - 每页只绘制本页源矩形对应的场景内容（通过坐标平移与裁剪实现），背景填充整页。
#[allow(clippy::too_many_arguments)]
pub(crate) fn export_print_pages_bytes(
    map: &MindMap,
    layout: &Layout,
    style: &LayoutStyle,
    base_dir: Option<&Path>,
    plan: &PrintPlan,
    page_indices: &[usize],
    include_notes: bool,
) -> Result<Vec<u8>> {
    const PAD: f32 = 40.0;
    let b = layout.bounds;
    if !b.is_finite() || b.width() <= 0.0 || b.height() <= 0.0 {
        bail!("导图为空或布局无效，无法导出打印 PDF");
    }
    if page_indices.is_empty() {
        bail!("没有选择要打印的页面");
    }
    let width = b.width() + PAD * 2.0;
    let height = b.height() + PAD * 2.0;
    let ox = PAD - b.left();
    let oy = PAD - b.top();

    // 备注附录（与 T57 单页 PDF 相同的行模型与高度计算）。
    let rows = if include_notes {
        let entries = note_entries(map, layout);
        if entries.is_empty() {
            Vec::new()
        } else {
            let wrap_w = (width - NOTES_PAD * 2.0).max(160.0);
            build_note_rows(&entries, wrap_w)
        }
    } else {
        Vec::new()
    };

    let pal = style.map_palette();
    let background = if style.map_theme == theme::MapTheme::Classic {
        Color32::WHITE
    } else {
        pal.canvas_bg
    };
    let mut resources = PdfResources::new()?;
    let mut pages: Vec<PdfPageContent> = Vec::with_capacity(page_indices.len());
    for &index in page_indices {
        let Some(page) = plan.pages.get(index) else {
            bail!("页码超出范围：{}（共 {} 页）", index + 1, plan.page_count());
        };
        // 场景坐标 → 页面坐标：先减去本页源矩形原点，再按页缩放并平移到落点。
        let origin_x = page.source_x - page.dest_x_pt / page.scale;
        let origin_y = page.source_y - page.dest_y_pt / page.scale;
        let mut canvas = PdfCanvas::new(
            page.scale,
            page.page_h_pt,
            origin_x,
            origin_y,
            &mut resources,
        )?;
        canvas.fill_page_rect_pt(0.0, page.page_w_pt, page.page_h_pt, background);
        // 只让内容区可见：超出页边距的相邻页内容被裁剪掉。
        canvas.begin_clip_pt(page.margin_pt, page.content_w_pt, page.content_h_pt);
        // 绘制顺序与 SVG/T57 一致：边 → 节点 → 箭头链接 → 备注附录。
        draw_edges(&mut canvas, map, layout, style, ox, oy);
        map.for_each(|node| {
            if let Some(nb) = layout.boxes.get(&node.id) {
                draw_node(
                    &mut canvas,
                    node,
                    nb,
                    style,
                    &map.attribute_registry,
                    ox,
                    oy,
                    base_dir,
                );
            }
        });
        draw_arrowlinks(&mut canvas, map, layout, ox, oy);
        if !rows.is_empty() {
            draw_notes_appendix(&mut canvas, &rows, width, height);
        }
        canvas.end_clip();
        pages.push(PdfPageContent {
            width: page.page_w_pt,
            height: page.page_h_pt,
            content: canvas.into_content(),
        });
    }
    finish_pdf_pages(resources, &pages).context("打印 PDF 写出失败")
}

// ---------------------------------------------------------------------------
// 测试辅助：轻量 PDF 结构/文本读取（只依赖本模块写出的固定结构，不引入 PDF 解析依赖）
// ---------------------------------------------------------------------------

/// 在字节串中查找子串（测试用）。
#[cfg(test)]
fn debug_find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// 拆分间接对象：(对象号, 对象体字节)。跳过 stream 内容，避免二进制数据干扰。
#[cfg(test)]
pub(crate) fn debug_objects(pdf: &[u8]) -> Vec<(i32, Vec<u8>)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < pdf.len() {
        let line_end = pdf[i..]
            .iter()
            .position(|&b| b == b'\n')
            .map(|p| i + p)
            .unwrap_or(pdf.len());
        let line = &pdf[i..line_end];
        if line.len() > 6 && line.ends_with(b" 0 obj") {
            if let Ok(id) = std::str::from_utf8(&line[..line.len() - 6])
                .unwrap_or("")
                .trim()
                .parse::<i32>()
            {
                let start = (line_end + 1).min(pdf.len());
                let end = debug_find(&pdf[start..], b"\nendobj")
                    .map(|p| start + p)
                    .unwrap_or(pdf.len());
                out.push((id, pdf[start..end].to_vec()));
                i = (end + 1).min(pdf.len());
                continue;
            }
        }
        i = line_end + 1;
    }
    out
}

/// 解码一个 stream 对象的数据（支持 FlateDecode）。
#[cfg(test)]
pub(crate) fn debug_stream_data(body: &[u8]) -> Vec<u8> {
    use std::io::Read as _;
    let text = String::from_utf8_lossy(body);
    let Some(pos) = text.find("\nstream\n") else {
        return Vec::new();
    };
    let dict = &text[..pos];
    let start = pos + "\nstream\n".len();
    let rest = &body[start..];
    let end = debug_find(rest, b"\nendstream").unwrap_or(rest.len());
    let raw = &rest[..end];
    if !dict.contains("/FlateDecode") {
        return raw.to_vec();
    }
    let mut out = Vec::new();
    let mut decoder = flate2::read::ZlibDecoder::new(raw);
    let _ = decoder.read_to_end(&mut out);
    out
}

/// 读取字典中 `key` 后的第一个整数（如 `/Contents 4 0 R`）。
#[cfg(test)]
fn debug_ref_after(text: &str, key: &str) -> Option<i32> {
    let pos = text.find(key)? + key.len();
    let rest = text[pos..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// 全部页面对象体（按对象号顺序，不含 `/Type /Pages`）。
#[cfg(test)]
fn debug_page_bodies(pdf: &[u8]) -> Vec<Vec<u8>> {
    let pages: Vec<Vec<u8>> = debug_objects(pdf)
        .into_iter()
        .map(|(_, body)| body)
        .filter(|body| {
            let text = String::from_utf8_lossy(body);
            text.contains("/Type /Page\n") && !text.contains("/Type /Pages")
        })
        .collect();
    assert!(!pages.is_empty(), "PDF 应包含页面对象");
    pages
}

/// 页面对象体（不含 `/Type /Pages`；单页/首页用）。
#[cfg(test)]
fn debug_page_body(pdf: &[u8]) -> Vec<u8> {
    debug_page_bodies(pdf)
        .into_iter()
        .next()
        .expect("PDF 应包含页面对象")
}

/// PDF 页数（T59：与分页计划页数对照）。
#[cfg(test)]
pub(crate) fn debug_page_count(pdf: &[u8]) -> usize {
    debug_page_bodies(pdf).len()
}

/// 解析单页 MediaBox 的（宽, 高）。
#[cfg(test)]
fn debug_media_box_of(page_body: &[u8]) -> (f32, f32) {
    let page = String::from_utf8_lossy(page_body).into_owned();
    let pos = page.find("/MediaBox [").expect("页面应有 MediaBox");
    let rest = &page[pos + "/MediaBox [".len()..];
    let end = rest.find(']').expect("MediaBox 应有右括号");
    let vals: Vec<f32> = rest[..end]
        .split_whitespace()
        .filter_map(|v| v.parse::<f32>().ok())
        .collect();
    assert_eq!(vals.len(), 4, "MediaBox 应有 4 个数值");
    (vals[2] - vals[0], vals[3] - vals[1])
}

/// 页面 MediaBox 的（宽, 高）。
#[cfg(test)]
pub(crate) fn debug_media_box(pdf: &[u8]) -> (f32, f32) {
    debug_media_box_of(&debug_page_body(pdf))
}

/// 全部页面的 MediaBox（按页序）。
#[cfg(test)]
pub(crate) fn debug_media_boxes(pdf: &[u8]) -> Vec<(f32, f32)> {
    debug_page_bodies(pdf)
        .iter()
        .map(|body| debug_media_box_of(body))
        .collect()
}

/// 解码单页的内容流文本。
#[cfg(test)]
fn debug_content_of(pdf: &[u8], page_body: &[u8]) -> String {
    let page = String::from_utf8_lossy(page_body).into_owned();
    let content_id = debug_ref_after(&page, "/Contents ").expect("页面应有 /Contents");
    let objects = debug_objects(pdf);
    let body = &objects
        .iter()
        .find(|(id, _)| *id == content_id)
        .expect("找不到内容流对象")
        .1;
    String::from_utf8_lossy(&debug_stream_data(body)).into_owned()
}

/// 解码后的页面内容流文本（首页）。
#[cfg(test)]
pub(crate) fn debug_content(pdf: &[u8]) -> String {
    debug_content_of(pdf, &debug_page_body(pdf))
}

/// 解析 ToUnicode CMap 的 `beginbfchar` 部分（CID → Unicode）。
#[cfg(test)]
fn debug_parse_cmap(text: &str) -> std::collections::HashMap<u16, char> {
    let mut map = std::collections::HashMap::new();
    let mut in_char = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.ends_with("beginbfchar") {
            in_char = true;
            continue;
        }
        if line == "endbfchar" {
            in_char = false;
            continue;
        }
        if !in_char {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(src), Some(dst)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some(cid) = u16::from_str_radix(src.trim_matches(|c| c == '<' || c == '>'), 16).ok()
        else {
            continue;
        };
        let units: Vec<u16> = dst
            .trim_matches(|c| c == '<' || c == '>')
            .as_bytes()
            .chunks(4)
            .filter_map(|chunk| std::str::from_utf8(chunk).ok())
            .filter_map(|hex| u16::from_str_radix(hex, 16).ok())
            .collect();
        let decoded: String = char::decode_utf16(units.iter().copied())
            .filter_map(|r| r.ok())
            .collect();
        if let Some(ch) = decoded.chars().next() {
            map.insert(cid, ch);
        }
    }
    map
}

/// 单页字体资源名（如 `/F0`）到 ToUnicode 映射的字典。
#[cfg(test)]
fn debug_font_cmaps_of_page(
    pdf: &[u8],
    page_body: &[u8],
) -> std::collections::HashMap<String, std::collections::HashMap<u16, char>> {
    use std::collections::HashMap;
    let mut out: HashMap<String, HashMap<u16, char>> = HashMap::new();
    let page = String::from_utf8_lossy(page_body).into_owned();
    let Some(pos) = page.find("/Font <<") else {
        return out;
    };
    let rest = &page[pos + "/Font <<".len()..];
    let Some(end) = rest.find(">>") else {
        return out;
    };
    let objects = debug_objects(pdf);
    for line in rest[..end].lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 || !parts[0].starts_with('/') {
            continue;
        }
        let Ok(font_id) = parts[1].parse::<i32>() else {
            continue;
        };
        let Some(body) = objects
            .iter()
            .find(|(id, _)| *id == font_id)
            .map(|(_, b)| b)
        else {
            continue;
        };
        let body_text = String::from_utf8_lossy(body);
        let Some(cmap_id) = debug_ref_after(&body_text, "/ToUnicode ") else {
            continue;
        };
        let Some(cmap_body) = objects
            .iter()
            .find(|(id, _)| *id == cmap_id)
            .map(|(_, b)| b)
        else {
            continue;
        };
        let cmap_text = String::from_utf8_lossy(&debug_stream_data(cmap_body)).into_owned();
        out.insert(parts[0].to_string(), debug_parse_cmap(&cmap_text));
    }
    out
}

/// 按单页内容流操作顺序提取文字。
#[cfg(test)]
fn debug_extract_text_from(
    content: &str,
    maps: &std::collections::HashMap<String, std::collections::HashMap<u16, char>>,
) -> String {
    let mut cur_font = String::new();
    let mut out = String::new();
    for raw in content.lines() {
        let line = raw.trim();
        if let Some(stripped) = line.strip_suffix(" Tf") {
            if let Some(name) = stripped.split_whitespace().next() {
                cur_font = name.to_string();
            }
        } else if line.ends_with(" Tj") && line.starts_with('<') {
            let Some(close) = line.find('>') else {
                continue;
            };
            let hex = &line[1..close];
            let Some(map) = maps.get(&cur_font) else {
                continue;
            };
            let bytes = hex.as_bytes();
            let mut i = 0usize;
            while i + 4 <= bytes.len() {
                if let Ok(cid) = u16::from_str_radix(&hex[i..i + 4], 16) {
                    if let Some(ch) = map.get(&cid) {
                        out.push(*ch);
                    }
                }
                i += 4;
            }
        }
    }
    out
}

/// 按内容流操作顺序提取文字（通过 ToUnicode 反查），用于验证文字可选中/复制（首页）。
#[cfg(test)]
pub(crate) fn debug_extract_text(pdf: &[u8]) -> String {
    let content = debug_content(pdf);
    let maps = debug_font_cmaps_of_page(pdf, &debug_page_body(pdf));
    debug_extract_text_from(&content, &maps)
}

/// 提取全部页面的文字（按页序拼接；T59 多页输出对照）。
#[cfg(test)]
pub(crate) fn debug_extract_text_all(pdf: &[u8]) -> String {
    let mut out = String::new();
    for body in debug_page_bodies(pdf) {
        let content = debug_content_of(pdf, &body);
        let maps = debug_font_cmaps_of_page(pdf, &body);
        out.push_str(&debug_extract_text_from(&content, &maps));
        out.push('\n');
    }
    out
}

/// PDF 中 Type0 字体资源数量（用于回退字体测试）。
#[cfg(test)]
fn debug_type0_font_count(pdf: &[u8]) -> usize {
    debug_objects(pdf)
        .iter()
        .filter(|(_, body)| {
            let text = String::from_utf8_lossy(body);
            text.contains("/Subtype /Type0") && text.contains("/ToUnicode")
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{ExportFold, ExportOptions, ExportScope};
    use crate::model::MindMap;
    use std::path::PathBuf;

    /// 测试用临时目录（位于 target 下，结束后由调用方清理）。
    fn temp_dir(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("t57-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn export(map: &MindMap, options: &ExportOptions, base: Option<&Path>) -> Vec<u8> {
        crate::export::export_pdf_with_options(map, &LayoutStyle::default(), base, options)
            .expect("PDF 导出应成功")
    }

    /// SVG 根元素的开始标签（跳过 XML 声明）。
    fn test_svg_head(svg: &str) -> &str {
        let start = svg.find("<svg ").expect("SVG 应包含 <svg> 根元素");
        let end = svg[start..].find('>').expect("SVG 根元素应有结束 >") + start;
        &svg[start..end]
    }

    /// 基础地图：中文节点、备注、云框、图标、箭头与子树。
    fn feature_map() -> MindMap {
        let mut m = MindMap::with_root_text("项目计划");
        let a = m.add_child(1, "需求 分析", None).unwrap();
        m.add_child(a, "调研 <用户> & 竞品", None);
        let b = m.add_child(1, "开发", None).unwrap();
        m.add_child(b, "实现", None);
        let b2 = m.add_child(1, "测试", None).unwrap();
        m.add_child(b2, "回归", None);
        let node_a = m.find_mut(a).unwrap();
        node_a.note = Some("需求备注：第一行\n第二行".into());
        node_a.cloud = Some("#60a5fa".into());
        node_a.cloud_shape = Some("STAR".into());
        node_a.icons = vec!["flag".into(), "idea".into()];
        node_a.arrowlinks.push(crate::model::ArrowLink {
            destination: "ID_b".into(),
            target: Some(b),
            start_arrow: Some("None".into()),
            end_arrow: Some("Default".into()),
            color: Some("#ef4444".into()),
            extra_attrs: vec![("ID".into(), "Arrow_1".into())],
        });
        m.find_mut(b).unwrap().file_id = Some("ID_b".into());
        m.find_mut(b).unwrap().folded = true;
        m
    }

    /// T57：PDF 结构、矢量路径与可选文字；页面尺寸与 SVG 一致。
    #[test]
    fn t57_pdf结构_矢量图形与可选文字() {
        let map = feature_map();
        let options = ExportOptions::default();
        let pdf = export(&map, &options, None);
        assert!(pdf.starts_with(b"%PDF-1.7"), "PDF 头应为 %PDF-1.7");
        assert!(
            String::from_utf8_lossy(&pdf).contains("%%EOF"),
            "PDF 应有 %%EOF 结尾"
        );
        let text = String::from_utf8_lossy(&pdf).into_owned();
        for marker in [
            "/Type /Page",
            "/MediaBox [",
            "/Subtype /Type0",
            "/Subtype /CIDFontType2",
            "/Encoding /Identity-H",
            "/ToUnicode",
            "/FontFile2",
            "/Length1",
            "/CIDToGIDMap /Identity",
            "begincmap",
            "/ca 0.18",
        ] {
            assert!(text.contains(marker), "PDF 缺少结构标记：{marker}");
        }
        assert!(
            !text.contains("/Subtype /Image"),
            "纯文字/图标地图不应含位图对象（图标应为矢量）"
        );
        // 文字通过 ToUnicode 可反查（中文、符号、备注）
        let extracted = debug_extract_text(&pdf);
        for needle in [
            "项目计划",
            "需求 分析",
            "调研 <用户> & 竞品",
            "开发",
            "实现",
            "测试",
            "回归",
            "需求备注",
            "第二行",
            "备注",
        ] {
            assert!(
                extracted.contains(needle),
                "PDF 文字缺少：{needle}\n{extracted}"
            );
        }
        // 矢量内容流：树边/圆角节点/云框为路径运算符，云框使用半透明填充 ExtGState
        let content = debug_content(&pdf);
        for op in [" m\n", " l\n", " c\n", "\nS\n", "\nB\n", "\nf\n", " re\n"] {
            assert!(content.contains(op), "内容流缺少矢量运算符 {op:?}");
        }
        assert!(
            content.contains("/GS0 gs"),
            "云框应使用 ExtGState 半透明填充"
        );
        // 页面尺寸与 SVG 导出完全一致
        let svg =
            crate::export::export_svg_with_options(&map, &LayoutStyle::default(), None, &options)
                .unwrap();
        let head = test_svg_head(&svg);
        let attr = |name: &str| -> f32 {
            let pos = head.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
            let end = head[pos..].find('"').unwrap();
            head[pos..pos + end].parse::<f32>().unwrap()
        };
        let (w, h) = debug_media_box(&pdf);
        assert!((w - attr("width")).abs() < 0.01, "PDF 宽 {w} 应与 SVG 一致");
        assert!(
            (h - attr("height")).abs() < 0.01,
            "PDF 高 {h} 应与 SVG 一致"
        );
    }

    /// T57 × T55：范围、折叠、备注与过滤隐藏语义与现有导出契约一致。
    #[test]
    fn t57_pdf导出选项_范围折叠备注与过滤隐藏() {
        let mut map = feature_map();
        let a = map.root.children[0].id;
        let b = map.root.children[1].id;
        // 默认：全图、全部展开（忽略文档折叠）、含备注与备注附录
        let all = ExportOptions::default();
        let pdf = export(&map, &all, None);
        let text = debug_extract_text(&pdf);
        for needle in [
            "项目计划",
            "需求 分析",
            "调研 <用户> & 竞品",
            "开发",
            "实现",
            "测试",
            "回归",
        ] {
            assert!(text.contains(needle), "默认导出缺少：{needle}\n{text}");
        }
        assert!(
            text.contains("需求备注") && text.contains("第二行"),
            "应包含备注正文"
        );
        assert!(text.contains("备注"), "应包含备注附录标题");

        // 保持当前折叠：折叠节点本身保留、其后代不导出；其他分支完整
        let current = ExportOptions {
            fold: ExportFold::Current,
            ..all
        };
        let text = debug_extract_text(&export(&map, &current, None));
        assert!(text.contains("开发"), "折叠节点本身应保留");
        assert!(!text.contains("实现"), "折叠隐藏的后代不应导出");
        assert!(text.contains("调研"), "未折叠分支的后代仍应导出");

        // Preserve：按布局隐藏折叠后代（与 SVG 默认语义一致），但保留折叠标记
        let preserve = ExportOptions {
            fold: ExportFold::Preserve,
            notes_appendix: false,
            ..all
        };
        let text = debug_extract_text(&export(&map, &preserve, None));
        assert!(text.contains("开发"));
        assert!(!text.contains("实现"));

        // 不含备注：备注正文、徽标与附录全部消失
        let no_notes = ExportOptions {
            include_notes: false,
            ..all
        };
        let text = debug_extract_text(&export(&map, &no_notes, None));
        assert!(!text.contains("需求备注"), "取消包含备注后备注正文不应导出");
        assert!(!text.contains("备注"), "取消包含备注后附录标题不应导出");

        // 含备注但不追加附录（旧 CLI 语义）：徽标仍在、附录不追加
        let badge_only = ExportOptions {
            notes_appendix: false,
            ..all
        };
        let pdf = export(&map, &badge_only, None);
        let text = debug_extract_text(&pdf);
        assert!(!text.contains("需求备注"), "未启用附录时备注正文不追加");
        assert!(!text.contains("第二行"));
        let content = debug_content(&pdf);
        assert!(content.contains("/F0 7.5 Tf"), "备注徽标 N 应保留");

        // 选中分支：只导出该分支（不含根与其它分支）
        let branch = ExportOptions {
            scope: ExportScope::Branch(a),
            ..all
        };
        let text = debug_extract_text(&export(&map, &branch, None));
        assert!(text.contains("需求 分析") && text.contains("调研"));
        assert!(!text.contains("项目计划"), "分支导出不应包含根节点");
        assert!(!text.contains("开发"), "分支导出不应包含其它分支");

        // 条件过滤隐藏只是当前视图：导出完整文档（且不改原地图的隐藏标记）
        map.apply_filter_visibility(&[]);
        assert!(map.root.children[2].filter_hidden, "过滤应隐藏未匹配节点");
        let before = crate::mm::to_xml(&map).unwrap();
        let pdf = export(&map, &all, None);
        let text = debug_extract_text(&pdf);
        assert!(text.contains("回归"), "过滤隐藏的节点仍应导出");
        assert!(
            map.root.children[2].filter_hidden,
            "导出不得修改原地图过滤状态"
        );
        assert_eq!(crate::mm::to_xml(&map).unwrap(), before);
        let _ = b;
    }

    /// T57：富文本（混合样式/下划线/删除线/表格）、本地图片、缺失图片占位、自定义图标与箭头。
    #[test]
    fn t57_pdf富文本_表格_图片_自定义图标与箭头() {
        let dir = temp_dir("rich");
        let icons_dir = dir.join("icons");
        std::fs::create_dir_all(&icons_dir).unwrap();
        // 本地图片：不透明 PNG（Flate 嵌入）
        image::RgbaImage::from_pixel(20, 10, image::Rgba([255, 0, 0, 255]))
            .save(dir.join("pic.png"))
            .unwrap();
        // 自定义图标：带透明通道（SMask 嵌入）
        let mut icon = image::RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 0, 0]));
        for y in 4..12 {
            for x in 4..12 {
                icon.put_pixel(x, y, image::Rgba([37, 99, 235, 255]));
            }
        }
        icon.save(icons_dir.join("star.png")).unwrap();

        let mut m = MindMap::with_root_text("富文本根节点");
        let rich = m.add_child(1, "富文本节点", None).unwrap();
        {
            let node = m.find_mut(rich).unwrap();
            node.rich_html = Some(
                "<html><body><p><b>粗体</b><font color=\"#ff0000\">红字</font><u>下划线</u><s>删除线</s></p>\
                 <table border=\"1\"><tr><td>甲</td><td>乙</td></tr></table>\
                 <p><img src=\"pic.png\" width=\"40\"/></p>\
                 <p><img src=\"missing.png\"/></p></body></html>"
                    .into(),
            );
        }
        let target = m.add_child(1, "箭头目标", None).unwrap();
        m.find_mut(target).unwrap().file_id = Some("ID_target".into());
        let icon_node = m.add_child(1, "图标节点", None).unwrap();
        {
            let node = m.find_mut(icon_node).unwrap();
            node.icons = vec!["star".into(), "user:star.png".into()];
            node.cloud = Some("#fde68a".into());
            node.cloud_shape = Some("ROUND_RECT".into());
            node.arrowlinks.push(crate::model::ArrowLink {
                destination: "ID_target".into(),
                target: Some(target),
                start_arrow: Some("None".into()),
                end_arrow: Some("Default".into()),
                color: None,
                extra_attrs: vec![],
            });
        }
        let pdf = export(&m, &ExportOptions::default(), Some(&dir));
        let text = String::from_utf8_lossy(&pdf).into_owned();
        assert!(
            text.contains("/Subtype /Image"),
            "富文本图片/自定义图标应嵌入为图片对象"
        );
        assert!(text.contains("/SMask"), "带透明通道的自定义图标应带软蒙版");
        assert!(text.contains("/ExtGState"), "云框应有透明度状态");
        let extracted = debug_extract_text(&pdf);
        for needle in [
            "富文本根节点",
            "粗体",
            "红字",
            "下划线",
            "删除线",
            "甲",
            "乙",
            "箭头目标",
            "图标节点",
            "图片无法加载",
        ] {
            assert!(
                extracted.contains(needle),
                "PDF 缺少文字：{needle}\n{extracted}"
            );
        }
        let content = debug_content(&pdf);
        assert!(content.contains(" Do\n"), "图片应以 XObject 绘制");
        assert!(content.contains("[5 3] 0 d"), "箭头链接应为虚线");
        assert!(
            content.contains("0.3922 0.4549 0.5451 RG"),
            "默认箭头颜色应写入内容流"
        );
        // 下划线/删除线为附加细线：字号 14.5 时线宽 0.07×14.5 ≈ 1.015
        assert!(content.contains("1.015 w"), "下划线/删除线应绘制附加线段");
        // 自定义图标缺失：不失败，回退通用矢量图形（无图片对象）
        let mut missing = MindMap::with_root_text("缺失图标");
        let n = missing.add_child(1, "缺图", None).unwrap();
        missing.find_mut(n).unwrap().icons = vec!["user:not-there.png".into()];
        let pdf = export(&missing, &ExportOptions::default(), Some(&dir));
        assert!(!String::from_utf8_lossy(&pdf).contains("/Subtype /Image"));
        assert!(debug_extract_text(&pdf).contains("缺失图标"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T57：内置字体许可资产存在且为 GB2312 子集；缺字回退系统字体须通过 fsType 检查。
    #[test]
    fn t57_pdf字体许可_子集嵌入与缺字回退() {
        // 随包字体许可文件与体积（OFL 1.1；GB2312 子集 + gzip）
        let license = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/OFL-NotoSansSC.txt"),
        )
        .expect("应随包携带 OFL 许可文件");
        assert!(license.contains("SIL Open Font License"));
        let font_gz = std::fs::metadata(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("assets/fonts/NotoSansSC-Regular-gb2312.ttf.gz"),
        )
        .unwrap();
        assert!(
            font_gz.len() < 2 * 1024 * 1024,
            "随包字体压缩后应控制在 2MB 内，实际 {}",
            font_gz.len()
        );

        // 只嵌入用到的字形：单页中文地图的 PDF 远小于完整字体，FontFile2 解压后也应是小子集
        let mut map = MindMap::with_root_text("字体子集");
        map.add_child(1, "中文测试", None);
        let pdf = export(&map, &ExportOptions::default(), None);
        assert!(
            pdf.len() < 600 * 1024,
            "子集字体 PDF 不应携带完整字体：{} 字节",
            pdf.len()
        );
        let objects = debug_objects(&pdf);
        let file_obj = objects
            .iter()
            .find(|(_, body)| String::from_utf8_lossy(body).contains("/Length1"))
            .expect("应嵌入 FontFile2");
        let font_data = debug_stream_data(&file_obj.1);
        assert!(
            font_data.len() < 300 * 1024 && font_data.len() > 1000,
            "FontFile2 应为按需子集，实际 {} 字节",
            font_data.len()
        );

        // 缺字回退：GB2312 之外的繁体字（體/測/試）。本机有允许嵌入的系统 CJK 字体时
        // 应以第二个 Type0 字体嵌入并保持文字可提取；没有时不应失败且随包字体内的常用字仍可提取。
        let has_fallback = crate::text::pdf_fallback_font_paths().iter().any(|path| {
            let Ok(data) = std::fs::read(path) else {
                return false;
            };
            let faces = ttf_parser::fonts_in_collection(&data).unwrap_or(1);
            (0..faces).any(|index| {
                Face::parse(&data, index).is_ok_and(|face| {
                    PdfFontFace::embeddable(&face) && face.glyph_index('體').is_some()
                })
            })
        });
        // 基础节点仅使用随包 GB2312 子集内汉字，可跨平台无条件断言；
        // 只有确实存在可嵌入回退字体时，才加入超出随包子集的繁体字。
        let mut trad = MindMap::with_root_text("繁体中文 测试");
        trad.add_child(1, "简体也支持", None);
        if has_fallback {
            trad.add_child(1, "繁體", None);
        }
        let pdf = export(&trad, &ExportOptions::default(), None);
        let extracted = debug_extract_text(&pdf);
        assert!(
            extracted.contains("繁体中文") && extracted.contains("简体也支持"),
            "GB2312 子集内常用字应可提取：{extracted}"
        );
        if has_fallback {
            assert!(
                extracted.contains("繁體"),
                "缺字应回退到允许嵌入的系统字体：{extracted}"
            );
            assert!(
                debug_type0_font_count(&pdf) >= 2,
                "回退字体应作为独立 Type0 字体嵌入"
            );
        }
    }

    /// T57：页面超过 PDF 限值时整体等比缩小（不裁切内容，文字仍可提取）。
    #[test]
    fn t57_pdf超限页面等比缩小不裁切() {
        let mut m = MindMap::with_root_text("超长导图");
        for i in 0..380 {
            m.add_child(1, format!("节点 {i}"), None).unwrap();
        }
        let pdf = export(&m, &ExportOptions::default(), None);
        let (w, h) = debug_media_box(&pdf);
        assert!(
            w <= PDF_MAX_PAGE_SIDE + 0.01 && h <= PDF_MAX_PAGE_SIDE + 0.01,
            "页面应不超过 PDF 单边上限：{w}×{h}"
        );
        assert!(
            (w - PDF_MAX_PAGE_SIDE).abs() < 0.5 || (h - PDF_MAX_PAGE_SIDE).abs() < 0.5,
            "超限页面应占满允许的最大边：{w}×{h}"
        );
        let extracted = debug_extract_text(&pdf);
        assert!(extracted.contains("节点 0"), "缩小时不得丢失节点");
        assert!(extracted.contains("节点 379"), "末端节点不得被裁切");

        // 与 SVG 尺寸比例一致（等比缩放）
        let svg = crate::export::export_svg_with_options(
            &m,
            &LayoutStyle::default(),
            None,
            &ExportOptions::default(),
        )
        .unwrap();
        let head = test_svg_head(&svg);
        let attr = |name: &str| -> f32 {
            let pos = head.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
            let end = head[pos..].find('"').unwrap();
            head[pos..pos + end].parse::<f32>().unwrap()
        };
        let (sw, sh) = (attr("width"), attr("height"));
        assert!((w / h - sw / sh).abs() < 0.01, "缩放应保持宽高比");
    }

    /// T57：写文件入口、未知格式与无效分支/空布局的错误路径。
    #[test]
    fn t57_pdf写文件与错误路径() {
        let dir = temp_dir("errors");
        let mut m = MindMap::with_root_text("错误路径");
        m.add_child(1, "分支", None);
        let out = dir.join("out.pdf");
        crate::export::export_map_to_file(
            &m,
            "pdf",
            &out,
            None,
            &ExportOptions::default(),
            &crate::export::BitmapOptions::default(),
        )
        .unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert!(bytes.starts_with(b"%PDF-1.7"));
        assert!(debug_extract_text(&bytes).contains("错误路径"));

        let err = crate::export::export_map_to_file(
            &m,
            "bogus",
            &dir.join("x.bin"),
            None,
            &ExportOptions::default(),
            &crate::export::BitmapOptions::default(),
        )
        .unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("不支持的导出格式") && msg.contains("pdf"),
            "{msg}"
        );

        let bad_branch = ExportOptions {
            scope: ExportScope::Branch(999_999),
            ..ExportOptions::default()
        };
        let err =
            crate::export::export_pdf_with_options(&m, &LayoutStyle::default(), None, &bad_branch)
                .unwrap_err();
        assert!(format!("{err:#}").contains("分支不存在"), "{err:#}");

        // 空布局：给出明确错误而不是生成损坏 PDF
        let empty = Layout {
            boxes: std::collections::HashMap::new(),
            bounds: Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(0.0, 0.0)),
        };
        let err = export_pdf_bytes(&m, &empty, &LayoutStyle::default(), None, false).unwrap_err();
        assert!(format!("{err:#}").contains("导图为空"), "{err:#}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T57：主题切换改变背景与节点配色，且不修改原地图。
    #[test]
    fn t57_pdf主题与导出只读() {
        let map = feature_map();
        let before = crate::mm::to_xml(&map).unwrap();
        let mut style = LayoutStyle::default();
        let classic = export(&map, &ExportOptions::default(), None);
        style.map_theme = theme::MapTheme::Business;
        let business =
            crate::export::export_pdf_with_options(&map, &style, None, &ExportOptions::default())
                .unwrap();
        assert_ne!(classic, business, "主题变化应反映到 PDF");
        let content = debug_content(&business);
        let bg = style.map_palette().canvas_bg;
        let expected = format!(
            "{} {} {} rg\n",
            c(bg.r() as f32 / 255.0),
            c(bg.g() as f32 / 255.0),
            c(bg.b() as f32 / 255.0)
        );
        assert!(
            content.starts_with(&expected),
            "PDF 背景应为主题画布色 {expected:?}，实际开头：{:?}",
            &content[..content.len().min(60)]
        );
        assert_eq!(crate::mm::to_xml(&map).unwrap(), before, "导出不得修改文档");
        // 同一输入输出稳定一致（便于缓存/校验）
        let again = export(&map, &ExportOptions::default(), None);
        assert_eq!(classic, again);
    }
}
