# freemind-rs

[![CI](https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/jjoji9600-lang/freemind-rs)](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)

用 **Rust + egui/eframe** 编写的桌面思维导图编辑器，兼容 **FreeMind `.mm`** 文件格式。
单文件原生程序，无 WebView、无 Node 依赖，同时支持命令行批量导出。

![界面截图](assets/screenshot.png)

## 图标

内置 **40 个自绘矢量图标**（状态与提示 / 标记 / 文件与设备 / 媒体 / 方向 / 优先级），节点可叠加多个图标，与 FreeMind 的 `<icon BUILTIN="...">` 一致：

- 右侧样式面板的分类网格、顶部「图标」菜单、右键「图标」子菜单都可添加/移除图标，已选图标高亮，支持一键清除
- `messagebox_warning`、`closed`、`wait`、`Mail`、`desktop_new`、`knot`、`up/down/left/right` 等常见 FreeMind 别名自动映射
- 未知图标以紫色标签显示，写入 `.mm` 时原名完整保留
- 图标全部为项目自绘图形（MIT），未使用 FreeMind 的 GPL 图片资源；画布、样式面板与 SVG 导出共用同一套图元

![图标选择面板](assets/icons.png)

## 富文本与图片

![富文本与图片演示](assets/rich.png)

节点可以像 FreeMind 一样保存为 `<richcontent TYPE="NODE">`，由项目直接排版绘制：

- **文字样式**：粗体 / 斜体 / 下划线 / 删除线、文字颜色、字号与标题、项目符号列表、超链接样式
- **图片**：`<img src="...">` 支持相对路径、绝对路径、`file://` 与 `data:` URI（PNG / JPEG / GIF / WebP / BMP）；图片在节点中独占一行
- **富文本编辑器**：菜单「编辑 → 编辑富文本…」、右键「编辑富文本…」，或双击 / `F2` 富文本节点；上方工具栏可包裹选区、插入图片，下方实时预览
- **图片落盘**：地图已保存时，插入的图片自动复制到地图同级的 `images/` 目录并写成相对路径；未保存时使用绝对路径
- **导出**：SVG 输出带样式的 `<text>/<tspan>` 与 `<image>`，本地图片以内嵌 data URI 写入，远程图片保留 URL；PNG 导出即所见画布
- **回退**：`TEXT` 属性同步为纯文本用于搜索与兼容；无格式内容自动降级回普通节点

![富文本编辑器](assets/rich-editor.png)

> 限制：富文本编辑器使用 HTML 标记 + 工具栏（不是完整所见即所得）；表格、对齐、字体族等复杂样式不参与渲染。远程图片不在界面中加载；备注仍为纯文本。示例见 `assets/rich-demo.mm`（配图 `assets/rich-sample.png`）。

## 功能

- **FreeMind 兼容**
  - 读取 `.mm`（FreeMind 0.8 / 0.9 / 1.0+、Freeplane 生成的文件）
  - 节点属性：`TEXT` `POSITION` `FOLDED` `COLOR` `BACKGROUND_COLOR` `LINK` `STYLE`
  - 子元素：`font` `icon` `cloud` `edge` `richcontent NOTE/NODE` `attribute` `arrowlink`
  - 未知属性与加密节点属性原样保留，往返保存不丢信息
  - 编码自动识别：UTF-8（含 BOM）与 GB18030/GBK 老文件
  - 保存为标准 UTF-8 的 `.mm`，可直接用 FreeMind / Freeplane 打开
