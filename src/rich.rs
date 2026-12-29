//! FreeMind 富文本节点（`<richcontent TYPE="NODE">`）的解析、渲染与图片支持。
//!
//! 支持 HTML 的一个常用子集：`<b>/<strong>`、`<i>/<em>`、`<u>`、`<s>/<strike>`、
//! `<font color size>`、`<span style="...">`、`<a href>`、`<p>/<div>/<br>`、
//! `<ul>/<ol>/<li>`、`<h1>..<h6>`、`<img src width height>`。
//! 生成的 HTML 仍写回 FreeMind 的 `<richcontent TYPE="NODE">`，FreeMind 可正常打开。
//!
//! 图片支持：
//! - 相对路径（相对 .mm 文件所在目录）、绝对路径、`file://`、`data:` URI
//! - 远程 `http(s)` 图片在界面中显示占位符，不发起网络请求
//! - 画布与 SVG 导出共用同一套解析结果；SVG 会把本地图片内嵌为 data URI

use crate::model::Node;
use crate::theme;
use base64::Engine as _;
use egui::{
    pos2, vec2, Align, Align2, Color32, Context, FontId, Painter, Pos2, Rect, Stroke, StrokeKind,
    TextFormat, TextureHandle, TextureOptions,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// 图片在自动折行关闭时的最大显示宽度
const MAX_IMAGE_WIDTH: f32 = 320.0;
/// 相邻富文本块之间的间距
pub(crate) const BLOCK_GAP: f32 = 2.0;

// ---------------------------------------------------------------------------
// 富文本数据模型
// ---------------------------------------------------------------------------

/// 一段文字的样式（HTML 子集）。
#[derive(Clone, Debug, PartialEq)]
pub struct RichStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Option<Color32>,
    /// 局部字体族（`<font face>` / CSS `font-family`，T27）
    pub family: Option<String>,
    /// 相对基础字号的比例（`font size="1..7"`、`em`、`%`）
    pub size_scale: f32,
    /// 绝对像素字号（`font-size: 14px`）
    pub size_px: Option<f32>,
    /// 超链接（`<a href>`）
    pub link: Option<String>,
}

impl Default for RichStyle {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            color: None,
            family: None,
            size_scale: 1.0,
            size_px: None,
            link: None,
        }
    }
}

/// 一段连续文字。
#[derive(Clone, Debug)]
pub struct RichRun {
    pub text: String,
    pub style: RichStyle,
}

/// 富文本块。
#[derive(Clone, Debug)]
pub enum RichBlock {
    /// 一个段落/一行文字（可包含混合样式）
    Text {
        runs: Vec<RichRun>,
        /// 是否为列表项（有序、无序列表共用）
        bullet: bool,
        /// 有序列表的序号（无序列表与普通段落为 `None`，T27）
        number: Option<usize>,
        indent: usize,
    },
    /// 独占一行的图片
    Image {
        src: String,
        width: Option<f32>,
        height: Option<f32>,
    },
    /// 表格（T28）：每行每格为带样式的文字；`complex` 表示含合并单元格、
    /// 嵌套表格等暂不支持编辑的结构，界面只读显示。
    Table {
        rows: Vec<Vec<Vec<RichRun>>>,
        complex: bool,
    },
}

/// 解析后的富文本文档。
#[derive(Clone, Debug, Default)]
pub struct RichDoc {
    pub blocks: Vec<RichBlock>,
}

// ---------------------------------------------------------------------------
// HTML 解析
// ---------------------------------------------------------------------------

/// 解析富文本 HTML。
pub fn parse_html(html: &str) -> RichDoc {
    let mut p = Parser::new(html);
    p.run();
    p.finish()
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    doc: RichDoc,
    runs: Vec<RichRun>,
    bullet: bool,
    number: Option<usize>,
    indent: usize,
    style: RichStyle,
    stack: Vec<(String, RichStyle)>,
    /// 当前嵌套列表类型（true 为有序列表）与各层计数器
    list_kinds: Vec<bool>,
    list_counters: Vec<usize>,
    skip: Option<String>,
    /// 正在解析的表格（`rows`、单元格内容、是否复杂表格）
    table: Option<TableBuilder>,
    /// 表格嵌套深度（>1 视为复杂表格）
    table_depth: usize,
    /// 当前单元格的样式片段
    cell_runs: Vec<RichRun>,
    table_cell_open: bool,
    table_row_open: bool,
}

struct TableBuilder {
    rows: Vec<Vec<Vec<RichRun>>>,
    current_row: Vec<Vec<RichRun>>,
    complex: bool,
}

impl Parser {
    fn new(html: &str) -> Self {
        Self {
            chars: html.chars().collect(),
            pos: 0,
            doc: RichDoc::default(),
            runs: Vec::new(),
            bullet: false,
            number: None,
            indent: 0,
            style: RichStyle::default(),
            stack: Vec::new(),
            list_kinds: Vec::new(),
            list_counters: Vec::new(),
            skip: None,
            table: None,
            table_depth: 0,
            cell_runs: Vec::new(),
            table_cell_open: false,
            table_row_open: false,
        }
    }

    fn run(&mut self) {
        let n = self.chars.len();
        while self.pos < n {
            if self.chars[self.pos] == '<' {
                if self.starts_with("<!--") {
                    self.skip_until("-->");
                    continue;
                }
                if self.starts_with("<!") || self.starts_with("<?") {
                    self.skip_past('>');
                    continue;
                }
                match self.read_tag() {
                    Some(raw) => self.handle_tag(&raw),
                    None => break,
                }
            } else {
                let start = self.pos;
                while self.pos < n && self.chars[self.pos] != '<' {
                    self.pos += 1;
                }
                let text: String = self.chars[start..self.pos].iter().collect();
                self.handle_text(&text);
            }
        }
    }

    fn starts_with(&self, pat: &str) -> bool {
        for (i, ch) in pat.chars().enumerate() {
            let idx = self.pos + i;
            if idx >= self.chars.len() || self.chars[idx] != ch {
                return false;
            }
        }
        true
    }

    fn skip_until(&mut self, pat: &str) {
        let mut idx = self.pos;
        while idx < self.chars.len() {
            let mut k = idx;
            let mut ok = true;
            for ch in pat.chars() {
                if k >= self.chars.len() || self.chars[k] != ch {
                    ok = false;
                    break;
                }
                k += 1;
            }
            if ok {
                self.pos = k;
                return;
            }
            idx += 1;
        }
        self.pos = self.chars.len();
    }

    fn skip_past(&mut self, ch: char) {
        while self.pos < self.chars.len() {
            let c = self.chars[self.pos];
            self.pos += 1;
            if c == ch {
                break;
            }
        }
    }

