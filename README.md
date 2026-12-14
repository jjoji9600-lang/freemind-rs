# freemind-rs

用 **Rust + egui/eframe** 编写的桌面思维导图编辑器，兼容 **FreeMind `.mm`** 文件格式。
单文件原生程序，无 WebView、无 Node 依赖，同时支持命令行批量导出。

![界面截图](assets/screenshot.png)

## 功能

- **FreeMind 兼容**
  - 读取 `.mm`（FreeMind 0.8 / 0.9 / 1.0+、Freeplane 生成的文件）
  - 节点属性：`TEXT` `POSITION` `FOLDED` `COLOR` `BACKGROUND_COLOR` `LINK` `STYLE`
  - 子元素：`font` `icon` `cloud` `edge` `richcontent NOTE` `attribute` `arrowlink`
  - 未知属性原样保留，往返保存不丢信息
  - 编码自动识别：UTF-8（含 BOM）与 GB18030/GBK 老文件
  - 保存为标准 UTF-8 的 `.mm`，可直接用 FreeMind / Freeplane 打开
- **编辑**
  - 双击 / `F2` 编辑文字，`Tab` 加子节点，`Enter` 加兄弟节点
  - `Delete` 删除子树，`空格` 折叠 / 展开，方向键按方位跳转
  - 拖动节点挂到另一个节点下（自动阻止拖进自己的子树）
  - `Ctrl+E` 编辑备注与超链接（FreeMind `NOTE` / `LINK`），`Ctrl+Enter` 用浏览器打开链接
  - 撤销 / 重做（120 步快照），折叠全部 / 展开全部，左右均衡分配
  - 把 `.mm` 文件直接拖进窗口即可打开
  - 新建 / 打开前会把未保存内容自动备份到临时目录，避免误操作丢数据
- **视图**
  - 根节点居中、左右分支自动布局，贝塞尔连线
  - 滚轮缩放（跟随鼠标）、拖动空白或中键平移、适应窗口
  - 加载系统中文字体渲染中文，浅色纸张主题 + 每支一种配色
- **导出**
  - PNG（当前视图截图）、SVG（矢量，按布局坐标生成）
  - OPML 2.0（可导入 Xmind / 幕布 / Workflowy 等）
  - Markdown 大纲
  - 命令行批量导出：`--export svg|opml|md`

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

## 快捷键

| 操作 | 快捷键 |
| --- | --- |
| 新建 / 打开 / 保存 | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` |
| 另存为 | `Ctrl+Shift+S` |
| 撤销 / 重做 | `Ctrl+Z` / `Ctrl+Y` |
| 编辑文字 | 双击 或 `F2` |
| 添加子节点 / 兄弟节点 | `Tab` / `Enter` |
| 删除节点 | `Delete` |
| 折叠 / 展开 | `空格` |
| 编辑备注 / 链接 | `Ctrl+E` |
| 打开节点链接 | `Ctrl+Enter` |
| 按方位跳转 | 方向键 |
| 平移 / 缩放 | 拖动空白（或中键）/ 滚轮 |
| 适应窗口 / 100% | `F` / `Ctrl+0` |

## 项目结构

```
src/
├── main.rs      入口：GUI 启动、命令行导出
├── app.rs       应用状态、画布绘制、交互、菜单与文件操作
├── model.rs     节点树数据模型与树操作（移动 / 删除 / 增补）
├── mm.rs        FreeMind .mm 的解析与序列化
├── layout.rs    思维导图自动布局（左右分支、子树块垂直居中）
├── theme.rs     配色、节点外观、图标样式
├── text.rs      系统字体加载与文本测量
└── export.rs    SVG / OPML / Markdown / PNG 导出
assets/
└── demo.mm      示例导图
```

## FreeMind 兼容性说明

**读取**：支持上表所有常见元素。富文本节点（`richcontent TYPE="NODE"`）会降级为纯文本；
加密节点（`ENCRYPTED_CONTENT`）内容无法解密，按普通节点处理。

**写出**：输出标准 `<map version="…">` 结构，保留原文件的版本号；
节点存在箭头链接时自动写出 `ID` 属性；`arrowlink` 目标会在保存时重新解析，
悬空链接会被丢弃。

**图标**：FreeMind 的 `BUILTIN` 图标用彩色圆 + 符号近似渲染（idea / help / info /
warning / button_ok / button_cancel / attach / bookmark / clock 等），未知图标显示为紫色圆点。

## 测试

```powershell
cargo test
```

覆盖：树操作、`.mm` 解析 / 序列化往返、GBK 兼容、布局几何关系、导出格式。