- **高效编辑**
  - 双击 / `F2` 多行编辑（`Shift+Enter` 换行，`Enter` 确认），`Tab` 加子节点，`Enter` 加兄弟节点  - `Alt+↑ / Alt+↓` 上下调整同级节点顺序
  - 拖动节点支持**三区落点**（插入到目标前/后为兄弟、挂入为子节点、拖到根节点左/右切换分支方向，自动阻止拖入自身子树）
  - `Ctrl+C / X / V` 复制/剪切/粘贴完整子树，并与系统剪贴板联动（支持直接粘贴外部缩进大纲或 Markdown 列表）
  - `Ctrl+F` 实时查找节点文字、富文本与备注，高亮匹配项并自动展开折叠祖先居中跳转
  - 右键节点上下文菜单 + 可收起的**右侧属性与样式面板**：可视化编辑图标、颜色、字号/粗斜体、云框、直线/曲线连线与跨分支箭头链接（`<arrowlink>`）
  - `Ctrl+E` 编辑备注与超链接（FreeMind `NOTE` / `LINK`），节点右侧显示 `N` / `L` 徽标并支持悬停预览，`Ctrl+Enter` 安全打开 `http/https/mailto` 链接
  - **富文本节点**：粗体/斜体/颜色/字号/标题/列表/链接与图片；通过菜单、右键，或双击富文本节点打开富文本编辑器（工具栏 + 实时预览），详情见上文「富文本与图片」
  - 撤销 / 重做（120 步快照），折叠全部 / 展开全部，左右均衡分配
  - 支持直接拖入 `.mm` / `.opml` / `.md` 文件打开，记录最近打开的文件列表
  - 切换文档前自动备份 + 定时静默草稿备份 + 临时文件原子写入，防止误操作或中断丢数据
- **视图与排版**
  - 两种布局模式：**双向思维导图（左右分支）** 与 **逻辑结构图（全向右展开）**
  - **长文本自动折行**（默认最大 280px，可一键开关）
  - 导航/编辑自动跟随滚动（Auto-Pan）、滚轮缩放（跟随鼠标）、拖动空白/中键平移、适应窗口
  - **浅色纸张 / 深色护眼**双主题切换，自动持久化界面偏好
  - 可切换的**左侧大纲树面板**与**右下角交互缩略图（Minimap）**
  - 跨平台自动加载系统中文字体（Windows / macOS / Linux）
- **导入与导出**
  - **导入**：Markdown 大纲（`#` 标题、缩进列表、`>` 引用备注、链接）与 OPML 2.0
  - **导出**：PNG（仅裁剪纯净导图画布，自动隐藏浮层）、SVG（矢量，含富文本样式与内嵌图片、折行、连线、云框、箭头链接、徽标）、OPML 2.0、Markdown 大纲
  - 命令行批量导出：`--export svg|opml|md`

## 下载

从 [Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest) 下载对应平台的压缩包，解压后直接运行：

| 平台 | 压缩包 | 说明 |
| --- | --- | --- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | 单文件 `freemind-rs.exe`；未签名，首次运行可能出现 SmartScreen 提示 |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | 需要系统自带 X11/Wayland 与 OpenGL 环境 |
| macOS (Apple Silicon) | `freemind-rs-macos-arm64.zip` | 未签名，首次运行前执行 `xattr -dr com.apple.quarantine freemind-rs` |

压缩包内含程序、示例导图 `demo.mm`、README 和 LICENSE。

## 构建与运行

```powershell
# 开发运行
cargo run --release -- assets/demo.mm

# 打包（单文件 exe，已开启 LTO + strip + opt-level=z）
cargo build --release
# 产物：target\release\freemind-rs.exe
```

要求：Rust 1.80+，Windows / Linux / macOS（本仓库主要在 Windows 上验证）。

## 命令行导出

```powershell
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export opml assets/demo.mm demo.opml
freemind-rs --export md   assets/demo.mm demo.md
```

无窗口运行，内部用离屏 egui 上下文测量文字，SVG 布局与界面一致。

> Windows Release 版为 GUI 子系统（双击不弹黑框），命令行模式下会自动附着父终端输出；在 PowerShell 批处理脚本中若需同步等待导出完成，可附加管道（如 `.\freemind-rs.exe --export svg assets/demo.mm demo.svg | Out-Host`）或在 CMD 中使用 `start /wait`。

## 快捷键