    fn read_tag(&mut self) -> Option<String> {
        self.pos += 1; // '<'
        let start = self.pos;
        let mut quote: Option<char> = None;
        while self.pos < self.chars.len() {
            let c = self.chars[self.pos];
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
            } else if c == '"' || c == '\'' {
                quote = Some(c);
            } else if c == '>' {
                let raw: String = self.chars[start..self.pos].iter().collect();
                self.pos += 1;
                return Some(raw);
            }
            self.pos += 1;
        }
        None
    }

    fn handle_text(&mut self, text: &str) {
        if self.skip.is_some() {
            return;
        }
        let decoded = decode_entities(text);
        let ws = normalize_space(&decoded);
        if ws.is_empty() {
            return;
        }
        let style = self.style.clone();
        // 表格内的文字只进入当前单元格；单元格之外的表内文字忽略（T28）。
        let target = if self.table.is_some() {
            if !self.table_cell_open {
                return;
            }
            &mut self.cell_runs
        } else {
            if self.runs.is_empty() && ws.trim().is_empty() {
                return;
            }
            &mut self.runs
        };
        if let Some(last) = target.last_mut() {
            if last.style == style {
                last.text.push_str(&ws);
                return;
            }
        }
        target.push(RichRun { text: ws, style });
    }

    fn handle_tag(&mut self, raw: &str) {
        let mut s = raw.trim();
        if s.is_empty() {
            return;
        }
        let closing = s.starts_with('/');
        if closing {
            s = &s[1..];
        }
        let trimmed_end = s.trim_end();
        let self_close = trimmed_end.ends_with('/') && !closing;
        let s_no_slash = if self_close {
            &trimmed_end[..trimmed_end.len() - 1]
        } else {
            trimmed_end
        };
        let (name, rest) = split_name(s_no_slash);
        let name = name.to_ascii_lowercase();
        if name.is_empty() {
            return;
        }

        if let Some(skip_tag) = self.skip.clone() {
            if closing && name == skip_tag {
                self.skip = None;
            }
            return;
        }

        // 表格标签优先处理，避免单元格文字被当作普通段落写出（T28）。
        if matches!(
            name.as_str(),
            "table"
                | "tr"
                | "td"
                | "th"
                | "thead"
                | "tbody"
                | "tfoot"
                | "caption"
                | "colgroup"
                | "col"
        ) {
            self.handle_table_tag(&name, closing, self_close, rest);
            return;
        }
        // 表格内部的其他标记：样式标签照常生效，块级/列表/图片标记按只读近似处理。
        if self.table.is_some() {
            if closing {
                match name.as_str() {
                    "b" | "strong" | "i" | "em" | "u" | "s" | "strike" | "del" | "font"
                    | "span" | "a" => self.pop_style(&name),
                    _ => {}
                }
                return;
            }
            match name.as_str() {
                "br" => {
                    if self.table_cell_open {
                        let style = self.style.clone();
                        self.cell_runs.push(RichRun {
                            text: "\n".to_string(),
                            style,
                        });
                    }
                }
                "img" => {
                    // 单元格里的图片暂不参与表格排版：标记为复杂表格并显示占位文字。
                    if let Some(t) = self.table.as_mut() {
                        t.complex = true;
                    }
                    if self.table_cell_open {
                        let style = self.style.clone();
                        self.cell_runs.push(RichRun {
                            text: "[图片]".to_string(),
                            style,
                        });
                    }
                }
                "ul" | "ol" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    if let Some(t) = self.table.as_mut() {
                        t.complex = true;
                    }
                }
                "b" | "strong" => {
                    self.push_style(&name);
                    self.style.bold = true;
                }
                "i" | "em" => {
                    self.push_style(&name);
                    self.style.italic = true;
                }
                "u" => {
                    self.push_style(&name);
                    self.style.underline = true;
                }
                "s" | "strike" | "del" => {
                    self.push_style(&name);
                    self.style.strike = true;
                }
                "font" => {
                    self.push_style(&name);
                    for (k, v) in parse_attrs(rest) {
                        match k.as_str() {
                            "color" => {
                                if let Some(c) = parse_color(&v) {
                                    self.style.color = Some(c);
                                }
                            }
                            "face" => {
                                let face = v.trim();
                                if !face.is_empty() {
                                    self.style.family = Some(face.to_string());
                                }
                            }
                            "size" => apply_font_size(&mut self.style, &v),
                            _ => {}
                        }
                    }
                }
                "span" => {
                    self.push_style(&name);
                    for (k, v) in parse_attrs(rest) {
                        if k == "style" {
                            apply_css(&mut self.style, &v);
                        }
                    }
                }
                "a" => {
                    self.push_style(&name);
                    for (k, v) in parse_attrs(rest) {
                        if k == "href" {
                            self.style.link = Some(v);
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        if !closing && matches!(name.as_str(), "head" | "style" | "script" | "title") {
            self.flush();
            if !self_close {
                self.skip = Some(name);
            }
            return;
        }
        if closing {
            match name.as_str() {
                "p" | "div" | "li" => self.flush(),
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    self.flush();
                    self.pop_style(&name);
                }
                "ul" | "ol" => {
                    self.list_kinds.pop();
                    self.list_counters.pop();
                }
                "b" | "strong" | "i" | "em" | "u" | "s" | "strike" | "del" | "font" | "span"
                | "a" => self.pop_style(&name),
                _ => {}
            }
            return;
        }

        match name.as_str() {
            "br" => self.flush(),
            "img" => {
                self.flush();
                let attrs = parse_attrs(rest);
                let get = |key: &str| attrs.iter().find(|(n, _)| n == key).map(|(_, v)| v.clone());
                if let Some(src) = get("src") {
                    let src = src.trim().to_string();
                    if !src.is_empty() {
                        let width = get("width").and_then(|v| parse_dimension(&v));
                        let height = get("height").and_then(|v| parse_dimension(&v));
                        self.doc
                            .blocks
                            .push(RichBlock::Image { src, width, height });
                    }
                }
            }
            "p" | "div" => self.flush(),
            "li" => {
                self.flush();
                self.bullet = true;
                self.indent = self.list_kinds.len().saturating_sub(1);
                let ordered = self.list_kinds.last().copied().unwrap_or(false);
                if ordered {
                    // 有序列表按层计数；`<li value="N">` 可指定起始序号（T27）。
                    let mut value: Option<usize> = None;
                    for (k, v) in parse_attrs(rest) {
                        if k == "value" {
                            value = v.trim().parse::<usize>().ok();
                        }
                    }
                    if let Some(counter) = self.list_counters.last_mut() {
                        if let Some(v) = value {
                            *counter = v;
                            self.number = Some(v);
                        } else {
                            *counter += 1;
                            self.number = Some(*counter);
                        }
                    } else {
                        self.number = Some(value.unwrap_or(1));
                    }
                }
            }
            "ul" | "ol" => {
                self.list_kinds.push(name == "ol");
                self.list_counters.push(0);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.flush();
                self.push_style(&name);
                self.style.bold = true;
                self.style.size_scale = match name.as_str() {
                    "h1" => 1.6,
                    "h2" => 1.45,
                    "h3" => 1.3,
                    "h4" => 1.2,
                    "h5" => 1.1,
                    _ => 1.0,
                };
            }
            "b" | "strong" => {
                self.push_style(&name);
                self.style.bold = true;
            }
            "i" | "em" => {
                self.push_style(&name);
                self.style.italic = true;
            }
            "u" => {
                self.push_style(&name);
                self.style.underline = true;
            }
            "s" | "strike" | "del" => {
                self.push_style(&name);
                self.style.strike = true;
            }
            "font" => {
                self.push_style(&name);
                for (k, v) in parse_attrs(rest) {
                    match k.as_str() {
                        "color" => {
                            if let Some(c) = parse_color(&v) {
                                self.style.color = Some(c);
                            }
                        }
                        "face" => {
                            let face = v.trim();
                            if !face.is_empty() {
                                self.style.family = Some(face.to_string());
                            }
                        }
                        "size" => apply_font_size(&mut self.style, &v),
                        _ => {}
                    }
                }
            }
            "span" => {
                self.push_style(&name);
                for (k, v) in parse_attrs(rest) {
                    if k == "style" {
                        apply_css(&mut self.style, &v);
                    }
                }
            }
            "a" => {
                self.push_style(&name);
                for (k, v) in parse_attrs(rest) {
                    if k == "href" {
                        self.style.link = Some(v);
                    }
                }
            }
            _ => {}
        }
    }

    fn push_style(&mut self, name: &str) {
        self.stack.push((name.to_string(), self.style.clone()));
    }

    fn pop_style(&mut self, name: &str) {
        if let Some(idx) = self.stack.iter().rposition(|(n, _)| n == name) {
            let (_, prev) = self.stack.remove(idx);
            self.stack.truncate(idx);
            self.style = prev;
        }
    }

    /// 表格标签处理（T28）：支持简单表格；合并单元格、嵌套表格与
    /// `thead/tbody/caption/colgroup` 等结构标记为复杂表格（界面只读）。
    fn handle_table_tag(&mut self, name: &str, closing: bool, _self_close: bool, rest: &str) {
        // 表头/表体/标题/列组等分组标记不参与当前表格排版，遇到即视为复杂表格（只读）。
        if matches!(
            name,
            "thead" | "tbody" | "tfoot" | "caption" | "colgroup" | "col"
        ) {
            if self.table.is_some() && self.table_depth == 1 {
                if let Some(t) = self.table.as_mut() {
                    t.complex = true;
                }
            }
            return;
        }
        match name {
            "table" => {
                if !closing {
                    if self.table.is_some() {
                        self.table_depth += 1;
                        if let Some(t) = self.table.as_mut() {
                            t.complex = true;
                        }
                        return;
                    }
                    self.flush();
                    self.table = Some(TableBuilder {
                        rows: Vec::new(),
                        current_row: Vec::new(),
                        complex: false,
                    });
                    self.table_depth = 1;
                    self.table_cell_open = false;
                    self.table_row_open = false;
                    self.cell_runs.clear();
                } else if self.table.is_some() {
                    if self.table_depth > 1 {
                        self.table_depth -= 1;
                    } else {
                        self.finish_table();
                    }
                }
            }
            "tr" => {
                if self.table.is_none() || self.table_depth > 1 {
                    return;
                }
                if closing {
                    self.finish_row();
                } else {
                    self.finish_row();
                    self.table_row_open = true;
                }
            }
            "td" | "th" => {
                if self.table.is_none() || self.table_depth > 1 {
                    return;
                }
                if closing {
                    self.finish_cell();
                } else {
                    self.finish_cell();
                    self.table_row_open = true;
                    self.table_cell_open = true;
                    self.cell_runs.clear();
                    for (k, v) in parse_attrs(rest) {
                        if matches!(k.as_str(), "colspan" | "rowspan") && v.trim() != "1" {
                            if let Some(t) = self.table.as_mut() {
                                t.complex = true;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn finish_cell(&mut self) {
        if !self.table_cell_open {
            return;
        }
        self.table_cell_open = false;
        trim_runs(&mut self.cell_runs);
        let runs = std::mem::take(&mut self.cell_runs);
        if let Some(t) = self.table.as_mut() {
            t.current_row.push(runs);
        }
    }

    fn finish_row(&mut self) {
        self.finish_cell();
        if !self.table_row_open {
            return;
        }
        self.table_row_open = false;
        if let Some(t) = self.table.as_mut() {
            let row = std::mem::take(&mut t.current_row);
            if !row.is_empty() {
                t.rows.push(row);
            }
        }
    }

    fn finish_table(&mut self) {
        self.finish_row();
        self.table_depth = 0;
        self.table_cell_open = false;
        self.table_row_open = false;
        self.cell_runs.clear();
        if let Some(t) = self.table.take() {
            if !t.rows.is_empty() {
                self.doc.blocks.push(RichBlock::Table {
                    rows: t.rows,
                    complex: t.complex,
                });
            }
        }
    }

    fn flush(&mut self) {
        loop {
            if self.runs.is_empty() {
                break;
            }
            let t = self.runs[0].text.trim_start().to_string();
            if t.is_empty() {
                self.runs.remove(0);
            } else {
                self.runs[0].text = t;
                break;
            }
        }
        loop {
            if self.runs.is_empty() {
                break;
            }
            let idx = self.runs.len() - 1;
            let t = self.runs[idx].text.trim_end().to_string();
            if t.is_empty() {
                self.runs.pop();
            } else {
                self.runs[idx].text = t;
                break;
            }
        }
        let bullet = self.bullet;
        let number = self.number.take();
        let indent = self.indent;
        self.bullet = false;
        if self.runs.is_empty() {
            return;
        }
        let runs = std::mem::take(&mut self.runs);
        self.doc.blocks.push(RichBlock::Text {
            runs,
            bullet,
            number,
            indent,
        });
    }

    fn finish(mut self) -> RichDoc {
        if self.table.is_some() {
            self.finish_table();
        }
        self.flush();
        self.doc
    }
}

/// 去掉一段文字两端空白（表格单元格解析时用，语义与段落 flush 一致）。
fn trim_runs(runs: &mut Vec<RichRun>) {
    loop {
        let Some(first) = runs.first_mut() else {
            return;
        };
        let t = first.text.trim_start().to_string();
        if t.is_empty() {
            runs.remove(0);
        } else {
            first.text = t;
            break;
        }
    }
    loop {
        let Some(last) = runs.last_mut() else {
            return;
        };
        let t = last.text.trim_end().to_string();
        if t.is_empty() {
            runs.pop();
        } else {
            last.text = t;
            break;
        }
    }
}

fn split_name(s: &str) -> (&str, &str) {
    match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], &s[i..]),
        None => (s, ""),
    }
}

fn parse_attrs(rest: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = rest.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut attrs = Vec::new();
    while i < len {
        while i < len && (chars[i].is_whitespace() || chars[i] == '/') {
            i += 1;
        }
        if i >= len {
            break;
        }
        let start = i;
        while i < len && !chars[i].is_whitespace() && chars[i] != '=' {
            i += 1;
        }
        let name: String = chars[start..i]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        while i < len && chars[i].is_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < len && chars[i] == '=' {
            i += 1;
            while i < len && chars[i].is_whitespace() {
                i += 1;
            }
            if i < len && (chars[i] == '"' || chars[i] == '\'') {
                let q = chars[i];
                i += 1;
                let vs = i;
                while i < len && chars[i] != q {
                    i += 1;
                }
                value = chars[vs..i].iter().collect();
                if i < len {
                    i += 1;
                }
            } else {
                let vs = i;
                while i < len && !chars[i].is_whitespace() {
                    i += 1;
                }
                value = chars[vs..i].iter().collect();
            }
        }
        if !name.is_empty() {
            attrs.push((name, decode_entities(&value)));
        }
    }
    attrs
}

fn normalize_space(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(end) = s[i..].find(';').map(|p| i + p) {
                let entity = &s[i + 1..end];
                let replacement = match entity {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some('\u{00a0}'),
                    _ => entity
                        .strip_prefix("#x")
                        .or_else(|| entity.strip_prefix("#X"))
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse::<u32>().ok()))
                        .and_then(char::from_u32),
                };
                if let Some(c) = replacement {
                    out.push(c);
                    i = end + 1;
                    continue;
                }
            }
        }
        if let Some(c) = s[i..].chars().next() {
            out.push(c);
            i += c.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn parse_color(raw: &str) -> Option<Color32> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if s.starts_with('#') {
        return theme::parse_hex(&s);
    }
    if let Some(inner) = s.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 3 {
            let r = parts[0].parse::<u8>().ok()?;
            let g = parts[1].parse::<u8>().ok()?;
            let b = parts[2].parse::<u8>().ok()?;
            return Some(Color32::from_rgb(r, g, b));
        }
    }
    let c = match s.as_str() {
        "black" => Color32::from_rgb(0, 0, 0),
        "white" => Color32::WHITE,
        "red" => Color32::from_rgb(0xff, 0x00, 0x00),
        "green" => Color32::from_rgb(0x00, 0x80, 0x00),
        "lime" => Color32::from_rgb(0x00, 0xff, 0x00),
        "blue" => Color32::from_rgb(0x00, 0x00, 0xff),
        "yellow" => Color32::from_rgb(0xff, 0xff, 0x00),
        "orange" => Color32::from_rgb(0xff, 0xa5, 0x00),
        "purple" => Color32::from_rgb(0x80, 0x00, 0x80),
        "gray" | "grey" => Color32::from_rgb(0x80, 0x80, 0x80),
        "silver" => Color32::from_rgb(0xc0, 0xc0, 0xc0),
        "maroon" => Color32::from_rgb(0x80, 0x00, 0x00),
        "navy" => Color32::from_rgb(0x00, 0x00, 0x80),
        "teal" => Color32::from_rgb(0x00, 0x80, 0x80),
        "aqua" => Color32::from_rgb(0x00, 0xff, 0xff),
        "fuchsia" | "magenta" => Color32::from_rgb(0xff, 0x00, 0xff),
        "olive" => Color32::from_rgb(0x80, 0x80, 0x00),
        _ => return None,
    };
    Some(c)
}

/// 解析 `font size` 属性 / CSS `font-size`。
fn apply_font_size(style: &mut RichStyle, raw: &str) {
    let v = raw.trim().to_ascii_lowercase();
    if let Some(px) = v.strip_suffix("px") {
        if let Ok(n) = px.trim().parse::<f32>() {
            style.size_px = Some(n.max(6.0));
            style.size_scale = 1.0;
            return;
        }
    }
    if let Some(p) = v.strip_suffix('%') {
        if let Ok(n) = p.trim().parse::<f32>() {
            style.size_scale = (n / 100.0).clamp(0.5, 4.0);
            style.size_px = None;
            return;
        }
    }
    if let Some(e) = v.strip_suffix("em").or_else(|| v.strip_suffix("rem")) {
        if let Ok(n) = e.trim().parse::<f32>() {
            style.size_scale = n.clamp(0.5, 4.0);
            style.size_px = None;
            return;
        }
    }
    if let Ok(n) = v.parse::<f32>() {
        if n >= 6.0 {
            style.size_px = Some(n);
            style.size_scale = 1.0;
        } else if (1.0..=7.0).contains(&n) {
            // HTML 的 1..7 号字
            let factors = [0.67, 0.83, 1.0, 1.17, 1.33, 1.5, 1.67];
            let idx = (n.round() as usize).clamp(1, 7) - 1;
            style.size_scale = factors[idx];
            style.size_px = None;
        }
    }
}

fn apply_css(style: &mut RichStyle, css: &str) {
    for decl in css.split(';') {
        let Some((k, v)) = decl.split_once(':') else {
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        let v = v.trim();
        match k.as_str() {
            "color" => {
                if let Some(c) = parse_color(v) {
                    style.color = Some(c);
                }
            }
            "font-weight" => {
                let low = v.to_ascii_lowercase();
                if low == "bold" || low == "bolder" {
                    style.bold = true;
                } else if low == "normal" || low == "lighter" {
                    style.bold = false;
                } else if let Ok(n) = low.parse::<u32>() {
                    style.bold = n >= 600;
                }
            }
            "font-style" => {
                style.italic =
                    v.eq_ignore_ascii_case("italic") || v.eq_ignore_ascii_case("oblique");
            }
            "font-family" => {
                // 取字体族列表的第一项并去掉引号（T27）
                let first = v.split(',').next().unwrap_or("").trim();
                let first = first.trim_matches(|c| c == '"' || c == '\'').trim();
                if !first.is_empty() {
                    style.family = Some(first.to_string());
                }
            }
            "text-decoration" | "text-decoration-line" => {
                let low = v.to_ascii_lowercase();
                if low.contains("underline") {
                    style.underline = true;
                }
                if low.contains("line-through") {
                    style.strike = true;
                }
                if low == "none" {
                    style.underline = false;
                    style.strike = false;
                }
            }
            "font-size" => apply_font_size(style, v),
            _ => {}
        }
    }
}

fn parse_dimension(v: &str) -> Option<f32> {
    let s = v.trim().to_ascii_lowercase();
    let s = s.strip_suffix("px").unwrap_or(&s).trim();
    s.parse::<f32>().ok().filter(|n| n.is_finite() && *n > 0.0)
}

// ---------------------------------------------------------------------------
// 纯文本 / 编辑器辅助
// ---------------------------------------------------------------------------

/// 提取纯文本（用于 `TEXT` 回退属性、搜索与编辑器的“转为纯文本”）。
pub fn html_to_plain(html: &str) -> String {
    let doc = parse_html(html);
    let mut out = String::new();
    for (i, block) in doc.blocks.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        match block {
            RichBlock::Text {
                runs,
                bullet,
                number,
                indent,
            } => {
                if *bullet {
                    out.push_str(&list_prefix(true, *number, *indent));
                }
                for r in runs {
                    out.push_str(&r.text);
                }
            }
            RichBlock::Image { .. } => {}
            RichBlock::Table { rows, .. } => {
                for (ri, row) in rows.iter().enumerate() {
                    if ri > 0 {
                        out.push('\n');
                    }
                    for (ci, cell) in row.iter().enumerate() {
                        if ci > 0 {
                            out.push_str(" | ");
                        }
                        for r in cell {
                            out.push_str(&r.text);
                        }
                    }
                }
            }
        }
    }
    out.trim_end().to_string()
}

/// 提取 `<body>` 内部内容（用于富文本编辑器显示）。
pub fn body_inner(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    if let Some(body_idx) = lower.find("<body") {
        if let Some(gt) = lower[body_idx..].find('>') {
            let start = body_idx + gt + 1;
            if let Some(end_rel) = lower[start..].find("</body") {
                return html[start..start + end_rel].trim().to_string();
            }
            return html[start..].trim().to_string();
        }
    }
    let mut out = html.to_string();
    // 去掉 <head>...</head>
    if let Some(start) = out.to_ascii_lowercase().find("<head") {
        if let Some(rel_end) = out[start..].to_ascii_lowercase().find("</head>") {
            let end = start + rel_end + "</head>".len();
            out.replace_range(start..end, "");
        }
    }
    let mut trimmed = out.trim().to_string();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("<html") {
        if let Some(gt) = trimmed.find('>') {
            trimmed = trimmed[gt + 1..].to_string();
        }
    }
    let lower_trimmed = trimmed.to_ascii_lowercase();
    if lower_trimmed.ends_with("</html>") {
        let cut = trimmed.len() - "</html>".len();
        trimmed.truncate(cut);
    }
    trimmed.trim().to_string()
}

/// 文档是否包含真正的格式（样式/列表/图片）。没有时可以直接存成纯文本。
pub fn has_formatting(doc: &RichDoc) -> bool {
    doc.blocks.iter().any(|b| match b {
        RichBlock::Image { .. } => true,
        RichBlock::Table { .. } => true,
        RichBlock::Text {
            runs,
            bullet,
            number,
            ..
        } => *bullet || number.is_some() || runs.iter().any(|r| r.style != RichStyle::default()),
    })
}

/// 把纯文本转成 HTML 片段（用于编辑器预填与“转为纯文本”）。
pub fn markup_from_plain(text: &str) -> String {
    escape_html(text).replace('\n', "<br/>")
}

/// 查找标签结束的 `>`（跳过引号中的 `>`）。
fn tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (i, ch) in s.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '>' => return Some(i),
            _ => {}
        }
    }
    None
}

