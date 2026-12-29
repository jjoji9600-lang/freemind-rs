<div align="center">
  <img src="assets/app-icon.png" width="112" height="112" alt="freemind-rs 应用图标">
  <h1>freemind-rs</h1>
  <p><strong>用 Rust 编写的轻量级思维导图工具 · 原生兼容 FreeMind <code>.mm</code> · 本地离线 · MIT 开源</strong></p>
  <p>
    <strong>简体中文</strong> ·
    <a href="README_EN.md">English</a> ·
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
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-6b7280" alt="支持平台">
  </p>
  <img src="assets/screenshot.png" alt="freemind-rs 主界面">
</div>

## 🤖 让 AI 帮您设计思维导图

**以下提示词复制给 AI，让 AI 帮您设计思维导图：**

```text
你是一名思维导图设计专家。请先阅读并严格遵守技能文档 skills/freemind-rs-cli/SKILL.md（https://github.com/jjoji9600-lang/freemind-rs/blob/main/skills/freemind-rs-cli/SKILL.md）。

请根据我提供的主题或资料，为我设计一张结构清晰、重点突出的思维导图，并生成可被 FreeMind / freemind-rs 打开的 .mm 文件：
1. 围绕核心主题提炼 4–7 个一级分支，每个分支下再展开 2–5 个具体要点；使用简短关键词，避免大段文字，层级一般不超过 4 层。
2. 按“是什么 / 为什么 / 怎么做 / 风险与下一步”等逻辑组织内容，必要时用节点颜色或备注突出关键项。
3. 将导图保存为新的 UTF-8 .mm 文件（不要覆盖已有文件），文件名使用主题命名。
4. 获取 freemind-rs 二进制（任选其一）：优先使用环境中已有的 freemind-rs（PATH、当前目录、仓库根目录或解压包内）；没有则用 `cargo build --release --locked` 自行编译（产物位于 `target/release/freemind-rs(.exe)`）；也可以运行 `python skills/freemind-rs-cli/scripts/fetch_latest_release.py`（或手动从 https://github.com/jjoji9600-lang/freemind-rs/releases/latest 下载对应平台包）获取最新 Release 二进制。然后用它导出 SVG 或 PNG 预览（`freemind-rs --export svg|png ...`），确认退出码为 0 且输出文件存在且非空；如果以上方式都不可用，请直接输出完整的 .mm XML 内容。
5. 最后简要说明导图结构，并告诉我生成的 .mm 与预览文件路径。

我的主题是：<请在这里填写你的主题、受众和期望深度>
```

> 技能文档：[`skills/freemind-rs-cli/SKILL.md`](skills/freemind-rs-cli/SKILL.md) —— 同时包含命令行导出全部参数、分支选择、退出码、输出校验与批量导出说明。
>
> 获取二进制（任选其一）：使用现成的 `freemind-rs` / 自行 `cargo build --release --locked` 编译 / 运行 `python skills/freemind-rs-cli/scripts/fetch_latest_release.py` 下载最新 Release 对应平台二进制（也可手动从 Releases 下载）。

## ✨ 为什么选择 freemind-rs

| 卖点 | 说明 |
| :--- | :--- |
| ⚡ **原生轻量** | 基于 Rust + egui 的单个原生可执行文件；无 Electron、Java、Node.js、WebView。启动快、体积小、资源占用低。 |
| 🧩 **FreeMind 兼容** | 直接读写 `.mm`，兼容 FreeMind 0.8 / 0.9 / 1.0+ 与 Freeplane；自动识别 UTF-8 / GBK；颜色、图标、备注、富文本、属性、箭头、克隆、云框与未知 XML 均保留。 |
| 🎨 **中文体验** | 系统字体清晰渲染中文；GBK 自动识别；支持拼音 / 首字母搜索与简繁归一；应用界面内置简体中文与 English，README 提供 11 种语言。 |
| 🖼️ **富文本与图片** | 节点支持局部字体、颜色、粗斜体、下划线、列表、表格与图片；可直接粘贴剪贴板截图和常见格式图片，资源自动随导图保存到 `images/`。 |
| 🔒 **本地优先，数据安全** | 完全离线、无账号、无遥测；原子写入、外部修改冲突检测、草稿恢复、历史版本、只读模式与单实例编辑锁。 |
| 📦 **全流程效率** | 多标签页、左右分屏、专注模式、独占大纲编辑、层级折叠、条件过滤、搜索替换、命令面板、打印预览与多格式导入导出。 |

