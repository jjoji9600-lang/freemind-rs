# freemind-rs

**English** | [简体中文](README.md)

[![CI](https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/jjoji9600-lang/freemind-rs)](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)

A desktop mind-map editor written in **Rust + egui/eframe**, compatible with the **FreeMind `.mm`** format.
It is a single native executable with no WebView and no Node.js dependency, and it also supports command-line batch export.

> This is the English translation of [README.md](README.md). The application UI and planning documents (TODO, changelog, compatibility matrix) are currently in Chinese; menu labels in this README are translated for readability.

![Screenshot](assets/screenshot.png)

## Icons

The app ships with **94 self-drawn vector icons** (status & messages / markers / files & devices / media / directions / priorities / people / smileys), covering all 75 FreeMind 1.0.1 `BUILTIN` identifiers plus 19 local extension icons. Nodes can stack multiple icons, matching FreeMind's `<icon BUILTIN="...">`:

- Add or remove icons from the category grid in the right-side style panel, the top "Icons" menu, or the "Icons" submenu of the context menu. Selected icons are highlighted, and all icons can be cleared in one click. Search by identifier/name and sort by group/identifier/name are supported.
- Common FreeMind aliases such as `messagebox_warning`, `closed`, `wait`, `Mail`, `desktop_new`, `knot`, and `up/down/left/right` are mapped automatically.
- Unknown icons are shown as purple labels, and their original names and order are preserved verbatim through save/reopen.
- **Custom icons (T37)**: import bitmap icons (PNG / JPEG / GIF / WebP / BMP, ≤2MB and ≤1024×1024); they are saved under `icons/` next to the map. Missing or invalid files fall back to a generic shape without losing the name or reference; they migrate with the "Images and attachments" resources. SVG / ICO are not supported, and unreferenced custom icons are not cleaned up automatically.
- All icons are drawn by this project (MIT); no GPL image assets from FreeMind are used. The canvas, style panel, and SVG/PNG/JPEG export share the same icon primitives.

![Icon picker](assets/icons.png)

## Rich text and images

![Rich text and images demo](assets/rich.png)

Nodes can be stored as `<richcontent TYPE="NODE">` just as in FreeMind, and are laid out and painted directly by the application:

- **Text styles**: bold / italic / underline / strikethrough, text color, font size and headings, local font families (monospace / Song / Kai / YaHei, etc.), hyperlink styling, unordered and ordered lists (including nesting), and tables.
- **Images**: `<img src="...">` supports relative paths, absolute paths, `file://`, and `data:` URIs (PNG / JPEG / GIF / WebP / BMP); images occupy a line of their own in a node.
- **Rich-text editor**: use the menu "Edit → Edit rich text…", the context menu's "Edit rich text…", or double-click / press `F2` on a rich-text node. The toolbar can wrap the selection, insert images, and set local fonts, links, and lists, with a live preview underneath.
- **Preserving unknown fragments**: saving titles preserves tables, unknown HTML fragments, and the `<head>`/`<body>` wrapper instead of silently downgrading to plain text when no known style is present. The T27 sample `t27-richtext.mm` was reopened in FreeMind 1.0.1 to check local fonts, colors, bold/italic, underline, strikethrough, links, and ordered/unordered lists.
- **Docked notes panel (T28)**: a collapsible rich-text notes panel at the bottom; the original notes dialog is retained. Drafts are bound to the node, so switching selection or tabs never mixes them; Cancel/collapse restores the saved note. Saving updates only `note`/`note_html` and never touches the title's `rich_html` or `LINK`. Simple tables preview live; complex tables are read-only.
- **Image persistence**: once the map has a saved file path, inserted images are copied into the `images/` directory next to the map and referenced by relative paths; for unsaved maps they are staged in memory and written to `images/` on save (auto-numbered names avoid overwrites).
- **Export**: SVG emits styled `<text>/<tspan>` and `<image>`; local images are embedded as data URIs, while remote images keep their URLs. PNG/JPEG export uses offscreen whole-map rendering (see the export section).
- **Fallback**: the `TEXT` attribute is kept in sync as plain text for compatibility. Find and replace use the displayed plain text of rich-text titles. Content without formatting falls back to a regular node automatically.

![Rich-text editor](assets/rich-editor.png)

> Limitations: The rich-text editor uses HTML markup plus a toolbar (not a full WYSIWYG editor); alignment and some complex styling remain incomplete, tables are shown read-only or with simplified previews, and complex tables are not editable. Remote images are not loaded in the UI. See `assets/rich-demo.mm` (with image `assets/rich-sample.png`).

## Features

- **FreeMind compatibility**
  - Reads `.mm` files (FreeMind 0.8 / 0.9 / 1.0+ and files generated by Freeplane).
  - Node attributes: `TEXT`, `POSITION`, `FOLDED`, `COLOR`, `BACKGROUND_COLOR`, `LINK`, `STYLE`.
  - Child elements: `font`, `icon`, `cloud`, `edge`, `richcontent` NOTE/NODE, `attribute`, `arrowlink`.
  - Unknown `map`/`node` attributes and unknown child elements are preserved verbatim; encrypted node attributes are retained; other content that cannot be fully preserved is listed and confirmed before saving.
  - Automatic encoding detection: UTF-8 (with BOM) and legacy GB18030/GBK files.
  - Saves standard UTF-8 `.mm` files that FreeMind / Freeplane can open directly.