/// 用新的 `<body>` 内部标记重建 HTML。
///
/// 尽量保留原文档的 `<html>` 开始标签、`<head>`（含样式）与 `<body>` 属性，
/// 编辑正文时不会丢掉 `<head>` 中的内容（T02）。
pub fn rebuild_html(original: Option<&str>, new_body_inner: &str) -> String {
    if let Some(orig) = original {
        let lower = orig.to_ascii_lowercase();
        if let Some(body_start) = lower.find("<body") {
            if let Some(rel) = tag_end(&lower[body_start..]) {
                let open_end = body_start + rel + 1;
                if let Some(close_rel) = lower[open_end..].find("</body") {
                    let close_start = open_end + close_rel;
                    let mut out = String::with_capacity(orig.len() + new_body_inner.len());
                    out.push_str(&orig[..open_end]);
                    out.push_str(new_body_inner);
                    out.push_str(&orig[close_start..]);
                    return out;
                }
                return format!("{}{}</body></html>", &orig[..open_end], new_body_inner);
            }
        }
        // 没有完整 body 时：保留 html 开始标签与 head
        let html_open = if let Some(hs) = lower.find("<html") {
            tag_end(&lower[hs..])
                .map(|rel| orig[hs..hs + rel + 1].to_string())
                .unwrap_or_else(|| "<html>".to_string())
        } else {
            "<html>".to_string()
        };
        if let Some(head_start) = lower.find("<head") {
            if let Some(rel) = tag_end(&lower[head_start..]) {
                let head_open_end = head_start + rel + 1;
                if let Some(close_rel) = lower[head_open_end..].find("</head") {
                    let close_start = head_open_end + close_rel;
                    if let Some(rel2) = tag_end(&lower[close_start..]) {
                        let head_end = close_start + rel2 + 1;
                        return format!(
                            "{html_open}{}<body>{new_body_inner}</body></html>",
                            &orig[head_start..head_end]
                        );
                    }
                }
            }
        }
        return format!("{html_open}<head></head><body>{new_body_inner}</body></html>");
    }
    format!("<html><head></head><body>{new_body_inner}</body></html>")
}

/// 判断备注正文是否包含无法在纯文本编辑中保留的格式。
///
/// 只有 `<p>` / `<br>` 且不带属性的备注可在普通编辑器中安全改写；
/// 其他标签、属性、列表、链接、图片、表格都会判定为“有格式”，编辑保存前需用户确认。
pub fn html_body_has_formatting(html: &str) -> bool {
    let body = body_inner(html);
    let lower = body.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(open_rel) = lower[i..].find('<') else {
            break;
        };
        let open = i + open_rel;
        let rest = &lower[open..];
        if rest.starts_with("<!--") {
            i = rest
                .find("-->")
                .map(|p| open + p + 3)
                .unwrap_or(bytes.len());
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            i = tag_end(rest).map(|p| open + p + 1).unwrap_or(bytes.len());
            continue;
        }
        let mut j = open + 1;
        if j < bytes.len() && bytes[j] == b'/' {
            j += 1;
        }
        if j >= bytes.len() || !bytes[j].is_ascii_alphabetic() {
            i = open + 1;
            continue;
        }
        let name_start = j;
        while j < bytes.len()
            && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'-' | b':' | b'_'))
        {
            j += 1;
        }
        let name = &lower[name_start..j];
        let Some(close_rel) = tag_end(rest) else {
            i = open + 1;
            continue;
        };
        let close = open + close_rel;
        let attrs = lower[j..close].trim().trim_end_matches('/').trim();
        if (name != "p" && name != "br") || !attrs.is_empty() {
            return true;
        }
        i = close + 1;
    }
    false
}

/// 是否包含当前富文本子集之外的标签或注释（T27）。
///
/// 保存标题时即使正文没有受支持的样式，只要还有未知片段就不能静默降级成
/// 纯文本，否则 `<table>`、自定义标签等数据会直接丢失。
pub fn has_unknown_markup(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(rel) = lower[i..].find('<') else {
            break;
        };
        let open = i + rel;
        let rest = &lower[open..];
        if rest.starts_with("<!--") || rest.starts_with("<![cdata[") {
            // 注释与 CDATA 不参与排版，但属于不能静默丢弃的原文片段
            return true;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            return true;
        }
        let mut j = open + 1;
        if j < bytes.len() && bytes[j] == b'/' {
            j += 1;
        }
        if j >= bytes.len() || !bytes[j].is_ascii_alphabetic() {
            i = open + 1;
            continue;
        }
        let name_start = j;
        while j < bytes.len()
            && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'-' | b':' | b'_'))
        {
            j += 1;
        }
        let name = &lower[name_start..j];
        let known = matches!(
            name,
            "html"
                | "head"
                | "body"
                | "style"
                | "meta"
                | "title"
                | "p"
                | "div"
                | "br"
                | "b"
                | "strong"
                | "i"
                | "em"
                | "u"
                | "s"
                | "strike"
                | "del"
                | "font"
                | "span"
                | "a"
                | "ul"
                | "ol"
                | "li"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "img"
                | "table"
                | "tr"
                | "td"
                | "th"
        );
        if !known {
            return true;
        }
        let Some(close_rel) = tag_end(rest) else {
            break;
        };
        i = open + close_rel + 1;
    }
    false
}

/// 把纯文本备注转换成 `<p>` 段落正文（空行为 `<p></p>`），与旧版备注写出保持一致。
pub fn plain_to_note_body(note: &str) -> String {
    let mut body = String::new();
    for line in note.lines() {
        if line.trim().is_empty() {
            body.push_str("<p></p>");
        } else {
            body.push_str(&format!("<p>{}</p>", escape_html(line)));
        }
    }
    body
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// 生成 `<img>` 标记（`src` 中的特殊字符会转义）。
pub fn image_markup(src: &str) -> String {
    format!("<img src=\"{}\"/>", escape_html(src))
}

/// 生成带原始像素尺寸的 `<img>` 标记（T29/T30：保留宽高，重开与导出尺寸一致）。
pub fn image_markup_sized(src: &str, width: Option<u32>, height: Option<u32>) -> String {
    if width.filter(|w| *w > 0).is_none() && height.filter(|h| *h > 0).is_none() {
        return image_markup(src);
    }
    let mut attrs = format!("src=\"{}\"", escape_html(src));
    if let Some(w) = width.filter(|w| *w > 0) {
        attrs.push_str(&format!(" width=\"{w}\""));
    }
    if let Some(h) = height.filter(|h| *h > 0) {
        attrs.push_str(&format!(" height=\"{h}\""));
    }
    format!("<img {attrs}/>")
}

/// 从图片字节读取原始像素尺寸；无法解码时返回 `None`。
pub fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::load_from_memory(bytes)
        .ok()
        .map(|img| (img.width(), img.height()))
}

/// 在标记文本的字符选区 `[start, end)` 外包裹 `open`/`close`。
///
/// 返回新文本以及应用后对应的字符选区（便于编辑器把光标放回内容处）。
pub fn insert_markup(
    markup: &str,
    start: usize,
    end: usize,
    open: &str,
    close: &str,
) -> (String, usize, usize) {
    let total = markup.chars().count();
    let mut s = start.min(total);
    let mut e = end.min(total);
    if s > e {
        std::mem::swap(&mut s, &mut e);
    }
    let byte = |idx: usize| -> usize {
        markup
            .char_indices()
            .nth(idx)
            .map(|(b, _)| b)
            .unwrap_or(markup.len())
    };
    let (bs, be) = (byte(s), byte(e));
    let mut out = String::with_capacity(markup.len() + open.len() + close.len());
    out.push_str(&markup[..bs]);
    out.push_str(open);
    out.push_str(&markup[bs..be]);
    out.push_str(close);
    out.push_str(&markup[be..]);
    let open_chars = open.chars().count();
    let sel_start = s + open_chars;
    let sel_end = e + open_chars;
    (out, sel_start, sel_end)
}

/// 用 `replacement` 替换字符选区（用于插入图片等非包裹场景）。
pub fn replace_selection(
    markup: &str,
    start: usize,
    end: usize,
    replacement: &str,
) -> (String, usize, usize) {
    let total = markup.chars().count();
    let mut s = start.min(total);
    let mut e = end.min(total);
    if s > e {
        std::mem::swap(&mut s, &mut e);
    }
    let byte = |idx: usize| -> usize {
        markup
            .char_indices()
            .nth(idx)
            .map(|(b, _)| b)
            .unwrap_or(markup.len())
    };
    let (bs, be) = (byte(s), byte(e));
    let mut out = String::with_capacity(markup.len() + replacement.len());
    out.push_str(&markup[..bs]);
    out.push_str(replacement);
    out.push_str(&markup[be..]);
    let pos = s + replacement.chars().count();
    (out, pos, pos)
}

/// 把字符选区按行转为列表（T27）。选区为空时插入带占位文字的列表项。
///
/// 返回新标记与插入后位于列表末尾的光标位置（字符下标）。
pub fn insert_list(
    markup: &str,
    start: usize,
    end: usize,
    ordered: bool,
) -> (String, usize, usize) {
    let total = markup.chars().count();
    let mut s = start.min(total);
    let mut e = end.min(total);
    if s > e {
        std::mem::swap(&mut s, &mut e);
    }
    let selected: String = markup.chars().skip(s).take(e - s).collect();
    let placeholder = selected.trim().is_empty();
    let source = if placeholder {
        "列表项".to_string()
    } else {
        selected
    };
    let lines: Vec<&str> = source
        .split('\n')
        .map(|l| l.trim_end_matches('\r').trim())
        .filter(|l| !l.is_empty())
        .collect();
    let tag = if ordered { "ol" } else { "ul" };
    let mut insert = String::new();
    insert.push_str(&format!("<{tag}>"));
    if lines.is_empty() {
        insert.push_str("<li>列表项</li>");
    } else {
        for line in lines {
            insert.push_str(&format!("<li>{line}</li>"));
        }
    }
    insert.push_str(&format!("</{tag}>"));
    let (out, pos, _) = replace_selection(markup, s, e, &insert);
    (out, pos, pos)
}

/// 在字符选区插入超链接（T27）。
///
/// `href` 中的 `&`、引号等会被转义，保证写回 `.mm` 后仍是合法 XML；
/// 选区为空时插入占位文字“链接文字”并选中它，便于直接改写。
pub fn insert_link(markup: &str, start: usize, end: usize, href: &str) -> (String, usize, usize) {
    let total = markup.chars().count();
    let mut s = start.min(total);
    let mut e = end.min(total);
    if s > e {
        std::mem::swap(&mut s, &mut e);
    }
    let href = escape_html(href.trim());
    let open = format!("<a href=\"{href}\">");
    let close = "</a>";
    if s == e {
        let placeholder = "链接文字";
        let insert = format!("{open}{placeholder}{close}");
        let (out, pos, _) = replace_selection(markup, s, e, &insert);
        let text_start = pos - close.chars().count() - placeholder.chars().count();
        let text_end = text_start + placeholder.chars().count();
        (out, text_start, text_end)
    } else {
        insert_markup(markup, s, e, &open, close)
    }
}

