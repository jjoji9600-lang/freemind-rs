//! T58 离线 HTML 导出。
//!
//! 生成单个自包含 HTML 文件：
//! - 侧栏是由 Rust 直接渲染的静态大纲，不依赖 JavaScript 也能阅读全部内容；
//! - 主区域是由内联 JavaScript 根据内嵌 JSON 数据绘制的交互导图，支持离线查找、
//!   缩放/平移、折叠/展开节点和查看备注；
//! - CSS、JavaScript 与导图数据全部内联，不引用任何外部资源，也不发起网络请求；
//! - 节点标题、备注、链接等用户内容一律按纯文本写入：静态大纲使用 HTML 文本转义，
//!   内嵌数据使用转义后的 JSON（`<`/`>`/`&`/U+2028/U+2029 均转为 `\uXXXX`），
//!   交互视图只用 `textContent` 写文字，因此地图内容中的脚本或 HTML 不会被执行。
//!
//! 富文本节点（`richcontent TYPE="NODE"`）和富文本备注在这里只导出纯文本回退
//! （`Node::text` / `Node::note`），不内嵌图片，也不访问远程图片地址。

use crate::model::{MindMap, Node};

/// 生成单文件离线 HTML（完整文档，含静态大纲与交互导图）。
pub fn to_offline_html(map: &MindMap) -> String {
    let title = display_title(&map.root.text);
    let mut outline = String::new();
    write_outline(&mut outline, &map.root);
    let data = format!(
        "{{\"title\":{},\"version\":{},\"root\":{}}}",
        json_string(&map.root.text),
        json_string(&map.version),
        node_json(&map.root)
    );

    let mut html = String::with_capacity(
        HTML_STYLE.len() + HTML_SCRIPT.len() + outline.len() + data.len() + 8192,
    );
    html.push_str("<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n");
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    // 内容安全策略：禁止任何外部请求与表单提交，只允许内联样式/脚本和 data: 图片。
    html.push_str(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'\">\n",
    );
    html.push_str("<meta name=\"referrer\" content=\"no-referrer\">\n");
    html.push_str("<meta name=\"generator\" content=\"freemind-rs 离线 HTML 导出\">\n");
    html.push_str("<title>");
    html.push_str(&esc_html(title));
    html.push_str(" - 离线导图</title>\n<style>\n");
    html.push_str(HTML_STYLE);
    html.push_str("\n</style>\n</head>\n<body>\n");
    html.push_str(
        r#"<header class="topbar">
  <div class="brand"><span class="dot"></span><h1 id="doc-title">"#,
    );
    html.push_str(&esc_html(title));
    html.push_str(
        r#"</h1></div>
  <div class="tools" role="toolbar" aria-label="导图工具">
    <label class="search-wrap"><span class="sr-only">查找节点</span><input id="search" type="search" placeholder="查找节点或备注" autocomplete="off" spellcheck="false"></label>
    <span id="match-count" class="count" aria-live="polite">0 个匹配</span>
    <button id="prev-match" type="button" title="上一个匹配（Shift+Enter）">上一个</button>
    <button id="next-match" type="button" title="下一个匹配（Enter）">下一个</button>
    <span class="sep" aria-hidden="true"></span>
    <button id="zoom-out" type="button" title="缩小">−</button>
    <button id="zoom-reset" type="button" title="重置为 100%">100%</button>
    <button id="zoom-in" type="button" title="放大">+</button>
    <button id="zoom-fit" type="button" title="适应窗口">适应窗口</button>
    <span class="sep" aria-hidden="true"></span>
    <button id="expand-all" type="button" title="展开所有分支">全部展开</button>
    <button id="collapse-all" type="button" title="折叠除根节点外的所有分支">全部折叠</button>
  </div>
</header>
<main>
  <section id="map-pane" aria-label="交互导图">
    <svg id="map-svg" aria-label="思维导图交互视图"><g id="map-root"></g></svg>
    <div id="map-hint">拖动平移 · 滚轮缩放 · 点击节点查看备注/链接 · 双击或点圆点折叠/展开</div>
    <div id="map-empty" hidden>没有可显示的节点。</div>
  </section>
  <aside id="side">
    <section id="detail" class="card" aria-live="polite" hidden>
      <h2>节点详情</h2>
      <div class="detail-title" id="detail-title"></div>
      <div class="detail-row" id="detail-note-row" hidden><span class="label">备注</span><div class="note" id="detail-note"></div></div>
      <div class="detail-row" id="detail-link-row" hidden><span class="label">链接</span><div class="link" id="detail-link"></div></div>
    </section>
    <section class="outline-card" aria-label="静态大纲">
      <h2>静态大纲</h2>
      <div class="outline-wrap">
        <ul id="outline" class="outline">
"#,
    );
    html.push_str(&outline);
    html.push_str(
        r#"        </ul>
      </div>
    </section>
  </aside>
</main>
<noscript><div class="noscript">交互导图需要启用浏览器 JavaScript；静态大纲仍可阅读全部内容。</div></noscript>
<script type="application/json" id="fmm-data">"#,
    );
    html.push_str(&data);
    html.push_str("</script>\n<script>\n");
    html.push_str(HTML_SCRIPT);
    html.push_str("\n</script>\n</body>\n</html>\n");
    html
}