## 🖼️ 界面预览

| 富文本与图片 | 图标选择器 |
| :---: | :---: |
| ![富文本与图片](assets/rich.png) | ![图标选择器](assets/icon-picker.png) |
| **富文本编辑器** | **逐层收起 / 逐层展开** |
| ![富文本编辑器](assets/rich-editor.png) | ![逐层收起与逐层展开按钮](assets/fold-level-buttons.png) |

## ⬇️ 下载

前往 **[Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)** 下载最新版本。GitHub Actions 会自动为每个版本构建全部平台产物：

| 平台 | 文件 | 说明 |
| :--- | :--- | :--- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | 便携版，解压即用 |
| Windows x64 | `freemind-rs-*-windows-x86_64-setup.exe` | 可选按用户安装包，无需管理员权限 |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | 便携版 |
| macOS Apple Silicon | `freemind-rs-macos-arm64.zip` | 便携版 |
| Android | `freemind-rs-*-android-debug.apk` | 实验性，debug 签名 |
| 校验文件 | `SHA256SUMS` | 所有产物的 SHA-256 校验和 |

> Windows 可执行文件与安装包未签名（SmartScreen 可能提示），macOS 为未签名裸二进制（首次打开可能被 Gatekeeper 拦截），Android 为 debug 签名。请从 Releases 页面下载，并使用 `SHA256SUMS` 校验。

## 🚀 30 秒上手

1. 启动后**直接打字**：占位根节点“中心主题”会整体替换为你的主题。
2. `Tab` 添加子节点，`Enter` 添加兄弟节点，`Shift+Enter` 在上方插入兄弟；编辑节点时也可以直接按 `Tab` 提交并继续新建子节点。
3. 拖动节点：拖到目标上方或下方成为兄弟，拖到中部成为子节点，拖到根节点左右侧可切换分支方向；按住 `Ctrl` 拖动为复制。拖到画布边缘会自动平移。
4. 右键节点或空白画布打开完整菜单；选中节点后底部会出现快捷操作条。
5. `Ctrl+F` 搜索，`Ctrl+Shift+P` 打开命令面板，`F1` 查看全部快捷键。

## 🧰 核心功能

### 编辑与内容

- **画布与大纲双向同步**：左侧大纲面板、独占大纲编辑；多选、框选、批量改色 / 图标 / 云框 / 删除。
- **富文本节点与备注**：局部字体、文字颜色、粗斜体、下划线、删除线、链接、列表、表格、图片；底部常驻富文本备注面板。
- **图片**：直接粘贴剪贴板截图或 PNG / JPEG / GIF / WebP / BMP 图片文件，自动保存到导图同级的 `images/` 目录。
- **搜索、替换与过滤**：标题 / 备注、整图 / 当前分支、正则与区分大小写；按图标、颜色、时间、属性组合过滤（AND / OR）。
- **撤销 / 重做**：细粒度撤销，复杂操作一步回滚。

### 视图与效率

- **多标签页 + 左右分屏**：标签拖拽排序、固定、中键关闭；分屏对比、跨图拖拽复制。
- **专注模式**：以任意节点为临时根查看；面包屑导航；`Esc` 返回。
- **层级折叠**：逐层收起 / 逐层展开、展开至 1–4 层、仅显示当前路径、恢复原状态。
- **缩略图、点阵背景与主题**：浅色 / 深色界面；多套导图主题与自定义配色。
- **顺滑交互**：滚轮平滑缩放、拖拽边缘自动平移、悬停快捷添加、新手引导、保存 / 导出 toast 提示、窗口位置记忆。

### 文件、导出与安全

- **文件**：`.mm` 无损保存；未知 XML 属性与元素原样保留，无法完整保留的内容在保存前确认。
- **导入**：`.mm`、OPML、Markdown、JSON、CSV、TXT 缩进、结构化 HTML、目录树、XMind。
- **导出**：SVG、PDF、PNG、JPEG、离线单文件 HTML、Markdown、OPML；支持命令行批处理 `--export`。
- **打印**：打印预览、A4 / A3、边距、缩放、分页；支持系统打印或打印到文件。
- **数据安全**：原子写入、外部修改与多实例冲突检测、未保存草稿恢复、历史版本对比与恢复；完全离线，无遥测。

