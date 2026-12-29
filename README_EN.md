<div align="center">
  <img src="assets/app-icon.png" width="112" height="112" alt="freemind-rs app icon">
  <h1>freemind-rs</h1>
  <p><strong>A lightweight mind-mapping tool written in Rust · Native FreeMind <code>.mm</code> compatibility · Local &amp; offline · MIT open source</strong></p>
  <p>
    <a href="README.md">简体中文</a> ·
    <strong>English</strong> ·
    <a href="README_ja.md">日本語</a> ·
    <a href="README_ko.md">한국어</a> ·
    <a href="README_zh-TW.md">繁體中文</a> ·
    <a href="README_es.md">Español</a> ·
    <a href="README_ar.md">العربية</a> ·
    <a href="README_fr.md">Français</a> ·
    <a href="README_ru.md">Русский</a> ·
    <a href="README_hi.md">हिन्दी</a> ·
    <a href="README_pt.md">Português</a>
  </p>
  <p>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml"><img src="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest"><img src="https://img.shields.io/github/v/release/jjoji9600-lang/freemind-rs?color=1a73e8" alt="Release"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-green.svg" alt="MIT License"></a>
    <img src="https://img.shields.io/badge/Rust-1.80%2B-orange?logo=rust&logoColor=white" alt="Rust 1.80+">
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-6b7280" alt="Supported platforms">
  </p>
  <img src="assets/screenshot.png" alt="freemind-rs main window">
</div>

## 🤖 Let AI Design Your Mind Map

**Copy the prompt below to your AI assistant and let it design a mind map for you:**

```text
You are a mind-map design expert. First read and strictly follow the skill at skills/freemind-rs-cli/SKILL.md (https://github.com/jjoji9600-lang/freemind-rs/blob/main/skills/freemind-rs-cli/SKILL.md).

Design a clear, well-structured mind map for the topic or material I provide, and create a .mm file that FreeMind / freemind-rs can open:
1. Extract 4–7 first-level branches around the central topic, each with 2–5 concrete sub-points; use short keywords instead of long paragraphs, and keep the depth within about 4 levels.
2. Organize the content logically (e.g. what / why / how / risks & next steps) and highlight key items with node colors or notes when useful.
3. Save the map as a new UTF-8 .mm file (never overwrite existing files), named after the topic.
4. Obtain the freemind-rs binary (choose whichever works): prefer an existing `freemind-rs` on PATH / in the current directory / in the repository root / in an extracted release package; otherwise build it with `cargo build --release --locked` (output at `target/release/freemind-rs(.exe)`); or run `python skills/freemind-rs-cli/scripts/fetch_latest_release.py` (or manually download the matching package from https://github.com/jjoji9600-lang/freemind-rs/releases/latest) to get the latest release binary. Then export an SVG or PNG preview (`freemind-rs --export svg|png ...`) and confirm exit code 0 plus an existing non-empty output file; if none of these are available, output the complete .mm XML instead.
5. Finish with a short outline summary and tell me the paths of the generated .mm and preview files.

My topic is: <fill in your topic, audience and desired depth>
```

> Skill document: [`skills/freemind-rs-cli/SKILL.md`](skills/freemind-rs-cli/SKILL.md) — also covers CLI export options, branch selection, exit codes, output verification and batch export.
>
> Getting the binary (any option works): use an existing `freemind-rs`, build it with `cargo build --release --locked`, or run `python skills/freemind-rs-cli/scripts/fetch_latest_release.py` to download the matching binary from the latest release (manual download from Releases also works).

## ✨ Why freemind-rs

| Selling point | What you get |
| :--- | :--- |
| ⚡ **Native & lightweight** | A single native executable built with Rust + egui — no Electron, Java, Node.js or WebView. Fast startup, small footprint, low memory use. |
| 🧩 **FreeMind compatible** | Reads and writes `.mm` files from FreeMind 0.8 / 0.9 / 1.0+ and Freeplane. Auto-detects UTF-8 / GBK. Preserves colors, icons, notes, rich text, attributes, arrows, clones, clouds and unknown XML. |
| 🎨 **Made for Chinese too** | Crisp CJK system-font rendering, GBK detection, Pinyin / initial search and Simplified–Traditional normalization. UI available in Simplified Chinese and English; README available in 11 languages. |
| 🖼️ **Rich text & images** | Per-node fonts, colors, bold/italic/underline, lists, tables and images. Paste screenshots or image files directly; assets are saved under `images/` beside the map. |
| 🔒 **Local-first & safe** | Fully offline, no account, no telemetry. Atomic writes, external-change conflict detection, draft recovery, version history, read-only mode and single-instance file locks. |
| 📦 **End-to-end workflow** | Tabs, split view, focus mode, dedicated outline editing, multi-level folding, conditional filters, find & replace, command palette, print preview and broad import/export. |