/// 空标题的占位文字（与 Markdown 导出保持一致）。
fn display_title(text: &str) -> &str {
    if text.trim().is_empty() {
        "（空节点）"
    } else {
        text
    }
}

/// HTML 文本/属性转义：`& < > " '`。用户内容进入静态大纲前必须经过这里。
pub fn esc_html(s: &str) -> String {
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

/// 把字符串序列化为可安全放进 `<script type="application/json">` 的 JSON 字符串字面量。
///
/// 除 JSON 标准转义（引号、反斜杠、控制字符）外，额外把 `<`、`>`、`&` 转成
/// `\u003c` / `\u003e` / `\u0026`（避免出现 `</script>`、`<!--` 等序列），
/// 并把 U+2028/U+2029 转义，保证该字面量无论放在 JSON 还是 JavaScript 里都不会越界。
pub fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 单个节点的内嵌 JSON 数据；字段含义：
/// `t` 标题、`n` 备注纯文本、`l` 链接、`f` 是否折叠、`p` 方位（仅根节点子节点使用）、
/// `ch` 子节点数组。
fn node_json(node: &Node) -> String {
    let mut s = String::new();
    s.push_str("{\"t\":");
    s.push_str(&json_string(&node.text));
    s.push_str(",\"n\":");
    s.push_str(&json_string(node.note.as_deref().unwrap_or("")));
    s.push_str(",\"l\":");
    s.push_str(&json_string(node.link.as_deref().unwrap_or("")));
    s.push_str(",\"f\":");
    s.push_str(if node.folded { "true" } else { "false" });
    s.push_str(",\"p\":");
    s.push_str(&json_string(match node.position.as_deref() {
        Some("left") => "left",
        _ => "",
    }));
    s.push_str(",\"ch\":[");
    for (i, child) in node.children.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&node_json(child));
    }
    s.push_str("]}");
    s
}

/// 递归写出静态大纲（嵌套 `<ul>`）。标题、备注、链接全部作为文本转义，不生成链接或标签。
fn write_outline(out: &mut String, node: &Node) {
    out.push_str("<li>");
    out.push_str("<div class=\"o-title\">");
    out.push_str(&esc_html(display_title(&node.text)));
    if node.folded && !node.children.is_empty() {
        out.push_str("<span class=\"o-folded\">（已折叠）</span>");
    }
    out.push_str("</div>");
    if let Some(note) = node.note.as_deref() {
        if !note.trim().is_empty() {
            out.push_str("<div class=\"o-note\"><span class=\"o-label\">备注</span>");
            out.push_str(&esc_html(note));
            out.push_str("</div>");
        }
    }
    if let Some(link) = node.link.as_deref() {
        if !link.trim().is_empty() {
            out.push_str("<div class=\"o-link\"><span class=\"o-label\">链接</span>");
            out.push_str(&esc_html(link));
            out.push_str("</div>");
        }
    }
    if !node.children.is_empty() {
        out.push_str("<ul>");
        for child in &node.children {
            write_outline(out, child);
        }
        out.push_str("</ul>");
    }
    out.push_str("</li>\n");
}

// ---------------------------------------------------------------------------
// 内联样式
// ---------------------------------------------------------------------------