## 🧩 FreeMind 兼容性

- 读写 `.mm`（FreeMind 0.8 / 0.9 / 1.0+、Freeplane 生成文件），保存为标准 UTF-8 `.mm`，可直接用 FreeMind / Freeplane 打开。
- 支持节点文字、折叠、左右位置、颜色与背景、链接、样式、字体、图标、云框、连线、富文本标题与备注、属性、箭头；支持 `attribute_registry` / `attribute_layout`、`patterns.xml`、`.mmfilter` 与克隆节点。
- 自动识别 UTF-8（含 BOM）与 GB18030 / GBK 编码。
- 完整字段矩阵与已知边界见 [兼容性说明](freemind-rs-plan/COMPATIBILITY.md)。

## ⌨️ 常用快捷键

| 操作 | 快捷键 |
| :--- | :--- |
| 新建 / 打开 / 保存 / 另存为 | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| 新建子节点 / 兄弟节点 / 上方兄弟 | `Tab`（或 `Insert`） / `Enter` / `Shift+Enter` |
| 编辑节点 / 确认 / 换行 / 取消 | `F2` 或双击 / `Enter` / `Shift+Enter` / `Esc` |
| 搜索 / 查找替换 / 命令面板 / 帮助 | `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+P` / `F1` |
| 复制 / 剪切 / 粘贴 / 快速复制分支 | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` |
| 撤销 / 重做 | `Ctrl+Z` / `Ctrl+Y` |
| 升一级 / 降一级 | `Alt+←` / `Alt+→` |
| 上移 / 下移同级节点 | `Alt+↑` / `Alt+↓` |
| 折叠 / 展开当前节点 | `Space` |
| 适应窗口 / 放大 / 缩小 / 100% | `Ctrl+Shift+F` / `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| 删除节点 / 删除但保留孩子 | `Delete` / `Shift+Delete` |

> macOS 上以 `Cmd` 代替 `Ctrl`；完整快捷键可在应用内 `F1` 或命令面板查看与自定义。

## 💻 命令行导出

```bash
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export html assets/demo.mm demo.html
```

支持 `svg` / `pdf` / `png` / `jpeg` / `html` / `md` / `opml`，无需打开窗口即可批量导出；完整参数见 `freemind-rs --help`。

## 🛠️ 构建与测试

需要 Rust 1.80+。

```bash
git clone https://github.com/jjoji9600-lang/freemind-rs.git
cd freemind-rs

cargo run --release -- assets/demo.mm   # 运行应用
cargo test                              # 500+ 自动化测试
cargo build --release                   # 生成 target/release/freemind-rs(.exe)
```

- CI 覆盖 Windows / Linux / macOS：格式检查、Clippy、特性检查与测试。
- Release 工作流自动构建 Windows 便携版 / 安装包、Linux、macOS Apple Silicon 与 Android debug APK，并生成 `SHA256SUMS`。
- PDF 导出内嵌 Noto Sans SC 字体，采用 SIL Open Font License 1.1（见 [OFL-NotoSansSC.txt](assets/fonts/OFL-NotoSansSC.txt)）；Android 实验性工程位于 `android/`。

## 📚 文档

- [完整旧版手册（中文归档）](README_FULL_ZH.md) · [Full archived manual (English)](README_FULL_EN.md)
- [更新日志](freemind-rs-plan/CHANGELOG.md) · [兼容性矩阵](freemind-rs-plan/COMPATIBILITY.md) · [测试计划](freemind-rs-plan/TEST_PLAN.md)
- [发布记录](RELEASES.md) · [RELEASES_EN](RELEASES_EN.md) · [TODO / 路线图](freemind-rs-TODO.md)

## 📄 许可证

- 本项目代码与自绘图标采用 [MIT License](LICENSE)。
- PDF 导出嵌入的 Noto Sans SC 字体采用 [SIL Open Font License 1.1](assets/fonts/OFL-NotoSansSC.txt)。
- FreeMind 是独立项目；本项目与 FreeMind 官方无关联，`.mm` 为其公开文件格式，本项目独立实现兼容读写。

<div align="center">
  <p><strong>如果 freemind-rs 对你有帮助，欢迎 Star ⭐ 或提交 Issue / PR</strong></p>
  <p><a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest">下载最新版本</a> · <a href="README_EN.md">English</a></p>
</div>
