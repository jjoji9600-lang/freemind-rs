---
name: freemind-rs-cli
description: Use the freemind-rs command-line tool to export FreeMind .mm mind maps to SVG, PDF, PNG, JPEG, single-file offline HTML, Markdown, and OPML without a GUI, and follow the built-in authoring workflow when asked to design or create a new .mm mind map. Use when asked to design a mind map, convert/render/export/batch-process .mm maps, or automate freemind-rs from a terminal or script.
---

# freemind-rs CLI

Use the `freemind-rs` desktop executable in command-line mode. No separate CLI binary is required, and no window opens for `--export` or `--help`.

## Scope and safety rules

- **Supported CLI jobs**: `--help`, `--export`, and optional performance commands (`--perf*`, only in builds with the `perf` feature).
- **Not supported by the CLI**: editing nodes, creating maps, validating/querying map metadata, and running the GUI headlessly. Do not claim those actions succeeded. If the user needs interactive editing, point them to the desktop GUI; if they explicitly want XML-level changes, edit the `.mm` file separately and re-export to verify.
- **Designing a new mind map**: the CLI does not create files, but you can author a new `.mm` XML file yourself following **Authoring a new `.mm` mind map** below, then use `--export` to produce and verify a preview. Never imply that `--export` created or edited the map.
- **Never modify the input `.mm` file.** Treat it as read-only. When designing a new map, write to a **new** `.mm` file; if it already exists, choose a new name unless the user explicitly approved overwriting.
- **Never silently overwrite** an existing output file or the input file. Use a new name or a dedicated output directory; overwrite only when the user explicitly asks.
- **Do not launch the GUI** in headless/CI/agent environments. Always use `--export` for conversions.
- **Quote every path** (spaces, Chinese and other non-ASCII characters are valid). In PowerShell use the call operator, e.g. `& '.\freemind-rs.exe' --export ...`; in bash/zsh use `'path/to/freemind-rs' --export ...`.
- **There is no `--version` flag.** Do not invent one; use `--help` to inspect usage.
- **Oracle rule**: verify the process exit code and the produced file before reporting success. Never report a path that was not created.

## Authoring a new `.mm` mind map

When the user asks you to **design / create / generate a mind map**, author a valid FreeMind XML file yourself (UTF-8), then optionally verify it with `freemind-rs --export`.

### Design checklist

1. Identify the central topic, audience and desired depth (if missing, choose sensible defaults and mention them).
2. Create **4–7 first-level branches**; give each 2–5 concrete sub-points. Prefer short keywords (roughly 2–12 CJK characters or 1–6 words) over paragraphs. Keep depth generally ≤ 4 levels.
3. Group ideas logically (for example what / why / how / risks / next steps, or 5W1H) and avoid overlapping branches.
4. Highlight key nodes sparingly with `COLOR` / `BACKGROUND_COLOR` (hex, e.g. `#1a73e8`) or add brief notes where explanation is needed.
5. Keep node text concise; put longer explanation in child nodes or notes.

### Minimal `.mm` format (FreeMind 1.0.1 compatible)

```xml
<?xml version="1.0" encoding="UTF-8"?>
<map version="1.0.1">
  <node TEXT="中心主题">
    <node TEXT="分支一" POSITION="right">
      <node TEXT="要点 1.1"/>
      <node TEXT="要点 1.2"/>
    </node>
    <node TEXT="分支二" POSITION="left">
      <node TEXT="要点 2.1"/>
      <node TEXT="要点 2.2"/>
    </node>
  </node>
</map>
```

- Always escape XML text/attributes: `&` → `&amp;`, `<` → `&lt;`, `>` → `&gt;`, `"` → `&quot;`.
- Use only standard FreeMind elements/attributes unless the user asks otherwise: `<node TEXT="…" POSITION="left|right" COLOR="#rrggbb" BACKGROUND_COLOR="#rrggbb" FOLDED="true">`, nested `<node>` children, optional `<icon BUILTIN="…"/>`, `<font NAME="…" SIZE="…"/>`, `<richcontent TYPE="NOTE"><html><body><p>…</p></body></html></richcontent>`.
- Root `<node>` should contain the central topic. Avoid duplicate `ID` values if you add `ID` attributes.
- Save as UTF-8 with a `.mm` extension, named after the topic (sanitize path separators and illegal filename characters). Do not overwrite the user's source or existing files.
- After writing, run `freemind-rs --export svg <new.mm> <preview.svg>` (or `png` / `pdf`) if the binary is available. Confirm exit code `0`, non-empty output, and (if you can view images) that the rendered preview looks reasonable. If the CLI is unavailable, validate the XML syntax and offer the generated XML to the user.
- Report: the `.mm` path, the preview path (if produced), the command used (if any), and a short outline of the structure. If you could not run the CLI or verify the output, say so explicitly.

## Acquiring the executable (multiple options)