/// 判断富文本中是否存在暂不支持编辑的复杂表格（T28）。
pub fn html_has_complex_table(html: &str) -> bool {
    parse_html(html)
        .blocks
        .iter()
        .any(|b| matches!(b, RichBlock::Table { complex: true, .. }))
}

// ---------------------------------------------------------------------------
// 图片加载与缓存
// ---------------------------------------------------------------------------

pub struct LoadedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub original: Vec<u8>,
    pub mime: String,
}

/// 全局图片与缩略图缓存预算上限，防止长时间浏览多份带图导图时内存无限增长。
const IMAGE_CACHE_MAX_ENTRIES: usize = 128;
const IMAGE_CACHE_MAX_BYTES: usize = 128 * 1024 * 1024;
const THUMB_CACHE_MAX_ENTRIES: usize = 512;
const THUMB_CACHE_MAX_BYTES: usize = 96 * 1024 * 1024;
const RICH_TEX_CACHE_MAX_ENTRIES: usize = 512;

/// 单个图片缓存条目：记录最近访问序号、估算内存占用与解码结果。
struct CachedImageEntry {
    last_used: u64,
    bytes: usize,
    value: Result<Arc<LoadedImage>, String>,
}

/// 带最近使用时间与总字节预算的图片缓存（LRU 淘汰）。
struct BoundedImageCache {
    entries: HashMap<String, CachedImageEntry>,
    total_bytes: usize,
    tick: u64,
}

impl BoundedImageCache {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            total_bytes: 0,
            tick: 0,
        }
    }

    fn get(&mut self, key: &str) -> Option<Result<Arc<LoadedImage>, String>> {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        let entry = self.entries.get_mut(key)?;
        entry.last_used = tick;
        Some(entry.value.clone())
    }

    fn insert(&mut self, key: String, val: Result<Arc<LoadedImage>, String>) {
        let bytes = match &val {
            Ok(img) => img.rgba.len().saturating_add(img.original.len()),
            Err(_) => 0,
        };
        if let Some(old) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }
        // 单张图本身超过总预算时也允许作为唯一最新项进入，避免同一帧反复解码。
        while !self.entries.is_empty()
            && (self.entries.len() >= IMAGE_CACHE_MAX_ENTRIES
                || self.total_bytes.saturating_add(bytes) > IMAGE_CACHE_MAX_BYTES)
        {
            let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(old) = self.entries.remove(&oldest_key) {
                self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
            }
        }
        self.tick = self.tick.wrapping_add(1);
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        self.entries.insert(
            key,
            CachedImageEntry {
                last_used: self.tick,
                bytes,
                value: val,
            },
        );
    }
}

static IMAGE_CACHE: OnceLock<Mutex<BoundedImageCache>> = OnceLock::new();

fn image_cache() -> &'static Mutex<BoundedImageCache> {
    IMAGE_CACHE.get_or_init(|| Mutex::new(BoundedImageCache::new()))
}

fn fnv1a(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in data {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn mime_from_path(path: &Path) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "png" => "image/png",
        _ => "image/png",
    }
    .to_string()
}

fn decode_data_uri(uri: &str) -> Result<(Vec<u8>, String), String> {
    // 按字节校验 ASCII 前缀，避免对非 ASCII 字符串做 `uri[..5]` 触发非字符边界 panic。
    let rest = if uri
        .as_bytes()
        .get(..5)
        .is_some_and(|head| head.eq_ignore_ascii_case(b"data:"))
    {
        &uri[5..]
    } else {
        return Err(crate::i18n::trc("data URI 格式错误").to_string());
    };
    let comma = rest
        .find(',')
        .ok_or_else(|| crate::i18n::trc("data URI 缺少逗号").to_string())?;
    let meta = &rest[..comma];
    let data = &rest[comma + 1..];
    let mime = meta
        .split(';')
        .next()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("image/png")
        .to_string();
    let is_base64 = meta.to_ascii_lowercase().contains(";base64");
    if is_base64 {
        let cleaned: String = data.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(cleaned.as_bytes())
            .map_err(|e| crate::ui_fmt!("图片 base64 解码失败：{e}"))?;
        Ok((bytes, mime))
    } else {
        Ok((crate::media::percent_decode(data).into_bytes(), mime))
    }
}

/// 延迟加载的图片来源：先仅凭元信息生成缓存键，命中缓存时跳过磁盘读取与 base64 解码。
enum ImageSourceKind<'a> {
    Pending { bytes: Vec<u8>, mime: String },
    DataUri { raw: &'a str },
    LocalFile { path: PathBuf },
}

/// 只解析缓存键与来源描述，不在查缓存前读取本地文件或解码 base64。
fn resolve_image_key<'a>(
    src: &'a str,
    base_dir: Option<&Path>,
) -> Result<(String, ImageSourceKind<'a>), String> {
    let s = src.trim();
    if s.is_empty() {
        return Err(crate::i18n::trc("图片地址为空").to_string());
    }
    // T29：未命名文档暂存的图片直接从内存注册表取字节，键包含内容哈希以便替换后刷新。
    if crate::media::is_pending_image(s) {
        let (bytes, mime) = crate::media::pending_image_bytes(s)
            .ok_or_else(|| crate::ui_fmt!("待保存图片已失效：{s}"))?;
        let key = format!("pending|{}|{:016x}", s, fnv1a(&bytes));
        return Ok((key, ImageSourceKind::Pending { bytes, mime }));
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("data:") {
        let key = format!("data:{:016x}:{}", fnv1a(s.as_bytes()), s.len());
        return Ok((key, ImageSourceKind::DataUri { raw: s }));
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Err(crate::ui_fmt!("远程图片未加载：{s}"));
    }
    let path_str = if lower.starts_with("file://") {
        let mut p = crate::media::percent_decode(&s[7..]);
        // file:///C:/x 与 file://localhost/C:/x
        if let Some(rest) = p.strip_prefix("localhost") {
            p = rest.to_string();
        }
        if cfg!(windows)
            && p.len() >= 3
            && p.starts_with('/')
            && p.as_bytes()[1].is_ascii_alphabetic()
            && p.as_bytes()[2] == b':'
        {
            p = p[1..].to_string();
        }
        p
    } else {
        crate::media::percent_decode(s)
    };
    let raw = PathBuf::from(&path_str);
    let path = if raw.is_absolute() {
        raw
    } else if let Some(dir) = base_dir {
        dir.join(raw)
    } else {
        return Err(crate::ui_fmt!("相对路径缺少基准目录：{s}"));
    };
    let meta = std::fs::metadata(&path)
        .map_err(|e| crate::ui_fmt!("图片读取失败 {}：{e}", path.display()))?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key = format!("{}|{}|{}", path.display(), meta.len(), mtime);
    Ok((key, ImageSourceKind::LocalFile { path }))
}

fn load_image(src: &str, base_dir: Option<&Path>) -> Result<(String, Arc<LoadedImage>), String> {
    let (key, source) = resolve_image_key(src, base_dir)?;
    {
        // 图片缓存锁中毒（例如其他线程在持有锁时 panic）时仍复用内部数据，
        // 避免为一张图的缓存状态再次 panic 整个界面。
        let mut cache = image_cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = cache.get(&key) {
            return entry.map(|img| (key, img));
        }
    }
    let (bytes, mime) = match source {
        ImageSourceKind::Pending { bytes, mime } => (bytes, mime),
        ImageSourceKind::DataUri { raw } => decode_data_uri(raw)?,
        ImageSourceKind::LocalFile { path } => {
            let bytes = std::fs::read(&path)
                .map_err(|e| crate::ui_fmt!("图片读取失败 {}：{e}", path.display()))?;
            let mime = mime_from_path(&path);
            (bytes, mime)
        }
    };
    let decoded =
        image::load_from_memory(&bytes).map_err(|e| crate::ui_fmt!("图片解码失败：{e}"))?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    let img = Arc::new(LoadedImage {
        width,
        height,
        rgba: rgba.into_raw(),
        original: bytes,
        mime,
    });
    let mut cache = image_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache.insert(key.clone(), Ok(img.clone()));
    Ok((key, img))
}

fn fit_width(max_width: Option<f32>, scale: f32) -> f32 {
    max_width
        .unwrap_or(MAX_IMAGE_WIDTH * scale)
        .max(8.0 * scale)
}

/// 计算图片显示尺寸：无论写了一个还是两个宽高属性，都按原始宽高比等比缩放；
/// 两个属性同时存在时视为适配框（保持比例放入框内），最后再受可用宽度限制。
fn fit_display_size(
    natural_w: f32,
    natural_h: f32,
    width_attr: Option<f32>,
    height_attr: Option<f32>,
    avail: f32,
    scale: f32,
) -> (f32, f32) {
    let nw = natural_w.max(0.001);
    let nh = natural_h.max(0.001);
    let valid = |v: Option<f32>| v.filter(|x| x.is_finite() && *x > 0.0);
    let (mut w, mut h) = match (valid(width_attr), valid(height_attr)) {
        (Some(w), Some(h)) => {
            let bw = w * scale;
            let bh = h * scale;
            let k = (bw / nw).min(bh / nh);
            (nw * k, nh * k)
        }
        (Some(w), None) => {
            let w = w * scale;
            (w, w * nh / nw)
        }
        (None, Some(h)) => {
            let h = h * scale;
            (h * nw / nh, h)
        }
        (None, None) => (nw * scale, nh * scale),
    };
    if w > avail && w > 0.0 {
        let k = avail / w;
        w = avail;
        h *= k;
    }
    (w.max(1.0), h.max(1.0))
}

/// 图片显示尺寸（`max_width` 与返回值使用同一套坐标；`scale` 用于把原图像素换算到目标坐标）。
pub fn image_display_size(
    src: &str,
    base_dir: Option<&Path>,
    width_attr: Option<f32>,
    height_attr: Option<f32>,
    max_width: Option<f32>,
    scale: f32,
) -> (f32, f32) {
    let avail = fit_width(max_width, scale);
    match load_image(src, base_dir) {
        Ok((_, img)) => fit_display_size(
            img.width.max(1) as f32,
            img.height.max(1) as f32,
            width_attr,
            height_attr,
            avail,
            scale,
        ),
        // 缺图占位：按 160×30 的占位比例缩放；若标记带宽高属性，占位框也按属性适配。
        Err(_) => fit_display_size(160.0, 30.0, width_attr, height_attr, avail, scale),
    }
}

/// 读取图片并返回 data URI（用于 SVG 内嵌）。
pub fn image_data_uri(src: &str, base_dir: Option<&Path>) -> Option<String> {
    let (_, img) = load_image(src, base_dir).ok()?;
    Some(format!(
        "data:{};base64,{}",
        img.mime,
        base64::engine::general_purpose::STANDARD.encode(&img.original)
    ))
}

/// T57：PDF 导出读取图片原始字节与 MIME；远程图片不联网加载，缺失/解码失败返回 None。
pub(crate) fn pdf_image_source(src: &str, base_dir: Option<&Path>) -> Option<(Vec<u8>, String)> {
    let (_, img) = load_image(src, base_dir).ok()?;
    Some((img.original.clone(), img.mime.clone()))
}

/// T30 缩略图：按显示所需像素分档缩放，避免大图每次都整张上传为纹理。
pub struct ThumbImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// 带最近使用时间与字节预算的缩略图缓存（LRU 淘汰）。
struct BoundedThumbCache {
    entries: HashMap<String, (u64, usize, Arc<ThumbImage>)>,
    total_bytes: usize,
    tick: u64,
}

impl BoundedThumbCache {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            total_bytes: 0,
            tick: 0,
        }
    }

    fn get(&mut self, key: &str) -> Option<Arc<ThumbImage>> {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        let entry = self.entries.get_mut(key)?;
        entry.0 = tick;
        Some(entry.2.clone())
    }

    fn insert(&mut self, key: String, thumb: Arc<ThumbImage>) {
        let bytes = thumb.rgba.len();
        if let Some((_, old_bytes, _)) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old_bytes);
        }
        while !self.entries.is_empty()
            && (self.entries.len() >= THUMB_CACHE_MAX_ENTRIES
                || self.total_bytes.saturating_add(bytes) > THUMB_CACHE_MAX_BYTES)
        {
            let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, (t, _, _))| *t)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some((_, old_bytes, _)) = self.entries.remove(&oldest_key) {
                self.total_bytes = self.total_bytes.saturating_sub(old_bytes);
            }
        }
        self.tick = self.tick.wrapping_add(1);
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        self.entries.insert(key, (self.tick, bytes, thumb));
    }
}

static THUMB_CACHE: OnceLock<Mutex<BoundedThumbCache>> = OnceLock::new();

fn thumb_cache() -> &'static Mutex<BoundedThumbCache> {
    THUMB_CACHE.get_or_init(|| Mutex::new(BoundedThumbCache::new()))
}

/// 把所需纹理像素宽度归入固定档位，提升跨帧/跨缩放命中的缓存命中率。
fn thumb_bucket(px: u32) -> u32 {
    const BUCKETS: &[u32] = &[64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536, 2048, 4096];
    for b in BUCKETS {
        if px <= *b {
            return *b;
        }
    }
    *BUCKETS.last().unwrap_or(&4096)
}