const HTML_STYLE: &str = r##"
:root { color-scheme: light; }
* { box-sizing: border-box; }
html, body { height: 100%; }
body {
  margin: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: #f1f5f9;
  color: #1f2937;
  font-family: "Microsoft YaHei", "PingFang SC", "Noto Sans CJK SC", "Segoe UI", "Helvetica Neue", Arial, sans-serif;
  font-size: 14px;
}
[hidden] { display: none !important; }
.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}
.topbar {
  flex: 0 0 auto;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 16px;
  padding: 10px 16px;
  background: #ffffff;
  border-bottom: 1px solid #dbe2ea;
  box-shadow: 0 1px 3px rgba(15, 23, 42, 0.06);
  z-index: 2;
}
.brand { display: flex; align-items: center; gap: 8px; min-width: 0; flex: 1 1 200px; }
.brand .dot { width: 10px; height: 10px; border-radius: 50%; background: #2563eb; flex: 0 0 auto; }
.brand h1 {
  margin: 0;
  font-size: 17px;
  font-weight: 700;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 46vw;
}
.tools { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
.search-wrap { display: inline-flex; }
.tools input[type="search"] {
  width: 220px;
  padding: 6px 10px;
  border: 1px solid #cbd5e1;
  border-radius: 6px;
  font-size: 13px;
  outline: none;
  background: #ffffff;
  color: inherit;
}
.tools input[type="search"]:focus { border-color: #2563eb; box-shadow: 0 0 0 2px rgba(37, 99, 235, 0.18); }
.tools button {
  padding: 6px 10px;
  border: 1px solid #cbd5e1;
  border-radius: 6px;
  background: #ffffff;
  color: #1f2937;
  font-size: 13px;
  line-height: 1.2;
  cursor: pointer;
}
.tools button:hover { background: #f1f5f9; border-color: #94a3b8; }
.tools button:active { background: #e2e8f0; }
.tools button:focus-visible { outline: 2px solid #2563eb; outline-offset: 1px; }
.tools .count { min-width: 84px; font-size: 12.5px; color: #475569; text-align: center; }
.tools .sep { width: 1px; height: 22px; background: #dbe2ea; margin: 0 2px; }
#zoom-reset { min-width: 56px; font-variant-numeric: tabular-nums; }
main { flex: 1 1 auto; min-height: 0; display: flex; }
#map-pane {
  position: relative;
  flex: 1 1 auto;
  min-width: 0;
  background-color: #f8fafc;
  background-image: radial-gradient(#dbe4ee 1px, transparent 1px);
  background-size: 22px 22px;
  overflow: hidden;
}
#map-svg {
  display: block;
  width: 100%;
  height: 100%;
  cursor: grab;
  touch-action: none;
  user-select: none;
  -webkit-user-select: none;
}
#map-svg.dragging { cursor: grabbing; }
#map-hint {
  position: absolute;
  left: 12px;
  bottom: 10px;
  padding: 4px 10px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.88);
  border: 1px solid #e2e8f0;
  font-size: 12px;
  color: #64748b;
  pointer-events: none;
}
#map-empty {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #64748b;
}
.node { cursor: pointer; }
.node text { pointer-events: none; }
.node:hover .node-box { stroke-width: 2.2; }
.node.match .node-box { stroke: #f59e0b !important; stroke-width: 2.6; stroke-dasharray: 5 3; }
.node.selected .node-box { stroke: #2563eb !important; stroke-width: 2.6; }
.node.current .node-box {
  stroke: #ea580c !important;
  stroke-width: 3.2;
  stroke-dasharray: none;
  filter: drop-shadow(0 0 4px rgba(234, 88, 12, 0.55));
}
.fold-toggle { cursor: pointer; }
#side {
  flex: 0 0 340px;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  overflow: auto;
  background: #eef2f7;
  border-left: 1px solid #dbe2ea;
  min-height: 0;
}
.card, .outline-card {
  background: #ffffff;
  border: 1px solid #dbe2ea;
  border-radius: 10px;
  padding: 12px 12px 14px;
  box-shadow: 0 1px 2px rgba(15, 23, 42, 0.04);
}
.card h2, .outline-card h2 {
  margin: 0 0 8px;
  font-size: 13px;
  letter-spacing: 0.04em;
  color: #475569;
  font-weight: 700;
}
.outline-card { flex: 1 1 auto; min-height: 140px; display: flex; flex-direction: column; }
.outline-wrap { overflow: auto; flex: 1 1 auto; padding-right: 4px; }
.detail-title { font-weight: 700; font-size: 15px; white-space: pre-wrap; word-break: break-word; margin-bottom: 8px; }
.detail-row { margin-top: 8px; }
.detail-row .label { display: inline-block; font-size: 12px; color: #64748b; margin-bottom: 3px; }
.detail-row .note {
  white-space: pre-wrap;
  word-break: break-word;
  background: #fffbeb;
  border: 1px solid #fde68a;
  border-radius: 6px;
  padding: 8px 10px;
  font-size: 13px;
  line-height: 1.55;
}
.detail-row .link { white-space: pre-wrap; word-break: break-all; color: #1d4ed8; font-size: 13px; }
ul.outline { list-style: none; margin: 0; padding: 0; }
ul.outline ul { list-style: none; margin: 0; padding: 0 0 0 16px; border-left: 1px dashed #d7dee8; }
ul.outline li { margin: 0; padding: 3px 0; }
ul.outline .o-title { font-weight: 600; word-break: break-word; white-space: pre-wrap; }
ul.outline .o-folded { margin-left: 6px; font-size: 11px; font-weight: 400; color: #b45309; }
ul.outline .o-note {
  white-space: pre-wrap;
  word-break: break-word;
  margin: 4px 0 2px 10px;
  padding: 6px 9px;
  background: #fffbeb;
  border-left: 3px solid #f59e0b;
  border-radius: 4px;
  font-size: 12.5px;
  color: #4b5563;
}
ul.outline .o-link {
  margin: 3px 0 2px 10px;
  font-size: 12.5px;
  color: #1d4ed8;
  word-break: break-all;
  white-space: pre-wrap;
}
.o-label {
  display: inline-block;
  margin-right: 6px;
  padding: 0 4px;
  font-size: 11px;
  color: #64748b;
  background: #f1f5f9;
  border-radius: 3px;
  vertical-align: 1px;
}
.noscript {
  padding: 8px 16px;
  background: #fef3c7;
  color: #92400e;
  font-size: 13px;
  border-top: 1px solid #fde68a;
}
@media (max-width: 900px) {
  main { flex-direction: column; }
  #map-pane { min-height: 280px; }
  #side { flex: 0 0 auto; max-height: 45vh; border-left: none; border-top: 1px solid #dbe2ea; }
  .brand h1 { max-width: 70vw; }
  .tools input[type="search"] { width: 150px; }
}
"##;

// ---------------------------------------------------------------------------
// 内联交互脚本
// ---------------------------------------------------------------------------

const HTML_SCRIPT: &str = r##"
(function () {
  'use strict';

  var rawEl = document.getElementById('fmm-data');
  var svg = document.getElementById('map-svg');
  var rootG = document.getElementById('map-root');
  var pane = document.getElementById('map-pane');
  var emptyEl = document.getElementById('map-empty');
  var searchEl = document.getElementById('search');
  var countEl = document.getElementById('match-count');
  var zoomEl = document.getElementById('zoom-reset');
  var detailEl = document.getElementById('detail');
  var detailTitleEl = document.getElementById('detail-title');
  var detailNoteRow = document.getElementById('detail-note-row');
  var detailNoteEl = document.getElementById('detail-note');
  var detailLinkRow = document.getElementById('detail-link-row');
  var detailLinkEl = document.getElementById('detail-link');

  var data = null;
  try {
    data = JSON.parse(rawEl && rawEl.textContent ? rawEl.textContent : 'null');
  } catch (err) {
    data = null;
  }
  if (!data || !data.root || !svg || !rootG) {
    if (emptyEl) emptyEl.hidden = false;
    return;
  }

  // 直接使用已在 SVG 命名空间中的元素的命名空间，避免在脚本里写死任何外部地址
  var NS = svg.namespaceURI;
  var FONT = '"Microsoft YaHei", "PingFang SC", "Noto Sans CJK SC", "Segoe UI", "Helvetica Neue", Arial, sans-serif';
  var PALETTE = ['#2563eb', '#dc2626', '#059669', '#d97706', '#7c3aed', '#0891b2', '#db2777', '#4d7c0f'];
  var PADX = 12;
  var PADY = 7;
  var MINW = 42;
  var MINH = 28;
  var HGAP = 46;
  var VGAP = 14;
  var MAXW = 280;
  var MIN_SCALE = 0.1;
  var MAX_SCALE = 5;

  var measureCtx = null;
  try {
    measureCtx = document.createElement('canvas').getContext('2d');
  } catch (err) {
    measureCtx = null;
  }

  function hasText(v) {
    return typeof v === 'string' && v.trim() !== '';
  }
  function fontSpec(depth) {
    if (depth === 0) return { fs: 18, weight: 700 };
    if (depth === 1) return { fs: 14.5, weight: 600 };
    return { fs: 13, weight: 400 };
  }
  function cssFont(spec) {
    return spec.weight + ' ' + spec.fs + 'px ' + FONT;
  }
  function textWidth(text, spec) {
    if (measureCtx) {
      measureCtx.font = cssFont(spec);
      return measureCtx.measureText(text).width;
    }
    // 无 canvas 时按字符估算：CJK 全角按字号，其余按 0.55 倍
    var w = 0;
    Array.from(text).forEach(function (c) {
      w += c.charCodeAt(0) > 255 ? spec.fs : spec.fs * 0.55;
    });
    return w;
  }

  // ---- 树结构与初始状态（折叠状态来自文件里的 FOLDED） ----
  var all = [];
  function buildSub(node, parent, depth, side, branch) {
    var rec = {
      raw: node, parent: parent, depth: depth, side: side, branch: branch,
      folded: !!node.f, children: [], idx: all.length,
      x: 0, y: 0, w: 0, h: 0, lines: [], lh: 17, bh: 0, spec: fontSpec(depth)
    };
    all.push(rec);
    if (parent) parent.children.push(rec);
    var kids = node.ch || [];
    for (var i = 0; i < kids.length; i++) {
      buildSub(kids[i], rec, depth + 1, side, branch);
    }
    return rec;
  }
  var rootRec = {
    raw: data.root, parent: null, depth: 0, side: 'c', branch: -1,
    folded: !!data.root.f, children: [], idx: 0,
    x: 0, y: 0, w: 0, h: 0, lines: [], lh: 24, bh: 0, spec: fontSpec(0)
  };
  all.push(rootRec);
  var rightCount = 0;
  var leftCount = 0;
  (data.root.ch || []).forEach(function (child) {
    var isLeft = child.p === 'left';
    var branch = isLeft ? 4 + (leftCount++) : (rightCount++);
    buildSub(child, rootRec, 1, isLeft ? 'l' : 'r', branch);
  });

  // ---- 尺寸测量与布局（与 Rust 端布局同一套规则：根居中，左右分组，子树垂直居中） ----
  function wrapText(text, spec) {
    var src = text == null ? '' : String(text);
    var lines = [];
    src.split(/\r\n|\r|\n/).forEach(function (para) {
      if (para === '') {
        lines.push('');
        return;
      }
      var chars = Array.from(para);
      var cur = '';
      for (var i = 0; i < chars.length; i++) {
        var next = cur + chars[i];
        if (cur !== '' && textWidth(next, spec) > MAXW) {
          lines.push(cur);
          cur = chars[i];
        } else {
          cur = next;
        }
      }
      lines.push(cur);
    });
    if (!lines.length) lines.push('');
    return lines;
  }
  function measureRec(rec) {
    rec.lines = wrapText(rec.raw.t, rec.spec);
    rec.lh = Math.max(14, Math.round(rec.spec.fs * 1.35));
    var w = 0;
    rec.lines.forEach(function (line) {
      w = Math.max(w, textWidth(line, rec.spec));
    });
    var badges = (hasText(rec.raw.n) ? 1 : 0) + (hasText(rec.raw.l) ? 1 : 0);
    rec.w = Math.max(MINW, Math.ceil(w + badges * 14 + PADX * 2));
    rec.h = Math.max(MINH, rec.lines.length * rec.lh + PADY * 2);
    rec.bh = 0;
  }
  function measureAll(rec) {
    measureRec(rec);
    if (!rec.folded) rec.children.forEach(measureAll);
  }
  function blockHeight(rec) {
    if (rec.folded || !rec.children.length) {
      rec.bh = rec.h;
      return rec.bh;
    }
    var total = 0;
    rec.children.forEach(function (c, i) {
      total += (i ? VGAP : 0) + blockHeight(c);
    });
    rec.bh = Math.max(rec.h, total);
    return rec.bh;
  }

  var visible = [];
  function placeNode(rec, parentEdgeX, side, cy) {
    rec.side = side;
    rec.y = cy;
    rec.x = side === 'l' ? parentEdgeX - rec.w / 2 : parentEdgeX + rec.w / 2;
    visible.push(rec);
    var edgeX = side === 'l' ? rec.x - rec.w / 2 - HGAP : rec.x + rec.w / 2 + HGAP;
    placeChildren(rec, edgeX);
  }
  function placeChildren(rec, childEdgeX) {
    var kids = rec.folded ? [] : rec.children;
    if (!kids.length) return;
    var total = 0;
    kids.forEach(function (c, i) {
      total += (i ? VGAP : 0) + blockHeight(c);
    });
    var y = rec.y - total / 2;
    kids.forEach(function (c) {
      var h = blockHeight(c);
      placeNode(c, childEdgeX, rec.side === 'l' ? 'l' : 'r', y + h / 2);
      y += h + VGAP;
    });
  }
  function layoutPass() {
    measureAll(rootRec);
    blockHeight(rootRec);
    rootRec.x = 0;
    rootRec.y = 0;
    rootRec.side = 'c';
    visible = [rootRec];
    if (rootRec.folded) return;
    var rightKids = [];
    var leftKids = [];
    rootRec.children.forEach(function (c) {
      if (c.side === 'l') leftKids.push(c);
      else rightKids.push(c);
    });
    var totalR = 0;
    rightKids.forEach(function (c, i) {
      totalR += (i ? VGAP : 0) + blockHeight(c);
    });
    var yr = -totalR / 2;
    var edgeR = rootRec.x + rootRec.w / 2 + HGAP;
    rightKids.forEach(function (c) {
      var h = blockHeight(c);
      placeNode(c, edgeR, 'r', yr + h / 2);
      yr += h + VGAP;
    });
    var totalL = 0;
    leftKids.forEach(function (c, i) {
      totalL += (i ? VGAP : 0) + blockHeight(c);
    });
    var yl = -totalL / 2;
    var edgeL = rootRec.x - rootRec.w / 2 - HGAP;
    leftKids.forEach(function (c) {
      var h = blockHeight(c);
      placeNode(c, edgeL, 'l', yl + h / 2);
      yl += h + VGAP;
    });
  }
  function boundsOf() {
    var minX = Infinity;
    var minY = Infinity;
    var maxX = -Infinity;
    var maxY = -Infinity;
    visible.forEach(function (rec) {
      var extra = rec.children.length ? 16 : 0;
      minX = Math.min(minX, rec.x - rec.w / 2 - extra);
      maxX = Math.max(maxX, rec.x + rec.w / 2 + extra);
      minY = Math.min(minY, rec.y - rec.h / 2);
      maxY = Math.max(maxY, rec.y + rec.h / 2);
    });
    if (!isFinite(minX)) return { x: -1, y: -1, w: 2, h: 2 };
    return { x: minX, y: minY, w: Math.max(1, maxX - minX), h: Math.max(1, maxY - minY) };
  }

  // ---- 交互状态 ----
  var selected = null;
  var matches = [];
  var matchSet = {};
  var matchPos = -1;
  var currentNodeIdx = -1;
  var query = '';
  var suppressClick = false;
  var view = { x: 0, y: 0, scale: 1 };
  var drag = null;

  function branchColor(rec) {
    var b = rec.branch < 0 ? 0 : rec.branch;
    return PALETTE[b % PALETTE.length];
  }
  function makeEl(name, attrs) {
    var el = document.createElementNS(NS, name);
    if (attrs) {
      for (var k in attrs) {
        if (Object.prototype.hasOwnProperty.call(attrs, k)) el.setAttribute(k, attrs[k]);
      }
    }
    return el;
  }
  function clearNode(el) {
    while (el.firstChild) el.removeChild(el.firstChild);
  }
  function drawEdge(rec) {
    var p = rec.parent;
    if (!p) return;
    var x1 = rec.side === 'l' ? p.x - p.w / 2 : p.x + p.w / 2;
    var y1 = p.y;
    var x2 = rec.side === 'l' ? rec.x + rec.w / 2 : rec.x - rec.w / 2;
    var y2 = rec.y;
    var cx = (x1 + x2) / 2;
    var d = 'M ' + x1.toFixed(1) + ' ' + y1.toFixed(1) +
      ' C ' + cx.toFixed(1) + ' ' + y1.toFixed(1) +
      ' ' + cx.toFixed(1) + ' ' + y2.toFixed(1) +
      ' ' + x2.toFixed(1) + ' ' + y2.toFixed(1);
    rootG.appendChild(makeEl('path', {
      d: d,
      fill: 'none',
      stroke: branchColor(rec),
      'stroke-width': rec.depth <= 1 ? '2.4' : '1.6',
      'stroke-linecap': 'round',
      'stroke-opacity': '0.9'
    }));
  }
  function drawBadge(g, cx, cy, color, letter) {
    g.appendChild(makeEl('circle', { cx: cx.toFixed(1), cy: cy.toFixed(1), r: '4.5', fill: color }));
    var t = makeEl('text', {
      x: cx.toFixed(1), y: (cy + 2.4).toFixed(1), 'font-size': '7', 'font-weight': '700',
      'font-family': FONT, fill: '#ffffff', 'text-anchor': 'middle'
    });
    t.textContent = letter;
    g.appendChild(t);
  }
  function drawNode(rec) {
    var palette = branchColor(rec);
    var cls = 'node';
    if (rec === selected) cls += ' selected';
    if (matchSet[rec.idx]) cls += ' match';
    if (rec.idx === currentNodeIdx) cls += ' current';
    var g = makeEl('g', { 'class': cls, 'data-idx': rec.idx });
    var fill;
    var stroke;
    var textFill;
    if (rec.depth === 0) {
      fill = '#1e3a8a'; stroke = '#1e3a8a'; textFill = '#ffffff';
    } else if (rec.depth === 1) {
      fill = palette; stroke = palette; textFill = '#ffffff';
    } else {
      fill = '#ffffff'; stroke = palette; textFill = '#1f2937';
    }
    g.appendChild(makeEl('rect', {
      'class': 'node-box',
      x: (rec.x - rec.w / 2).toFixed(1), y: (rec.y - rec.h / 2).toFixed(1),
      width: rec.w.toFixed(1), height: rec.h.toFixed(1), rx: '6', ry: '6',
      fill: fill, stroke: stroke, 'stroke-width': rec === selected ? '2.4' : '1.2'
    }));
    var top = rec.y - (rec.lines.length * rec.lh) / 2;
    var tx = rec.x - rec.w / 2 + PADX;
    for (var i = 0; i < rec.lines.length; i++) {
      if (rec.lines[i] === '') continue;
      var ty = top + i * rec.lh + rec.lh / 2 + rec.spec.fs * 0.35;
      var t = makeEl('text', {
        x: tx.toFixed(1), y: ty.toFixed(1), 'font-size': rec.spec.fs,
        'font-weight': rec.spec.weight, 'font-family': FONT,
        fill: textFill, 'text-anchor': 'start'
      });
      // 地图文字永远作为纯文本写入，不会被解析成 HTML
      t.textContent = rec.lines[i];
      g.appendChild(t);
    }
    // 右侧备注 / 链接徽标
    var bx = rec.x + rec.w / 2 - PADX - 5;
    var by = rec.y;
    if (hasText(rec.raw.l)) {
      drawBadge(g, bx, by, '#2563eb', 'L');
      bx -= 13;
    }
    if (hasText(rec.raw.n)) drawBadge(g, bx, by, '#f59e0b', 'N');
    // 折叠/展开圆点
    if (rec.children.length) {
      var cx = rec.side === 'l' ? rec.x - rec.w / 2 - 11 : rec.x + rec.w / 2 + 11;
      var toggle = makeEl('g', { 'class': 'fold-toggle' });
      var tip = makeEl('title');
      tip.textContent = rec.folded ? '展开节点（' + rec.children.length + ' 个子节点）' : '折叠节点';
      toggle.appendChild(tip);
      toggle.appendChild(makeEl('circle', {
        cx: cx.toFixed(1), cy: rec.y.toFixed(1), r: '8',
        fill: '#ffffff', stroke: palette, 'stroke-width': '1.4'
      }));
      var label = makeEl('text', {
        x: cx.toFixed(1), y: (rec.y + 3.4).toFixed(1), 'font-size': '9', 'font-weight': '700',
        'font-family': FONT, fill: palette, 'text-anchor': 'middle'
      });
      label.textContent = rec.folded ? String(rec.children.length) : '−';
      toggle.appendChild(label);
      toggle.addEventListener('click', function (ev) {
        ev.stopPropagation();
        if (suppressClick) return;
        toggleFold(rec);
      });
      toggle.addEventListener('dblclick', function (ev) { ev.stopPropagation(); });
      g.appendChild(toggle);
    }
    g.addEventListener('click', function (ev) {
      if (suppressClick) return;
      ev.stopPropagation();
      selectNode(rec);
    });
    g.addEventListener('dblclick', function (ev) {
      ev.preventDefault();
      ev.stopPropagation();
      if (rec.children.length) toggleFold(rec);
    });
    rootG.appendChild(g);
  }
  function render() {
    layoutPass();
    if (selected && visible.indexOf(selected) < 0) {
      selected = null;
      showDetail(null);
    }
    clearNode(rootG);
    visible.forEach(drawEdge);
    visible.forEach(drawNode);
  }

  // ---- 缩放 / 平移 / 适应窗口 ----
  function applyTransform() {
    rootG.setAttribute(
      'transform',
      'translate(' + view.x.toFixed(2) + ' ' + view.y.toFixed(2) + ') scale(' + view.scale.toFixed(4) + ')'
    );
    if (zoomEl) zoomEl.textContent = Math.round(view.scale * 100) + '%';
  }
  function viewSize() {
    var r = svg.getBoundingClientRect();
    var w = r.width > 0 ? r.width : (pane ? pane.clientWidth : 0);
    var h = r.height > 0 ? r.height : (pane ? pane.clientHeight : 0);
    return { w: w || 800, h: h || 600 };
  }
  function fitView() {
    var b = boundsOf();
    var size = viewSize();
    var pad = 48;
    var s = Math.min((size.w - pad * 2) / b.w, (size.h - pad * 2) / b.h);
    if (!isFinite(s) || s <= 0) s = 1;
    s = Math.max(MIN_SCALE, Math.min(1.4, s));
    view.scale = s;
    view.x = size.w / 2 - (b.x + b.w / 2) * s;
    view.y = size.h / 2 - (b.y + b.h / 2) * s;
    applyTransform();
  }
  function zoomAt(px, py, factor) {
    var next = Math.max(MIN_SCALE, Math.min(MAX_SCALE, view.scale * factor));
    var wx = (px - view.x) / view.scale;
    var wy = (py - view.y) / view.scale;
    view.x = px - wx * next;
    view.y = py - wy * next;
    view.scale = next;
    applyTransform();
  }
  function zoomBy(factor) {
    var size = viewSize();
    zoomAt(size.w / 2, size.h / 2, factor);
  }
  function resetZoom() {
    view.scale = 1;
    var size = viewSize();
    view.x = size.w / 2 - rootRec.x;
    view.y = size.h / 2 - rootRec.y;
    applyTransform();
  }
  function centerOn(rec) {
    var size = viewSize();
    view.x = size.w / 2 - rec.x * view.scale;
    view.y = size.h / 2 - rec.y * view.scale;
    applyTransform();
  }

  // ---- 选择与详情（备注/链接均以 textContent 显示） ----
  function displayTitle(text) {
    var s = text == null ? '' : String(text);
    return s.trim() === '' ? '（空节点）' : s;
  }
  function showDetail(rec) {
    if (!detailEl) return;
    if (!rec) {
      detailEl.hidden = true;
      return;
    }
    detailEl.hidden = false;
    if (detailTitleEl) detailTitleEl.textContent = displayTitle(rec.raw.t);
    var note = rec.raw.n == null ? '' : String(rec.raw.n);
    if (detailNoteRow && detailNoteEl) {
      if (note.trim() !== '') {
        detailNoteRow.hidden = false;
        detailNoteEl.textContent = note;
      } else {
        detailNoteRow.hidden = true;
        detailNoteEl.textContent = '';
      }
    }
    var link = rec.raw.l == null ? '' : String(rec.raw.l);
    if (detailLinkRow && detailLinkEl) {
      if (link.trim() !== '') {
        detailLinkRow.hidden = false;
        detailLinkEl.textContent = link;
      } else {
        detailLinkRow.hidden = true;
        detailLinkEl.textContent = '';
      }
    }
  }
  function selectNode(rec) {
    selected = rec;
    render();
    showDetail(rec);
  }
  function toggleFold(rec) {
    if (!rec.children.length) return;
    rec.folded = !rec.folded;
    render();
  }

  // ---- 离线查找 ----
  function updateCount() {
    if (!countEl) return;
    if (!query) {
      countEl.textContent = '0 个匹配';
    } else if (!matches.length) {
      countEl.textContent = '未找到匹配';
    } else {
      countEl.textContent = (matchPos + 1) + ' / ' + matches.length + ' 个匹配';
    }
  }
  function revealAncestors(rec) {
    var p = rec.parent;
    while (p) {
      if (p.folded) p.folded = false;
      p = p.parent;
    }
  }
  function focusMatch(rec) {
    revealAncestors(rec);
    currentNodeIdx = rec.idx;
    render();
    centerOn(rec);
  }
  function search(reset) {
    var q = searchEl ? searchEl.value.trim() : '';
    query = q;
    matches = [];
    matchSet = {};
    if (q) {
      var needle = q.toLowerCase();
      all.forEach(function (rec) {
        var title = String(rec.raw.t == null ? '' : rec.raw.t).toLowerCase();
        var note = String(rec.raw.n == null ? '' : rec.raw.n).toLowerCase();
        var link = String(rec.raw.l == null ? '' : rec.raw.l).toLowerCase();
        if (title.indexOf(needle) >= 0 || note.indexOf(needle) >= 0 || link.indexOf(needle) >= 0) {
          matches.push(rec);
        }
      });
    }
    matches.forEach(function (rec) { matchSet[rec.idx] = true; });
    if (!matches.length) {
      matchPos = -1;
      currentNodeIdx = -1;
      updateCount();
      render();
      return;
    }
    if (reset || matchPos < 0 || matchPos >= matches.length) matchPos = 0;
    updateCount();
    focusMatch(matches[matchPos]);
  }
  function gotoMatch(delta) {
    if (!matches.length || matchPos < 0) return;
    matchPos = (matchPos + delta + matches.length) % matches.length;
    updateCount();
    focusMatch(matches[matchPos]);
  }

  // ---- 事件绑定 ----
  function on(id, handler) {
    var el = document.getElementById(id);
    if (el) el.addEventListener('click', handler);
  }
  on('prev-match', function () { gotoMatch(-1); });
  on('next-match', function () { gotoMatch(1); });
  on('zoom-in', function () { zoomBy(1.2); });
  on('zoom-out', function () { zoomBy(1 / 1.2); });
  on('zoom-fit', function () { fitView(); });
  on('zoom-reset', function () { resetZoom(); });
  on('expand-all', function () {
    all.forEach(function (r) { r.folded = false; });
    render();
  });
  on('collapse-all', function () {
    all.forEach(function (r) { r.folded = r.depth >= 1 && r.children.length > 0; });
    render();
  });

  if (searchEl) {
    searchEl.addEventListener('input', function () { search(true); });
    searchEl.addEventListener('keydown', function (ev) {
      if (ev.key === 'Enter') {
        ev.preventDefault();
        if (ev.shiftKey) gotoMatch(-1);
        else gotoMatch(1);
      } else if (ev.key === 'Escape') {
        searchEl.value = '';
        search(true);
        searchEl.blur();
      }
    });
  }
  document.addEventListener('keydown', function (ev) {
    if ((ev.ctrlKey || ev.metaKey) && (ev.key === 'f' || ev.key === 'F')) {
      if (searchEl) {
        ev.preventDefault();
        searchEl.focus();
        searchEl.select();
      }
    }
  });

  // 滚轮以指针位置为中心缩放
  svg.addEventListener('wheel', function (ev) {
    ev.preventDefault();
    var rect = svg.getBoundingClientRect();
    var dy = ev.deltaY;
    if (ev.deltaMode === 1) dy *= 16;
    else if (ev.deltaMode === 2) dy *= 400;
    var factor = Math.exp(-dy * 0.0015);
    zoomAt(ev.clientX - rect.left, ev.clientY - rect.top, factor);
  }, { passive: false });

  // 拖动平移；拖动结束后抑制误触发的节点点击
  svg.addEventListener('pointerdown', function (ev) {
    if (ev.pointerType === 'mouse' && ev.button !== 0 && ev.button !== 1) return;
    drag = { x: ev.clientX, y: ev.clientY, vx: view.x, vy: view.y, moved: false };
  });
  window.addEventListener('pointermove', function (ev) {
    if (!drag) return;
    var dx = ev.clientX - drag.x;
    var dy = ev.clientY - drag.y;
    if (!drag.moved && Math.abs(dx) + Math.abs(dy) > 4) {
      drag.moved = true;
      svg.classList.add('dragging');
    }
    if (drag.moved) {
      view.x = drag.vx + dx;
      view.y = drag.vy + dy;
      applyTransform();
    }
  });
  window.addEventListener('pointerup', function () {
    if (!drag) return;
    var moved = drag.moved;
    drag = null;
    svg.classList.remove('dragging');
    if (moved) {
      suppressClick = true;
      setTimeout(function () { suppressClick = false; }, 0);
    }
  });
  window.addEventListener('pointercancel', function () {
    drag = null;
    svg.classList.remove('dragging');
  });
  window.addEventListener('resize', function () { applyTransform(); });

  // 初始化：先布局渲染，再适应窗口
  render();
  fitView();
  updateCount();
})();
"##;