You have three ways to obtain a `freemind-rs` binary. Prefer an existing binary; otherwise choose **either** building from source **or** downloading the latest release depending on what the environment allows. Never claim a binary exists or a step succeeded without verifying it.

### Option A — use an existing binary (fastest)

Check these locations first:

1. `freemind-rs` (or `freemind-rs.exe` on Windows) already on `PATH`.
2. Repository root / current directory: `./freemind-rs`, `./freemind-rs.exe`.
3. An extracted GitHub Release package: the executable sits at the package root next to `README.md`, `demo.mm` and `LICENSE`.
4. Repository build output:
   - Windows: `target\release\freemind-rs.exe`
   - Linux/macOS: `target/release/freemind-rs`

Verify it runs with `<bin> --help` (exit code 0). Note this skill's own repository root does **not** normally contain a committed binary; release packages do.

### Option B — build it yourself from source

If Rust/Cargo (`rustc` + `cargo`) is installed and the full repository is available:

```bash
cargo build --release --locked
./target/release/freemind-rs --help
```

- Windows executable: `target\release\freemind-rs.exe`.
- Building release mode can take several minutes (LTO is enabled) and needs network access for crates if they are not cached.
- Linux may need native dependencies (CI installs `libxkbcommon-dev libxkbcommon-x11-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxcb-xkb-dev libx11-dev libx11-xcb-dev libwayland-dev`). If those are missing and cannot be installed, use Option C instead.
- On build failure, do not loop blindly: report the error briefly, then try Option C or fall back to outputting the `.mm` XML.

### Option C — download the latest release binary