/// 读取（或生成并缓存）图片的缩略图；结果按源缓存键与尺寸档位缓存，重复调用返回同一份数据。
pub fn thumbnail_for(
    src: &str,
    base_dir: Option<&Path>,
    max_px: u32,
) -> Option<(String, Arc<ThumbImage>)> {
    let (key, img) = load_image(src, base_dir).ok()?;
    let bucket = thumb_bucket(max_px.max(1));
    let thumb_key = format!("{key}|thumb:{bucket}");
    {
        let mut cache = thumb_cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = cache.get(&thumb_key) {
            return Some((thumb_key, t));
        }
    }
    let max_dim = img.width.max(img.height).max(1);
    let thumb = if max_dim <= bucket {
        Arc::new(ThumbImage {
            width: img.width,
            height: img.height,
            rgba: img.rgba.clone(),
        })
    } else {
        let k = bucket as f32 / max_dim as f32;
        let tw = ((img.width as f32 * k).round() as u32)
            .max(1)
            .min(img.width.max(1));
        let th = ((img.height as f32 * k).round() as u32)
            .max(1)
            .min(img.height.max(1));
        let rgba_img = image::RgbaImage::from_raw(img.width, img.height, img.rgba.clone())?;
        let resized = image::imageops::thumbnail(&rgba_img, tw, th);
        let (w, h) = resized.dimensions();
        Arc::new(ThumbImage {
            width: w,
            height: h,
            rgba: resized.into_raw(),
        })
    };
    let mut cache = thumb_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache.insert(thumb_key.clone(), thumb.clone());
    Some((thumb_key, thumb))
}

#[derive(Clone)]
struct CachedTex {
    handle: TextureHandle,
}

type TexMap = HashMap<String, CachedTex>;

fn texture_for(
    ctx: &Context,
    src: &str,
    base_dir: Option<&Path>,
    desired_px: u32,
) -> Option<CachedTex> {
    let (key, thumb) = thumbnail_for(src, base_dir, desired_px)?;
    let id = egui::Id::new("rich_image_textures");
    let existing: Option<CachedTex> = ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with::<TexMap>(id, TexMap::default)
            .get(&key)
            .cloned()
    });
    if let Some(t) = existing {
        return Some(t);
    }
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [thumb.width as usize, thumb.height as usize],
        &thumb.rgba,
    );
    let handle = ctx.load_texture(key.clone(), color_image, TextureOptions::LINEAR);
    let tex = CachedTex { handle };
    ctx.data_mut(|d| {
        let map = d.get_temp_mut_or_insert_with::<TexMap>(id, TexMap::default);
        if map.len() >= RICH_TEX_CACHE_MAX_ENTRIES {
            map.clear();
        }
        map.insert(key, tex.clone());
    });
    Some(tex)
}

/// 放大预览/编辑器预览使用的纹理与原始尺寸。
pub struct PreviewTexture {
    pub handle: TextureHandle,
    pub width: u32,
    pub height: u32,
}

/// 为图片查看窗口准备纹理（按需缩略缓存，不改变图片文件的原始字节）。
pub fn preview_texture(
    ctx: &Context,
    src: &str,
    base_dir: Option<&Path>,
    desired_px: u32,
) -> Option<PreviewTexture> {
    let (_, img) = load_image(src, base_dir).ok()?;
    let tex = texture_for(ctx, src, base_dir, desired_px)?;
    Some(PreviewTexture {
        handle: tex.handle,
        width: img.width,
        height: img.height,
    })
}

// ---------------------------------------------------------------------------
// 富文本排版与绘制
// ---------------------------------------------------------------------------

/// 列表前缀：无序列表为 `• `，有序列表为 `1. `（T27）。
fn list_prefix(bullet: bool, number: Option<usize>, indent: usize) -> String {
    if !bullet {
        return String::new();
    }
    let mut s = "  ".repeat(indent.min(6));
    match number {
        Some(n) => s.push_str(&format!("{n}. ")),
        None => s.push_str("• "),
    }
    s
}

/// 富文本片段的字体：粗体使用粗体族，局部字体由 `text::rich_font_family` 映射（T27）。
/// 若当前上下文未注册对应命名族（无界面测试等），回退到比例字体避免 panic。
fn run_font(ctx: &Context, style: &RichStyle, size: f32) -> FontId {
    let family = if style.bold {
        crate::text::bold_family()
    } else {
        crate::text::rich_font_family(style.family.as_deref())
    };
    // 未调用过 install_fonts 的上下文（无界面测试等）没有命名族，回退比例字体避免 panic。
    let family = match &family {
        egui::FontFamily::Name(_) if !ctx.fonts(|f| f.families().contains(&family)) => {
            egui::FontFamily::Proportional
        }
        _ => family,
    };
    FontId::new(size, family)
}

#[allow(clippy::too_many_arguments)]
fn build_text_job(
    ctx: &Context,
    runs: &[RichRun],
    bullet: bool,
    number: Option<usize>,
    indent: usize,
    base_font: f32,
    max_width: Option<f32>,
    default_color: Color32,
    scale: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_width.unwrap_or(f32::INFINITY);
    job.halign = Align::LEFT;
    let base = base_font.max(1.0);
    if bullet {
        let prefix = list_prefix(true, number, indent);
        job.append(
            &prefix,
            0.0,
            TextFormat {
                font_id: FontId::proportional(base),
                color: default_color,
                ..Default::default()
            },
        );
    }
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        let style = &run.style;
        let size = style
            .size_px
            .map(|px| px * scale)
            .unwrap_or(base * style.size_scale)
            .max(4.0);
        let color = style.color.unwrap_or(default_color);
        let font = run_font(ctx, style, size);
        let underline = if style.underline || style.link.is_some() {
            Stroke::new(1.0_f32, color)
        } else {
            Stroke::NONE
        };
        let strikethrough = if style.strike {
            Stroke::new(1.0_f32, color)
        } else {
            Stroke::NONE
        };
        job.append(
            &run.text,
            0.0,
            TextFormat {
                font_id: font,
                color,
                italics: style.italic,
                underline,
                strikethrough,
                ..Default::default()
            },
        );
    }
    job
}

/// 表格列宽与行高（测量与绘制共用，T28）。
struct TableMetrics {
    col_widths: Vec<f32>,
    row_heights: Vec<f32>,
    total_width: f32,
}

/// 表格单元格内边距与最小列宽（逻辑像素）
const TABLE_PAD: f32 = 5.0;
const TABLE_MIN_COL: f32 = 24.0;

fn table_metrics(
    ctx: &Context,
    rows: &[Vec<Vec<RichRun>>],
    base_font: f32,
    max_width: Option<f32>,
    default_color: Color32,
    scale: f32,
) -> TableMetrics {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let pad = TABLE_PAD * scale;
    let min_col = TABLE_MIN_COL * scale;
    let mut natural = vec![0.0f32; cols];
    for row in rows {
        for (ci, cell) in row.iter().enumerate() {
            if cell.is_empty() {
                continue;
            }
            let job = build_text_job(
                ctx,
                cell,
                false,
                None,
                0,
                base_font,
                None,
                default_color,
                scale,
            );
            let size = ctx.fonts(|f| f.layout_job(job)).size();
            natural[ci] = natural[ci].max(size.x);
        }
    }
    let mut col_widths: Vec<f32> = natural
        .iter()
        .map(|w| (w + pad * 2.0).max(min_col + pad * 2.0))
        .collect();
    let total: f32 = col_widths.iter().sum();
    if let Some(avail) = max_width.filter(|a| a.is_finite() && *a > 0.0) {
        if total > avail && total > 0.0 {
            let factor = avail / total;
            for w in &mut col_widths {
                *w = (*w * factor).max(min_col);
            }
        }
    }
    let mut row_heights = Vec::with_capacity(rows.len());
    for row in rows {
        let mut rh = base_font * 1.2 + pad * 2.0;
        for (ci, cell) in row.iter().enumerate() {
            if cell.is_empty() || ci >= col_widths.len() {
                continue;
            }
            let wrap = (col_widths[ci] - pad * 2.0).max(8.0 * scale);
            let job = build_text_job(
                ctx,
                cell,
                false,
                None,
                0,
                base_font,
                Some(wrap),
                default_color,
                scale,
            );
            let size = ctx.fonts(|f| f.layout_job(job)).size();
            rh = rh.max(size.y + pad * 2.0);
        }
        row_heights.push(rh);
    }
    let total_width = col_widths.iter().sum();
    TableMetrics {
        col_widths,
        row_heights,
        total_width,
    }
}

/// 测量整篇富文本文档（`base_font`/`max_width` 与 `scale` 使用同一套坐标）。
pub fn measure_doc(
    ctx: &Context,
    doc: &RichDoc,
    base_font: f32,
    max_width: Option<f32>,
    base_dir: Option<&Path>,
    scale: f32,
) -> egui::Vec2 {
    let mut w = 0.0f32;
    let mut h = 0.0f32;
    let mut first = true;
    for block in &doc.blocks {
        if !first {
            h += BLOCK_GAP * scale;
        }
        first = false;
        match block {
            RichBlock::Text {
                runs,
                bullet,
                number,
                indent,
            } => {
                let job = build_text_job(
                    ctx,
                    runs,
                    *bullet,
                    *number,
                    *indent,
                    base_font,
                    max_width,
                    Color32::BLACK,
                    scale,
                );
                let galley = ctx.fonts(|f| f.layout_job(job));
                w = w.max(galley.size().x);
                h += galley.size().y;
            }
            RichBlock::Image { src, width, height } => {
                let (iw, ih) = image_display_size(src, base_dir, *width, *height, max_width, scale);
                w = w.max(iw);
                h += ih;
            }
            RichBlock::Table { rows, .. } => {
                let metrics = table_metrics(ctx, rows, base_font, max_width, Color32::BLACK, scale);
                w = w.max(metrics.total_width);
                h += metrics.row_heights.iter().sum::<f32>();
            }
        }
    }
    if h > 0.0 {
        vec2(w, h)
    } else {
        egui::Vec2::ZERO
    }
}

/// 测量节点富文本内容的尺寸（布局阶段使用，1:1 世界坐标）。
pub fn measure_node(
    ctx: &Context,
    node: &Node,
    base_font: f32,
    max_width: Option<f32>,
    base_dir: Option<&Path>,
) -> egui::Vec2 {
    let Some(html) = node.rich_html.as_deref() else {
        return egui::Vec2::ZERO;
    };
    if html.trim().is_empty() {
        return egui::Vec2::ZERO;
    }
    let doc = parse_html(html);
    measure_doc(ctx, &doc, base_font, max_width, base_dir, 1.0)
}

/// 绘制富文本文档（`top_left` 为内容左上角，使用屏幕坐标）。
#[allow(clippy::too_many_arguments)]
pub fn paint_doc(
    ctx: &Context,
    painter: &Painter,
    doc: &RichDoc,
    top_left: Pos2,
    base_font: f32,
    max_width: Option<f32>,
    default_color: Color32,
    base_dir: Option<&Path>,
    scale: f32,
) {
    let mut y = top_left.y;
    let mut first = true;
    for block in &doc.blocks {
        if !first {
            y += BLOCK_GAP * scale;
        }
        first = false;
        match block {
            RichBlock::Text {
                runs,
                bullet,
                number,
                indent,
            } => {
                let job = build_text_job(
                    ctx,
                    runs,
                    *bullet,
                    *number,
                    *indent,
                    base_font,
                    max_width,
                    default_color,
                    scale,
                );
                let galley = ctx.fonts(|f| f.layout_job(job));
                let size = galley.size();
                painter.galley(pos2(top_left.x, y), galley, default_color);
                y += size.y;
            }
            RichBlock::Image { src, width, height } => {
                let (iw, ih) = image_display_size(src, base_dir, *width, *height, max_width, scale);
                let rect = Rect::from_min_size(pos2(top_left.x, y), vec2(iw, ih));
                // T30：按屏幕物理像素请求缩略图，避免把超大原图整张上传 GPU。
                let ppp = ctx.pixels_per_point().max(1.0);
                let desired_px = ((iw * ppp).ceil() as u32).clamp(32, 4096);
                if let Some(tex) = texture_for(ctx, src, base_dir, desired_px) {
                    painter.image(
                        tex.handle.id(),
                        rect,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    painter.rect_filled(rect, 4.0 * scale, Color32::from_gray(228));
                    painter.rect_stroke(
                        rect,
                        4.0 * scale,
                        Stroke::new((1.0 * scale).max(0.8), Color32::from_gray(140)),
                        StrokeKind::Inside,
                    );
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        crate::i18n::trc("图片无法加载"),
                        FontId::proportional((12.0 * scale).max(8.0)),
                        Color32::from_gray(90),
                    );
                }
                y += ih;
            }
            RichBlock::Table { rows, .. } => {
                let metrics = table_metrics(ctx, rows, base_font, max_width, default_color, scale);
                let total_w = metrics.total_width;
                let total_h: f32 = metrics.row_heights.iter().sum();
                let pad = TABLE_PAD * scale;
                // 先画网格线，再画单元格文字
                let line = Stroke::new((1.0 * scale).max(0.8), default_color.gamma_multiply(0.45));
                let mut x = top_left.x;
                painter.line_segment([pos2(x, y), pos2(x, y + total_h)], line);
                for cw in &metrics.col_widths {
                    x += *cw;
                    painter.line_segment([pos2(x, y), pos2(x, y + total_h)], line);
                }
                let mut ly = y;
                painter.line_segment([pos2(top_left.x, ly), pos2(top_left.x + total_w, ly)], line);
                for rh in &metrics.row_heights {
                    ly += *rh;
                    painter
                        .line_segment([pos2(top_left.x, ly), pos2(top_left.x + total_w, ly)], line);
                }
                let mut cy = y;
                for (ri, row) in rows.iter().enumerate() {
                    let mut cx = top_left.x;
                    for (ci, cell) in row.iter().enumerate() {
                        let Some(&col_w) = metrics.col_widths.get(ci) else {
                            break;
                        };
                        if !cell.is_empty() {
                            let wrap = (col_w - pad * 2.0).max(8.0 * scale);
                            let job = build_text_job(
                                ctx,
                                cell,
                                false,
                                None,
                                0,
                                base_font,
                                Some(wrap),
                                default_color,
                                scale,
                            );
                            let galley = ctx.fonts(|f| f.layout_job(job));
                            painter.galley(pos2(cx + pad, cy + pad), galley, default_color);
                        }
                        cx += col_w;
                    }
                    if let Some(rh) = metrics.row_heights.get(ri) {
                        cy += *rh;
                    }
                }
                y += total_h;
            }
        }
    }
}