- **Efficient editing**
  - Double-click or `F2` for multi-line editing (`Shift+Enter` inserts a newline, `Enter` confirms); `Tab` adds a child and `Enter` adds a sibling.
  - Quick entry: `Insert` adds a child, `Shift+Enter` inserts a sibling above; typing directly with a node selected starts editing (appends to the end of the existing text; `Esc` cancels without leaving an empty node); `F5` or the Edit/context menu inserts the current UTC time; global shortcuts are suppressed while an IME composition/candidate session is active.
  - Hierarchy editing: insert parent (Edit menu / context menu), `Alt+←` promotes, `Alt+→` demotes. Demoting attaches the node under the previous sibling while preserving its subtree, order, IDs, and references. The menu items are disabled for the root or when no valid target exists; each operation is a single undo step.
  - Multi-select: `Ctrl+click` toggles a node; `Shift+click` selects a contiguous range of siblings under the same parent. Canvas and outline highlight selections in sync; a plain click returns to single selection. Batch color (background; Edit/context menu) and batch delete (`Delete`/context menu) each create one undo step. Batch delete only removes top-level selected nodes and never the root.
  - Marquee and range commands: `Shift`+drag on empty canvas starts a marquee (plain blank drag / middle-button drag still pans; `Ctrl/Cmd` adds the marquee result to the current selection). The Edit menu's "Select" offers Select All (`Ctrl+A`), Select Siblings (all siblings), Direct Children (next level only), and Entire Branch (the node and all descendants).
  - `Alt+↑ / Alt+↓` moves a node up or down among its siblings.
  - Delete but keep children: `Shift+Delete`, the Edit menu, or the context menu. Direct children are promoted in their original order to the original position (children of root-level nodes inherit the branch side). References affected by the operation are confirmed first; the root is disabled; one undo restores the original tree and arrows.
  - Drag a node with **three drop zones** (before/after the target as a sibling, into the target as a child, or onto a root's left/right side to switch branch direction). With a multi-selection, dragging any selected node moves the whole group; hold `Ctrl` to copy the group. Dropping into the dragged node's own subtree or any source node's subtree is blocked for the whole group, and cyclic/invalid drops are rejected without modifying the document.
  - `Ctrl+C / X / V` copies, cuts, and pastes full subtrees. With multiple selected nodes, the root is ignored, duplicate ancestors are removed, and top-level nodes are processed in document order; each operation creates a single undo step. The system clipboard interoperates as well: you can paste external indented outlines or Markdown lists, and Windows CRLF line endings do not break internal subtree paste.
  - Batch insert common parent: select multiple nodes and choose "Insert common parent" from the Edit/context menu; all top-level selected nodes are grouped at the first target's position, preserving IDs, subtrees, notes, and references, as one undo step.
  - `Ctrl+Shift+C` copies node plain text (replacing the system clipboard and the internal subtree clipboard); `Ctrl+D` quickly duplicates a branch as the next sibling.
  - Sorting: the Edit/context menu can stably sort siblings or children by text (case-insensitive), natural numbers (`A2` before `A10`), or date (`YYYY-MM-DD` / `YYYY/MM/DD` / `YYYY.MM.DD` / `YYYY年M月D日`). Missing dates sort last.
  - Split and merge: `Ctrl+Shift+K` while editing splits a node at the cursor (grapheme clusters/emoji sequences are aligned to a safe boundary; the original node keeps its subtree, notes, and ID, while the new sibling takes the tail text and visual style). The Edit/context menu can merge adjacent siblings (single selection merges with the next sibling; multiple selected contiguous siblings; if several nodes have notes, a preview appears first; arrow links and `LINK="#ID"` references are retargeted to the retained node, as one undo step). Merging is refused for rich-text nodes, multiple distinct `LINK`s, conflicting extension attributes, or non-contiguous selections; the first node's visual style wins.
  - `Ctrl+F` finds node text, rich text, and notes live, highlights matches, expands folded ancestors, and jumps to the match; `Ctrl+H` opens the search bar with the replace row expanded, and `Ctrl+F` switches back to find-only.
  - The search field scope can be "Title + Notes / Title only / Notes only" (default Title + Notes), and shows "current/total nodes · N matches". Matching is case-insensitive and literal; rich-text titles are searched using their displayed plain text.
  - Replace: "Replace current" replaces only the first occurrence in the current matching node (within the same node, the title takes priority; after replacing, the selection moves to the current or next match); "Replace all" replaces every occurrence in the current scope with a single undo step. An empty query, no match, or a replacement that produces no change does not modify the document or create an undo step; replacement is refused while a node edit is active or a confirmation dialog is open. When replacing a rich-text title or formatted notes would degrade them to plain text, a warning appears first and a second confirmation is required; the original `<head>`/`<body>` wrapper is preserved and the body is rebuilt as plain text. Replacing a title never touches notes, and replacing a note never touches the title's rich text.
  - Advanced find (T22): switch the search range between "Whole map" and "Current branch" (the branch includes descendants hidden inside collapsed nodes), and enable "Case-sensitive" and "Regex". Invalid expressions such as malformed regexes show a red error in the search bar and hide stale matches. A virtual-scrolling result list shows matches (title + ancestor path, with a notes-only marker); click an entry or use the up/down buttons to jump. Search jumps temporarily unfold folded ancestors; closing the search, clearing conditions, hiding results, or switching branches restores the previous folded state, and manual folding is not overwritten. Undo snapshots and saving exclude temporary unfolds. When Regex, Case-sensitive, or Current branch is active, replacement is disabled with a hint; the default T06 replacement behavior is unchanged.
  - Chinese search (T72): the search bar offers "Pinyin" (full pinyin + initials, on by default), "Simplified/Traditional" (query and text are compared as simplified without modifying the original), and "Natural sort" (titles in pinyin order, numeric segments by value); for example `xmgl` finds "项目管理". It works with whole map/current branch, case-sensitive/regex, conditional filtering, and tab isolation; replacement always operates literally on the original text.
  - Node context menu plus a collapsible right-side **properties and style panel**: visually edit icons, colors, font size/bold-italic, clouds, straight/curved edges, and cross-branch arrow links (`<arrowlink>`).
  - `Ctrl+E` edits the note and hyperlink (FreeMind `NOTE` / `LINK`); the node shows `N` / `L` badges on its right with hover previews; `Ctrl+Enter` opens `http/https/mailto` links safely.
  - **Rich-text nodes**: bold/italic/color/font size/heading/list/link/image; open via the menu, context menu, or double-clicking a rich-text node to use the rich-text editor (toolbar + live preview). See "Rich text and images" above.
  - Undo/redo (120 snapshots), collapse all / expand all, and balance left/right.
  - Drop `.mm` / `.opml` / `.md` files directly onto the window to open them; recently opened files are remembered.
  - Automatic backup before switching documents, periodic silent draft backups, and atomic temporary-file writes protect against accidental actions or interruptions.
- Draft recovery: on startup or via "File → Recover drafts…", backups are listed with source, time, and a node preview. Restore a backup as a new unsaved document without overwriting the original file or deleting the backup; named files, untitled documents, and legacy backups with no source are marked separately.
- External change protection: before saving, the current file is checked by content fingerprint. If it was changed or deleted externally, or another instance is editing it, saving pauses with a "Save Conflict" dialog: reload (backing up unsaved changes first), Save As, or Cancel. The external file is never overwritten; reopening the same path reuses the current document.
- Version history: "File → Version history…" lists snapshots of named files (recorded after successful saves and during editing at intervals or manually; default interval 300 seconds, keeping the latest 30 versions per source, adjustable in the window). Diffs by stable IDs show added/deleted/modified/moved nodes, and a selected non-root branch can be restored to its old content and old position (including its subtree, as one undo step). Only expired history entries with `kind=history` metadata and a matching source are cleaned up; drafts, other sources, and files without metadata are left untouched. Restored snapshots keep their IDs; root nodes, newly added nodes, and stable-ID conflicts are rejected. Nodes without an explicit `ID` do not have stable identities across sessions.
- **Tabs and sessions (T24/T25)**
  - Multi-tab editing: each tab keeps its own map, layout, file path, dirty flag, undo/redo, selection, search, note/rich-text editing, pending dialogs, zoom/pan, draft/history timestamps, disk fingerprint, and cross-instance lock; switching tabs never mixes state.
  - The tab bar below the toolbar shows file names (or "Untitled"), pin markers, and `*` for unsaved changes, and supports click-to-switch, drag reordering, right-click pin/unpin, × close, ＋ new, and ↺ restore recently closed. `Ctrl+Tab` / `Ctrl+Shift+Tab` cycle tabs, `Ctrl+W` closes the active tab, and `Ctrl+Shift+T` restores the most recently closed tab; pinned tabs stay first and must be unpinned before they can be closed.
  - Closing a dirty tab offers "Save and close / Don't save and close / Cancel"; on exit, every dirty tab is saved in turn and any failure aborts the exit. On startup the previous tab order, pinned state, active tab, and per-tab zoom/pan are restored (missing or corrupt files are skipped with a notice); recent files and favorites are stored separately, and reopening an already-open file switches to its existing tab.
  - Limits: sessions do not restore selection, undo stacks, or search; untitled/unsaved tabs reopen as blank pages (rely on draft recovery); only the active tab is auto-saved and gets timed history snapshots; the session is written while idle, so a crash may lose the last view change; per-button mouse/touch behavior and the Android tab bar have not been manually verified.
- **Attributes, timestamps, and conditional filtering (T40/T41/T23)**
  - Custom attributes: add/edit/delete key-value pairs, reorder them, choose overwrite or allow duplicate appends, and batch-assign to the selection in one undo step; duplicate keys in old files are preserved, and save/reopen stays consistent.
  - Timestamps: display and read/write FreeMind `CREATED` / `MODIFIED` (usually UTC milliseconds, with legacy seconds supported); editing updates only the affected nodes, while browsing, searching, exporting, and save-as resource migration do not change timestamps.
  - Conditional filtering: icon (specific/any), color (text/background/any), creation/modification time (within N days / older than N days), and custom attribute (key exists or key-value equals), combined with AND/OR. Presets can be saved/loaded/deleted. Applying a filter shows only matches and their ancestors; clearing restores the full view. Filtering changes only the view; batch operations act only on explicitly selected nodes, and export includes nodes hidden by the filter.
- **Media and attachments (T29–T31)**
  - Image input (T29): choose a local file, drag in, or paste a screenshot (text clipboard takes priority); images in unsaved documents are staged in memory, written under `images/` next to the map on save, and rewritten to relative paths with auto-numbered names to avoid overwrites.
  - Display (T30): scale to the width/height attributes at the original aspect ratio, cache thumbnails by tier, zoom in (double-click/preview/attachment list), show a placeholder for missing files, and relocate them; SVG/PNG/JPEG export and reopening keep display sizes consistent.
  - Resource management (T31): "File → Images and attachments…" lists attachments; Save As migrates relative/external resources and rewrites references without deleting the original external files; cleaning unreferenced `images/` files previews first and moves them to a backup directory; "Pack as ZIP…" / "Unpack ZIP…" use Stored/Deflate and reject path traversal and overwrites.
- **Appearance, edges/clouds, and icons (T32/T35/T36)**
  - Node appearance: font family/size/bold-italic, text/background/border colors (HEX/RGB), bubble/fork shapes, border and line width, wrapping and max width, padding, and one-click reset; the canvas aligns with SVG/PNG/JPEG export, and supported fields survive save/reopen.
  - Edges and clouds: edge shape, dashed/dotted lines, line width; cloud fill and shape; unknown styles are preserved and exported consistently with the UI.
  - Icons are described under "Icons" above: 94 built-in icons (all 75 FreeMind 1.0.1 identifiers + 19 local extension icons), with search/sort/remove, and unknown names/order preserved.
- **Format painter, map themes, and templates (T33/T34)**
  - Format painter: copy node appearance, apply it to the selection, apply by level, or batch-clear appearance; one undo step, changing only appearance and not text/links/notes; disabled in read-only mode; there is no persistent format-rule set.
  - Map themes are separate from UI light/dark: Classic / Business / Colorful / Print / Custom; Custom defines only the canvas background, root fill, and primary color (branch colors are derived from the primary color). Map themes affect the canvas and SVG/PNG/JPEG export, but not offline HTML export; UI light/dark is independent and persisted.
  - Content templates: File → New from template offers Meeting, Project, Study, and SWOT; it always creates a copy and never modifies the template. Template bodies are Chinese and remain readable when English translations are missing.
- **Links, arrows, and clones (T38/T39/T42)**
  - Link manager (T38): extra links can be stored beside the primary `LINK` in the `<freemind-rs-links>` extension; the manager adds/removes links, sets the primary link, generates `#ID` links by choosing in-map nodes, and copies in-map/cross-map node links. Supports in-map, cross-map `.mm#ID`, relative files/directories, and external resources; missing targets show a notice, and opening external resources requires confirmation; `Ctrl+Shift+←/→` goes back/forward (cross-tab history, not written to documents/sessions).
  - Limits: extra links are lost when FreeMind 1.0.1 re-saves the file, leaving only the primary `LINK`; opening external resources is not automatically verified.
  - Arrow editor (T39): edit and read back direction (preset/custom start and end arrows), color, shape (CUBIC_CURVE/LINE/FLOW, etc.), and start/end inclination control points; preserves `DESTINATION` and unknown extension attributes (including T05 arrow `ID`s); folded arrows reappear after expansion; invalid targets still go through T04 save-risk handling.
  - Limits: no canvas drag handles for arrows/control points; some `SHAPE` values may be ignored by FreeMind.
  - Clone nodes (T42): `Ctrl+Shift+D` or the menu/context menu creates a clone distinct from a normal copy, bidirectionally synchronizing subtrees (including internal links, arrows, and extra-link remapping); detaching makes nodes independent; nested/overlapping clones are forbidden; on conflict, lost members, cycles, or failed mirror validation, the relation is detached and each member's original data is kept.
  - Limits: the synchronization relationship exists only at runtime and is not written to `.mm`; after reopening, each member is an independent node; folding, positions, and member timestamps are not synchronized.
- **Outline, hierarchy folding, focus, and read-only (T46–T49)**
  - Hierarchy folding (T46): expand to N levels, recursively expand the current branch, fold other branches, show only the current path, and restore the previous state; hidden nodes remain in the document.
  - Focus and read-only (T47): focus uses the current node as a temporary root with a breadcrumb, parent/whole-map navigation, `Home`, and `F11` fullscreen; exiting restores the view, and temporary focus never changes the original tree. Read-only mode forbids edits, undo/redo, and saving while navigation, selection, copying, search, and export remain available.
  - Exclusive outline editing (T48/T49): enter from the top-bar "Outliner" button; inline rename, `Enter` adds, `Tab` demotes, `Shift+Tab` promotes, multi-line paste, drag-row reordering, and batch notes; shares selection/folding/undo with the canvas, and after exiting, Tab on the canvas still adds a child.
- **Command table, preferences, and command palette (T61/T62)**
  - A unified command table is shared by menus, shortcuts, Help (`F1`), and the command palette, with a default FreeMind-compatible scheme. Preferences (`Ctrl+,`) allow rebinding one shortcut per command (replacing all default aliases); conflicting combinations execute nothing and show a hint, and defaults can be reset. Global commands (find/replace, preferences, command palette, help) and canvas commands are separated by context.
  - Preferences configure node/UI font sizes, wrap width, backup interval, history versions, view, and theme, plus the UI language; drafts are written only after clicking "Apply", and Cancel changes nothing; bad configuration values fall back item by item with diagnostics. The command palette (`Ctrl+Shift+P`) searches and executes commands and shows why disabled commands are unavailable.
  - Limits: fine-grained style/icon/link/template content operations still use panels/windows and do not each have a CommandId/shortcut; macOS physical modifier keys have not been tested on real hardware.
- **Chinese input and internationalization (T71/T73)**
  - Chinese input (T71): IME candidate confirmation does not accidentally commit/cancel, and releasing edit focus avoids dropped text; CJK punctuation line-breaking rules, mixed CJK/Latin, and emoji grapheme clusters are preserved; CJK font preference and fallback chain keep the default emoji font; Chinese paths, GBK opening, and UTF-8 saving; input/hit tests cover 125/150/200% zoom.
  - Localization (T73): "View → UI language" supports Follow system / Simplified Chinese / English and is persisted; 1833 English entries (including T70 async status, `--perf-t70` messages, T57 PDF, and T59/T60 print prompts) cover main menus, panels, dialogs, status messages, and errors. Switching language only changes the UI and does not alter documents, notes, search, undo stacks, caches, or shortcuts; low-level parse/export errors, specific built-in icon names, template bodies, and the embedded UI of offline HTML fall back to readable Chinese; the optional offline spell checker is not implemented.
- **Split view and cross-map drag-and-drop (T26)**
  - View → Left/right split (or a tab's context menu) is a fixed 50/50 split (6 px gap, no draggable divider, no independent tab bar per pane); each pane shows one tab's document. Click a pane or press `F6` to switch focus; the focused pane determines the target of menus, shortcuts, search, undo, save, close, and export; the tab bar switches the focused pane's document.
  - Cross-map drag-and-drop copies the whole subtree by default (source unchanged, one undo step in the target): supports regular drop zones, multi-selected top-level groups, and root-level drops; dragging the source root is rejected. New runtime IDs are allocated, file IDs and arrow links are cleared; images and custom icons are copied into the target's `images/` and `icons/` without overwriting same-named files, and failures roll back the whole operation; relative attachments referenced by node `LINK`s are not migrated.
  - Split-view sessions save the other pane's document and the focused side; following T25, untitled page content, selection, and undo stacks are not saved.
  - Limits: fixed 50/50 split without a draggable divider or per-pane tab bar; cross-map drag only copies, never moves; only Windows desktop is verified.
- **Memory and async (T70)**
  - Opening, saving, exporting, and saving a branch as a separate `.mm` for named documents run on background threads. Each task records the originating tab `uid` and content version `map_rev`, and its result is applied only if the tab still exists, the version is unchanged, and the task was not cancelled; otherwise the stale result is discarded. Closing a tab cancels its tasks, and switching tabs/editing/reopening/changing focus never writes old results back. Async save preserves the T12 conflict, T14 history, T22 search/folding, T29–T31 media, and T37 custom-icon semantics, falling back to synchronous file writing for resource migration, missing icons, and similar paths.
  - Undo/redo now uses structurally shared incremental snapshots (`UndoStack`, 120 steps), preserving map-level state, clone groups, search folding overrides, and filter-hidden conventions. For a 100k-node wide/deep tree with 120 undo steps, the working set drops from about 8.2 GiB to about 162 MiB (the old mode stops at its 110/120-step budget).
  - Benchmarks: `--perf-t70 undo old|new <wide|deep> <nodes> [--steps 120] [--budget-mib 6144]` and `--perf-t70 ops <wide|deep> <nodes> [--reps 3] [--svg]` (requires `--features perf`); async save UI-commit blocking drops from about 133 ms to about 36 ms (measured on Windows).
  - Limits: some save paths remain synchronous (Save a copy, first save of an untitled document, resource migration, missing icons, save-risk confirmation); two UI whole-map clones (~36 ms at 100k) and undo pop (~63–67 ms) remain; cancellation is cooperative with a tiny write-order race; performance was measured only on Windows, not Linux/macOS.
- **View and layout**
  - Two layout modes: **two-way mind map (left/right branches)** and **logic chart (everything expands to the right)**.
  - **Automatic wrapping of long text** (default maximum width 280 px, with a one-click toggle).
- Auto-Pan follows navigation/editing; mouse-wheel zoom follows the pointer; on touch screens, pinch to zoom and drag with two fingers to pan, with status-bar + / - / Fit buttons; drag blank canvas / middle-button drag to pan; fit to window.
  - Large-map rendering and caches (T69): viewport culling (subtree bounds, batched tree-edge culling, 2 px minimap grid deduplication); incremental layout (node measurement fingerprint cache, reused output containers and work areas); cross-frame text measurement cache; cross-frame minimap shape cache; outline panel and exclusive-outline virtualization. Incremental layout matches the old full layout bit for bit, and caches invalidate on filtering/projection/theme/icon/clone changes. Dirty-subtree-only relayout is not implemented, and the ignored performance benchmarks were not rerun after the latest integration (earlier same-machine data is reused).
  - **Light paper / dark eye-care** UI themes are separate from the map theme (Classic/Business/Colorful/Print/Custom); UI preferences are persisted automatically.
  - Toggleable **left outline panel** and **bottom-right interactive minimap**.
  - Automatically loads system CJK fonts on Windows / macOS / Linux; the experimental Android build uses system-font candidate paths.
- **Import and export**
  - **Import**: Markdown outlines (`#` headings, indented lists, `>` quoted notes, links), OPML 2.0, and JSON / CSV node data (`id` / `parent_id` / `order` / `text` / `note` fields; UTF-8/GBK auto-detection; duplicate IDs, missing parents, cycles, and multiple/no roots report their source line).
  - **TXT / HTML / directory import (T52)**: TXT uses leading indentation (space = 1 column, Tab = 4 columns; Markdown markup is not stripped); structured HTML supports nested `ul/ol/li`, `h1`–`h6`, `p`, `br`, and `a href` (complex HTML is not guaranteed); directory trees are scanned read-only first and confirmed in a preview window (default max depth 8, backend limit 64, UI slider 0–16; optional files, default node cap 20000; symlinks and cyclic directories are skipped). On encoding failure you can cancel or force a lossy UTF-8/GB18030 import; cancel/failure leaves the current map unchanged.
  - **XMind read-only import (T54)**: supports XMind 8/2013 `content.xml` and XMind Zen/2020–2024 `content.json`; maps sheets, topic hierarchy, titles, external links, and plain-text notes; provides multi-sheet selection, a preview, and an unsupported-content report, and replaces the current map only after confirmation; does not map theme styles, labels, markers, images, tasks, summaries, boundaries, relationships, or internal links, and **does not promise full compatibility**; the source file is read-only.
  - **Export**: a unified Export Settings dialog first selects the scope (whole map / selected branch), folding (expand all [default] / keep current folding), and whether to include notes (outline notes, note badges, and the note appendix; on by default); then exports PNG / JPEG (whole-map offscreen rendering independent of window size; default 2×, or 0.1–16× / explicit width or height; PNG may use a transparent background, JPEG composites on white; max 16384 px per side and 32 million pixels total, with a feasible size reported when exceeded), SVG (vector, with rich-text styles and embedded images, wrapping, edges, clouds, arrow links, badges, optional note appendix), PDF (T57, single-page vector: selectable/copyable text that stays crisp when zoomed; edges, clouds, node shapes, built-in icons, arrows, badges, folding markers, and the note appendix are vector; rich-text images and custom icons are bitmap XObjects; bundled Noto Sans SC subset font with fsType-permitted TrueType(glyf) fallback; shares scope/fold/notes/theme options; GUI "PDF Document…" with default file name `mindmap.pdf`; command table `export.pdf`, allowed read-only, T70 async), OPML 2.0, Markdown outlines, and offline HTML (a single self-contained file: static outline + inline-script interactive map with offline search, zoom/pan, folding, and notes; no external resources, and no scripts embedded in the map are executed).
  - **Branch and insert**: File → Export also offers "Save branch as .mm…" (keeps the branch's descendants, notes, and internal arrows without modifying the current document; a non-root branch does not copy map-level unknown XML/attributes) and "Insert map (.mm)…" (inserts another `.mm` as a subtree under the currently selected node, modifying only the active tab's document, with the source read-only and one-step undo; insertion clears `file_id` and arrow links, and internal arrows are not remapped).
  - Command-line batch export: `--export svg|pdf|opml|md|html|png|jpeg` (`jpg` is a JPEG alias); `pdf` produces a single-page vector PDF and ignores `--scale`/`--width`/`--height`/`--transparent`; `--notes-appendix` applies to svg/pdf/png/jpeg. The old three-argument usage keeps its legacy semantics (no note appendix for SVG), with new options `--branch <1-based preorder|file ID|unique title>`, `--current-fold`, `--expanded`, `--no-notes`, `--notes-appendix`, `--scale <factor>`, `--width <px>`, `--height <px>`, `--transparent`.
  - Export limits: exports only read the active document and do not modify the map, undo stack, or dirty flag; switching/closing tabs, creating/opening, or import replacement resets the export settings. PDF (T57) export is still single-page with no internal pagination (print pagination is provided by T59 print preview, merged into main); it has no PDF link annotations or title metadata; custom icons are bitmap XObjects subject to T37 import limits; rich-text `font-family` maps to the embedded Noto Sans SC and bold/italic are synthesized; rare characters/emoji are skipped when no permitted fallback font is available and there is no UI missing-glyph warning; CFF-outline system fallback is unsupported; `--scale`/`--width`/`--height`/`--transparent` have no effect on PDF; filter-hidden content is still exported as the full document. The old canvas screenshot PNG path is retained but normal export no longer triggers it.
  - **Print preview and system printing (T59/T60, merged in `5b8a9c5`)**: File → Print Preview (`Ctrl+P`) supports A4/A3, portrait/landscape, millimeter margins, single-page fit, and multi-page tiling; the same `PrintPlan` drives per-page bitmap preview, multi-page PDF output, and page-number validation; command table, T70 async, and virtual print files; default is "print fixed whole map + all expanded". The T60 Windows slice supports winspool device enumeration/default device, page range, cancellation (background generation/before writing to disk; cannot be cancelled after submitting to the OS), and no-printer/missing-device/submit-failure prompts; system printing hands off via ShellExecuteW `"printto"` to the default PDF-associated program, and non-Windows supports print-to-file only.
  - **Printing limits (T59/T60)**: fixed whole-map/all-expanded layout; page seams may split nodes; per-page 360 px thumbnails are rebuilt continuously; temporary print PDFs remain under `%TEMP%\freemind-rs-print` and are not auto-cleaned; real mouse buttons are not individually click-tested (screenshot/offscreen-render verification); T60 is only partially complete (not complete) — real physical printers are unverified (requires a system PDF program supporting printto; this machine has no physical printer), non-Windows system printing is not implemented (print-to-file only), and submissions to the OS cannot be cancelled.

> **Release status**: The latest official release is still **v0.4.0**. `v0.5.0` has version numbers updated (`Cargo.toml`/`Cargo.lock`, `android/rust/Cargo.toml`/`Cargo.lock` = 0.5.0; `android/app/build.gradle` `versionCode 5` / `versionName 0.5.0`), but it is **not tagged or released yet**; the planned v0.5.0 assets and checksums below are not available until release and will be updated then. T57 vector PDF is complete with limitations; T59 print preview is complete with limitations (merged into main), T60 system printing is partially complete (Windows slice merged; real devices untested, non-Windows system printing is not implemented, and it is not marked complete); T79 release acceptance and T80/T81 packaging/install await post-release verification and are not marked complete. Current `main`/`origin/main` is `5b8a9c5` (pushed; includes T59/T60), with `cargo test --locked` at 461 passed, 3 ignored (464 total); CI run 49870461025 passed all three platforms (Linux: fmt + Clippy + test; Windows/macOS: test).

## Download

### Currently released: v0.4.0 (historical)

Download the v0.4.0 archive for your platform from [Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest) and run it after extracting:

| Platform | Archive | Notes |
| --- | --- | --- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | Single-file `freemind-rs.exe`; unsigned, so Windows SmartScreen may warn on first run |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | Requires the system's X11/Wayland and OpenGL environment |
| macOS (Apple Silicon) | `freemind-rs-macos-arm64.zip` | Unsigned; run `xattr -dr com.apple.quarantine freemind-rs` before first launch |
| Android (debug APK) | `freemind-rs-<version>-android-debug.apk` | Experimental; debug-signed and ready to sideload; touch and soft-keyboard support; requires Android 7.0 (API 24) |

Each desktop archive contains the executable, the example map `demo.mm`, the README, and the LICENSE; the Android debug APK and the desktop archives are built and uploaded by the same release workflow. v0.4.0 does not include T05 or later features, nor T57 PDF, the Windows installer, SHA256SUMS, or the font license file.

### Planned for v0.5.0 (update at release)

- Three-platform portable archives (`freemind-rs-windows-x86_64.zip`, `freemind-rs-linux-x86_64.tar.gz`, `freemind-rs-macos-arm64.zip`) and the Android debug APK (names unchanged); each portable archive adds `licenses/OFL-NotoSansSC.txt`.
- Optional per-user Windows installer `freemind-rs-<version>-windows-x86_64-setup.exe` (**planned, not downloadable yet**).
- `SHA256SUMS`: the release job generates and uploads it for all assets of the release; after release verify with `sha256sum -c SHA256SUMS` or `python packaging/generate_checksums.py <assets-dir> --check`.
- The actual GitHub Release workflow has not run yet; the assets, install/upgrade behavior, and checksums need verification after the v0.5.0 release.

### Optional Windows installer (from v0.5.0, pending release verification)

The installer is built with Inno Setup 6.3+ (the script reuses an installed version or downloads fixed 6.7.3 with SHA-256 verification). Behavior and limits:

- Per-user installation to `%LOCALAPPDATA%\Programs\freemind-rs`, writing HKCU only and requesting no administrator rights.
- Desktop shortcut and `.mm` association are both unchecked by default. When `.mm` association is selected, it becomes the default only if the system has no existing default `.mm` handler; otherwise it only registers "Open with" and does not override the existing default. The association can be removed during an upgrade.
- Upgrades preserve the `AppId`, install directory, user preferences (`%APPDATA%\freemind-rs`), and user maps; uninstall removes only program files, its own shortcuts, and its association entries, never preferences or maps.
- The installer wizard is English with Chinese task descriptions. `freemind-rs.exe` and the installer are **unsigned** (SmartScreen may warn); the Android APK remains debug-signed.
- Local Windows verification covered the 6-step install/associate/upgrade to test version 99.0.0/unassociate/uninstall lifecycle, clean Chinese-path portable smoke, and checksum generation/check; the actual GitHub Release workflow has not run. Linux/macOS installers are not built; the Android APK does not yet include the font license file. See [packaging/README.md](packaging/README.md). T80/T81 remain unverified and are not marked complete.

## Build and run

```powershell
# Run during development
cargo run --release -- assets/demo.mm

# Build (single-file exe; LTO + strip + opt-level=z enabled)
cargo build --release
# Output: target\release\freemind-rs.exe
```

Requirements: Rust 1.80+, Windows / Linux / macOS (this repository is primarily verified on Windows). Android build instructions are below (experimental).

Version: `Cargo.toml` / `Cargo.lock` and `android/rust/Cargo.toml` / `Cargo.lock` are upgraded to `0.5.0`; Android `android/app/build.gradle` uses `versionCode 5` / `versionName 0.5.0`. It is not tagged or released yet.

### PDF export dependencies and bundled font license (new in 0.5.0)

- T57 adds pure-Rust dependencies `pdf-writer 0.16.0`, `ttf-parser 0.25.1`, and `subsetter 0.2.6` (with `variable-fonts` disabled; TrueType `glyf` path only), plus transitive `ryu 1.0.23`; all are MIT OR Apache-2.0, with no new system libraries; the release binary grows by about 1.64 MB.
- Bundled font: `assets/fonts/NotoSansSC-Regular-gb2312.ttf.gz` (Noto Sans SC Regular, all GB2312 Han characters + common Latin ranges, gzip TTF, 1,512,149 bytes; SIL OFL 1.1); license text at `assets/fonts/OFL-NotoSansSC.txt`; it is subset again at runtime for the glyphs actually used in an export.
- The three-platform portable archives and the Windows installer will include `licenses/OFL-NotoSansSC.txt` at v0.5.0 release (pending verification); the Android APK does not yet include that license file, a known limitation.

### Android (experimental)

The repository includes a minimal Android Gradle shell (`android/`, using GameActivity). The Rust library is built by the `android/rust` wrapper crate for `arm64-v8a` / `x86_64`, Gradle produces a debug APK, and the app has been launched on the user's Android device. The top menu and bottom status bar reserve space for system bars/display cutouts, and system-keyboard Chinese input with candidate commits is confirmed working in an Android device screenshot (the desktop build keeps crates.io winit 0.30.13). The canvas now supports two-finger pinch zoom and two-finger pan, and touch devices show + / - / Fit buttons in the status bar (desktop zoom interactions are unchanged; these new touch gestures still need on-device confirmation). Android file picking (SAF), app-private storage paths, clipboard integration, and other platform adaptations remain to be done. See [android/README.md](android/README.md) for build steps, requirements, and known limitations.

## Command-line export

```powershell
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export opml assets/demo.mm demo.opml
freemind-rs --export md   assets/demo.mm demo.md
freemind-rs --export html assets/demo.mm demo.html
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export png  assets/demo.mm branch.png --branch 2 --current-fold --width 2000
```

Runs without a window. It measures text using an offscreen egui context, so SVG layout matches the UI; `html` produces a single-file offline HTML page (inline CSS/JS and map data, no external resources), `png`/`jpeg` produce whole-map offscreen bitmaps (default 2×, independent of window size; `jpg` is a JPEG alias), and `pdf` produces a single-page vector PDF (selectable/copyable text; `--scale`/`--width`/`--height`/`--transparent` have no effect, and `--notes-appendix` appends the notes appendix). The interactive offline HTML view supports offline search, up/down navigation, zoom/pan, fit to window, collapse/expand, and node details; rich-text titles/notes and images fall back to plain text.

> The Windows release build uses the GUI subsystem (no console window flashes on double-click); in command-line mode it attaches to the parent terminal for output. In a PowerShell batch script, if you need to wait synchronously for export completion, append a pipeline (for example `.\freemind-rs.exe --export svg assets/demo.mm demo.svg | Out-Host`) or use `start /wait` from CMD.

## Shortcuts

| Action | Shortcut |
| --- | --- |
| New / Open / Save | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` |
| Save As | `Ctrl+Shift+S` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Y` |
| Preferences / Command palette / Help | `Ctrl+,` / `Ctrl+Shift+P` / `F1` |
| Quit | `Ctrl+Q` |
| Switch tabs | `Ctrl+Tab` / `Ctrl+Shift+Tab` (cycle) |
| Close / restore closed tab | `Ctrl+W` / `Ctrl+Shift+T` |
| Pin / unpin tab | Tab context menu or "File" menu (pinned tabs stay first and are not closed by `Ctrl+W`) |
| Copy / Cut / Paste subtree | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` |
| Copy node plain text | `Ctrl+Shift+C` |
| Quick duplicate branch | `Ctrl+D` (copies as the next sibling) |
| Drag-copy / group move | Hold `Ctrl` while dragging a node to copy it; with a multi-selection, dragging any selected node moves the whole group, and `Ctrl`-dragging copies the group |
| Sort siblings / children | Edit or context menu: Text / Natural / Date |
| Find node | `Ctrl+F` (`Enter` / `Shift+Enter` to jump; while the replace row is open, switches back to find-only; in the search bar you can switch Whole map / Current branch, Case-sensitive, Regex, Pinyin/Simplified-Traditional/Natural sort, and the result list) |
| Find and replace | `Ctrl+H` expands the replace row; "Replace current" replaces one occurrence at a time, "Replace all" is one undo step |
| Edit text / new line | Double-click or `F2` (`Shift+Enter` inserts a newline while editing; rich-text nodes open the rich-text editor) |
| Edit rich text | Menu "Edit → Edit rich text…" / node context menu / double-click a rich-text node |
| Add child / sibling below | `Tab` or `Insert` / `Enter` |
| Insert sibling above | `Shift+Enter` |
| Direct typing | Select a node and start typing (appends to the end of the existing text; `Esc` cancels) |
| Insert current time | `F5` (when not editing; UTC); while editing, use the Edit/context menu |
| Split node at cursor | `Ctrl+Shift+K` while editing; the original node keeps its subtree/notes/ID; CJK and emoji sequences are never cut in the middle |
| Merge adjacent siblings | Edit or context menu; a single selection merges with the next sibling, a multi-selection merges contiguous siblings; multiple notes are previewed first |
| Insert parent / common parent | "Edit" menu / context menu; "Insert common parent" appears for multiple selected nodes |
| Promote / demote | `Alt+←` / `Alt+→` |
| Multi-select | `Ctrl+click` toggles; `Shift+click` selects contiguous siblings under the same parent |
| Batch clipboard | With multiple selected, `Ctrl+C / X / V`: root ignored, ancestor duplicates removed, document order, single undo |
| Marquee select | `Shift`+drag on empty canvas; `Ctrl/Cmd` adds the marquee result to the existing selection; plain blank drag / middle-button drag still pans |
| Range selection | Edit menu "Select": Select all `Ctrl+A` / Select siblings / Direct children / Entire branch |
| Batch color / batch delete | "Batch color" in the Edit menu or context menu; with multiple selected, `Delete` / context menu "Delete selected nodes" |
| Move siblings up / down | `Alt+↑` / `Alt+↓` |
| Delete node | `Delete` |
| Delete but keep children | `Shift+Delete` (primary selection only; confirmation if references are affected) |
| Collapse / expand | `Space` |
| Edit note / link | `Ctrl+E` |
| Open node link | `Ctrl+Enter` |
| Create clone / detach clone | `Ctrl+Shift+D` / Edit or context menu "Detach clone" |
| Link back / forward | `Ctrl+Shift+←` / `Ctrl+Shift+→` (cross-tab history) |
| Split-pane focus / fullscreen / go to root | `F6` / `F11` / `Home` |
| Context/style menu | Right-click a node |
| Navigate by direction | Arrow keys (auto-pan follows) |
| Pan / zoom | Desktop: drag blank canvas (or middle-button drag / minimap drag) / mouse wheel; touch: two-finger drag / pinch, or status bar + / - / Fit |
| Fit window / 100% / zoom | `Ctrl+Shift+F` / `Ctrl+0` / `Ctrl+=` / `Ctrl+-` |

## Project structure

```
src/
├── main.rs       Thin desktop/CLI entry point (calls lib.rs)
├── lib.rs        Library entry: shared GUI startup, CLI dispatch and export option parsing (Android entry lives in the android/rust wrapper)
├── app.rs        Core app state, commands, clipboard, search, preferences, tabs/split view, filtering, and file operations
├── canvas.rs     Canvas rendering (viewport culling), three-zone drag/drop, context menu, inline editing, arrow drawing, and minimap
├── ui.rs         Menu bar, toolbar, search bar, outline/notes/attributes/filter/preferences/command-palette panels and dialogs
├── model.rs      Node-tree data model and tree operations (attributes, timestamps, links, clones, filtering, search)
├── mm.rs         FreeMind .mm parsing and serialization (extension fields, icons/timestamps/links retained)
├── import.rs     OPML 2.0 / Markdown / clipboard outline / JSON / CSV / TXT / HTML / directory tree / read-only XMind import
├── layout.rs     Mind-map and logic-chart layout, incremental layout cache, and subtree bounds
├── theme.rs      UI light/dark, map themes, node appearance, and edge/cloud styles
├── icons.rs      94 built-in icons (75 from FreeMind 1.0.1 + 19 local extensions), custom icon import, and SVG output
├── rich.rs       Rich-text HTML parsing/rendering, image loading/caching, and SVG output
├── text.rs       Cross-platform system fonts, font fallback chain, auto-wrap, and cross-frame text measurement cache
├── media.rs      Image/attachment resource management, save-as migration, unreferenced cleanup, and ZIP pack/unpack
├── commands.rs   Unified command table, shortcut resolution/conflict detection, and command search
├── templates.rs  Built-in content templates (Meeting/Project/Study/SWOT)
├── i18n.rs       UI language, system-language detection, and missing-translation fallback
├── i18n_data.rs  Chinese/English UI resources (1833 entries, including T70 async/benchmark, T57 PDF, and T59/T60 print messages)
├── zh.rs         Chinese-search helpers (pinyin/initials and simplified/traditional normalization)
├── async_task.rs T70 background tasks (async open/save/export/print preview, cancellation, and generation records)
├── undo.rs       T70 structurally shared incremental undo snapshots (120 steps)
├── platform.rs   Platform glue (file dialogs; Android safe-area insets, file picking pending SAF)
├── export.rs     SVG / OPML / Markdown / offline HTML / offscreen PNG / JPEG export (unified scope/fold/notes options; PDF lives in export_pdf.rs)
├── export_pdf.rs T57 single-page vector PDF export (Unicode-mapped text, OFL font subsetting, vector graphics, bitmap XObjects)
├── print.rs      T59/T60 print pagination model, per-page bitmap preview, multi-page PDF, and virtual/system printing
├── offline_html.rs  Single-file offline HTML (inline CSS/JS, static outline, and interactive map)
└── perf.rs       T68 performance baseline tool (`--perf` / `--perf-gui`, `perf` feature)
assets/
├── demo.mm       Example mind map
├── rich-demo.mm  Rich-text and image example
├── rich-sample.png Example image
└── fonts/        Noto Sans SC GB2312 subset font and OFL license (T57)
packaging/        Release packaging and verification scripts (Windows installer, portable smoke, SHA256SUMS; T80/T81; see packaging/README.md)
android/        Android Gradle project and wrapper (GameActivity shell, manifest; rust/ is the cdylib wrapper crate with a vendored winit Android IME patch)
```

## FreeMind compatibility notes

**Reading**: all common elements listed above are supported. Both rich-text nodes (`richcontent TYPE="NODE"`) and notes (`TYPE="NOTE"`) keep their original HTML and display text: NODE is rendered on the canvas with a common HTML subset (including local fonts, links, nested lists, and tables); NOTE is shown in the notes dialog and the docked notes panel, and original lists/links/styles are written back verbatim when not edited; the docked panel treats complex tables as read-only. `<head>/<style>` is not used for canvas display and is written back unchanged when not edited. Unknown `map`/`node` attributes, unknown child elements (including self-closing and nested elements), and FreeMind/Freeplane extensions are preserved verbatim and not executed. Encrypted nodes (`ENCRYPTED_CONTENT`) cannot be decrypted, but their original attributes are preserved intact. The T27 rich-text sample `t27-richtext.mm` was reopened in FreeMind 1.0.1 to check local fonts, colors, bold/italic, underline, strikethrough, links, and ordered/unordered lists.

**Writing**: outputs a standard `<map version="…">` and preserves the source version number. Nodes that already have an `ID` always keep it; an ID is generated only for an ID-less target referenced by an `arrowlink`, and unreferenced nodes are not bulk-assigned IDs. Copied subtrees receive new runtime IDs and their old file IDs are cleared to avoid duplicates. When an `arrowlink` target resolves, the current ID is written; otherwise the original `DESTINATION` is kept and flagged as a save risk.

**Save protection**: before saving, the app collects content that cannot be fully preserved and unresolved arrows (for example, unknown attributes on known child elements, duplicate `cloud`/`edge`/`richcontent`, elements missing required attributes) along with their counts, and opens a risk dialog. By default it does not overwrite; options are "Cancel", "Save a Copy…", or an explicit "Save Anyway". Cancel writes nothing and keeps the unsaved state; files without risks save directly.

**Icons**: 94 self-drawn vector icons (all 75 FreeMind 1.0.1 `BUILTIN` identifiers + 19 local extensions; status/markers/files/media/directions/priorities/people/smileys) support multiple icons per node, search, sorting, and removal; common FreeMind `BUILTIN` names and aliases are mapped automatically, and unknown icons are shown as purple labels with their original names and order preserved; the canvas, style panel, and SVG/PNG/JPEG export share the same primitives. Custom icons support PNG/JPEG/GIF/WebP/BMP bitmaps (≤2MB, ≤1024×1024), are stored under `icons/`, and migrate with resources; missing files fall back to a generic shape. SVG/ICO are not supported.

**Rich text and images**: the rich-text editor is based on HTML markup plus a toolbar (bold/italic/underline/strikethrough, five colors, local font families, links, ordered/unordered lists, insert image, convert to plain text) with a live preview. Editing the body preserves the original `<head>` and `<body>` wrapper and replaces only the body; tables and unknown fragments are not silently deleted. `<img>` supports relative paths, absolute paths, `file://`, and `data:` URIs (PNG/JPEG/GIF/WebP/BMP); each image occupies its own line. Remote `http(s)` images are never fetched (the canvas shows a placeholder and keeps the address; SVG keeps the remote href). Images inserted into a saved map are copied into the sibling `images/` directory and referenced by relative path; for unsaved maps they are staged in memory/absolute paths and written to `images/` on save (auto-numbered names avoid overwrites). The plain-text fallback `TEXT` is updated in sync; editing plain-text notes that had formatting first warns about possible loss and requires a second confirmation before saving. The T28 docked notes panel retains the notes dialog and supports simple-table previews; complex tables are read-only.

**Extensions and runtime-only relationships**: extra node links besides the primary `LINK` are stored in the `<freemind-rs-links>` extension; when FreeMind 1.0.1 re-saves the file, extra links are lost and only the primary `LINK` is retained. Opening external resources is not automatically verified. Clone synchronization exists only at runtime and is not written to `.mm`; saving writes a complete independent subtree for each clone member, so members reopen as independent nodes. Folding, positions, and member timestamps are not synchronized, and nested/overlapping clones are unsupported. The arrow editor edits start/end arrows, color, shape (`CUBIC_CURVE`/`LINE`/`FLOW`, etc.), and control points while preserving unknown extension attributes; some `SHAPE` values may be ignored by FreeMind, and invalid targets still go through T04 save-risk handling.

## Tests

```powershell
cargo test --locked
```

Current local results: `cargo test --locked` — **461 passed, 3 ignored** (464 total; the 3 ignored are the manual performance benchmarks `t69_大纲面板帧耗时基准`, `t69_增量布局性能基准`, and `t69_文字测量缓存性能基准`, not counted as passed; T57 adds 9, T59/T60 add 13). Composition: 168 baseline + 40 added in batch 18 (T24/T25 10, T52 9, T54 5, T55/T56 16) + 256 added by later integrations (including 25 from T70, 9 from T57, and 13 from T59/T60; 3 ignored). Locally 461 passed/3 ignored on Rust 1.100 under the English locale; `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `git diff --check` passed. Local `main` and `origin/main` are both `5b8a9c5` (verified 2026-12-17, pushed; includes T59/T60); v0.5.0 version numbers are bumped but it is not tagged or released; v0.4.0 is the latest official release and does not include T05 or later features. Remote CI: run 49870461025 (`5b8a9c5`) passed all three platforms (Linux: fmt + Clippy + test; Windows/macOS: test); `78fc9fb`'s run 49864295200 passed all three platforms; T57-era `593162b`'s run 49856942144 failed due to cross-platform assumptions in the font-license tests (Linux had no system fallback font; Windows used an unused-font Ref(0) assumption); after the `95cf252` fix Ubuntu/Windows passed and the macOS job was canceled after 15 minutes queued with no runner (infrastructure, not an assertion failure); the earlier `537f912` failure and `4033b85` fix records are retained; T05 run 49793894294 passed.

The T05 cross-validation with original FreeMind 1.0.1 passed, and its GitHub Actions CI run 49793894294 passed on ubuntu / windows / macos; sample provenance and results are in [T05_REAL_FREEMIND.md](freemind-rs-plan/T05_REAL_FREEMIND.md).

Coverage includes: tree operations (move/sibling sort/subtree paste/expand ancestors/search), hierarchy editing (insert parent/promote/demote, preserving IDs and references), multi-selection (`Ctrl`/`Shift` same-parent ranges), marquee selection and range commands (`Shift`+drag on blank canvas, screen-rectangle hit-testing after zoom/pan, `Ctrl` append, select all/select siblings/direct children/entire branch) and batch color/delete (single undo, top-level only), batch move/copy (multi-select group drag/`Ctrl` group copy, root ignored and ancestor dedup, document order, insert common parent, cyclic/invalid drop targets rejected for the whole group, clipboard CRLF normalization, single undo), delete but keep children (order and position, reference confirmation, arrow cleanup, single undo), copy and sort (plain-text copy, `Ctrl+D` quick duplicate, `Ctrl`-drag copy, stable sibling/child sorting by text/natural number/date), split and merge (cursor split with grapheme/emoji boundaries, merge adjacent siblings, note preview, reference retargeting, refusal for non-adjacent/multi-link selections), quick entry (`Insert` add child, `Shift+Enter` sibling above, direct typing with IME composition protection, UTC time insertion, `Esc` cancels empty nodes), find and replace (T06: scope switching and match counts, single/all replacement, title priority, empty query/no-change not modifying the document, rich-text degradation confirmation without title/note overwrites, `Ctrl+H`/`Ctrl+F` switching), advanced find (T22: whole map/current branch including folded hidden descendants, case-sensitive and regex with invalid-expression recovery, result-list order and up/down navigation, temporary unfolding and fold restoration, undo/save excluding temporary unfolds), tabs and sessions (T24/T25: per-tab state isolation, tab-bar click/drag/pin/close/new/restore, `Ctrl+Tab`/`Ctrl+Shift+Tab`/`Ctrl+W`/`Ctrl+Shift+T`, cancelable close of dirty tabs, save-all on exit, session JSON restoring order/pinning/active tab/zoom/pan, reopening an already-open file reuses its tab, recent files and favorites stored separately), version history (full-ID snapshots, per-source retention limits with cleanup limited to files created by this app, ID-based diff of added/deleted/modified/moved nodes, single-branch restore with conflict rejection and arrow remapping, interval configuration), `.mm` parse and round-trip, ID/`LINK`/`arrowlink` preservation, NODE/NOTE raw preservation, unknown map/node XML and attributes, save-risk interception (cancel / save a copy / explicit save), GBK compatibility, OPML/Markdown/clipboard import, JSON/CSV import (fields and order, quotes/newlines, error line numbers, encoding, save round-trip), TXT/structured HTML/directory import (T52: indentation hierarchy, strict encoding detection and lossy import, limited HTML structures, read-only directory preview with depth/node caps and symlink/cycle skipping), read-only XMind import (T54: JSON/XML field mapping, multiple sheets, self-contained ZIP/DEFLATE with limits, unsupported-content report, preview confirmation and cancel leaving the map unchanged), unified export and high-resolution bitmaps (T55/T56: scope/fold/notes and note appendix, branch save as .mm, map insertion with read-only source and one-step undo, export-settings reset, legacy export default semantics, offscreen PNG/JPEG size/transparency/encoding/oversized feasible-size errors, window-size independence, CLI options and branch identifiers), two-way and logic-chart layout, wrapping and custom style export, offline HTML (T58: structure/self-containment, malicious content escaping, empty title and deep tree, error paths, sample smoke), rendering optimizations (T69: viewport culling matches full scan, subtree bounds, tree-edge endpoint culling, minimap grid dedup, drag-drop target/marquee start consistency, whole-frame rendering smoke), safe link validation, undo-stack state machine, atomic writes and failure/retry paths (close-cancel, save failure keeps the window open, backup before file switch, temp-file naming), draft recovery (backup scanning/source distinction/restore as a copy/corrupted backup rejection), external modification/deletion/second-instance conflicts and same-path reuse, and round-trips over the `samples/` library. Sample-library notes: [samples/README.md](samples/README.md).

Additional automated regression (T78): UTF-8 BOM and GB18030 four-byte decoding, fixed-seed random tree-operation invariants with two write/parse round-trips, OPML/Markdown empty titles and escaping, SVG empty layout and text escaping, 400-level deep-tree export and layout, export-entry error paths (unsupported format/missing input/unwritable output), and OPML/Markdown smoke tests for every sample. Per-batch required commands, coverage map, and unverified items are in [TEST_PLAN.md](freemind-rs-plan/TEST_PLAN.md).

Batch 19 integration coverage also includes: attributes, timestamps, and conditional filtering (T40/T41/T23: attribute add/edit/delete/reorder/duplicate handling/batch assign, CREATED/MODIFIED updating only affected nodes, filter AND/OR, preset persistence, filtered views with projection/read-only/export interactions); rich-text titles and docked notes (T27/T28: local font/link/list/table preservation, unknown-fragment retention, note-draft isolation and read-only guards, simple-table preview and complex-table read-only); media and attachments (T29–T31: image input/staging/display cache/zoom/missing fallback, save-as migration, unreferenced-cleanup preview, ZIP packing and safe unpacking); appearance/edges/clouds/icons (T32/T35/T36/T37: appearance fields, dashed/cloud styles, 94 built-in icons, custom bitmap icons, export alignment and read-only guards); format painter/map themes/templates (T33/T34: copy/apply/by-level/clear, theme separation and custom themes, template copies); links/arrows/clones (T38/T39/T42: multi-link round-trips and clearing, link navigation/history, arrow shapes and invalid targets, clone sync/detach/conflict retention/runtime-only relationships); hierarchy folding/focus/read-only/exclusive outline (T46–T49); command table/shortcuts/preferences/command palette (T61/T62: conflict detection, contexts, bad-config fallback, read-only disabled reasons); Chinese input/search/localization (T71–T73: IME protection, font fallback, pinyin/simplified-traditional/natural sort, English resources and fallback); split view and cross-map drag-and-drop (T26: focus isolation, subtree copy with resource migration/rollback, session restoration, tab maintenance); memory and async (T70: async open/save/export, uid+map_rev generation validation and cancellation, structurally shared incremental undo, `--perf-t70`, media/icon/clone/cache/split-view/i18n integration).

T57, T59/T60, and release preparation also cover: T57 vector PDF (single page; ToUnicode selectable/copyable text; vector edges/clouds/node shapes/built-in icons/arrows/badges/folding markers/note appendix; rich-text images and custom icons as bitmap XObjects; scope/fold/notes/theme; GUI/CLI/command table `export.pdf`/T70 async; `--export pdf`; 9 new i18n entries) via `export_pdf::tests::t57_*`, `app::tests::t57_*`, `commands::tests::t57_*`, and related tests (9 total); opened and Chinese text extracted in Xpdf 4.05 / Poppler 23.13.0 / MuPDF (PyMuPDF) / pypdf(strict); MuPDF checks on 6 samples found 0 text/image/drawing objects outside the page, 600 dpi Chinese/graphics are crisp, and `pdffonts` shows embedded subsets + ToUnicode. T59/T60 printing (merged in `5b8a9c5`): A4/A3, portrait/landscape, millimeter margins, single-page fit/multi-page tiling; the same `PrintPlan` drives per-page bitmap preview, multi-page PDF output, and page-number validation; File → Print Preview `Ctrl+P`, command table, T70 async, virtual print files; T60 Windows slice: winspool devices/default, page range, cancellation, error prompts, and ShellExecuteW `"printto"` handoff to the default PDF-associated program; 13 new tests and 55 new i18n entries (1833 total after T57 and printing); T59 is complete with limitations, T60 is only partially complete (real physical printers unverified, non-Windows print-to-file only, submissions to the OS cannot be cancelled, fixed whole-map/all-expanded layout, page seams may split nodes, per-page 360 px thumbnails rebuilt continuously, temporary print PDFs remain under `%TEMP%\freemind-rs-print` without auto-cleanup, real mouse buttons not individually click-tested). T80/T81 packaging preparation (pending release, not marked complete): `packaging/` delivers the optional Windows installer, three-platform portable clean Chinese-path smoke, `SHA256SUMS` generation/verification, and local 6-step install/associate/upgrade/unassociate/uninstall verification; local pkg-dev passed 448/3 tests, Clippy 1.100, release build, and actionlint on 95cf252; the actual GitHub Release workflow has not run and must be verified after the v0.5.0 release; Linux/macOS installers are not built, Windows exe/installer are unsigned, and the Android APK remains debug-signed without the font OFL license file.

Performance baseline (development only; not part of the default binary): T68 adds `--perf` / `--perf-gui` behind the `perf` feature, driven by [perf-baseline.ps1](freemind-rs-plan/perf-baseline.ps1), measuring startup, open, search, drag frames, and 120-step undo memory on 1k/10k/50k/100k wide and deep trees; T70 adds `--perf-t70` (`undo old|new <wide|deep> <nodes>`, `ops <wide|deep> <nodes>`) to compare whole-map snapshots with structurally shared incremental undo. Machine results, failure points, limits, and reproduction commands are in [PERF_BASELINE.md](freemind-rs-plan/PERF_BASELINE.md). Build: `cargo build --release --locked --features perf`. The tool does not change the default build. Batch 17 viewport culling, batched tree-edge submission, minimap grid dedup, and T69 incremental layout, cross-frame text/minimap caches, and outline virtualization are complete and correctness-tested; the 3 T69 `#[ignore]` performance benchmarks were not rerun after the latest integration (earlier same-machine data is reused). T70 implements structurally shared incremental undo (100k wide/deep 120-step working set ~8.2 GiB → ~162 MiB; old mode stops at the 110/120-step budget) and background async open/save/export (async save UI-commit blocking ~133 ms → ~36 ms, Windows measurements; some save paths remain synchronous, two UI whole-map clones ~36 ms, undo pop ~63–67 ms, cooperative cancellation with a tiny write-order race, Linux/macOS performance untested); dirty-subtree-only relayout is not implemented. Full before/after data, remaining items, and limits are in [CHANGELOG.md](freemind-rs-plan/CHANGELOG.md) and the [TODO](freemind-rs-TODO.md).

## License

The project code is licensed under [MIT](LICENSE) © 2026 jjoji9600-lang.

The T57 bundled font, Noto Sans SC Regular GB2312 subset, is licensed under **SIL OFL 1.1** (license text at `assets/fonts/OFL-NotoSansSC.txt`). The three-platform portable archives and the Windows installer will include `licenses/OFL-NotoSansSC.txt` at v0.5.0 release; the Android APK does not yet include that license file. The T57 dependencies `pdf-writer`, `ttf-parser`, `subsetter`, and transitive `ryu` are MIT OR Apache-2.0. See "PDF export dependencies and bundled font license" above and [assets/fonts/README.md](assets/fonts/README.md).