Supported prebuilt assets on the [latest release](https://github.com/jjoji9600-lang/freemind-rs/releases/latest) (`https://api.github.com/repos/jjoji9600-lang/freemind-rs/releases/latest`):

| Platform | Asset | Executable inside |
| --- | --- | --- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | `freemind-rs.exe` at archive root |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | `freemind-rs` inside the archive |
| macOS Apple Silicon (arm64) | `freemind-rs-macos-arm64.zip` | `freemind-rs` inside the archive |

There is **no prebuilt** macOS Intel, Windows ARM or Linux ARM asset — those platforms require Option B; the Android APK is not a CLI. Never download the Windows installer exe or Android APK for CLI use.

**Easiest way — helper script** (Python 3.9+ standard library only; queries the GitHub API, downloads the matching asset, verifies `SHA256SUMS`, extracts it safely and prints the executable path):

```bash
python skills/freemind-rs-cli/scripts/fetch_latest_release.py --dir .freemind-rs-bin
# stdout: absolute path of the freemind-rs executable; use it with --export as usual
# optional: --tag v0.6.7
```

If you have network access and Python is available, run this script from the repository root (or copy `fetch_latest_release.py` next to your work). Mark the printed path as your `freemind-rs` binary.

**Manual alternative** (when Python/the script cannot be used):

1. Read the latest release JSON from `https://api.github.com/repos/jjoji9600-lang/freemind-rs/releases/latest` (set a `User-Agent` header).
2. Find the asset name for the current platform from the table above and download its `browser_download_url` into a temporary directory.
3. Verify its SHA-256 against the release's `SHA256SUMS` asset.
4. Extract it: `Expand-Archive` on Windows PowerShell, `tar -xzf` for the Linux tarball, `unzip` on macOS; on Unix run `chmod +x freemind-rs`.
5. Run `<bin> --help` to confirm it executes, then use the printed executable path.

Downloads are unsigned (SmartScreen/Gatekeeper may warn in a GUI session); in headless environments this usually does not block CLI execution. Only download from the official repository `jjoji9600-lang/freemind-rs`.

### If none of the options work

Say clearly that the binary could not be obtained/built/downloaded, include the key error (no Rust toolchain, no network, unsupported architecture, etc.), and either stop or output the complete `.mm` XML as the fallback deliverable — do not pretend a preview was generated.

## Command reference

```text
freemind-rs --help
freemind-rs --export <format> <input.mm> <output-file> [options]
```

### Formats (`<format>` must be lowercase)

| Format | Result | Notes |
| --- | --- | --- |
| `svg` | Vector SVG | Styled text; local images embedded; notes included by default |
| `pdf` | Single-page vector PDF | Selectable/copyable text; embedded font subset |
| `png` | Offscreen full-map bitmap | Default scale 2×, opaque; `--transparent` supported |
| `jpeg` | Offscreen full-map bitmap | Default scale 2×, opaque; transparency is flattened to white |
| `html` | Single-file offline HTML | Inline CSS/JS, no external dependencies |
| `md` | Markdown outline | Notes included by default |
| `opml` | OPML outline | Notes included by default |

### Export options

| Option | Meaning |
| --- | --- |
| `--branch <spec>` | Export only one branch as the new root. `<spec>` is a **1-based preorder index** (root = 1), an exact XML `ID` attribute value, or a **unique** node title. Duplicate titles fail — use an index or ID. |
| `--expanded` | Ignore folding and export all descendants expanded. |
| `--current-fold` | Keep current folding and omit descendants hidden by folded nodes from the exported output. |
| `--no-notes` | Do not include notes. |
| `--notes-appendix` | Append notes appendix for `svg` / `pdf` / `png` / `jpeg` (off by default). |
| `--scale <factor>` | Bitmap scale (default `2.0`). |
| `--width <px>` / `--height <px>` | Explicit bitmap width or height; the other side keeps aspect ratio. Use one of `--scale`, `--width`, `--height` per command. |
| `--transparent` | Transparent background for PNG only (ignored/flattened for JPEG). |

**Default behavior without flags**: export the whole map, preserve the document's folding state as-is, include notes, do **not** append a notes appendix, and render bitmaps at scale 2 with an opaque background. Use `--expanded` when all nodes must be visible; use `--current-fold` when hidden descendants must be excluded from the output.

### Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Export succeeded (still verify the output file). |
| `1` | Runtime failure: unreadable/invalid input, failed export, unresolved branch. |
| `2` | Usage error: missing/unknown arguments or invalid option values. |

Error descriptions go to stderr; successful export prints the output path.

## Standard workflow

1. Confirm the input path exists and ends with `.mm` (FreeMind/Freeplane XML).
2. Choose the format from the user's requested deliverable:
   - editable vector / design handoff → `svg`
   - printable document → `pdf`
   - shareable image / thumbnail → `png` (or `jpeg`)
   - browser preview without dependencies → `html`
   - text outline → `md` or `opml`
3. Choose a fresh output path in the user's requested directory (or a temp/output directory). Keep the original basename to avoid collisions.
4. For branch exports, determine a reliable `<spec>`:
   - Root is `1`; the first child in document order is `2`, etc. (preorder over the XML tree).
   - Prefer the XML `ID` attribute when it exists; a unique title is acceptable.
   - If a title matches multiple nodes, do **not** guess — report the ambiguity and use an ID/index.
5. Run the export. Quote paths. Capture stdout, stderr, and the exit code.
6. Verify success:
   - exit code is `0`;
   - output file exists and is non-empty;
   - for `svg` the file contains `<svg`; for `pdf` it starts with `%PDF-`; for `png` it starts with the PNG signature; for `jpeg` with `FF D8`; for `html` it contains `<html`; `md`/`opml` are non-empty text.
   - Only then report the exact command, output format, and absolute/relative output path. If verification fails, report stderr and do not claim success.

## Examples

```bash
# Inspect usage
freemind-rs --help

# Whole-map exports
freemind-rs --export svg  assets/demo.mm out/demo.svg
freemind-rs --export pdf  assets/demo.mm out/demo.pdf --notes-appendix
freemind-rs --export html assets/demo.mm out/demo.html
freemind-rs --export md   assets/demo.mm out/demo.md
freemind-rs --export opml assets/demo.mm out/demo.opml

# Bitmap exports with explicit size / transparency
freemind-rs --export png  assets/demo.mm out/demo.png --scale 2 --transparent
freemind-rs --export png  assets/demo.mm out/demo-2000.png --width 2000
freemind-rs --export jpeg assets/demo.mm out/demo.jpg --expanded

# Export only one branch: preorder index, ID, or unique title
freemind-rs --export png assets/demo.mm out/branch.png --branch 2 --current-fold --width 2000
freemind-rs --export pdf assets/demo.mm out/branch.pdf --branch ID_a
freemind-rs --export svg assets/demo.mm out/branch.svg --branch "设计要点" --expanded --no-notes
```

### Windows PowerShell

```powershell
& '.\freemind-rs.exe' --export pdf 'assets\demo.mm' 'out\demo.pdf' --notes-appendix
if ($LASTEXITCODE -ne 0) { throw "export failed with exit code $LASTEXITCODE" }
Get-Item 'out\demo.pdf' | Select-Object FullName, Length
```

### Batch export (bash)

```bash
mkdir -p out
for f in maps/*.mm; do
  base="$(basename "$f" .mm)"
  if freemind-rs --export svg "$f" "out/${base}.svg"; then
    echo "OK   $f -> out/${base}.svg"
  else
    echo "FAIL $f (exit $?)" >&2
  fi
done
```

## Troubleshooting

- `exit 2` + “未知的导出选项 / unknown export option”: check spelling; options are listed in `--help`. Do not pass GUI flags to `--export`.
- `exit 1` + “找不到分支 / 标题匹配到多个节点”: use a 1-based preorder index or the exact XML `ID`.
- `exit 1` + “读取 / 解析 … 失败”: verify the path, quoting, encoding and that the file is a valid `.mm` (FreeMind XML) file.
- Windows: the release exe uses the GUI subsystem so double-clicking does not open a black console; when invoked from an existing terminal it attaches to the parent console. When spawned by an agent/script, capture output through pipes/redirection.
- Output missing despite exit 0 should be treated as a failure; check that the output directory exists and is writable.
- `--perf*` commands are only available when the binary was built with `--features perf`; never use them for normal exports.