## 🖼️ Gallery

| Rich text & images | Icon picker |
| :---: | :---: |
| ![Rich text and images](assets/rich.png) | ![Icon picker window](assets/icon-picker.png) |
| **Rich-text editor** | **Fold / unfold one level** |
| ![Rich-text editor](assets/rich-editor.png) | ![Fold and unfold one level buttons](assets/fold-level-buttons.png) |

## ⬇️ Download

Get the latest build from **[Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)**. GitHub Actions builds every platform automatically for each release:

| Platform | File | Notes |
| :--- | :--- | :--- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | Portable, unzip and run |
| Windows x64 | `freemind-rs-*-windows-x86_64-setup.exe` | Optional per-user installer, no admin rights needed |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | Portable |
| macOS Apple Silicon | `freemind-rs-macos-arm64.zip` | Portable |
| Android | `freemind-rs-*-android-debug.apk` | Experimental, debug-signed |
| Checksums | `SHA256SUMS` | SHA-256 hashes for all assets |

> Windows executables and the installer are unsigned (SmartScreen may warn). The macOS build is an unsigned bare binary (Gatekeeper may block first launch). The Android APK is debug-signed. Download from Releases and verify with `SHA256SUMS`.

## 🚀 Quick start (30 seconds)

1. **Start typing right away**: the placeholder root “Central Topic” is replaced entirely by your topic.
2. `Tab` adds a child, `Enter` adds a sibling, `Shift+Enter` inserts a sibling above. While editing, `Tab` also commits the text and starts a new child.
3. Drag a node onto the top or bottom edge of a target to make it a sibling, onto the middle to make it a child, or onto the left/right side of the root to switch branches. Hold `Ctrl` while dragging to copy. Dragging near the canvas edge auto-pans.
4. Right-click a node or empty canvas for the full menu; selecting a node reveals a quick toolbar at the bottom.
5. `Ctrl+F` finds nodes, `Ctrl+Shift+P` opens the command palette, `F1` shows all shortcuts.

## 🧰 Core features

### Editing & content

- **Canvas + outline in sync**: left outline panel and dedicated outline editor; multi-select, marquee selection, batch color / icons / clouds / delete.
- **Rich-text nodes & notes**: local fonts, text colors, bold/italic, underline, strikethrough, links, lists, tables and images; docked rich-text notes panel at the bottom.
- **Images**: paste clipboard screenshots or PNG / JPEG / GIF / WebP / BMP files directly; they are stored under `images/` next to the map.
- **Search, replace & filters**: title / notes, whole map / current branch, regex and case-sensitive search; filter by icon, color, time and attributes with AND / OR logic.
- **Undo / redo**: fine-grained history, complex operations roll back in one step.

### Views & productivity

- **Tabs + split view**: drag to reorder, pin and middle-click to close tabs; compare maps side by side and drag-copy nodes across maps.
- **Focus mode**: use any node as a temporary root, with breadcrumb navigation and `Esc` to exit.
- **Multi-level folding**: fold / unfold one level, expand to levels 1–4, show only the current path, restore the previous state.
- **Minimap, dot grid & themes**: light / dark UI, multiple map themes and custom colors.
- **Smooth interactions**: animated wheel zoom, edge auto-pan while dragging, hover quick-add, onboarding guide, save/export toast notifications and remembered window geometry.

### Files, export & safety