/// 富文本中一张图片在屏幕上的矩形（用于「放大」命中检测与图片预览）。
#[derive(Clone, Debug)]
pub struct PaintedImage {
    pub rect: Rect,
    pub src: String,
}

/// 按与 [`paint_doc`] 相同的排版计算每张图片的矩形；坐标与 `top_left`/`scale` 同一套。
#[allow(clippy::too_many_arguments)]
pub fn layout_images(
    ctx: &Context,
    doc: &RichDoc,
    top_left: Pos2,
    base_font: f32,
    max_width: Option<f32>,
    base_dir: Option<&Path>,
    scale: f32,
) -> Vec<PaintedImage> {
    let mut out = Vec::new();
    let mut y = top_left.y;
    let mut first = true;
    for block in &doc.blocks {
        if !first {
            y += BLOCK_GAP * scale;
        }
        first = false;
        match block {
            RichBlock::Text {
                runs,
                bullet,
                number,
                indent,
            } => {
                let job = build_text_job(
                    ctx,
                    runs,
                    *bullet,
                    *number,
                    *indent,
                    base_font,
                    max_width,
                    Color32::BLACK,
                    scale,
                );
                let galley = ctx.fonts(|f| f.layout_job(job));
                y += galley.size().y;
            }
            RichBlock::Image { src, width, height } => {
                let (iw, ih) = image_display_size(src, base_dir, *width, *height, max_width, scale);
                out.push(PaintedImage {
                    rect: Rect::from_min_size(pos2(top_left.x, y), vec2(iw, ih)),
                    src: src.clone(),
                });
                y += ih;
            }
            RichBlock::Table { rows, .. } => {
                // 表格单元格目前不参与图片查看命中（单元格图片按占位文字显示），
                // 但仍按同一套表格排版推进纵向坐标，保证后续图片命中位置一致（T28）。
                let metrics = table_metrics(ctx, rows, base_font, max_width, Color32::BLACK, scale);
                y += metrics.row_heights.iter().sum::<f32>();
            }
        }
    }
    out
}

/// 返回屏幕点 `pos` 命中的图片地址。
pub fn image_at_point(images: &[PaintedImage], pos: Pos2) -> Option<&str> {
    images
        .iter()
        .find(|img| img.rect.contains(pos))
        .map(|img| img.src.as_str())
}

// ---------------------------------------------------------------------------
// SVG 导出
// ---------------------------------------------------------------------------

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn approx_char_width(ch: char, size: f32) -> f32 {
    if ch.is_ascii() {
        size * 0.56
    } else {
        size
    }
}

fn approx_width(text: &str, size: f32) -> f32 {
    text.chars().map(|c| approx_char_width(c, size)).sum()
}

/// 把一段文字切成可供 SVG 折行的单元：英文单词整体、中文单字、空格。
fn tokenize_svg(text: &str, style: &RichStyle, size: f32, out: &mut Vec<(String, RichStyle, f32)>) {
    let is_word = |c: char| {
        c.is_ascii_alphanumeric()
            || matches!(
                c,
                '_' | '-'
                    | '.'
                    | '/'
                    | ':'
                    | '@'
                    | '#'
                    | '+'
                    | '='
                    | '&'
                    | '%'
                    | '?'
                    | '!'
                    | ','
                    | ';'
                    | '\''
                    | '"'
                    | '('
                    | ')'
                    | '['
                    | ']'
            )
    };
    let mut word = String::new();
    for ch in text.chars() {
        if ch == ' ' {
            if !word.is_empty() {
                out.push((std::mem::take(&mut word), style.clone(), size));
            }
            out.push((" ".to_string(), style.clone(), size));
        } else if is_word(ch) {
            word.push(ch);
        } else {
            if !word.is_empty() {
                out.push((std::mem::take(&mut word), style.clone(), size));
            }
            out.push((ch.to_string(), style.clone(), size));
        }
    }
    if !word.is_empty() {
        out.push((word, style.clone(), size));
    }
}

/// T57：SVG/PDF 导出共用的富文本行模型（PDF 导出复用同一折行结果）。
pub(crate) struct SvgSeg {
    pub(crate) text: String,
    pub(crate) style: RichStyle,
    pub(crate) size: f32,
}

/// 一行已折行文字（`height` 为行高）。
pub(crate) struct SvgLine {
    pub(crate) segs: Vec<SvgSeg>,
    pub(crate) height: f32,
}

/// 导出用的富文本块（文字行、图片或表格）。
pub(crate) enum SvgBlock {
    Text(Vec<SvgLine>),
    Image {
        src: String,
        w: f32,
        h: f32,
    },
    Table {
        cells: Vec<Vec<Vec<SvgLine>>>,
        col_widths: Vec<f32>,
        row_heights: Vec<f32>,
    },
}

pub(crate) fn svg_text_blocks(
    runs: &[RichRun],
    bullet: bool,
    number: Option<usize>,
    indent: usize,
    base_font: f32,
    max_width: Option<f32>,
) -> Vec<SvgLine> {
    let limit = max_width.unwrap_or(f32::INFINITY);
    let mut lines: Vec<SvgLine> = Vec::new();
    let mut cur = SvgLine {
        segs: Vec::new(),
        height: base_font * 1.25,
    };
    let mut width = 0.0f32;
    let mut cur_max = base_font;

    // 先把所有文字拆成折行单元（中文按字、英文按词）
    let mut tokens: Vec<(String, RichStyle, f32)> = Vec::new();
    if bullet {
        tokens.push((
            list_prefix(true, number, indent),
            RichStyle::default(),
            base_font,
        ));
    }
    for run in runs {
        let size = run
            .style
            .size_px
            .unwrap_or(base_font * run.style.size_scale)
            .max(4.0);
        tokenize_svg(&run.text, &run.style, size, &mut tokens);
    }

    let push_seg = |cur: &mut SvgLine, text: &str, style: &RichStyle, size: f32| {
        if let Some(last) = cur.segs.last_mut() {
            if last.style == *style && (last.size - size).abs() < 0.01 {
                last.text.push_str(text);
                return;
            }
        }
        cur.segs.push(SvgSeg {
            text: text.to_string(),
            style: style.clone(),
            size,
        });
    };

    let flush_line = |lines: &mut Vec<SvgLine>, cur: &mut SvgLine, cur_max: &mut f32| {
        if cur.segs.is_empty() {
            return;
        }
        cur.height = *cur_max * 1.25;
        lines.push(std::mem::replace(
            cur,
            SvgLine {
                segs: Vec::new(),
                height: base_font * 1.25,
            },
        ));
        *cur_max = base_font;
    };

    for (tok, style, size) in tokens {
        let tw = approx_width(&tok, size);
        let is_space = tok.chars().all(char::is_whitespace);
        if is_space {
            if cur.segs.is_empty() {
                // 行首空格忽略
                continue;
            }
            if width + tw > limit {
                flush_line(&mut lines, &mut cur, &mut cur_max);
                width = 0.0;
                continue;
            }
            push_seg(&mut cur, &tok, &style, size);
            width += tw;
            cur_max = cur_max.max(size);
            continue;
        }
        if !cur.segs.is_empty() && width + tw > limit {
            flush_line(&mut lines, &mut cur, &mut cur_max);
            width = 0.0;
        }
        if tw > limit {
            // 单个词本身就超宽：按字符拆开
            for ch in tok.chars() {
                let cw = approx_char_width(ch, size);
                if !cur.segs.is_empty() && width + cw > limit {
                    flush_line(&mut lines, &mut cur, &mut cur_max);
                    width = 0.0;
                }
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                push_seg(&mut cur, s, &style, size);
                width += cw;
                cur_max = cur_max.max(size);
            }
        } else {
            push_seg(&mut cur, &tok, &style, size);
            width += tw;
            cur_max = cur_max.max(size);
        }
    }
    if !cur.segs.is_empty() || lines.is_empty() {
        cur.height = cur_max * 1.25;
        lines.push(cur);
    }
    lines
}

/// 单个 SVG 单元格/段落的近似宽度（用于表格列宽）。
fn svg_runs_width(runs: &[RichRun], base_font: f32) -> f32 {
    let mut w = 0.0f32;
    for run in runs {
        let size = run
            .style
            .size_px
            .unwrap_or(base_font * run.style.size_scale)
            .max(4.0);
        w += approx_width(&run.text, size);
    }
    w
}

/// 生成表格在 SVG 中的单元格折行、列宽与行高（T28）。
pub(crate) fn svg_table_layout(
    rows: &[Vec<Vec<RichRun>>],
    base_font: f32,
    max_width: Option<f32>,
) -> (Vec<Vec<Vec<SvgLine>>>, Vec<f32>, Vec<f32>) {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let pad = 5.0f32;
    let mut col_widths: Vec<f32> = vec![0.0; cols];
    for row in rows {
        for (ci, cell) in row.iter().enumerate() {
            col_widths[ci] = col_widths[ci].max(svg_runs_width(cell, base_font) + pad * 2.0);
        }
    }
    for w in &mut col_widths {
        *w = w.max(24.0);
    }
    let total: f32 = col_widths.iter().sum();
    if let Some(avail) = max_width.filter(|a| a.is_finite() && *a > 0.0) {
        if total > avail && total > 0.0 {
            let factor = avail / total;
            for w in &mut col_widths {
                *w = (*w * factor).max(12.0);
            }
        }
    }
    let mut cells = Vec::with_capacity(rows.len());
    let mut row_heights = Vec::with_capacity(rows.len());
    for row in rows {
        let mut svg_row = Vec::with_capacity(cols);
        let mut rh = base_font * 1.25 + pad * 2.0;
        for (ci, cw) in col_widths.iter().enumerate().take(cols) {
            let cell = row.get(ci).map(Vec::as_slice).unwrap_or(&[]);
            let wrap = (*cw - pad * 2.0).max(8.0);
            let lines = svg_text_blocks(cell, false, None, 0, base_font, Some(wrap));
            let h: f32 = lines.iter().map(|l| l.height).sum();
            rh = rh.max(h + pad * 2.0);
            svg_row.push(lines);
        }
        cells.push(svg_row);
        row_heights.push(rh);
    }
    (cells, col_widths, row_heights)
}

/// 把已折行的富文本片段写成 SVG `<text>` 行，返回结束 y 坐标。
fn push_svg_lines(
    out: &mut String,
    lines: &[SvgLine],
    x: f32,
    y_start: f32,
    default_color: Color32,
) -> f32 {
    let mut y = y_start;
    for line in lines {
        let baseline = y + line.height * 0.8;
        out.push_str(&format!(
            "<text x=\"{x:.1}\" y=\"{baseline:.1}\" xml:space=\"preserve\" font-family=\"DengXian, Microsoft YaHei, SimHei, Segoe UI, sans-serif\">"
        ));
        for seg in &line.segs {
            let style = &seg.style;
            let color = style.color.unwrap_or(default_color);
            let mut attrs = format!(
                "font-size=\"{:.1}\" fill=\"{}\"",
                seg.size,
                theme::to_hex(color)
            );
            if style.bold {
                attrs.push_str(" font-weight=\"bold\"");
            }
            if style.italic {
                attrs.push_str(" font-style=\"italic\"");
            }
            if let Some(family) = style.family.as_deref() {
                attrs.push_str(&format!(" font-family=\"{}\"", escape_xml(family)));
            }
            let mut decos: Vec<&str> = Vec::new();
            if style.underline || style.link.is_some() {
                decos.push("underline");
            }
            if style.strike {
                decos.push("line-through");
            }
            if !decos.is_empty() {
                attrs.push_str(&format!(" text-decoration=\"{}\"", decos.join(" ")));
            }
            out.push_str(&format!(
                "<tspan {}>{}</tspan>",
                attrs,
                escape_xml(&seg.text)
            ));
        }
        out.push_str("</text>\n");
        y += line.height;
    }
    y
}