| 操作 | 快捷键 |
| --- | --- |
| 新建 / 打开 / 保存 | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` |
| 另存为 | `Ctrl+Shift+S` |
| 撤销 / 重做 | `Ctrl+Z` / `Ctrl+Y` |
| 复制 / 剪切 / 粘贴子树 | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` |
| 查找节点 | `Ctrl+F`（`Enter` / `Shift+Enter` 跳转） |
| 编辑文字 / 换行 | 双击 或 `F2`（编辑中 `Shift+Enter` 换行；富文本节点会打开富文本编辑器） |
| 编辑富文本 | 菜单「编辑 → 编辑富文本…」/ 右键节点 / 双击富文本节点 |
| 添加子节点 / 兄弟节点 | `Tab` / `Enter` |
| 上移 / 下移同级顺序 | `Alt+↑` / `Alt+↓` |
| 删除节点 | `Delete` |
| 折叠 / 展开 | `空格` |
| 编辑备注 / 链接 | `Ctrl+E` |
| 打开节点链接 | `Ctrl+Enter` |
| 右键样式与快捷菜单 | 右键点击节点 |
| 按方位跳转 | 方向键（自动跟随滚动） |
| 平移 / 缩放 | 拖动空白（或中键 / 缩略图）/ 滚轮 |
| 适应窗口 / 100% / 缩放 | `F` / `Ctrl+0` / `Ctrl+=` / `Ctrl+-` |

## 项目结构

```
src/
├── main.rs      入口：GUI 启动、Windows 终端附着、命令行导出
├── app.rs       应用核心状态、命令、剪贴板、搜索、偏好持久化与文件操作
├── canvas.rs    画布渲染、三区拖拽、右键菜单、内联编辑、箭头拾取与缩略图
├── ui.rs        菜单栏、工具栏、搜索条、左侧大纲面板、右侧样式面板与弹窗
├── model.rs     节点树数据模型与树操作（移动 / 排序 / 子树粘贴 / 搜索）
├── mm.rs        FreeMind .mm 的解析与序列化
├── import.rs    OPML 2.0 / Markdown / 剪贴板缩进大纲导入
├── layout.rs    思维导图与逻辑图双模式自动布局
├── theme.rs     浅色/深色主题配色、节点外观与连线样式
├── icons.rs     40 个内置图标的矢量图元、别名映射与 SVG 输出
├── rich.rs      富文本 HTML 解析/渲染、图片加载缓存与 SVG 输出
├── text.rs      跨平台系统字体加载（含粗体族）与自动折行文本测量
└── export.rs    SVG / OPML / Markdown / 纯净画布 PNG 导出
assets/
├── demo.mm      示例导图
├── rich-demo.mm 富文本与图片示例
└── rich-sample.png 示例图片
```

## FreeMind 兼容性说明

**读取**：支持上表所有常见元素。富文本节点（`richcontent TYPE="NODE"`）保留原始 HTML，画布按常用 HTML 子集渲染（粗体/斜体/下划线/删除线、颜色、字号、标题、列表、链接、图片）；`<head>/<style>` 中的内容不参与显示，未在编辑器中修改时随原始 HTML 原样写回；加密节点（`ENCRYPTED_CONTENT`）内容无法解密，但原属性会完整保留不丢失。

**写出**：输出标准 `<map version="…">` 结构，保留原文件的版本号；
节点存在箭头链接时自动写出 `ID` 属性；`arrowlink` 目标会在保存时重新解析，悬空链接会被丢弃。

**图标**：内置 40 个自绘矢量图标（状态/标记/文件/媒体/方向/优先级），支持多图标叠加；
常见 FreeMind `BUILTIN` 名称与别名自动映射，未知图标以紫色标签显示且原名原样保留；
画布、样式面板与 SVG 导出共用同一套图元。

**富文本与图片**：富文本编辑器基于 HTML 标记 + 工具栏（粗体/斜体/下划线/删除线、5 种颜色、插入图片、转为纯文本）并提供实时预览；在编辑器中保存后会重写为 `<html><head></head><body>…`。`<img>` 支持相对路径、绝对路径、`file://` 与 `data:` URI（PNG/JPEG/GIF/WebP/BMP），图片独占一行；远程 `http(s)` 图片不发起网络请求（画布显示占位并保留地址，SVG 保留远程 href）。地图已保存时插入的图片复制到地图同级 `images/` 目录并使用相对路径；未保存地图时使用绝对路径。纯文本回退 `TEXT` 会同步更新。

## 测试

```powershell
cargo test
```

覆盖：树操作（移动/同级排序/子树粘贴/展开祖先/搜索）、`.mm` 解析与往返、GBK 兼容、OPML/Markdown/剪贴板导入、双向与逻辑图布局、折行与自定义样式导出、安全链接校验、撤销栈状态机与原子写文件。

## 许可证

[MIT](LICENSE) © 2026 94zuocom