- **Files**: lossless `.mm` saving; unknown XML attributes and elements are preserved verbatim, and anything that cannot be fully preserved is shown for confirmation before saving.
- **Import**: `.mm`, OPML, Markdown, JSON, CSV, indented TXT, structured HTML, directory tree and XMind.
- **Export**: SVG, PDF, PNG, JPEG, single-file offline HTML, Markdown and OPML; batch export via the `--export` CLI.
- **Printing**: print preview, A4 / A3, margins, zoom, paging; system printer or print to file.
- **Data safety**: atomic writes, external-change and multi-instance conflict detection, draft recovery, version history and restore; fully offline with no telemetry.

## 🧩 FreeMind compatibility

- Reads and writes `.mm` files from FreeMind 0.8 / 0.9 / 1.0+ and Freeplane; saves standard UTF-8 `.mm` files that FreeMind / Freeplane can open directly.
- Supports node text, folding, left/right position, colors and backgrounds, links, styles, fonts, icons, clouds, edges, rich-text titles and notes, attributes and arrows; also supports `attribute_registry` / `attribute_layout`, `patterns.xml`, `.mmfilter` and clone nodes.
- Automatically detects UTF-8 (with BOM) and GB18030 / GBK encodings.
- See the [compatibility notes](freemind-rs-plan/COMPATIBILITY.md) for the full field matrix and known limits (Chinese).

## ⌨️ Common shortcuts

| Action | Shortcut |
| :--- | :--- |
| New / Open / Save / Save As | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| Add child / sibling / sibling above | `Tab` (or `Insert`) / `Enter` / `Shift+Enter` |
| Edit node / confirm / new line / cancel | `F2` or double-click / `Enter` / `Shift+Enter` / `Esc` |
| Find / find & replace / command palette / help | `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+P` / `F1` |
| Copy / cut / paste / quick duplicate branch | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` |
| Promote / demote | `Alt+←` / `Alt+→` |
| Move sibling up / down | `Alt+↑` / `Alt+↓` |
| Collapse / expand current node | `Space` |
| Fit window / zoom in / zoom out / 100% | `Ctrl+Shift+F` / `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Delete node / delete but keep children | `Delete` / `Shift+Delete` |

> On macOS, use `Cmd` in place of `Ctrl`. See `F1` or the command palette for the full, customizable shortcut list.

## 💻 Command-line export

```bash
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export html assets/demo.mm demo.html
```

Supports `svg` / `pdf` / `png` / `jpeg` / `html` / `md` / `opml` without opening a window. Run `freemind-rs --help` for all options.

## 🛠️ Build & test

Requires Rust 1.80+.

```bash
git clone https://github.com/jjoji9600-lang/freemind-rs.git
cd freemind-rs

cargo run --release -- assets/demo.mm   # run the app
cargo test                              # 500+ automated tests
cargo build --release                   # output: target/release/freemind-rs(.exe)
```

- CI runs on Windows / Linux / macOS: format check, Clippy, feature checks and tests.
- The Release workflow automatically builds the Windows portable zip / installer, Linux, macOS Apple Silicon and Android debug APK, plus `SHA256SUMS`.
- PDF export embeds Noto Sans SC under the SIL Open Font License 1.1 (see [OFL-NotoSansSC.txt](assets/fonts/OFL-NotoSansSC.txt)). The experimental Android project lives in `android/`.

## 📚 Documentation

- [Full archived manual (Chinese)](README_FULL_ZH.md) · [Full archived manual (English)](README_FULL_EN.md)
- [Changelog](freemind-rs-plan/CHANGELOG.md) · [Compatibility matrix](freemind-rs-plan/COMPATIBILITY.md) · [Test plan](freemind-rs-plan/TEST_PLAN.md)
- [Release records](RELEASES.md) · [RELEASES_EN](RELEASES_EN.md) · [TODO / roadmap](freemind-rs-TODO.md)

## 📄 License

- Project code and self-drawn icons: [MIT License](LICENSE).
- Noto Sans SC embedded in PDF exports: [SIL Open Font License 1.1](assets/fonts/OFL-NotoSansSC.txt).
- FreeMind is an independent project. This project is not affiliated with FreeMind; `.mm` is its public file format and compatibility is implemented independently.

<div align="center">
  <p><strong>If freemind-rs helps you, please consider giving it a Star ⭐ or opening an Issue / PR</strong></p>
  <p><a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest">Download latest release</a> · <a href="README.md">简体中文</a></p>
</div>