/// 生成富文本的 SVG 片段（从 `(x, center_y)` 纵向居中绘制）。
pub fn to_svg_doc(
    doc: &RichDoc,
    x: f32,
    center_y: f32,
    base_font: f32,
    max_width: Option<f32>,
    default_color: Color32,
    base_dir: Option<&Path>,
) -> String {
    let mut blocks: Vec<SvgBlock> = Vec::new();
    for block in &doc.blocks {
        match block {
            RichBlock::Text {
                runs,
                bullet,
                number,
                indent,
            } => {
                let lines = svg_text_blocks(runs, *bullet, *number, *indent, base_font, max_width);
                blocks.push(SvgBlock::Text(lines));
            }
            RichBlock::Image { src, width, height } => {
                let (w, h) = image_display_size(src, base_dir, *width, *height, max_width, 1.0);
                blocks.push(SvgBlock::Image {
                    src: src.clone(),
                    w,
                    h,
                });
            }
            RichBlock::Table { rows, .. } => {
                let (cells, col_widths, row_heights) = svg_table_layout(rows, base_font, max_width);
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
    let mut y = center_y - total / 2.0;
    let mut out = String::new();
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            y += BLOCK_GAP;
        }
        match block {
            SvgBlock::Text(lines) => {
                y = push_svg_lines(&mut out, lines, x, y, default_color);
            }
            SvgBlock::Image { src, w, h } => {
                let lower = src.trim().to_ascii_lowercase();
                let href = if lower.starts_with("http://") || lower.starts_with("https://") {
                    Some(src.clone())
                } else {
                    image_data_uri(src, base_dir)
                };
                if let Some(href) = href {
                    out.push_str(&format!(
                        "<image x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" preserveAspectRatio=\"xMinYMin meet\" href=\"{}\"/>\n",
                        escape_xml(&href)
                    ));
                } else {
                    out.push_str(&format!(
                        "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"4\" fill=\"#e5e7eb\" stroke=\"#94a3b8\"/>\n"
                    ));
                    out.push_str(&crate::ui_fmt!(
                        "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12\" fill=\"#475569\" text-anchor=\"middle\">图片无法加载</text>\n",
                        x + w / 2.0,
                        y + h / 2.0 + 4.0
                    ));
                }
                y += h;
            }
            SvgBlock::Table {
                cells,
                col_widths,
                row_heights,
            } => {
                let total_h: f32 = row_heights.iter().sum();
                let total_w: f32 = col_widths.iter().sum();
                // 网格线
                let mut gx = x;
                out.push_str(&format!(
                    "<line x1=\"{gx:.1}\" y1=\"{y:.1}\" x2=\"{gx:.1}\" y2=\"{:.1}\" stroke=\"#94a3b8\" stroke-width=\"0.8\"/>\n",
                    y + total_h
                ));
                for cw in col_widths {
                    gx += cw;
                    out.push_str(&format!(
                        "<line x1=\"{gx:.1}\" y1=\"{y:.1}\" x2=\"{gx:.1}\" y2=\"{:.1}\" stroke=\"#94a3b8\" stroke-width=\"0.8\"/>\n",
                        y + total_h
                    ));
                }
                let mut gy = y;
                out.push_str(&format!(
                    "<line x1=\"{x:.1}\" y1=\"{gy:.1}\" x2=\"{:.1}\" y2=\"{gy:.1}\" stroke=\"#94a3b8\" stroke-width=\"0.8\"/>\n",
                    x + total_w
                ));
                for rh in row_heights {
                    gy += rh;
                    out.push_str(&format!(
                        "<line x1=\"{x:.1}\" y1=\"{gy:.1}\" x2=\"{:.1}\" y2=\"{gy:.1}\" stroke=\"#94a3b8\" stroke-width=\"0.8\"/>\n",
                        x + total_w
                    ));
                }
                let mut cy = y;
                for (ri, row) in cells.iter().enumerate() {
                    let mut cx = x;
                    for (ci, cell_lines) in row.iter().enumerate() {
                        let cw = col_widths.get(ci).copied().unwrap_or(0.0);
                        push_svg_lines(&mut out, cell_lines, cx + 5.0, cy + 5.0, default_color);
                        cx += cw;
                    }
                    cy += row_heights.get(ri).copied().unwrap_or(0.0);
                }
                y += total_h;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 解析富文本样式与块() {
        let doc = parse_html(
            r##"<html><body><p><b>粗体</b><i>斜体</i><font color="#ff0000">红色</font></p><br/><img src="a.png" width="100"/><ul><li>条目一</li><li>条目二</li></ul></body></html>"##,
        );
        assert_eq!(doc.blocks.len(), 4);
        let RichBlock::Text { runs, .. } = &doc.blocks[0] else {
            panic!("第一块应为文本");
        };
        assert_eq!(runs[0].text, "粗体");
        assert!(runs[0].style.bold);
        assert!(runs[1].style.italic);
        assert_eq!(runs[2].style.color, Some(Color32::from_rgb(255, 0, 0)));
        let RichBlock::Image { src, width, .. } = &doc.blocks[1] else {
            panic!("第二块应为图片");
        };
        assert_eq!(src, "a.png");
        assert_eq!(*width, Some(100.0));
        let RichBlock::Text { runs, bullet, .. } = &doc.blocks[2] else {
            panic!("第三块应为列表项");
        };
        assert!(*bullet);
        assert_eq!(runs[0].text, "条目一");

        // span 样式、链接与标题
        let doc = parse_html(
            r##"<span style="color:#00ff00;font-weight:bold;font-style:italic;text-decoration:underline">样式</span><a href="https://example.com">链接</a><h2>标题</h2>"##,
        );
        let RichBlock::Text { runs, .. } = &doc.blocks[0] else {
            panic!("应为文本块");
        };
        assert_eq!(runs[0].style.color, Some(Color32::from_rgb(0, 255, 0)));
        assert!(runs[0].style.bold);
        assert!(runs[0].style.italic);
        assert!(runs[0].style.underline);
        assert_eq!(runs[1].style.link.as_deref(), Some("https://example.com"));
        let RichBlock::Text { runs, .. } = &doc.blocks[1] else {
            panic!("标题应为独立文本块");
        };
        assert!(runs[0].style.bold);
        assert!((runs[0].style.size_scale - 1.45).abs() < 0.01);
    }

    #[test]
    fn 跳过样式头并处理实体() {
        let html = r#"<html><head><style>p { color: red; }</style></head><body><p>第一行 &amp; &lt;标签&gt; &#65;&#x42;</p><p>第二行</p></body></html>"#;
        assert_eq!(html_to_plain(html), "第一行 & <标签> AB\n第二行");
    }

    #[test]
    fn 纯文本与格式判断() {
        let rich = parse_html(r#"<b>加粗</b>普通"#);
        assert!(has_formatting(&rich));
        assert_eq!(
            html_to_plain(r#"<b>加粗</b>普通<br/>第二行"#),
            "加粗普通\n第二行"
        );
        let plain = parse_html("只有普通文字");
        assert!(!has_formatting(&plain));
        assert_eq!(html_to_plain("只有普通文字"), "只有普通文字");
        assert_eq!(
            body_inner(r#"<html><head><style>x</style></head><body><p>内容</p></body></html>"#),
            "<p>内容</p>"
        );
        assert_eq!(markup_from_plain("a<b>\n第二行"), "a&lt;b&gt;<br/>第二行");
    }

    #[test]
    fn 选区包裹与插入图片() {
        let (out, s, e) = insert_markup("你好世界", 0, 2, "<b>", "</b>");
        assert_eq!(out, "<b>你好</b>世界");
        assert_eq!((s, e), (3, 5));
        let (out, s, e) = insert_markup("abc", 1, 1, "<i>", "</i>");
        assert_eq!(out, "a<i></i>bc");
        assert_eq!((s, e), (4, 4));
        let (out, _, _) = insert_markup("abc", 1, 2, "<i>", "</i>");
        assert_eq!(out, "a<i>b</i>c");
        let (out, _, _) = replace_selection("abc", 1, 2, "<img src=\"x.png\"/>");
        assert_eq!(out, "a<img src=\"x.png\"/>c");
        let (out, pos, _) = replace_selection("abc", 1, 1, "<img src=\"x.png\"/>");
        assert_eq!(out, "a<img src=\"x.png\"/>bc");
        assert_eq!(pos, 1 + "<img src=\"x.png\"/>".chars().count());
        assert_eq!(image_markup("a\"b.png"), "<img src=\"a&quot;b.png\"/>");
    }

    #[test]
    fn data_uri_解码() {
        let (bytes, mime) = decode_data_uri("data:image/png;base64,aGVsbG8=").unwrap();
        assert_eq!(bytes, b"hello");
        assert_eq!(mime, "image/png");
        let (bytes, mime) = decode_data_uri("data:text/plain;charset=utf-8,hello%20world").unwrap();
        assert_eq!(bytes, b"hello world");
        assert_eq!(mime, "text/plain");
    }

    #[test]
    fn 图片加载与缩放() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("rich-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pic.png");
        let img = image::RgbaImage::from_pixel(20, 10, image::Rgba([255, 0, 0, 255]));
        img.save(&path).unwrap();
        let (w, h) = image_display_size("pic.png", Some(&dir), None, None, Some(280.0), 1.0);
        assert!((w - 20.0).abs() < 0.1);
        assert!((h - 10.0).abs() < 0.1);
        // 超过最大宽度时等比缩小
        let (w, h) = image_display_size("pic.png", Some(&dir), None, None, Some(10.0), 1.0);
        assert!((w - 10.0).abs() < 0.1);
        assert!((h - 5.0).abs() < 0.1);
        // 找不到的图片返回占位尺寸
        let (w, h) = image_display_size("nope.png", Some(&dir), None, None, Some(280.0), 1.0);
        assert!(w > 0.0 && h > 0.0);
        assert!(image_data_uri("pic.png", Some(&dir))
            .unwrap()
            .starts_with("data:image/png;base64,"));
        // SVG 内嵌图片
        let doc = parse_html(r#"<img src="pic.png" width="20"/>"#);
        let svg = to_svg_doc(
            &doc,
            0.0,
            50.0,
            14.0,
            Some(280.0),
            Color32::BLACK,
            Some(&dir),
        );
        assert!(svg.contains("<image"));
        assert!(svg.contains("data:image/png;base64,"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 双宽高属性保持原始宽高比() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("rich-aspect-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wide.png");
        let img = image::RgbaImage::from_pixel(200, 100, image::Rgba([0, 128, 255, 255]));
        img.save(&path).unwrap();
        // 只给宽度：高度按比例
        let (w, h) = image_display_size("wide.png", Some(&dir), Some(100.0), None, None, 1.0);
        assert!((w - 100.0).abs() < 0.1 && (h - 50.0).abs() < 0.1);
        // 同时给宽高：视为适配框，不拉伸变形
        let (w, h) =
            image_display_size("wide.png", Some(&dir), Some(100.0), Some(100.0), None, 1.0);
        assert!((w - 100.0).abs() < 0.1 && (h - 50.0).abs() < 0.1);
        let (w, h) =
            image_display_size("wide.png", Some(&dir), Some(300.0), Some(100.0), None, 1.0);
        assert!((w - 200.0).abs() < 0.1 && (h - 100.0).abs() < 0.1);
        // 超出可用宽度时仍等比缩小
        let (w, h) = image_display_size(
            "wide.png",
            Some(&dir),
            Some(400.0),
            Some(400.0),
            Some(80.0),
            1.0,
        );
        assert!((w - 80.0).abs() < 0.1 && (h - 40.0).abs() < 0.1);
        // 带尺寸标记写回再解析保持尺寸一致
        let markup = image_markup_sized("wide.png", Some(200), Some(100));
        assert_eq!(markup, r#"<img src="wide.png" width="200" height="100"/>"#);
        let doc = parse_html(&markup);
        let RichBlock::Image { width, height, .. } = &doc.blocks[0] else {
            panic!("应为图片块");
        };
        assert_eq!((*width, *height), (Some(200.0), Some(100.0)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 缩略图按档位缩放并命中缓存() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("rich-thumb-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big.png");
        let img = image::RgbaImage::from_pixel(400, 200, image::Rgba([1, 2, 3, 255]));
        img.save(&path).unwrap();
        let (key1, t1) = thumbnail_for("big.png", Some(&dir), 100).unwrap();
        // 100 像素归入 128 档位
        assert_eq!(t1.width, 128);
        assert_eq!(t1.height, 64);
        let (key2, t2) = thumbnail_for("big.png", Some(&dir), 128).unwrap();
        assert_eq!(key1, key2);
        assert!(Arc::ptr_eq(&t1, &t2), "同档位缩略图应命中缓存");
        // 更大档位重新生成缩略图，但不放大到超过原图
        let (key3, t3) = thumbnail_for("big.png", Some(&dir), 256).unwrap();
        assert_ne!(key1, key3);
        assert_eq!((t3.width, t3.height), (256, 128));
        let (_, t4) = thumbnail_for("big.png", Some(&dir), 4096).unwrap();
        assert_eq!((t4.width, t4.height), (400, 200));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 图片布局命中与题图宽高一致() {
        let ctx = Context::default();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("rich-layout-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbaImage::from_pixel(100, 100, image::Rgba([0, 0, 0, 255]));
        img.save(dir.join("a.png")).unwrap();
        let doc = parse_html(
            r#"<html><body><img src="a.png" width="50" height="50"/><img src="missing.png"/></body></html>"#,
        );
        let images = layout_images(&ctx, &doc, pos2(10.0, 20.0), 14.0, None, Some(&dir), 1.0);
        assert_eq!(images.len(), 2);
        assert!((images[0].rect.width() - 50.0).abs() < 0.1);
        assert!((images[0].rect.height() - 50.0).abs() < 0.1);
        assert_eq!(images[1].src, "missing.png");
        assert_eq!(
            image_at_point(&images, pos2(20.0, 30.0)),
            Some("a.png"),
            "图片区域应命中放大入口"
        );
        assert_eq!(image_at_point(&images, pos2(5.0, 5.0)), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn svg_按词折行() {
        let runs = vec![RichRun {
            text: "FreeMind richcontent TYPE".to_string(),
            style: RichStyle::default(),
        }];
        let lines = svg_text_blocks(&runs, false, None, 0, 14.0, Some(110.0));
        let texts: Vec<String> = lines
            .iter()
            .map(|l| {
                l.segs
                    .iter()
                    .map(|s| s.text.as_str())
                    .collect::<String>()
                    .trim()
                    .to_string()
            })
            .collect();
        assert_eq!(texts, vec!["FreeMind", "richcontent", "TYPE"]);
    }

    #[test]
    fn svg_富文本基本结构() {
        let doc = parse_html(r#"<b>粗体</b>普通<br/>第二行"#);
        let svg = to_svg_doc(&doc, 10.0, 50.0, 14.0, Some(280.0), Color32::BLACK, None);
        assert!(svg.contains("<tspan"));
        assert!(svg.contains("font-weight=\"bold\""));
        assert!(svg.contains("第二行"));
    }

    #[test]
    fn 重建富文本保留head与body属性() {
        let original = r##"<html lang="zh"><head><style>p { color: red; }</style></head><body class="x" bgcolor="#fff"><p>旧</p></body></html>"##;
        let out = rebuild_html(Some(original), "<p><b>新</b></p>");
        assert!(out.contains("<head><style>p { color: red; }</style></head>"));
        assert!(out.contains("<body class=\"x\" bgcolor=\"#fff\">"));
        assert!(out.contains("<p><b>新</b></p>"));
        assert!(!out.contains("旧"));
        assert!(out.ends_with("</body></html>"));
        assert_eq!(
            rebuild_html(None, "<p>x</p>"),
            "<html><head></head><body><p>x</p></body></html>"
        );
        // 缺少 </body> 时也能重建
        let out = rebuild_html(Some("<html><body class=\"x\"><p>旧"), "<p>新</p>");
        assert!(out.contains("<body class=\"x\">"));
        assert!(out.ends_with("</body></html>"));
    }

    #[test]
    fn 备注格式检测与段落生成() {
        assert!(!html_body_has_formatting(
            "<html><head><style>x</style></head><body><p>第一行</p><p></p><p>第二行</p></body></html>"
        ));
        assert!(html_body_has_formatting(
            "<html><body><ul><li>项</li></ul></body></html>"
        ));
        assert!(html_body_has_formatting(
            "<html><body><p style=\"color:red\">红</p></body></html>"
        ));
        assert!(html_body_has_formatting(
            "<html><body><table><tr><td>x</td></tr></table></body></html>"
        ));
        assert!(html_body_has_formatting(
            "<html><body><img src=\"a.png\"/></body></html>"
        ));
        assert!(!html_body_has_formatting(
            "<html><body><p>1 &lt; 2</p></body></html>"
        ));
        assert_eq!(
            plain_to_note_body("第一段\n\n第二段"),
            "<p>第一段</p><p></p><p>第二段</p>"
        );
    }

    #[test]
    fn t27_局部字体有序列表与链接解析() {
        let doc = parse_html(
            r##"<font face="SimSun">宋体</font><span style="font-family:'KaiTi', serif">楷体</span><ol><li>第一</li><li value="5">第五</li><li>第六</li></ol><ul><li>项目</li></ul>"##,
        );
        let RichBlock::Text { runs, .. } = &doc.blocks[0] else {
            panic!("字体片段应为文本块");
        };
        assert_eq!(runs[0].style.family.as_deref(), Some("SimSun"));
        assert_eq!(runs[1].style.family.as_deref(), Some("KaiTi"));
        let RichBlock::Text {
            runs,
            bullet,
            number,
            indent,
        } = &doc.blocks[1]
        else {
            panic!("应为有序列表项");
        };
        assert!(*bullet);
        assert_eq!(*number, Some(1));
        assert_eq!(*indent, 0);
        assert_eq!(runs[0].text, "第一");
        let RichBlock::Text { number, .. } = &doc.blocks[2] else {
            panic!("应为第二个列表项");
        };
        assert_eq!(*number, Some(5));
        let RichBlock::Text { number, .. } = &doc.blocks[3] else {
            panic!("应为第三个列表项");
        };
        assert_eq!(*number, Some(6));
        let RichBlock::Text {
            runs,
            bullet,
            number,
            ..
        } = &doc.blocks[4]
        else {
            panic!("应为无序列表项");
        };
        assert!(*bullet);
        assert_eq!(*number, None);
        assert_eq!(runs[0].text, "项目");
        let plain = html_to_plain(r##"<ol><li>第一</li><li>第二</li></ol><ul><li>项目</li></ul>"##);
        assert_eq!(plain, "1. 第一\n2. 第二\n• 项目");
        assert!(has_formatting(&parse_html("<ol><li>甲</li></ol>")));
    }

    #[test]
    fn t27_链接与列表编辑助手转义属性() {
        let (out, ns, ne) = insert_link("点击这里", 0, 2, "https://example.com/?a=1&b=\"x\"");
        assert_eq!(
            out,
            "<a href=\"https://example.com/?a=1&amp;b=&quot;x&quot;\">点击</a>这里"
        );
        let selected: String = out.chars().skip(ns).take(ne - ns).collect();
        assert_eq!(selected, "点击");

        let (out, ns, ne) = insert_link("abc", 1, 1, "https://e.com");
        assert_eq!(out, "a<a href=\"https://e.com\">链接文字</a>bc");
        let selected: String = out.chars().skip(ns).take(ne - ns).collect();
        assert_eq!(selected, "链接文字");

        let (out, _, pos) = insert_list("第一行\n第二行", 0, 7, true);
        assert_eq!(out, "<ol><li>第一行</li><li>第二行</li></ol>");
        assert_eq!(pos, out.chars().count());
        let (out, _, _) = insert_list("abc", 1, 1, false);
        assert_eq!(out, "a<ul><li>列表项</li></ul>bc");
        // 选区中的空行被忽略，仍生成合法列表
        let (out, _, _) = insert_list("甲\n\n乙", 0, 4, false);
        assert_eq!(out, "<ul><li>甲</li><li>乙</li></ul>");
    }

    #[test]
    fn t28_表格解析与复杂表格识别() {
        let html = "<table><tr><td>A</td><td><b>B</b></td></tr><tr><td>C</td></tr></table>";
        let doc = parse_html(html);
        assert_eq!(doc.blocks.len(), 1);
        let RichBlock::Table { rows, complex } = &doc.blocks[0] else {
            panic!("应为表格块");
        };
        assert!(!*complex);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].len(), 2);
        assert_eq!(rows[1].len(), 1);
        assert_eq!(rows[0][0][0].text, "A");
        assert!(rows[0][1][0].style.bold);
        assert_eq!(rows[0][1][0].text, "B");
        assert_eq!(html_to_plain(html), "A | B\nC");
        assert!(has_formatting(&doc));
        assert!(!html_has_complex_table(html));

        assert!(html_has_complex_table(
            "<table><tr><td colspan=\"2\">合并</td></tr></table>"
        ));
        assert!(html_has_complex_table(
            "<table><tr><td rowspan=\"2\">合并</td></tr></table>"
        ));
        assert!(html_has_complex_table(
            "<table><tr><td><table><tr><td>嵌套</td></tr></table></td></tr></table>"
        ));
        assert!(html_has_complex_table(
            "<table><tbody><tr><td>分组</td></tr></tbody></table>"
        ));
        assert!(html_has_complex_table(
            "<table><tr><td><img src=\"a.png\"/></td></tr></table>"
        ));
    }

    #[test]
    fn t28_表格测量与svg含网格() {
        let ctx = Context::default();
        // egui 字体在首次 run 后才可用
        let _ = ctx.run(Default::default(), |_| {});
        let doc = parse_html(
            "<table><tr><td>甲</td><td>乙</td></tr><tr><td>丙</td><td>丁</td></tr></table>",
        );
        let size = measure_doc(&ctx, &doc, 14.0, Some(200.0), None, 1.0);
        assert!(size.x > 0.0 && size.y > 0.0);
        assert!(size.x <= 200.5, "表格宽度应适配最大宽度：{size:?}");
        let svg = to_svg_doc(&doc, 0.0, 50.0, 14.0, Some(200.0), Color32::BLACK, None);
        assert!(svg.contains("<line"));
        for ch in ["甲", "乙", "丙", "丁"] {
            assert!(svg.contains(ch), "SVG 缺少单元格文字 {ch}");
        }
        // 有序列表在 SVG 中带序号
        let list = parse_html("<ol><li>第一</li></ol>");
        let svg = to_svg_doc(&list, 0.0, 20.0, 14.0, Some(200.0), Color32::BLACK, None);
        assert!(svg.contains("1. 第一"));
    }

    #[test]
    fn t27_未知片段检测() {
        assert!(has_unknown_markup("<custom data-x=\"1\">片段</custom>"));
        assert!(has_unknown_markup("<!-- 注释 --><p>x</p>"));
        assert!(has_unknown_markup("<p>x</p><svg width=\"1\"></svg>"));
        assert!(!has_unknown_markup(
            "<p><b>粗</b><font face=\"SimSun\">宋</font></p><table><tr><td>x</td></tr></table>"
        ));
        assert!(!has_unknown_markup("普通文字"));
    }

    #[test]
    fn t27_局部字体与字号进入字体id供后续缓存区分() {
        let ctx = Context::default();
        let _ = ctx.run(Default::default(), |_| {});
        let mono = RichStyle {
            family: Some("Consolas".into()),
            ..Default::default()
        };
        let serif = RichStyle {
            family: Some("SimSun".into()),
            ..Default::default()
        };
        let bold = RichStyle {
            bold: true,
            ..Default::default()
        };
        let f_mono = run_font(&ctx, &mono, 14.0);
        let f_serif = run_font(&ctx, &serif, 14.0);
        let f_big = run_font(&ctx, &serif, 18.0);
        let f_bold = run_font(&ctx, &bold, 14.0);
        // 等宽族与比例族必须区分；未注册 SimSun 命名族的上下文回退比例字体。
        assert_eq!(f_mono.family, egui::FontFamily::Monospace);
        assert_eq!(f_serif.family, egui::FontFamily::Proportional);
        assert_ne!(f_mono.family, f_serif.family);
        // 字号与字体族都在 FontId 中，后续文字测量缓存可按两者一起区分。
        assert_eq!(f_serif.size, 14.0);
        assert_eq!(f_big.size, 18.0);
        assert_ne!(f_serif.size, f_big.size);
        assert_eq!(f_bold.size, 14.0);
        assert_eq!(f_bold.family, egui::FontFamily::Proportional);
    }

    #[test]
    fn t30_表格之后的图片命中区域保持正确() {
        let ctx = Context::default();
        let _ = ctx.run(Default::default(), |_| {});
        let doc = parse_html(
            "<table><tr><td>格甲</td><td>格乙</td></tr></table><img src=\"a.png\" width=\"10\" height=\"10\"/>",
        );
        let images = layout_images(&ctx, &doc, pos2(0.0, 0.0), 14.0, Some(300.0), None, 1.0);
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].src, "a.png");
        // 缺图占位按原始宽高比适配宽高属性框：宽 10，高按比例缩放。
        assert!((images[0].rect.width() - 10.0).abs() < 1e-3);
        assert!(images[0].rect.height() > 0.0);
        // 图片排在表格之后：其顶部应大于 0，命中点也应落在图片内
        assert!(images[0].rect.min.y > 0.0);
        let center = images[0].rect.center();
        assert_eq!(image_at_point(&images, center), Some("a.png"));
        assert!(!images[0].rect.contains(pos2(0.0, 0.0)));
    }

    #[test]
    fn data_uri非ascii与含百分号中文路径不panic且图片缓存有界淘汰() {
        // 1. decode_data_uri 接收非 ASCII 字符串不得按非字符边界切片 panic。
        assert!(decode_data_uri("中文测试.png").is_err());
        assert!(decode_data_uri("图%测试").is_err());
        // 2. 含 `%中文` 的图片路径解析不 panic。
        assert!(load_image("100%测试.png", Some(Path::new("."))).is_err());
        // 3. BoundedImageCache 超条目上限时淘汰最旧项并保持字节记账一致。
        let mut cache = BoundedImageCache::new();
        let make_img = |n: usize| {
            Arc::new(LoadedImage {
                width: 1,
                height: 1,
                rgba: vec![0u8; n],
                original: vec![1u8; n],
                mime: "image/png".to_string(),
            })
        };
        for i in 0..(IMAGE_CACHE_MAX_ENTRIES + 5) {
            cache.insert(format!("k{i}"), Ok(make_img(8)));
        }
        assert_eq!(cache.entries.len(), IMAGE_CACHE_MAX_ENTRIES);
        assert_eq!(cache.total_bytes, IMAGE_CACHE_MAX_ENTRIES * 16);
        assert!(cache.get("k0").is_none(), "最旧条目应已被淘汰");
        assert!(
            cache
                .get(&format!("k{}", IMAGE_CACHE_MAX_ENTRIES + 4))
                .is_some(),
            "最新条目应仍在缓存中"
        );
        // 4. 命中一次后返回同一 Arc（避免重复解码/读盘）。
        let mut png_bytes = Vec::new();
        image::DynamicImage::new_rgba8(1, 1)
            .write_to(
                &mut std::io::Cursor::new(&mut png_bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        let tiny_png = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&png_bytes)
        );
        let (k1, img1) = load_image(&tiny_png, None).unwrap();
        let (k2, img2) = load_image(&tiny_png, None).unwrap();
        assert_eq!(k1, k2);
        assert!(Arc::ptr_eq(&img1, &img2));
    }
}
