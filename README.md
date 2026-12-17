# freemind-rs

**简体中文** | [English](README_EN.md)

[![CI](https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/jjoji9600-lang/freemind-rs)](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)

用 **Rust + egui/eframe** 编写的桌面思维导图编辑器，兼容 **FreeMind `.mm`** 文件格式。
单文件原生程序，无 WebView、无 Node 依赖，同时支持命令行批量导出。

![界面截图](assets/screenshot.png)

## 项目趋势

![项目趋势：自动测试与 i18n 词条增长](assets/project-trend.svg)

从 v0.2.0 到 v0.6.2，静态自动测试数由 34 增至 518，英文 i18n 词条自 v0.5.0 引入后由 1,867 增至 2,164。数据按各版本 release tag 源码统计。

## 逐层收起与逐层展开

![逐层收起/逐层展开按钮](assets/fold-level-buttons.png)

顶栏「适应窗口」后新增 **「逐层收起」** 与 **「逐层展开」** 两个按钮（「视图」菜单同步提供入口），对齐 FreeMind 1.0.1 `UnfoldAll` 的 Alt+滚轮阶段算法（`FoldOneStage` / `UnfoldOneStage`）；不需要使用 Alt+滚轮，直接点击即可（v0.6.2 新增）：

- **逐层收起**：每次从最外层（最深可见层）向内收起一层；反复点击可逐层收拢整棵树，直到只剩根节点与已折叠的一级子节点。
- **逐层展开**：每次从最内侧（最浅折叠边界）向外展开一层；反复点击可逐层展开整张导图。
- 两个方向都作用于整张导图，**根节点始终展开**；每次实际改变折叠状态的操作只产生一条撤销，无变化时不写撤销/脏标记；只读模式拒绝；改变折叠状态时清空搜索临时展开备份。命令面板提供同名命令（`FoldOneLevel` / `UnfoldOneLevel`），默认不绑定快捷键。
- 验证：新增 3 项 `fold_levels` 测试（逐层推进、撤销/只读/搜索备份、命令分发）；顶栏截图由 eframe 帧缓冲捕获，未做真实鼠标点击手测。

## 图标

内置 **94 个自绘矢量图标**（状态与提示 / 标记 / 文件与设备 / 媒体 / 方向 / 优先级 / 人员 / 表情），覆盖 FreeMind 1.0.1 的全部 75 个 `BUILTIN` 标识并保留 19 个本地扩展图标，节点可叠加多个图标，与 FreeMind 的 `<icon BUILTIN="...">` 一致：

- 顶部「图标」改为开关按钮，点击打开/关闭独立图标选择小窗（`Alt+I` 亦可开关）：点击图标即给节点添加/移除，可连续点选多个，小窗保持打开；小窗底部可移除最后图标、清除全部图标、导入自定义图标…；右侧样式面板的分类网格与右键「图标」子菜单仍保留添加/移除/清除/排序入口，已选图标高亮；支持按标识/名称检索、按分组/标识/名称排序
- 图标小窗限制（v0.6.1 已发布）：未做真实鼠标点击手测（截图由 eframe 帧缓冲捕获；仅无头渲染冒烟与领域测试，需用户实际点测）；未实现 FreeMind 弹窗的方向键选择/Enter 确认/底部实时名称描述条（现有悬停 tooltip 与检索/排序）；单击后保持打开而非自动关闭；首次默认位置在右上区域、不随选中节点锚定；无 Esc 关闭/最近使用/收藏；调色板高度仍上限 240 滚动；顶部旧「图标」下拉菜单被小窗开关取代（清除/导入移入小窗与右侧/右键入口）
- `messagebox_warning`、`closed`、`wait`、`Mail`、`desktop_new`、`knot`、`up/down/left/right` 等常见 FreeMind 别名自动映射
- 未知图标以紫色标签显示，写入 `.mm` 时原名完整保留；未知图标的原名与顺序在保存重开后不变
- **自定义图标（T37）**：可导入 PNG / JPEG / GIF / WebP / BMP 位图图标（≤2MB、≤1024×1024），保存到地图同级 `icons/` 目录；缺失或非法文件以通用图形回退，文件名与引用不丢失；随「图片与附件」的资源迁移一起复制。不支持 SVG / ICO，未引用的自定义图标不会自动清理
- 图标全部为项目自绘图形（MIT），未使用 FreeMind 的 GPL 图片资源；画布、样式面板与 SVG/PNG/JPEG 导出共用同一套图元

![图标选择小窗（v0.6.1）](assets/icon-picker.png)

## 富文本与图片

![富文本与图片演示](assets/rich.png)

节点可以像 FreeMind 一样保存为 `<richcontent TYPE="NODE">`，由项目直接排版绘制：

- **文字样式**：粗体 / 斜体 / 下划线 / 删除线、文字颜色、字号与标题、局部字体族（等宽 / 宋体 / 楷体 / 雅黑等）、超链接样式、无序与有序列表（含嵌套）、表格
- **图片**：`<img src="...">` 支持相对路径、绝对路径、`file://` 与 `data:` URI（PNG / JPEG / GIF / WebP / BMP）；图片在节点中独占一行
- **富文本编辑器**：菜单「编辑 → 编辑富文本…」、右键「编辑富文本…」，或双击 / `F2` 富文本节点；上方工具栏可包裹选区、插入图片、设置局部字体、链接与列表，下方实时预览
- **保留未知片段**：保存标题时保留表格、未知 HTML 片段与 `<head>`/`<body>` 外框，不再因缺少已知样式而静默降级为纯文本；T27 样例 `t27-richtext.mm` 已由 FreeMind 1.0.1 重开核对局部字体、颜色、粗斜体、下划线、删除线、链接与有序/无序列表
- **常驻备注面板（T28）**：底部可收起的富文本备注面板，保留原备注弹窗；草稿按节点绑定，切换选区或标签页不串写，取消/收起恢复已保存备注；保存只更新 `note`/`note_html`，不触碰标题 `rich_html` 与 `LINK`；简单表格实时预览，复杂表格只读
- **图片落盘**：地图已保存时，插入的图片自动复制到地图同级的 `images/` 目录并写成相对路径；未保存时暂存内存，保存时写入 `images/`（同名自动加序号，不覆盖）
- **导出**：SVG 输出带样式的 `<text>/<tspan>` 与 `<image>`，本地图片以内嵌 data URI 写入，远程图片保留 URL；PNG/JPEG 由离屏渲染输出整图（见导出说明）
- **回退**：`TEXT` 属性同步为纯文本用于兼容，查找/替换按富文本标题的显示纯文本进行；无格式内容自动降级回普通节点

![富文本编辑器](assets/rich-editor.png)

> 限制：富文本编辑器使用 HTML 标记 + 工具栏（不是完整所见即所得）；对齐等复杂样式仍不完整，表格以只读显示/简化预览为主，复杂表格不支持编辑；远程图片不在界面中加载。示例见 `assets/rich-demo.mm`（配图 `assets/rich-sample.png`）。

## 功能

- **FreeMind 兼容**
  - 读取 `.mm`（FreeMind 0.8 / 0.9 / 1.0+、Freeplane 生成的文件）
  - 节点属性：`TEXT` `POSITION` `FOLDED` `COLOR` `BACKGROUND_COLOR` `LINK` `STYLE`
  - 子元素：`font` `icon` `cloud` `edge` `richcontent NOTE/NODE` `attribute` `arrowlink`
  - 未知的 map/node 属性与未知子元素原样保留，加密节点属性保留；其余无法完整保留的内容会在保存前列出并确认
  - 批次 21 扩展兼容（v0.6.0 已发布）：`attribute_registry`/`attribute_layout`、FreeMind `patterns.xml`、ClonePlugin hook、`.mmfilter` 与新增过滤条件；均按下文已列范围与限制支持，不声称全量 FreeMind 兼容
  - 编码自动识别：UTF-8（含 BOM）与 GB18030/GBK 老文件
  - 保存为标准 UTF-8 的 `.mm`，可直接用 FreeMind / Freeplane 打开
- **高效编辑**
  - 双击 / `F2` 多行编辑（`Shift+Enter` 换行，`Enter` 确认），`Tab` 加子节点，`Enter` 加兄弟节点
  - 快速录入：`Insert` 加子节点、`Shift+Enter` 在上方插入兄弟；选中节点直接键入即开始编辑（追加到原文字末尾，`Esc` 取消且不留空节点）；`F5` 或编辑/右键菜单插入当前 UTC 时间；IME 候选组合/确认期间不触发全局快捷键
  - 层级编辑：插入父节点（编辑菜单 / 右键菜单）、`Alt+←` 升一级、`Alt+→` 降一级；降一级挂到前一个同级节点下，保留子树、顺序、ID 与引用；根节点及无合法目标时菜单项禁用，每次操作单步撤销
  - 多选：`Ctrl+点击` 增减选中节点，`Shift+点击` 选择同一父节点下的连续兄弟；画布与大纲同步高亮，单击恢复单选。批量改色（背景色，编辑菜单/右键）与批量删除（`Delete`/右键）各只产生一次撤销；批量删除只处理最上层且根节点不删；v0.6.0 起外观/图标批量动作作用于全部选中节点（详见下文 P1 多选批量编辑）
  - 框选与范围命令：画布空白处按住 `Shift` 拖动框选（普通空白拖动/中键拖动仍平移；`Ctrl/Cmd`+框选追加到原选区）；编辑菜单「选择」提供全选（`Ctrl+A`）、选同级（全部兄弟）、直接孩子（仅下一层）、整分支（含自身及全部后代）
  - `Alt+↑ / Alt+↓` 上下调整同级节点顺序
  - 删除但保留孩子：`Shift+Delete`、编辑菜单或右键；直接孩子按原顺序提升到原位置（根级孩子继承分支侧），引用受影响时先确认，根节点禁用，一次撤销恢复原树与箭头
  - 拖动节点支持**三区落点**（插入到目标前/后为兄弟、挂入为子节点、拖到根节点左/右切换分支方向）；多选时拖动任一已选节点整组移动，按住 `Ctrl` 整组复制；移动时阻止拖入自身或任一源节点的子树，循环/非法落点整组拒绝且不改文档
  - `Ctrl+C / X / V` 复制/剪切/粘贴完整子树；多选时忽略根、去重祖先、按文档顺序批量处理顶层节点，每次操作只产生一次撤销；并与系统剪贴板联动（支持直接粘贴外部缩进大纲或 Markdown 列表；Windows CRLF 换行不破坏内部子树粘贴）
  - 批量插入共同父节点：多选后从编辑/右键菜单选择「插入共同父节点」，按第一个目标的位置归组全部顶层选中节点，保留 ID、子树、备注与引用，一次撤销
  - `Ctrl+Shift+C` 复制节点纯文字（替换系统剪贴板与内部子树剪贴板），`Ctrl+D` 快速复制分支为下一个同级兄弟
  - 排序：编辑/右键菜单可按文字（忽略大小写）、自然数（`A2` 在 `A10` 前）或日期（`YYYY-MM-DD` / `YYYY/MM/DD` / `YYYY.MM.DD` / `YYYY年M月D日`）稳定排序同级或子节点；缺日期排末尾
  - 拆分与合并：编辑中 `Ctrl+Shift+K` 按光标拆分节点（组合字符/emoji 序列自动对齐到安全边界；原节点保留子树、备注与 ID，新兄弟继承后半段与视觉样式）；编辑/右键菜单合并相邻同级（单选与下一个同级，多选连续同级；多个备注先预览，箭头与 `LINK="#ID"` 改指保留节点，一次撤销）。合并遇到富文本节点、多个不同 `LINK`、冲突扩展属性或非连续选择会拒绝；视觉样式以第一个节点为准
  - `Ctrl+F` 实时查找节点文字、富文本与备注，高亮匹配项并自动展开折叠祖先居中跳转；`Ctrl+H` 打开搜索栏并展开替换行，`Ctrl+F` 可切回仅查找
  - 查找范围可选「标题+备注 / 仅标题 / 仅备注」（默认标题+备注），显示「当前/节点数 · N 处」命中数；不区分大小写的字面量匹配，富文本标题按显示纯文本参与查找
  - 替换：「替换当前」每次只替换当前命中节点的第一处（同一节点标题优先，替换后定位到当前或下一命中），「全部替换」替换当前范围内所有出现并只产生一次撤销；空查询或替换前后无变化不改文档、不产生撤销；活动节点编辑或确认弹窗期间拒绝替换。富文本标题或带格式备注在替换会降级为纯文本时先提示、再次点击确认才执行，保留原 `<head>`/`<body>` 外框并重建纯文本正文；替换标题不触碰备注，替换备注不触碰标题富文本
  - 高级查找（T22）：搜索栏可切换查找范围「整图 / 当前分支」（当前分支含折叠隐藏后代），并勾选「区分大小写」「正则」；非法正则等表达式错误在搜索栏以红色提示且不显示旧匹配。结果列表虚拟滚动显示命中（标题 + 祖先路径、仅备注标记），点击条目或上下按钮跳转。搜索跳转临时展开折叠祖先，关闭搜索 / 清空条件 / 隐藏结果 / 切换分支后恢复，手动折叠不被覆盖；撤销快照与保存不写入临时展开。正则 / 区分大小写 / 当前分支启用时替换禁用并提示，默认 T06 替换行为不变
  - 中文检索（T72）：搜索栏可勾选「拼音」（全拼 + 首字母，默认开启）、「简繁」（查询与文本统一按简体比较，不修改原文）、「自然排序」（标题按拼音序、数字段按数值）；例如「项目管理」可用 `xmgl` 找到；与整图/当前分支、大小写/正则、条件过滤及标签页隔离兼容，替换始终按原文字面量进行
  - 右键节点上下文菜单 + 可收起的**右侧属性与样式面板**：可视化编辑图标、颜色、字号/粗斜体、云框、直线/曲线连线与跨分支箭头链接（`<arrowlink>`）
  - `Ctrl+E` 编辑备注与超链接（FreeMind `NOTE` / `LINK`），节点右侧显示 `N` / `L` 徽标并支持悬停预览，`Ctrl+Enter` 安全打开 `http/https/mailto` 链接
  - **富文本节点**：粗体/斜体/颜色/字号/标题/列表/链接与图片；通过菜单、右键，或双击富文本节点打开富文本编辑器（工具栏 + 实时预览），详情见上文「富文本与图片」
  - 撤销 / 重做（120 步快照），折叠全部 / 展开全部、逐层收起 / 逐层展开，左右均衡分配
  - 支持直接拖入 `.mm` / `.opml` / `.md` 文件打开，记录最近打开的文件列表
  - 切换文档前自动备份 + 定时静默草稿备份 + 临时文件原子写入，防止误操作或中断丢数据
- 草稿恢复：启动时或「文件 → 恢复草稿…」列出备份文件、来源、时间与节点预览；按副本恢复为新的未保存文档，不覆盖原文件、不删除备份；已命名文件、未命名文档与旧版无来源备份分开标记
- 外部修改保护：保存前按内容指纹检查当前文件；外部改写、删除或另一实例正在编辑时暂停保存并弹出「保存冲突」，可选重新加载（先备份未保存修改）、另存为或取消，不覆盖外部文件；同一路径再次打开沿用当前文档
- 历史版本：「文件 → 历史版本…」列出已命名文件的快照（保存成功、编辑期按间隔或手动记录；默认间隔 300 秒、每个来源保留最近 30 版，可在窗口内调整）；按稳定 ID 对比新增/删除/修改/移动，并可将所选非根分支恢复到旧内容与旧位置（含子树，一次撤销）。只清理带 `kind=history` 元数据且来源匹配的过期历史，不碰草稿、其它来源或无元数据文件；恢复保留快照中的 ID，根节点/新增节点与稳定 ID 冲突会拒绝。无显式 `ID` 的节点跨会话身份不稳定
- **标签页与会话（T24/T25）**
  - 多标签页：每个标签页独立保存地图、布局、路径、脏标记、撤销/重做、选区、搜索、备注/富文本编辑、待确认弹窗、缩放平移、草稿/历史时间戳、磁盘指纹与跨实例锁，切换时不串状态
  - 标签页栏位于工具栏下方：显示文件名或“未命名”、固定标记与 `*` 未保存标记，支持点击切换、拖动排序、右键固定/取消固定、× 关闭、＋ 新建、↺ 恢复最近关闭；`Ctrl+Tab` / `Ctrl+Shift+Tab` 循环切换，`Ctrl+W` 关闭当前标签页，`Ctrl+Shift+T` 恢复关闭的标签页；固定标签页排最前，需先取消固定才能关闭
  - 关闭有未保存修改的标签页时可选「保存并关闭 / 不保存并关闭 / 取消」；退出时逐个保存全部未保存标签页，任一失败则中止退出。启动时还原上次的标签顺序、固定状态、活动页与各页缩放/平移（缺失或损坏的文件跳过并提示）；最近打开与收藏夹分开保存，再次打开已打开的文件会切换到已有标签页
  - 限制：会话不还原选区、撤销栈与搜索；未命名/未保存标签重启为空页（依靠草稿恢复）；仅活动标签自动草稿与定时历史；会话在空闲时落盘，崩溃可能丢失最后视图变化；标签页真实鼠标/触屏操作与 Android 标签栏尚未逐项手测
- **属性、时间与条件过滤（T40/T41/T23）**
  - 自定义属性：键值增删改、调整顺序、同名覆盖或允许重名追加、批量赋值到选区，一次撤销；旧文件重复键保留，保存重开一致
  - 时间记录：显示并读写 FreeMind `CREATED` / `MODIFIED`（通常为 UTC 毫秒，兼容旧秒级）；编辑只更新受影响节点，浏览、搜索、导出与另存迁移不改时间
  - 条件过滤：图标（指定/任意）、颜色（文字/背景/任一）、创建/修改时间（N 天内/早于 N 天）、自定义属性（键存在或键值相等），支持 AND/OR；预设可保存/加载/删除；应用后仅显示匹配项及祖先，清除后恢复完整视图；过滤只改变视图，批量操作只作用于明确选中的节点，导出包含被过滤隐藏的节点。v0.6.0 起新增文字/属性比较/图标不含、选区快照、单条件/整体 NOT、嵌套 Group、显示后代选项、视图展开与 `.mmfilter` 导入导出，详见下文 P1 过滤补全
- **图标选择小窗（v0.6.1 已发布；`a3e8dc4`）**
  - 顶部「图标」改为开关按钮，点击打开/关闭独立浮动小窗（标题“选择图标 (Alt+I)”，非模态、可移动、可调整大小、默认位于窗口右上区域）；新增统一命令 `ShowIconPicker`（显示名“选择图标…”，key `icons.picker`，Category::Edit，Canvas 上下文，默认快捷键 `Alt+I`，命令面板/帮助/快捷键设置可见；不修改文档、不因只读被禁用、默认方案无冲突；再次触发切换小窗）；只读模式可打开查看，实际修改由既有守卫拒绝。
  - 小窗复用真实图标选择器（按标识/名称检索、按分组/标识/名称排序、内置 94 个自绘图标 + 19 个扩展及自定义 `icons/` 图标、已选高亮、悬停名称/代码提示、滚动列表），检索/排序状态用独立 scope 隔离；点击图标按 E-01 多选语义对全部选中节点处理（全部已有则统一移除，否则仅给缺失节点添加；一次撤销/touch；无变化不写撤销/不置脏；只读/过滤隐藏守卫；点击后保持打开，可连续点选）。
  - 小窗底部提供移除最后图标、清除全部图标、导入自定义图标…（只读禁用；复用既有导入对话框/迁移/多选逻辑，沿用 PNG/JPG/GIF/WebP/BMP 校验与许可说明）；已选数量/多选统计与操作提示；未选择节点时显示引导且不自动关闭；右侧样式面板与右键「图标」子菜单保留。
  - 限制：没有真实鼠标点击手测（截图由 eframe 帧缓冲捕获；只有无头渲染冒烟和领域测试，需用户实际点测）；未实现 FreeMind 弹窗的方向键选择/Enter 确认/底部实时名称描述条（现有为悬停 tooltip 和检索/排序）；小窗单击后按设计保持打开而非自动关闭；首次默认位置在右上区域，不随选中节点锚定；未加 Esc 关闭/最近使用/收藏；调色板高度仍上限 240 滚动；顶部「图标」下拉菜单被小窗开关取代（清除/导入移入小窗与右侧/右键入口）；v0.6.0 全部既有功能限制保持不变，不声称全量 FreeMind 兼容或真实 GUI/硬件已验证。
- **FreeMind 1.0.1 P1 差距补全（v0.6.0 已发布）**
  - **属性表显示与属性管理器（N-03/N-04）**：画布与 SVG/PNG/JPEG/PDF/打印按同一规则在节点下方显示两列属性表，参与布局高度/边界/视口裁剪；遵循 `attribute_registry` 的 `SHOW_ATTRIBUTES` 显示模式（`extended` 全部[默认]、`selected` 仅 VISIBLE、`hide` 隐藏）及 `attribute_layout` 列宽/字号/默认值，过滤/折叠/缓存一致。读写 `attribute_registry` 与节点 `attribute_layout`，保留未知属性/扩展，旧文件无注册表不新增，并纳入撤销/快照。属性管理器支持显示模式、字号、全局限制属性名、属性名选择/新增、可见性、受限值、允许值、重命名、删除（同步节点同名属性）；全局限制/受限值在属性面板编辑、批量赋值与行内校验生效并提供受限值下拉；右侧面板和“视图”菜单提供“属性表显示”/“属性管理器…”入口，只读禁用。
    - 限制：属性表画布只读，不支持单元格内联编辑、列宽拖拽、右键菜单；未实现从其它已加载导图导入属性、独立批量赋值对话框、`el__show_icon_for_attributes` 属性提示图标；旧文件越界值不清除、移除允许值不改写已有值；注册表保存遵循 FreeMind 可见/受限过滤规则，其余属性生态细节未覆盖；无真实鼠标手测。
  - **多选批量编辑（E-01）**：多选（≥2）时外观/图标动作批量作用于全部选中节点，覆盖文字色、背景、形状、边框色/宽/线型、最大宽度/折行、内边距、字体族/字号/粗斜体、云框色/形状、连线色/线型/宽度及一键重置；图标统一切换（全有→全移除，否则仅补缺失）、索引移除/排序同步选区同名图标、清空、自定义图标仅补缺失；根节点参与外观/图标/重置，分支方向仅一级子节点，右键菜单/顶部菜单/面板接入。一次操作只产生一次撤销/touch，无变化不写撤销/不置脏，只读守卫，主选回显与选区顺序保留；T41 仅实际变化节点更新时间；过滤隐藏节点不修改且选区/匹配刷新；混合云框仅补缺失；6 个滑块使用 `SliderClamping::Edits` 防首帧量化回写；选中数文案与 3 静态+28 模板英文资源。
    - 限制：链接/`LINK`/箭头/备注/富文本/属性/克隆/解除/格式刷来源复制、重命名/富文本编辑仍按主选或单节点；面板只回显主选、不显示混合值“部分”；根节点写 edge 属性但不渲染，分支方向跳过根/非一级；无自动化 UI 交互测试（领域/右键分发/资源/多选截图验证）。
  - **样式模式 patterns（N-01）**：读写 FreeMind 1.0.1 `patterns.xml` 全部 schema 字段（背景/文字色、样式、文字、字体名称/粗斜体/字号、图标、连线色/线型/宽度、`pattern_child`、`pattern_script`），兼容旧 0.8 结构，严格校验/转义、限制大小/深度/节点数，损坏/未知元素报错且不破坏原库/原文件。应用语义为“不存在不修改、存在无值清除/恢复默认、有值设置”；图标仅缺失追加；保留文字（除非 `pattern_node_text`）、链接、备注/富文本、属性、箭头等；`pattern_child` 递归直接孩子（折叠不递归）；`pattern_script` 仅解析保留、不执行并提示；无变化不写撤销/时间戳/不脏，有变化单条撤销+touch。本应用库为 `<配置目录>/patterns.xml`（含 `prefs.config_path_override` 同目录），缺失且默认路径时只读回退 `~/.freemind/patterns.xml`，本应用库损坏时拒绝应用并提示；管理窗口支持新建/复制/删除/改名/编辑全部字段/保存/重新加载/导入/导出/恢复内置默认，打开屏蔽全局快捷键、关闭不自动保存。18 个命令槽 `ApplyPattern(u8)` 进入统一命令表（可改绑/冲突检测/只读禁用原因），默认快捷键槽 1..9 `Ctrl+Alt+1..9`、槽 10..18 `Ctrl+Shift+Alt+1..9`；编辑菜单“样式模式”子菜单列出库中前 18 个与管理入口。
    - 限制：FreeMind 1.0.1 schema 不含云框/边框/内边距（仍由 T32/T33 管）；多选时暂只应用主选节点（`apply_pattern_to_targets` 已预留批量）；管理窗口导入/导出文件选择器与按钮点击无真实鼠标手测；只读模式阻止应用样式到文档，但不阻止编辑 `patterns.xml` 偏好文件；内置默认样式集为项目自建示例，不复制 FreeMind GPL 内容；未在真实 FreeMind GUI 做双向手工互操作。
  - **克隆关系持久化与 FreeMind 兼容保护（N-02）**：按 FreeMind 1.0.1 `ClonePlugin`/`PermanentNodeHookAdapter`/`NodeAdapter` 结构解析/生成 ClonePlugin hook；完整克隆（`CLONE_ITSELF=true`）加载时恢复运行期 CloneGroup（含 clone_id），重开后仍双向同步。保存由克隆组生成兼容 hook，成员即使无原 ID 也分配文件 ID，`CLONE_IDS` 为当前成员；解除/删除成员后剩余 ≥2 成员保留组与 CLONE_ID，组 <2 或冲突解除不再写 hook；签名不含已消费 hook 原文；复制/剪切/普通粘贴/插入导图/克隆镜像/分支另存导出剥离 FreeMind 克隆 hook。
    - 限制：children-only（`CLONE_ITSELF=false`）、嵌套/重叠、根参与、同节点多 hook/归属冲突、成员缺失/ID 歧义、缺 CLONE_ID、malformed 均不建立同步，原 hook 原文完整保留在 `extra_xml`；加载状态栏持续警告、每次保存进入现有 `save_risks` 确认；`ensure_writable` 对受保护克隆子树（成员/后代/祖先/根）拒绝修改并提示，内联提交及克隆相关命令也拒绝，保存/另存为仍可用（受只读限制）。未运行真实 FreeMind Java/GUI 鼠标手测（依据上游源码与 FreeMind 风格 `.mm` fixture）；children-only/嵌套只保留 hook+提示/确认+保护，不维持同步、未实现分离的 children-only 运行期语义；编辑保护在 app 层选区/内联提交，直接模型 API 或画布拖放/全局替换等未以受保护节点为选区的路径可能绕过，由原样保留 hook+每次保存风险确认兜底，未做真实拖放测试；同步只覆盖内容/外观，不同步折叠/位置/成员时间戳/文件内 ID；未知 hook 扩展按 malformed 保留；T42 旧“仅运行期”限制由本项更新为持久化语义。
  - **条件过滤补全（V-01）**：新增文字包含/等于/不等于/大于/大于等于/小于/小于等于（`ignore_case`；空“包含”不匹配）、图标不包含（`*`=无图标）、属性不存在、属性比较（与 FreeMind 语义对齐：均可按 int 则整数比较；条件为数值时实际值也必须数值，否则不匹配；“不等于”对非数值也不匹配；其余字符串 UTF-16 顺序，`ignore_case` 近似 Java `compareToIgnoreCase`；属性缺失不匹配）。按当前选区（应用时快照，空选区不匹配，重应用刷新）、单条件 NOT/整体 NOT、嵌套 AND/OR Group；原有图标/颜色/时间/属性存在/相等保留。显示匹配节点的后代（匹配节点后代可见、祖先/根始终显示、无匹配仅根）；展开过滤节点仅视图层运行期 `filter_unfolded`，不改文档 `folded`/内容/脏/撤销/保存 XML，清理/快照/导出/跨图复制清运行期标记；应用/清除过滤不写文档、不产生撤销。预设 JSON 扩展新条件/`negate`/`show_descendants`/`unfold_ancestors`（旧 JSON 缺字段默认 false；未知/错误操作、嵌套 >48、条件 >1024 安全返回 None）；`.mmfilter` 导出/导入 FreeMind 条件元素（`node_contains_condition`、`ignore_case_node_contains_condition`、`node_compare_condition`、`icon_contained_condition`、`icon_not_contained_condition`、`attribute_exists_condition`、`attribute_not_exists_condition`、`attribute_compare_condition`、`negate_condition`、`conjunct_condition`、`disjunct_condition`），纯 ASCII 导出（非 ASCII 数字字符引用）、UTF-8 失败回退 GB18030、多顶层条件按 OR、深层嵌套保留 Group，损坏/未知/超限报错不改当前过滤；面板增加 `.mmfilter` 加载/保存与整体 NOT/显示后代/视图展开复选框、单条件 NOT、新条件按钮/编辑控件、预设摘要。
    - 限制：嵌套 Group 在面板只读摘要（可整体删除/NOT，不能逐项编辑）；`.mmfilter` 多顶层条件按 OR 映射而非 FreeMind 条件库逐个选用；选区/颜色/时间/任意图标/不含任意图标无法用 `.mmfilter` 表达，导出返回明确错误（这些仅由本应用预设 JSON 持久化）；选区为应用时快照，不随之后改选实时刷新；Java `Double.parseDouble` 特殊语法与完整 Unicode `compareToIgnoreCase` 仅近似；视图展开开启时常规折叠按钮视觉可能暂不变化，需重应用/关闭选项，文档折叠值不改；无真实 GUI 鼠标/截图手测，文件选择器点击流程未自动化。
  - 详见 [TODO 批次 21](freemind-rs-TODO.md)、[CHANGELOG 批次 21](freemind-rs-plan/CHANGELOG.md)、[COMPATIBILITY](freemind-rs-plan/COMPATIBILITY.md) 与 [TEST_PLAN](freemind-rs-plan/TEST_PLAN.md) 的兼容/测试覆盖与限制，以及 [packaging/README.md](packaging/README.md) 的版本预期说明。

**v0.6.1 图标选择小窗（已发布）**：对齐 FreeMind 1.0.1 `IconSelectionPlugin`/`IconSelectionPopupDialog` 的 “Select Icon...” 小窗与默认 `Alt+I`（上游 `IconSelectionPlugin.properties.properties_key=alt I`）：顶部「图标」开关 + `ShowIconPicker` 命令（默认 `Alt+I`、无冲突、非 mutating、只读不禁用）、独立非模态浮动小窗、点击即按 E-01 批量增删并保持打开、移除最后/清除全部/导入自定义图标、未选节点引导；右侧样式面板与右键「图标」子菜单保留。

**v0.6.1 限制**：未做真实鼠标点击手测（截图由 eframe 帧缓冲捕获；只有无头渲染冒烟和领域测试，需用户实际点测）；未实现 FreeMind 弹窗的方向键选择/Enter 确认/底部实时名称描述条（现有为悬停 tooltip 和检索/排序）；单击后按设计保持打开而非自动关闭；首次默认位置在右上区域、不随选中节点锚定；未加 Esc 关闭/最近使用/收藏；调色板高度仍上限 240 滚动；顶部旧「图标」下拉菜单被小窗开关取代（清除/导入移入小窗与右侧/右键入口）；v0.6.0 全部既有功能限制保持不变，不声称全量 FreeMind 兼容或真实 GUI/硬件已验证。

- **媒体与附件（T29–T31）**
  - 图片入口（T29）：本地选择、拖入、粘贴截图（有文字时优先文本）；未命名文档图片先暂存内存，保存时写入地图同级 `images/` 并改写为相对路径，同名自动加序号不覆盖
  - 显示（T30）：按原图比例适配宽高属性、缩略图分档缓存、放大查看（双击/预览/附件列表）、缺图占位与重新定位；SVG/PNG/JPEG 导出与重开尺寸一致
  - 资源管理（T31）：「文件 → 图片与附件…」列出附件；另存为时迁移相对/外部资源并改写引用，不删除外部原件；未引用 `images/` 清理先预览再移入备份目录；「打包为 ZIP…」「解包 ZIP…」使用 Stored/Deflate，解包拒绝路径越界与覆盖
- **外观、连线云框与图标（T32/T35/T36）**
  - 节点外观：字体族/字号/粗斜体、文字/背景/边框颜色（HEX/RGB）、气泡/叉形节点、边框与线宽、折行与最大宽度、内边距、一键重置；界面与 SVG/PNG/JPEG 对齐，保存重开可复现支持项
  - 连线与云框：连线形状、虚线/点线、线宽；云框填色与形状；未知样式保留，导出与界面一致
  - 图标见上文「图标」：内置 94 个（FreeMind 1.0.1 全部 75 个内置标识 + 19 个本地扩展），支持检索/排序/移除，未知名称与顺序保留
- **格式刷、导图主题与模板（T33/T34）**
  - 格式刷：复制节点外观，套用到选区、按层级套用或批量清除，一次撤销，只改外观不改文字/链接/备注；只读模式禁用；没有持久化的格式规则集
  - 导图主题与界面深浅分离：导图主题可选经典/商务/彩色/打印/自定义，自定义仅设置画布背景、根节点填充与主色（分支色由主色派生）；导图主题影响画布与 SVG/PNG/JPEG 导出，离线 HTML 不跟随导图主题；界面深浅独立并持久化
  - 内容模板：文件 → 从模板新建提供会议纪要/项目计划/学习计划/SWOT 分析，始终创建副本、不改模板；模板正文为中文，缺失英文翻译时保持可读
- **链接、箭头与克隆（T38/T39/T42）**
  - 链接管理（T38）：主 `LINK` 之外可在扩展 `<freemind-rs-links>` 保存多个附加链接；管理窗口添加/删除/设主链接、选择图内节点生成 `#ID`、复制图内/跨图节点链接；支持图内、跨图 `.mm#ID`、相对文件/目录与外部资源；缺失目标提示，外部资源打开前确认；`Ctrl+Shift+←/→` 后退/前进（跨标签页历史，不写入文档/会话）
  - 限制：附加链接在 FreeMind 1.0.1 重存后会丢失，仅主 `LINK` 保留；外部打开未自动化验证
  - 箭头编辑（T39）：方向（预设/自定义起止箭头）、颜色、形状（CUBIC_CURVE/LINE/FLOW 等）与起止倾斜控制点可编辑回读；保留 `DESTINATION`、未知扩展属性（含 T05 箭头 `ID` 等）；折叠后展开恢复显示；失效目标仍进入 T04 保存风险
  - 限制：画布无箭头/控制点拖拽手柄；部分 `SHAPE` 可能被 FreeMind 忽略
  - 克隆节点（T42）：`Ctrl+Shift+D` 或菜单/右键创建与普通复制分开的克隆，双向同步子树（含内部链接、箭头与附加链接重映射）；解除克隆后独立；禁止嵌套/重叠克隆；冲突、成员丢失、成环或镜像校验失败时解除关系并保留各成员原数据。v0.6.0 起完整克隆按 FreeMind ClonePlugin hook 持久化，重开后恢复运行期 CloneGroup 并继续双向同步；受保护的不支持类型见下文 P1 克隆持久化限制
  - 限制：同步仅覆盖内容/外观，不同步折叠、位置、成员时间戳与文件内 ID；嵌套/重叠克隆不支持；运行期旧限制由 v0.6.0 克隆持久化语义更新，children-only/嵌套等不支持类型的保留保护与未验证项见下文 P1 克隆持久化
- **大纲、层级折叠与专注/只读（T46–T49）**
  - 层级折叠（T46）：展开至 N 层、递归展开当前分支、折叠其他分支、仅显示当前路径、恢复原状态；隐藏节点仍保留在文档中
  - 逐层折叠按钮（v0.6.2 新增）：顶栏与视图菜单提供「逐层收起 / 逐层展开」，每次从最外层向内收起一层或从最内侧向外展开一层（FreeMind Alt+滚轮阶段算法）；整图生效、根节点始终展开、每次实际变化一条撤销、无变化不写撤销、只读拒绝，并清空搜索临时展开备份
  - 画布折叠控件（T46 修复，`f89c303`，已随 v0.5.2 发布）：展开但仍有未过滤子节点时显示 `−` 并可点击收起，折叠时显示隐藏子节点数；叶子节点及子节点全被过滤隐藏的节点不显示；悬停提示“折叠/展开节点”，命中区域与绘制条件一致；不改变 `hidden_children` 导出标记、过滤/折叠状态、只读或撤销
  - 专注与只读（T47）：专注以当前节点为临时根，提供面包屑、上级/全图、`Home`、`F11` 全屏；退出还原视图，临时聚焦不改原树；只读模式禁止修改、撤销/重做与保存，仍可导航、选择、复制、搜索、导出
  - 独占大纲编辑（T48/T49）：顶栏「大纲编辑」进入；行内改名、`Enter` 新增、`Tab` 降级、`Shift+Tab` 升级、多行粘贴、拖动行排序、批量备注；与画布共用选择/折叠/撤销栈，退出后画布 `Tab` 仍添加子节点
- **命令表、首选项与命令面板（T61/T62）**
  - 统一命令表供菜单、快捷键、帮助（`F1`）与命令面板共用，默认 FreeMind 兼容方案；首选项（`Ctrl+,`）中可按命令改绑单一快捷键（替换全部默认别名），冲突组合不执行并提示，可重置默认；全局命令（查找/替换、首选项、命令面板、帮助）与画布命令按上下文分离
  - 首选项配置节点/界面字号、折行宽度、备份间隔、历史版本、视图与主题，并支持界面语言；草稿仅点击「应用」才写回，取消不改；坏配置逐项回退并提示。命令面板（`Ctrl+Shift+P`）搜索并执行命令，禁用项显示原因
  - 限制：细粒度样式/图标/链接/模板内容操作仍走面板或窗口，未逐一建立命令 ID 与快捷键；macOS 物理修饰键未实机手测
- **中文交互与多语言（T71/T73）**
  - 中文交互（T71）：IME 候选确认不误提交/取消，编辑焦点释放避免丢字；中文标点避头尾、中英混排与 emoji 字素簇不截断；中文字体首选与回退链并保留默认 emoji 字体；中文路径、GBK 打开与 UTF-8 保存；125/150/200% 缩放下输入/命中已有测试
  - 多语言（T73）：「视图 → 界面语言」支持跟随系统/简体中文/English 并持久化；共 2164 条英文资源（静态 1695 + 模板 469；v0.6.1 为 2156=1687+469，新增 8 静态、0 模板；v0.6.0 为 2147=1678+469；v0.5.2 为 1876=1489+387，新增 271），覆盖主要菜单、面板、弹窗、状态与错误（含批次 21 属性/多选/patterns/克隆/过滤与批次 22 图标选择小窗新增文案）；切换语言只改界面，不改文档、备注、搜索、撤销栈、缓存或快捷键；低层解析/导出错误、内置图标具体名称、模板正文与离线 HTML 内嵌 UI 等仍中文回退可读；可选离线拼写检查未实现
- **分屏与跨图拖放（T26）**
  - 视图 → 左右分屏（或标签页右键）固定 50/50（中间 6px 缝，无拖动分隔条、无每窗格独立标签栏）；左右各显示一个标签页文档，点击窗格或 `F6` 切换焦点，焦点窗格决定菜单/快捷键/搜索/撤销/保存/关闭/导出作用对象；标签栏切换焦点窗格文档
  - 跨图拖放默认复制整棵子树（源图不变、目标一次撤销）：支持常规落点、多选顶层组与根级落点，源根节点拒绝；新运行期 ID，清除文件内 ID 与箭头链接；图片与自定义图标复制到目标 `images/`、`icons/` 且不覆盖同名，失败整体回滚；不迁移节点 `LINK` 的相对附件
  - 分屏会话保存另一窗格文档与焦点侧；沿用 T25：不保存未命名页内容、选区与撤销栈
  - 限制：固定 50/50 无拖动分隔、无每窗格独立标签栏；跨图拖放只复制不移动；仅 Windows 桌面验证
- **内存与异步（T70）**
  - 已命名文档的打开、保存、导出与分支另存由后台线程执行；任务携带发起标签页 `uid` 与内容版本 `map_rev`，完成时校验标签页仍存在、版本未变且未取消，否则丢弃旧结果；关闭标签页取消任务，切页/编辑/重开/换焦点后旧结果不写回；异步保存保留 T12 冲突、T14 历史、T22 搜索折叠、T29–T31 媒体与 T37 自定义图标语义，资源迁移/缺失图标等路径回退同步写文件
  - 撤销/重做改为结构共享的增量快照（`UndoStack`，120 步），保留 map 级状态、克隆组、搜索折叠覆盖与过滤隐藏约定；100k 宽/深树 120 步撤销工作集约 8.2GiB → 约 162MiB（旧模式在 110/120 步预算停止）
  - 基准：`--perf-t70 undo old|new <wide|deep> <节点数> [--steps 120] [--budget-mib 6144]` 与 `--perf-t70 ops <wide|deep> <节点数> [--reps 3] [--svg]`（需 `--features perf`）；异步保存 UI 提交阻塞约 133ms → 约 36ms（Windows 实测）
  - 限制：部分保存路径仍同步（保存副本/未命名首次保存/资源迁移/缺失图标/风险冲突确认）；两处 UI 整图克隆（100k 约 36ms）、撤销 pop 约 63–67ms；取消为协作式，仍有极小写序竞争；性能仅 Windows 实测，Linux/macOS 未测
- **视图与排版**
  - 两种布局模式：**双向思维导图（左右分支）** 与 **逻辑结构图（全向右展开）**
  - **长文本自动折行**（默认最大 280px，可一键开关）
  - 导航/编辑自动跟随滚动（Auto-Pan）、滚轮缩放（跟随鼠标）、触屏双指捏合缩放/平移与状态栏 + / - / 适应 按钮、拖动空白/中键平移、适应窗口
  - 大图渲染与缓存（T69）：视口裁剪（子树包围盒、树边裁剪批量提交、缩略图 2px 网格去重）；增量布局（节点测量指纹缓存、复用输出容器与工作区）、文字测量跨帧缓存、缩略图跨帧形状缓存、大纲面板与独占大纲虚拟化；增量布局与旧全量逐位一致，过滤/投影/主题/图标/克隆等变化及时失效；未实现仅脏子树重排，最新整合后未重跑 ignored 性能基准（沿用此前同机数据）
  - **浅色纸张 / 深色护眼**界面主题与导图主题分离（导图主题可选经典/商务/彩色/打印/自定义），自动持久化界面偏好
  - 可切换的**左侧大纲树面板**与**右下角交互缩略图（Minimap）**
  - 跨平台自动加载系统中文字体（Windows / macOS / Linux；Android 实验性构建使用系统字体候选路径）
- **导入与导出**
  - **导入**：Markdown 大纲（`#` 标题、缩进列表、`>` 引用备注、链接）、OPML 2.0、JSON / CSV 节点数据（`id` / `parent_id` / `order` / `text` / `note` 字段；UTF-8/GBK 自动识别，重复 ID、缺父、成环、多根/无根按源行号报错）
  - **TXT / HTML / 目录树导入（T52）**：TXT 按行首缩进（空格 1 列、Tab 4 列；不剥离 Markdown 标记）；结构化 HTML 支持嵌套 `ul/ol/li`、`h1`–`h6`、`p`、`br` 与 `a href`（不保证复杂 HTML）；目录树先只读扫描并在预览窗口确认（默认最大深度 8、后端上限 64；UI 滑杆 0–16，可选是否包含文件，节点上限默认 20000；跳过符号链接与循环目录），编码失败可取消或选择按 UTF-8/GB18030 有损导入，取消/失败不改当前图
  - **XMind 只读导入（T54）**：支持 XMind 8/2013 的 `content.xml` 与 XMind Zen/2020–2024 的 `content.json`；映射画布、主题层级、标题、外部链接与纯文本备注；支持多画布选择、预览与未支持内容报告，确认后才替换当前导图；不映射主题样式、标签、标记、图片、任务、概要、边界、关系、内部链接等，**不承诺完整兼容**，原文件只读
  - **导出**：统一导出设置窗口先选范围（全图 / 选中分支）、折叠处理（全部展开[默认] / 保持当前折叠）、是否包含备注（大纲备注、备注徽标与备注附录，默认开启）；随后按格式导出：PNG / JPEG（整图离屏渲染，与窗口大小无关；默认 2×，可按倍率 0.1–16 或指定宽/高像素；PNG 可选透明背景，JPEG 以白色合成；单边上限 16384 px、总计 3200 万像素，超限提示可行尺寸）、SVG（矢量，含富文本样式与内嵌图片、折行、连线、云框、箭头链接、徽标，可附备注附录）、PDF（T57，单页矢量；文字可选中/复制、放大清晰，边/连线、云框、节点形状、内置图标、箭头、徽标、折叠标记与备注附录为矢量，富文本图片与自定义图标为位图 XObject；随包 Noto Sans SC 子集字体，必要时按许可回退系统 TrueType(glyf) 字体；接入范围/折叠/备注/主题；GUI「PDF 文档…」，默认文件名「思维导图.pdf」；命令表 `export.pdf`，只读可用，T70 异步）、OPML 2.0、Markdown 大纲、离线 HTML（单文件自包含：静态大纲 + 内联脚本交互导图，支持离线查找、缩放平移、折叠与备注；不引用外部资源，不执行导图内脚本）
  - **分支与插入**：文件 → 导出还提供「分支另存为 .mm…」（保留分支后代、备注与分支内部箭头，不修改当前文档；非根分支不复制整图级未知 XML/属性）与「插入导图（.mm）…」（把另一个 `.mm` 作为子树插入当前选中节点下，仅修改活动标签页的当前文档，源文件只读，可一步撤销；插入会清除 `file_id` 与箭头链接，内部箭头不重映射）
  - 命令行批量导出：`--export svg|pdf|opml|md|html|png|jpeg`（`jpg` 为 JPEG 别名）；`pdf` 为单页矢量 PDF，`--scale`/`--width`/`--height`/`--transparent` 对 PDF 无效；`--notes-appendix` 对 svg/pdf/png/jpeg 生效。旧三参数保持旧语义（SVG 不追加备注附录），新选项 `--branch <先序序号|文件内 ID|唯一标题>`、`--current-fold`、`--expanded`、`--no-notes`、`--notes-appendix`、`--scale <倍率>`、`--width <像素>`、`--height <像素>`、`--transparent`
  - 导出限制：导出只读取当前活动文档，不改地图/撤销栈/脏标记；切换/关闭标签页、新建/打开/导入替换会重置导出设置。PDF（T57）导出仍为单页输出，无导出内部分页（打印分页由 T59 打印预览提供，已合入 main）；无 PDF 链接注解或标题元数据；自定义图标为位图且来源受 T37 限制；富文本 `font-family` 统一使用嵌入的 Noto Sans SC，粗体/斜体为合成；生僻字或 emoji 无允许回退字体时会被跳过且无 UI 缺字提示；不支持 CFF 轮廓系统回退；`--scale`/`--width`/`--height`/`--transparent` 对 PDF 无效；过滤隐藏仍按完整文档导出。旧画布截图 PNG 路径保留但常规导出不再触发
  - **打印预览与系统打印（T59/T60；T60 在 v0.5.1 已发布并随 v0.5.2 发布，标记 `[x]`，带限制）**：文件→打印预览（`Ctrl+P`），支持 A4/A3、横竖、毫米边距、单页适配与多页拼接；同一 `PrintPlan` 驱动真实每页位图预览、多页 PDF 输出与页码校验；命令表、T70 异步、虚拟打印文件；默认“打印固定全图+全部展开”。T60 Windows 切片（5b8a9c5 起）支持 winspool 枚举设备/默认设备、页码范围、取消（后台生成/写盘前；提交 OS 后无法取消）、无打印机/设备不存在/提交失败提示，系统打印通过 ShellExecuteW `"printto"` 交给默认 PDF 关联程序。Linux/macOS（808abeb，新 `src/print_unix.rs` 1182 行 + print.rs/app.rs/ui.rs/lib.rs/i18n_data.rs，无新依赖、未改 Cargo 版本）使用 CUPS：`lpstat -a` 枚举队列、`lpstat -d` 默认队列、`lp -d <queue> -P <pages> -- <tmp.pdf>` 分页提交（PDF 已按用户范围筛选为 1..N；`-P` 限制输出页）；队列名保守白名单、逐项 argv 无 shell；lpstat/lp 缺失、启动失败、非零退出、信号终止、无队列/无默认、无设备/空页数等错误提示与 UI CUPS 诊断；临时 PDF 在提交返回后清理；取消仍只保证提交前（T70 契约；交给 lp/OS 后无法取消）；Android/非 Windows 非 Unix 仍仅打印到文件。
  - **打印限制与未验证项（T59/T60）**：真实物理打印机和真实 CUPS 命令未在本机/CI 实际执行（测试用假执行器；Linux CI 另有 Unix-only 真实 Command 执行器/缺失命令测试）；Windows ShellExecute `printto` 仍未实测；CUPS 同步 `lpstat` 可能阻塞 UI；队列名白名单拒绝非 ASCII/额外标点；CUPS 返回即认为文件已被接收故随后清理临时 PDF；提交 OS 后不可取消；固定全图全部展开、跨页缝可能切开节点、每页 360px 缩略图连续重建、真实鼠标按钮未逐一点击手测（截图/离屏渲染验证）；Windows 切片既有临时打印 PDF 留在 `%TEMP%\freemind-rs-print` 不自动清理的记录保留，CUPS 路径在提交返回后清理。


## 下载

> **发布状态**：最新正式发布为 **v0.6.2**（非草稿/非预发布；发布时间 2026-12-17T10:47:18Z，北京时间 2026-12-17 18:47:18；[Release v0.6.2](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.2)；tag 指向 `9f02482f9dc38a4447bc45b6d1e628d9c6f3351b`）。发布工作流 run **50031317278** 最终成功但非一次成功：attempt 1 中 Android/Linux/Windows 构建与 Windows 测试成功，macOS 构建因 runner 排队被取消、Publish 跳过；重跑失败作业（attempt 2）后 Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过（仅历史记录，不计为一次成功）。tag 的 main CI run **50031303286** 最终三平台全部通过（Windows/Ubuntu 自 attempt 1 通过；macOS 测试因 runner 排队被取消，重跑后通过；Ubuntu/macOS 513 passed/3 ignored，运行 516 项；Windows 514 passed/3 ignored，运行 517 项）。本次发布后文档提交仅改文档，不改变 tag 发布代码 `9f02482` 或资产。当前正式发布为 v0.6.2；v0.6.1（tag `b44b796`，2026-12-17T07:47:22Z）及 v0.6.0/v0.5.2/v0.5.1/v0.5.0 历史发布记录、资产表与全部 SHA-256 保留。
>
> **v0.6.2 验收**：资产大小/SHA-256 已与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 核对一致；`SHA256SUMS` 为 500 B / `0f4431f1988480d8e1d184e6cb01eca3dbb475c8f394e2c06080479da00ec7e7`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html` 生成 33,122 B 离线 HTML、demo/LICENSE/OFL 存在；本地提取复验）；Windows zip/Linux tar.gz/macOS zip 均含程序、README（106,507 B；v0.6.1 为 99,914 B）、LICENSE、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows exe/安装包未签名（NotSigned），Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过。测试口径：静态 `#[test]` 518 项（3 ignored；v0.6.1 为 515，新增 3 项 `fold_levels` 测试）；Windows 514 passed/3 ignored（运行 517 项）；Linux Ubuntu 与 macOS 513 passed/3 ignored（运行 516 项）；i18n 2164 条（静态 1695 + 模板 469；v0.6.1 为 2156=1687+469，新增 8 静态）。功能：顶栏/视图菜单「逐层收起 / 逐层展开」按钮；`src/app.rs` 模块化拆分。限制：逐层按钮未做真实鼠标点击手测（顶栏截图由 eframe 帧缓冲捕获）、无默认快捷键；v0.6.1 图标小窗与 v0.6.0 既有功能限制保持不变；不声称全量 FreeMind 兼容。
>
> **v0.6.1 验收（历史）**：资产大小/SHA-256 已与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 核对一致；`SHA256SUMS` 500 B / `0afd18f440daacd1675d12663c9474817e6a5ffa6c92956fce5667857c6f814b`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Windows zip/Linux tar.gz/macOS zip 均含程序、README（99,914 B；v0.6.0 为 88,884 B）、LICENSE、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows exe/安装包未签名（NotSigned），Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过。测试口径保持静态 `#[test]` 515 项（3 ignored；v0.6.0 为 514，新增 1 项应用测试 `t_icon_picker_小窗命令渲染与只读不改文档`；v0.5.2 为 472）；Windows 本机/CI 511 passed/3 ignored（运行 514 项）；Linux Ubuntu 与 macOS CI 510 passed/3 ignored（运行 513 项）；i18n 2156 条（静态 1687 + 模板 469；v0.6.0 为 2147=1678+469，新增 9 静态、0 模板；v0.5.2 为 1876=1489+387；v0.5.0 实际 1867 条，旧 1833 已纠正）。T36/T37/T40 等既有状态保持；T46 与批次 21 五项 P1 功能、批次 22 图标选择小窗均 `[x]` 带限制并已随 v0.6.1 发布；T57/T59/T60/T79/T80/T81 保持 `[x]`（原有限制不变；T81 仅 Windows 安装包范围；v0.6.1 再发布/再验收已更新）；T73 可选离线拼写检查未实现。限制保留：图标小窗未做真实鼠标点击手测（截图由 eframe 帧缓冲捕获；仅无头渲染冒烟与领域测试，需用户实际点测）、无方向键/Enter/底部实时名称描述条、单击保持打开、首次右上不随节点锚定、无 Esc/最近使用/收藏、调色板高度上限 240 滚动、顶部旧「图标」下拉被小窗开关取代；v0.6.0 全部既有功能限制不变，不声称全量 FreeMind 兼容或真实 GUI/硬件已验证。
>
>
> **v0.6.0 发布验收（历史）**：资产大小/SHA-256 已与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 核对一致；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Windows zip/Linux tar.gz/macOS zip 均含程序、README（88,884 B）、LICENSE、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows exe/安装包未签名（NotSigned），Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装生命周期由 run 49980316902 attempt 2 的 Verify Windows installer lifecycle 在 Publish 前验证通过。测试口径保持静态 514 项 `#[test]`（3 ignored）；Windows 本机/CI 510 passed、3 ignored（运行 513 项）；Linux Ubuntu 与 macOS CI 509 passed、3 ignored（运行 512 项）；i18n 当前 2147 条（静态 1678 + 模板 469；v0.5.2 为 1876=1489+387；v0.5.0 实际 1867 条，旧 1833 已纠正）。T46 与 N-01/N-02/N-03/N-04/E-01/V-01 均 `[x]` 带限制；T57/T59/T60/T79/T80/T81 保持 `[x]`（T81 仅 Windows 安装包范围；v0.6.0 再发布/再验收已更新）；T73 可选离线拼写检查未实现；相关限制与未验证项见下文及待验证记录。
>
> **v0.5.2 发布验收（历史）**：资产大小/SHA-256 已与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 核对一致；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL）；Windows zip/Linux tar.gz/macOS zip 均含程序、README（71,908 B）、LICENSE、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows exe/安装包未签名（NotSigned），Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装生命周期由发布工作流 run 49969713132 的 Verify Windows installer lifecycle 验证通过。v0.5.2 发布时静态 `#[test]` 472 项（3 ignored）；Windows 468 passed/3 ignored（运行 471 项）；Linux Ubuntu 与 macOS 467 passed/3 ignored（运行 470 项）；i18n 1876 条（静态 1489 + 模板 387；v0.5.0 实际 1867 条，旧 1833 已纠正）。T46 折叠修复 `f89c303` 已随 v0.5.2 发布；T57/T59/T60 `[x]` 带限制；T79/T80/T81 保持 `[x]`（T81 仅 Windows 安装包范围；v0.5.2 再发布/验收已更新）；T73 可选离线拼写检查未实现。

### 当前正式发布：v0.6.2 资产

从 [Releases v0.6.2](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.2) 下载。实际资产大小与 SHA-256（已核对 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 一致；`SHA256SUMS` 为 500 B，SHA-256 `0f4431f1988480d8e1d184e6cb01eca3dbb475c8f394e2c06080479da00ec7e7`）：

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,089,814 | `31db46e697249e774c6d1a3d9f89e3a6227d517b59a5f3c37d6c67f2a79204b2` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.2-windows-x86_64-setup.exe` | 6,221,740 | `1aa6eb3515d0ddd87fe9217eccece5f97fb53ba777ef218e380109202b69a37b` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,899,404 | `b73420479b66ba24b5354187f811850dcf1091c68bf629ac233fc8173d403aae` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,994,668 | `ed0cb58789a1d8bb36603ac7f70ad6950e77362023adc30ce2bb9daaff8051d5` |
| Android（调试 APK） | `freemind-rs-0.6.2-android-debug.apk` | 21,401,931 | `e8ac99acdc623cc0fb164c099cbe23097264896655b5aaab48a15a924b7caf1c` |
| 校验和文件 | `SHA256SUMS` | 500 | `0f4431f1988480d8e1d184e6cb01eca3dbb475c8f394e2c06080479da00ec7e7` |

- Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、`README.md`（106,507 B；v0.6.1 为 99,914 B）、`LICENSE`、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Android APK 仍为 **debug 签名**且**未带 OFL 许可文件**。
- Windows `freemind-rs.exe` 与安装包均**未签名（NotSigned）**，首次运行/安装可能出现 SmartScreen 提示；macOS 便携包未签名（首次运行前按需执行 `xattr -dr com.apple.quarantine freemind-rs`）。
- 发布工作流 run 50031317278 attempt 2 成功（attempt 1 的 macOS 构建因 runner 排队被取消，重跑失败作业后通过）：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- 校验：`sha256sum -c SHA256SUMS` / `shasum -a 256 -c SHA256SUMS`，或 `python packaging/generate_checksums.py <资产目录> --check`。
- 详细验收记录、历史本地验证与限制见 [CHANGELOG.md](freemind-rs-plan/CHANGELOG.md)、[TEST_PLAN.md](freemind-rs-plan/TEST_PLAN.md) 与 [packaging/README.md](packaging/README.md)。

### 历史发布：v0.6.1 资产（2026-12-17T07:47:22Z，tag b44b796）

从 [Releases v0.6.1](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.1) 下载。实际资产大小与 SHA-256（已核对 `SHA256SUMS`、`generate_checksums.py --check` 与 GitHub API digest 一致；`SHA256SUMS` 为 500 B，SHA-256 `0afd18f440daacd1675d12663c9474817e6a5ffa6c92956fce5667857c6f814b`）：

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,086,534 | `56f71ca4fae3dafbf0575f999815552bd3d222214734613938da7d67a70e6afe` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.1-windows-x86_64-setup.exe` | 6,218,129 | `2b1084d290e6c111511627c290de2455c5673d0e64d8e2944418ced0a98fdd76` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,896,262 | `d228626fbd74447fbc150e04795c49d4bd3e6be4c987fa99694fbcbf7d5156c5` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,990,914 | `6043d30ae64de54e436ccfc39d2f0fe372fe1066ba512072e22d3dc2b026f523` |
| Android（调试 APK） | `freemind-rs-0.6.1-android-debug.apk` | 21,380,987 | `b0d5e31f3b7c9421dbd7cae25a294e46b4c8f483ad50b43957397eceb8e7ab8e` |
| 校验和文件 | `SHA256SUMS` | 500 | `0afd18f440daacd1675d12663c9474817e6a5ffa6c92956fce5667857c6f814b` |

- Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、`README.md`（99,914 B；v0.6.0 为 88,884 B）、`LICENSE`、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Android APK 仍为 **debug 签名**且**未带 OFL 许可文件**。
- Windows `freemind-rs.exe` 与安装包均**未签名（NotSigned）**，首次运行/安装可能出现 SmartScreen 提示；macOS 便携包未签名（首次运行前按需执行 `xattr -dr com.apple.quarantine freemind-rs`）。
- 发布工作流 run 50002169503 首次尝试（attempt 1）一次成功：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过，无失败重试；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。v0.6.0 发布工作流 attempt 1 的 Maven 429 限流与 attempt 2 重试仅保留为历史记录，不套用到 v0.6.1。
- 校验：`sha256sum -c SHA256SUMS` / `shasum -a 256 -c SHA256SUMS`，或 `python packaging/generate_checksums.py <资产目录> --check`。
- 详细验收记录、历史本地验证与限制见 [CHANGELOG.md](freemind-rs-plan/CHANGELOG.md)、[TEST_PLAN.md](freemind-rs-plan/TEST_PLAN.md) 与 [packaging/README.md](packaging/README.md)。

### 历史发布：v0.6.0 资产（2026-12-17T05:13:38Z，tag f2cb685）

以下为 v0.6.0 历史发布资产。

从 [Releases v0.6.0](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.0) 下载。实际资产大小与 SHA-256（已核对 `SHA256SUMS`、`generate_checksums.py --check` 与 GitHub API digest 一致；`SHA256SUMS` 为 500 B，SHA-256 `059a808e820e7df3c87024fe578b9d571d6bad2e8d887f86e0bb009b227743df`）：

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,081,759 | `eae67aa20b25df3889e50b96ab5b162babacb36493993b2e7fd3d1e8b4eb3a72` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.0-windows-x86_64-setup.exe` | 6,216,181 | `4e8e7b84f2f022293b48ccbb3f5bb873036b95d8305c9e1331da0aea069cbf82` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,892,652 | `b8f946c2c4ec8a4d061796b5c1c67e6129df0e919f672b60427b396f54d31dc8` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,986,486 | `82229a32e8eec48f3b3463c3db03cbd5d1ca73bbd073f5b07fdb24cbe216f8b9` |
| Android（调试 APK） | `freemind-rs-0.6.0-android-debug.apk` | 21,376,139 | `1b7d6effc2f8b72e94575380fb37bbcf057b3e5fc18ef51ac15414fd3bddec5e` |
| 校验和文件 | `SHA256SUMS` | 500 | `059a808e820e7df3c87024fe578b9d571d6bad2e8d887f86e0bb009b227743df` |

- Windows 便携包、Windows 安装包、Linux 便携包、macOS 便携包均含程序、`README.md`（88,884 B）、`LICENSE`、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Android APK 仍为 **debug 签名**且**未带 OFL 许可文件**。
- Windows `freemind-rs.exe` 与安装包均**未签名（NotSigned）**，首次运行/安装可能出现 SmartScreen 提示；macOS 便携包未签名（首次运行前按需执行 `xattr -dr com.apple.quarantine freemind-rs`）。
- 发布工作流 run 49980316902：attempt 1 时 Android 作业在 `Assemble Android debug APK` 失败（Gradle 配置阶段访问 Maven Central 拉取 `kotlin-stdlib`/`httpmime` 等收到上游 HTTP 429 Too Many Requests；同 attempt 的 Linux/Windows/macOS 构建、便携包冒烟、Windows 安装生命周期与上传均成功，Release 未发布、tag 未移动）；重跑失败作业（attempt 2）后 Android 构建、APK 上传与 Publish GitHub Release 全部成功，三平台产物与 `SHA256SUMS` 生成/校验/发布通过——**不是首次一次成功**。Windows 安装生命周期由 attempt 2 在 Publish 前的 Verify Windows installer lifecycle 验证成功；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- 校验：`sha256sum -c SHA256SUMS` / `shasum -a 256 -c SHA256SUMS`，或 `python packaging/generate_checksums.py <资产目录> --check`。
- 详细验收记录、历史本地验证与限制见 [CHANGELOG.md](freemind-rs-plan/CHANGELOG.md)、[TEST_PLAN.md](freemind-rs-plan/TEST_PLAN.md) 与 [packaging/README.md](packaging/README.md)。

### 历史发布：v0.5.2 资产（2026-12-17T03:47:21Z，tag 74756be）

以下为 v0.5.2 历史发布资产。从 [Releases v0.5.2](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.2) 下载。实际资产大小与 SHA-256（已核对 `SHA256SUMS`、`generate_checksums.py --check` 与 GitHub API digest 一致；`SHA256SUMS` 为 500 B，SHA-256 `389e2c07835c6662b083f85459fd30a704a8ac5cc735cb96644dd0ad53cf5b6e`）：

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 4,983,358 | `3c743834e8c854961763e42a28870eb6528342ea5ac780829e2ad28e692eb08f` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.5.2-windows-x86_64-setup.exe` | 6,152,916 | `9a2e05ec529943c4d00e78693ed986b3f573807b9767ba0a6aeae5f3b2ac772b` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,780,326 | `bc970f274888228a16e1805699cefb4b226d8c97def664257320e7d677373fe2` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,893,294 | `6c44b9b65f16c041bbc7b3ac91501090733ac87d4309a241e372c402f7f8f5e8` |
| Android（调试 APK） | `freemind-rs-0.5.2-android-debug.apk` | 20,960,187 | `77047fc990f4d2148aaec94d1bfa17e50e9776ad9d94ae7097b347ab26fac3c1` |
| 校验和文件 | `SHA256SUMS` | 500 | `389e2c07835c6662b083f85459fd30a704a8ac5cc735cb96644dd0ad53cf5b6e` |

- Windows 便携包、Windows 安装包、Linux 便携包、macOS 便携包均含程序、`README.md`（71,908 B）、`LICENSE`、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL）；Android APK 仍为 **debug 签名**且**未带 OFL 许可文件**。
- Windows `freemind-rs.exe` 与安装包均**未签名（NotSigned）**，首次运行/安装可能出现 SmartScreen 提示；macOS 便携包未签名（首次运行前按需执行 `xattr -dr com.apple.quarantine freemind-rs`）。
- 发布工作流 run 49969713132（attempt 1）一次成功（四构建 job + Publish GitHub Release；Windows/Linux/macOS 便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验/上传均成功）；未发生首发失败或移 tag。Windows 安装生命周期由该 run 的 Verify Windows installer lifecycle 验证成功；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- 校验：`sha256sum -c SHA256SUMS` / `shasum -a 256 -c SHA256SUMS`，或 `python packaging/generate_checksums.py <资产目录> --check`。
- 详细验收记录、历史本地验证与限制见 [CHANGELOG.md](freemind-rs-plan/CHANGELOG.md)、[TEST_PLAN.md](freemind-rs-plan/TEST_PLAN.md) 与 [packaging/README.md](packaging/README.md)。

### 历史发布：v0.5.1 资产（2026-12-16T20:31:51Z，tag da4607a）

以下为 v0.5.1 历史发布资产。从 [Releases v0.5.1](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.1) 下载。实际资产大小与 SHA-256（已核对 `SHA256SUMS`、`generate_checksums.py --check` 与 GitHub API digest 一致；`SHA256SUMS` 为 500 B，SHA-256 `0c68057a5cdd511d8e6f8472b7c76feac902f4ff312ff098dc4e9378c6a4f457`）：

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 4,980,801 | `61c204456acc299b755d6f36f810593f167ab5f40184066560f44e8be8ef030a` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.5.1-windows-x86_64-setup.exe` | 6,150,521 | `f38438bcccd54f4ab802ff38b50ff0e493865faafb25de1d53451a1f8562d52c` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,777,724 | `86c3116f54dfed7849bff46c37a0a154f6c8b3d25a0baa5c82b86de7b3d2323a` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,889,702 | `24625bf34a58fc75969ea23f000645669cae69a3d2855d859ee438543d7b2e71` |
| Android（调试 APK） | `freemind-rs-0.5.1-android-debug.apk` | 20,943,547 | `ce9cc8c6b013bf1932c81a3047c3fc54cd3962ee567d220f8f58409aa90b5d8e` |
| 校验和文件 | `SHA256SUMS` | 500 | `0c68057a5cdd511d8e6f8472b7c76feac902f4ff312ff098dc4e9378c6a4f457` |

- Windows 便携包、Windows 安装包、Linux 便携包、macOS 便携包均含程序、`README.md`（65,460 B）、`LICENSE`、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL）；Android APK 仍为 **debug 签名**且**未带 OFL 许可文件**。
- Windows `freemind-rs.exe` 与安装包均**未签名（NotSigned）**，首次运行/安装可能出现 SmartScreen 提示；macOS 便携包未签名（首次运行前按需执行 `xattr -dr com.apple.quarantine freemind-rs`）。
- 发布工作流 run 49896732520 一次成功（四构建 job + Publish GitHub Release；Windows/Linux/macOS 便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验/上传均成功）；未发生首发失败或移 tag。Windows 安装生命周期由该 run 的 Verify Windows installer lifecycle 验证成功；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- 校验：`sha256sum -c SHA256SUMS` / `shasum -a 256 -c SHA256SUMS`，或 `python packaging/generate_checksums.py <资产目录> --check`。
- 详细验收记录、历史本地验证与限制见 [CHANGELOG.md](freemind-rs-plan/CHANGELOG.md)、[TEST_PLAN.md](freemind-rs-plan/TEST_PLAN.md) 与 [packaging/README.md](packaging/README.md)。

### 历史发布：v0.5.0 资产（2026-12-16T18:43:58Z，tag ec33d2f）

以下为 v0.5.0 当前正式发布时的实际发布资产（历史记录）。从 [Releases v0.5.0](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.0) 下载。实际资产大小与 SHA-256（已核对 `SHA256SUMS`、`generate_checksums.py --check` 与 GitHub API digest 一致）：

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 4,977,492 | `236978d0b03af1b896b81ae36ca560ea024f9f0cf991b086f6e18d64b5e7bc9d` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.5.0-windows-x86_64-setup.exe` | 6,146,757 | `384eb940935ec53ae3ce84438f2ed1872872df7ca9c8aa733e344c2c3f9afeb0` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,770,294 | `e11f5c9e9015f446927185500f0c5e91353bb1fcb3ded45a99f3d854d26e44c7` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,878,097 | `0b80643f11d56d6993e8f3ee667b50e61856b58500cb525dda3d2faa2ebb19d7` |
| Android（调试 APK） | `freemind-rs-0.5.0-android-debug.apk` | 20,940,347 | `9f86547d14a1e4d49bada846920cdd9ac222dd773979c7602b05f7d8f4a07b07` |
| 校验和文件 | `SHA256SUMS` | 500 | `acaf7daf108145b209cac04befc1970e28b4bd4417c904ff70b8b8787459dfb5` |

- Windows 便携包、Windows 安装包、Linux 便携包、macOS 便携包均含程序、`README.md`、`LICENSE`、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Android APK 仍为 **debug 签名**且**未带 OFL 许可文件**。
- Windows `freemind-rs.exe` 与安装包均**未签名（NotSigned）**，首次运行/安装可能出现 SmartScreen 提示；macOS 便携包未签名（首次运行前按需执行 `xattr -dr com.apple.quarantine freemind-rs`）。
- 三平台便携包在 CI 的干净中文路径下冒烟通过（`--help`、`--export html`）；Windows 便携包另有本地干净中文路径冒烟通过；Windows 安装生命周期由 CI run 49874608103 的 Verify Windows installer lifecycle 验证成功。本机完整安装生命周期测试曾因 SmartScreen 交互提示中断（已清理，无安装），CI 侧成功。
- 校验：`sha256sum -c SHA256SUMS` / `shasum -a 256 -c SHA256SUMS`，或 `python packaging/generate_checksums.py <资产目录> --check`。
- 详细验收记录、历史本地验证与限制见 [CHANGELOG.md](freemind-rs-plan/CHANGELOG.md)、[TEST_PLAN.md](freemind-rs-plan/TEST_PLAN.md) 与 [packaging/README.md](packaging/README.md)。

### 历史发布：v0.4.0

从 [Releases v0.4.0](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.4.0) 下载对应平台的压缩包，解压后直接运行：

| 平台 | 压缩包 | 说明 |
| --- | --- | --- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | 单文件 `freemind-rs.exe`；未签名，首次运行可能出现 SmartScreen 提示 |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | 需要系统自带 X11/Wayland 与 OpenGL 环境 |
| macOS (Apple Silicon) | `freemind-rs-macos-arm64.zip` | 未签名，首次运行前执行 `xattr -dr com.apple.quarantine freemind-rs` |
| Android（调试 APK） | `freemind-rs-<版本>-android-debug.apk` | 实验性；debug 签名，可直接安装；适配触屏与软键盘；最低 Android 7.0 (API 24) |

桌面压缩包内含程序、示例导图 `demo.mm`、README 和 LICENSE；Android 调试 APK 与桌面压缩包由同一个 Release workflow 构建并上传。v0.4.0 不包含 T05 及之后功能，也不含 T57 PDF、Windows 安装包、SHA256SUMS 或字体许可文件。

### Windows 可选按用户安装包（v0.6.1 已发布，仅 Windows；v0.6.0/v0.5.2/v0.5.1 历史保留）

`freemind-rs-0.6.1-windows-x86_64-setup.exe`（6,218,129 B，SHA-256 `2b1084d290e6c111511627c290de2455c5673d0e64d8e2944418ced0a98fdd76`）已随 v0.6.1 发布；v0.6.0 的 6,216,181 B、v0.5.2 的 `freemind-rs-0.5.2-windows-x86_64-setup.exe`（6,152,916 B）与 v0.5.1 的 `freemind-rs-0.5.1-windows-x86_64-setup.exe`（6,150,521 B）历史保留；Linux/macOS 仍只提供便携包，**不是全平台安装包**。安装包使用 Inno Setup 6.3+ 构建（脚本优先复用已安装版本，否则下载固定 6.7.3 并校验 SHA-256）。行为与限制：

- 按当前用户安装到 `%LOCALAPPDATA%\Programs\freemind-rs`，仅写 HKCU，不请求管理员权限。
- 桌面快捷方式与 `.mm` 关联默认都不勾选；勾选 `.mm` 关联时，仅在系统无默认 `.mm` 程序时设为默认，否则只登记“打开方式”，不覆盖既有默认程序；升级时可取消关联。
- 升级保留 `AppId`、安装目录、用户偏好（`%APPDATA%\freemind-rs`）与用户地图；卸载只移除程序文件、自身快捷方式和关联登记，不删除用户偏好或地图。
- 安装向导为英文、任务描述为中文。`freemind-rs.exe` 与安装包均**未签名**（可能出现 SmartScreen 提示）；Android APK 仍为 debug 签名。
- CI run 50002169503（v0.6.1 发布工作流）首次尝试（attempt 1）一次成功，Verify Windows installer lifecycle 在 Publish 前通过（安装/可选 `.mm` 关联/升级保留数据/取消关联/卸载清理且用户数据保留；无失败重试）；v0.6.0 发布工作流 run 49980316902 attempt 1 Android 因 Maven Central HTTP 429 失败、同 attempt 三平台便携包 smoke/Windows 生命周期/上传成功但未发布 Release/未移 tag，重跑失败作业 attempt 2 后 Android 与 Publish 成功（历史保留）；v0.5.2 发布工作流 run 49969713132、v0.5.1 run 49896732520、v0.5.0 run 49874608103 历史验证保留；本地曾完成 6 步安装/关联/升级到测试版本 99.0.0/取消关联/卸载验证，另一次本机完整生命周期因 SmartScreen 交互提示中断（已清理、无安装）。Windows 安装包 6,218,129 B / SHA-256 `2b1084d290e6c111511627c290de2455c5673d0e64d8e2944418ced0a98fdd76`；Linux/macOS 安装包未做。

## 构建与运行

```powershell
# 开发运行
cargo run --release -- assets/demo.mm

# 打包（单文件 exe，已开启 LTO + strip + opt-level=z）
cargo build --release
# 产物：target\release\freemind-rs.exe
```

要求：Rust 1.80+，Windows / Linux / macOS（本仓库主要在 Windows 上验证）；Android 构建见下文。

版本：`Cargo.toml` / `android/rust/Cargo.toml` 为 `0.6.2`，`Cargo.lock` / `android/rust/Cargo.lock` 中 `freemind-rs` / `freemind-rs-android` 为 `0.6.2`，Android `android/app/build.gradle` 为 `versionCode 10` / `versionName "0.6.2"`；v0.6.2 已正式发布（2026-12-17T10:47:18Z，北京时间 2026-12-17 18:47:18；tag 指向 `9f02482f9dc38a4447bc45b6d1e628d9c6f3351b`）；当前正式发布为 v0.6.2；v0.6.1/v0.6.0/v0.5.2/v0.5.1/v0.5.0 历史记录与资产表保留；发布后文档提交仅改文档，不改变 tag 发布代码或资产。

### PDF 导出依赖与随包字体许可（0.5.0 新增）

- T57 新增纯 Rust 依赖：`pdf-writer 0.16.0`、`ttf-parser 0.25.1`、`subsetter 0.2.6`（关闭 `variable-fonts`，仅 TrueType `glyf` 路径），传递依赖 `ryu 1.0.23`；均为 MIT OR Apache-2.0，无新增系统库；release 二进制约增加 1.64MB。
- 随包字体：`assets/fonts/NotoSansSC-Regular-gb2312.ttf.gz`（Noto Sans SC Regular，GB2312 全部汉字 + Latin 常用区，gzip TTF，1,512,149 字节；SIL OFL 1.1），许可文本为 `assets/fonts/OFL-NotoSansSC.txt`；运行时按导出用字二次子集化后嵌入。
- 三平台便携包与 Windows 安装包已随 v0.6.1 附带 `licenses/OFL-NotoSansSC.txt`（v0.6.0/v0.5.2/v0.5.1/v0.5.0 同样附带）；Android APK 内未带该许可文件，是已知限制。

### Android（实验性）

仓库内提供最小 Android 工程壳（`android/`，使用 GameActivity）：Rust 动态库由 `android/rust` 包装层构建（`arm64-v8a` / `x86_64`），Gradle 生成 debug APK，并已在用户 Android 设备上启动。顶部菜单与底部状态栏已加入系统栏/挖孔安全区留白；系统软键盘中文输入与候选选词提交已通过 Android 真机截图确认可用（桌面端仍使用 crates.io winit 0.30.13，不受影响）。触屏画布已接入双指捏合缩放、双指平移，并在触屏状态栏提供 `+` / `-` / `适应` 按钮（桌面缩放交互不变；新触屏缩放尚待真机确认）。Android 文件选择器（SAF）、应用私有存储路径与剪贴板等适配仍在进行；构建步骤、环境要求与已知限制见 [android/README.md](android/README.md)。v0.6.1 Android debug APK 为 `versionCode 9` / `versionName "0.6.1"`，已随 v0.6.1 发布（仍为 debug 签名且未带 OFL 文件；v0.6.0 APK 的 versionCode 8/versionName 0.6.0、v0.5.2 APK 的 versionCode 7/versionName 0.5.2 历史保留）。

## 命令行导出

```powershell
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export opml assets/demo.mm demo.opml
freemind-rs --export md   assets/demo.mm demo.md
freemind-rs --export html assets/demo.mm demo.html
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export png  assets/demo.mm branch.png --branch 2 --current-fold --width 2000
```

无窗口运行，内部用离屏 egui 上下文测量文字，SVG 布局与界面一致；`html` 生成单文件离线 HTML（内联 CSS/JS 与导图数据，无外部资源），`png`/`jpeg` 生成整图离屏位图（默认 2×、与窗口大小无关，`jpg` 为 JPEG 别名）；`pdf` 生成单页矢量 PDF（文字可选中/复制，`--scale`/`--width`/`--height`/`--transparent` 无效，`--notes-appendix` 可追加备注附录）。离线 HTML 的交互视图支持离线查找、上下跳转、缩放平移、适应窗口、折叠展开与节点详情，富文本标题/备注与图片按纯文本回退。

> Windows Release 版为 GUI 子系统（双击不弹黑框），命令行模式下会自动附着父终端输出；在 PowerShell 批处理脚本中若需同步等待导出完成，可附加管道（如 `.\freemind-rs.exe --export svg assets/demo.mm demo.svg | Out-Host`）或在 CMD 中使用 `start /wait`。

## 快捷键

| 操作 | 快捷键 |
| --- | --- |
| 新建 / 打开 / 保存 | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` |
| 另存为 | `Ctrl+Shift+S` |
| 撤销 / 重做 | `Ctrl+Z` / `Ctrl+Y` |
| 首选项 / 命令面板 / 帮助 | `Ctrl+,` / `Ctrl+Shift+P` / `F1` |
| 退出 | `Ctrl+Q` |
| 切换标签页 | `Ctrl+Tab` / `Ctrl+Shift+Tab`（循环） |
| 关闭 / 恢复关闭的标签页 | `Ctrl+W` / `Ctrl+Shift+T` |
| 固定 / 取消固定标签页 | 标签页右键菜单或「文件」菜单（固定标签排最前，不随 `Ctrl+W` 关闭） |
| 复制 / 剪切 / 粘贴子树 | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` |
| 复制节点纯文字 | `Ctrl+Shift+C` |
| 快速复制分支 | `Ctrl+D`（复制为下一个同级兄弟） |
| 拖动复制 / 整组移动 | 按住 `Ctrl` 拖动节点复制；多选时拖动任一已选节点整组移动，`Ctrl` 拖动整组复制 |
| 排序同级 / 子节点 | 编辑菜单或右键菜单：文字 / 自然数 / 日期 |
| 查找节点 | `Ctrl+F`（`Enter` / `Shift+Enter` 跳转；替换行展开时切回仅查找；搜索栏内可切换整图/当前分支、区分大小写、正则、拼音/简繁/自然排序与结果列表） |
| 查找与替换 | `Ctrl+H` 展开替换行；「替换当前」每次一处，「全部替换」一步撤销 |
| 编辑文字 / 换行 | 双击 或 `F2`（编辑中 `Shift+Enter` 换行；富文本节点会打开富文本编辑器） |
| 编辑富文本 | 菜单「编辑 → 编辑富文本…」/ 右键节点 / 双击富文本节点 |
| 添加子节点 / 下方兄弟节点 | `Tab` 或 `Insert` / `Enter` |
| 上方插入兄弟节点 | `Shift+Enter` |
| 直接键入编辑 | 选中节点后直接输入文字（追加到原文字末尾；`Esc` 取消） |
| 插入当前时间 | `F5`（非编辑状态，UTC）；编辑中可用编辑/右键菜单 |
| 按光标拆分节点 | 编辑中 `Ctrl+Shift+K`；原节点保留子树/备注/ID，中文与 emoji 序列不截断 |
| 合并相邻同级节点 | 编辑或右键菜单；单选并下一个同级，多选连续同级；多个备注先预览 |
| 插入父节点 / 共同父节点 | 「编辑」菜单 / 右键菜单；多选时显示「插入共同父节点」 |
| 升一级 / 降一级 | `Alt+←` / `Alt+→` |
| 多选 | `Ctrl+点击` 增减；`Shift+点击` 选择同父连续节点 |
| 批量剪贴 | 多选后 `Ctrl+C / X / V`：忽略根、祖先去重、按文档顺序、一次撤销 |
| 框选 | 空白处 `Shift`+拖动；`Ctrl/Cmd`+框选追加到原选区；普通空白拖动/中键仍平移 |
| 范围选择 | 编辑菜单「选择」：全选 `Ctrl+A` / 选同级 / 直接孩子 / 整分支 |
| 批量改色 / 批量删除 | 编辑菜单「批量改色」或右键；多选后 `Delete` / 右键「删除选中节点」 |
| 上移 / 下移同级顺序 | `Alt+↑` / `Alt+↓` |
| 删除节点 | `Delete` |
| 删除但保留孩子 | `Shift+Delete`（仅主选节点；引用受影响时确认） |
| 折叠 / 展开 | `空格` |
| 编辑备注 / 链接 | `Ctrl+E` |
| 打开节点链接 | `Ctrl+Enter` |
| 创建克隆 / 解除克隆 | `Ctrl+Shift+D` / 编辑菜单或右键菜单「解除克隆」 |
| 链接后退 / 前进 | `Ctrl+Shift+←` / `Ctrl+Shift+→`（跨标签页历史） |
| 分屏切换焦点 / 全屏 / 回到根节点 | `F6` / `F11` / `Home` |
| 右键样式与快捷菜单 | 右键点击节点 |
| 按方位跳转 | 方向键（自动跟随滚动） |
| 平移 / 缩放 | 桌面：拖动空白（或中键 / 缩略图）/ 滚轮；触屏：双指拖动 / 双指捏合，或状态栏 + / - / 适应 |
| 适应窗口 / 100% / 缩放 | `Ctrl+Shift+F` / `Ctrl+0` / `Ctrl+=` / `Ctrl+-` |

## 项目结构

```
src/
├── main.rs      桌面/CLI 薄入口（调用 lib.rs）
├── lib.rs       库入口：共享 GUI 启动、命令行分发与导出选项解析（Android 入口由 android/rust 包装层提供）
├── app.rs       应用核心状态、构造、状态/撤销/主题/布局、窗口入口与跨领域辅助函数
├── app/         按领域拆分的 app 实现与测试
│   ├── view.rs       只读/专注/折叠/大纲、独占大纲编辑与视图操作/自动跟随
│   ├── files.rs      文件操作、历史版本、定时草稿与后台异步任务
│   ├── imports.rs    文本/HTML/目录树与 XMind 导入
│   ├── edit.rs       编辑、剪贴板、兄弟排序、样式修改与格式刷
│   ├── attributes.rs 自定义属性编辑、属性注册表与属性管理器
│   ├── relations.rs  链接导航、箭头编辑与克隆节点
│   ├── search.rs     搜索、节点定位与条件过滤
│   ├── drag.rs       三区拖拽提交
│   ├── input.rs      快捷键、系统剪贴板事件与命令分发
│   ├── tabs.rs       多文档标签页与会话
│   ├── panes.rs      分屏窗格
│   ├── tests.rs      测试共享辅助函数与核心测试
│   └── tests/        12 个按功能分组的测试子模块（标签页、导入、分支/多标签导出、关联、集成、分屏、异步、打印、克隆等）
├── canvas.rs    画布渲染（视口裁剪）、三区拖拽、右键菜单、内联编辑、箭头绘制与缩略图
├── ui.rs        菜单栏、工具栏、搜索条、大纲/备注/属性/过滤/首选项/命令面板等面板与弹窗（含属性管理器、样式模式管理窗口、.mmfilter 加载/保存）
├── model.rs     节点树数据模型与树操作（属性、时间、链接、克隆、过滤、搜索；条件过滤旧类型重导出）
├── mm.rs        FreeMind .mm 的解析与序列化（含扩展字段、图标/时间/链接保留；属性注册表/attribute_layout 与 ClonePlugin hook 的读写/保留）
├── import.rs    OPML 2.0 / Markdown / 剪贴板缩进大纲 / JSON / CSV / TXT / HTML / 目录树 / XMind 只读导入
├── layout.rs    思维导图与逻辑图布局、增量布局缓存与子树包围盒（含属性表高度、过滤视图展开）
├── theme.rs     界面深浅、导图主题、节点外观与连线/云框样式
├── icons.rs     94 个内置图标（FreeMind 1.0.1 的 75 个 + 19 个本地扩展）、自定义图标导入与 SVG 输出
├── rich.rs      富文本 HTML 解析/渲染、图片加载缓存与 SVG 输出
├── text.rs      跨平台系统字体加载、字体回退链、自动折行与跨帧文字测量缓存
├── media.rs     图片/附件资源管理、另存迁移、未引用清理与 ZIP 打包/解包
├── commands.rs  统一命令表、快捷键解析/冲突检测与命令搜索（含 ApplyPattern 槽位）
├── templates.rs 内置内容模板（会议/项目/学习/SWOT）
├── attributes.rs N-03/N-04 属性表显示规则、列宽/字号与属性注册表管理
├── patterns.rs  N-01 样式模式 patterns.xml 解析/保存、校验、应用与命令支持
├── clone_persist.rs N-02 克隆关系持久化与 FreeMind ClonePlugin hook 兼容保护
├── filter.rs    V-01 条件过滤条件模型、求值、预设 JSON/.mmfilter 映射
├── i18n.rs      界面语言、系统语言检测与缺翻译回退
├── i18n_data.rs 中英文界面资源（v0.6.2 当前 2164 条 = 静态 1695 + 模板 469；v0.6.1 为 2156=1687+469；v0.6.0 为 2147=1678+469；v0.5.2 为 1876=1489+387；v0.5.0 实际 1867 条）
├── zh.rs        中文检索辅助（拼音/首字母与简繁归一化）
├── async_task.rs T70 后台任务（异步加载/保存/导出/打印预览、取消与代际记录）
├── undo.rs      T70 结构共享增量撤销快照（120 步）
├── platform.rs  平台适配（文件对话框；Android 安全区留白，文件选择待 SAF）
├── export.rs    SVG / OPML / Markdown / 离线 HTML / 离屏 PNG / JPEG 导出（统一范围/折叠/备注；PDF 见 export_pdf.rs）
├── export_pdf.rs 单页矢量 PDF 导出（ToUnicode 文字、OFL 字体子集、矢量图形与位图 XObject）
├── print.rs     T59/T60 打印分页模型、每页位图预览、多页 PDF 与虚拟/系统打印（Windows/Unix 调度）
├── print_unix.rs T60 Linux/macOS CUPS 系统打印（lpstat 枚举/默认、lp -P 分页提交、诊断与假执行器测试）
├── offline_html.rs 单文件离线 HTML（内联 CSS/JS、静态大纲与交互导图）
└── perf.rs      T68 性能基线工具（--perf / --perf-gui，perf feature）
assets/
├── demo.mm      示例导图
├── rich-demo.mm 富文本与图片示例
├── rich-sample.png 示例图片
└── fonts/      Noto Sans SC GB2312 子集字体与 OFL 许可（T57）
packaging/       发布打包与验证脚本（Windows 安装包、便携包冒烟、SHA256SUMS；T80/T81，说明见 packaging/README.md）
android/         Android Gradle 工程与包装层（GameActivity 壳、manifest；rust/ 为 cdylib 包装 crate，内含 vendored winit Android IME 补丁）
```

## FreeMind 兼容性说明

**读取**：支持上表所有常见元素。富文本节点（`richcontent TYPE="NODE"`）与备注（`TYPE="NOTE"`）都保留原始 HTML 与纯文本显示文本：NODE 由画布按常用 HTML 子集渲染（含局部字体、链接、嵌套列表与表格）；NOTE 在备注弹窗与常驻备注面板中显示，未修改时原始列表/链接/样式随原文写回，常驻面板对复杂表格只读。`<head>/<style>` 不参与画布显示，未在编辑器中修改时随原文写回。未知的 `map`/`node` 属性、未知子元素（含自闭合与嵌套元素）和 FreeMind/Freeplane 扩展均原样保留，不执行。加密节点（`ENCRYPTED_CONTENT`）内容无法解密，但原属性会完整保留不丢失。T27 富文本样例 `t27-richtext.mm` 已由 FreeMind 1.0.1 重开核对局部字体、颜色、粗斜体、下划线、删除线、链接与有序/无序列表。

**写出**：输出标准 `<map version="…">` 并保留原文件的版本号。已有 `ID` 的节点始终写出 ID；仅为无 ID 但被 `arrowlink` 引用的目标生成 ID，不会给未被引用的节点批量补 ID；复制子树会重新分配运行期 ID 并清除旧文件 ID，避免重复。`arrowlink` 目标可解析时写当前 ID；无法解析时保留原 `DESTINATION` 并在保存前作为风险提示。

**保存保护**：保存前会汇总无法完整保留的内容与无法解析的箭头（例如已知子元素上的未知属性、重复的 `cloud`/`edge`/`richcontent`、缺少必要属性的元素等）及数量，弹出风险窗口；默认不覆盖，可选「取消」「另存为副本…」或明确「仍然保存」。取消不写文件、保留未保存状态；无风险文件照常直接保存。

**图标**：内置 94 个自绘矢量图标（FreeMind 1.0.1 全部 75 个 `BUILTIN` 标识 + 19 个本地扩展；状态/标记/文件/媒体/方向/优先级/人员/表情），支持多图标叠加、检索、排序与移除；
常见 FreeMind `BUILTIN` 名称与别名自动映射，未知图标以紫色标签显示且原名与顺序原样保留；
画布、样式面板与 SVG/PNG/JPEG 导出共用同一套图元。自定义图标支持 PNG/JPEG/GIF/WebP/BMP 位图（≤2MB、≤1024×1024），存入 `icons/` 目录并随资源迁移，缺失时回退通用图形；不支持 SVG/ICO。

**富文本与图片**：富文本编辑器基于 HTML 标记 + 工具栏（粗体/斜体/下划线/删除线、5 种颜色、局部字体族、链接、有序/无序列表、插入图片、转为纯文本）并提供实时预览；编辑正文时保留原 `<head>` 与 `<body>` 外框，只替换正文，表格与未知片段不静默删除。`<img>` 支持相对路径、绝对路径、`file://` 与 `data:` URI（PNG/JPEG/GIF/WebP/BMP），图片独占一行；远程 `http(s)` 图片不发起网络请求（画布显示占位并保留地址，SVG 保留远程 href）。地图已保存时插入的图片复制到地图同级 `images/` 目录并使用相对路径；未保存地图时先暂存内存/绝对路径，保存时写入 `images/`（同名加序号不覆盖）。纯文本回退 `TEXT` 会同步更新；修改含格式的纯文本备注时会先提示可能丢失格式，再次确认才保存。T28 常驻备注面板保留原备注弹窗，支持简单表格预览，复杂表格只读。

**扩展与运行期关系**：节点主 `LINK` 之外的附加链接保存在 `<freemind-rs-links>` 扩展中，FreeMind 1.0.1 重新保存后会丢失附加链接，仅主 `LINK` 保留；外部打开未做自动化验证。完整克隆（`CLONE_ITSELF=true`）在 v0.6.0 起由 FreeMind ClonePlugin hook 持久化，重开后恢复 CloneGroup 并继续双向同步；受保护的 children-only/嵌套/重叠/根参与/冲突/缺成员/缺 CLONE_ID/malformed 等不建立同步，原 hook 保留在扩展字段并在加载/保存时警告确认，编辑保护仅覆盖 app 层选区/内联提交等路径；同步只覆盖内容/外观，不同步折叠/位置/成员时间戳/文件内 ID。箭头编辑器修改起止箭头、颜色、形状（`CUBIC_CURVE`/`LINE`/`FLOW` 等）与控制点，保留未知扩展属性；部分 `SHAPE` 可能被 FreeMind 忽略，失效目标仍进入 T04 保存风险。

**v0.6.0 P1 兼容补全与限制（已发布）**：属性表/属性管理器读写 `attribute_registry` 与 `attribute_layout`，但画布属性表只读且未覆盖全部属性生态；多选批量编辑覆盖外观/图标，链接/箭头/备注/富文本/属性/克隆等仍按主选或单节点；样式模式读写 FreeMind 1.0.1 `patterns.xml`（含旧 0.8），但 schema 不含云框/边框/内边距、多选暂只应用主选、未在真实 FreeMind GUI 双向手工互操作；克隆完整关系经 ClonePlugin hook 持久化，children-only/嵌套等仅保留 hook+警告/确认/保护且不建立同步，编辑保护存在未以受保护节点为选区的路径；过滤补全面板对嵌套 Group 只读摘要、`.mmfilter` 多顶层条件按 OR 映射，且选区/颜色/时间/任意图标/不含任意图标无法由 `.mmfilter` 表达。以上均不声称全量 FreeMind 兼容，真实鼠标/硬件/FreeMind GUI 双向手工互操作限制保留；详见功能列表、[TODO](freemind-rs-TODO.md) 批次 21、[CHANGELOG](freemind-rs-plan/CHANGELOG.md)、[COMPATIBILITY](freemind-rs-plan/COMPATIBILITY.md) 与 [TEST_PLAN](freemind-rs-plan/TEST_PLAN.md)。

## 测试

```powershell
cargo test --locked
```

**v0.6.2 测试与 CI**：静态 `#[test]` 518 项（3 ignored；v0.6.1 为 515，新增 3 项 `fold_levels` 测试：逐层推进、撤销/只读/搜索备份、命令分发）；**Windows 本机/CI 514 passed、3 ignored（运行 517 项）**；**Linux Ubuntu 与 macOS CI 513 passed、3 ignored（运行 516 项）**；i18n 2164 条（静态 1695 + 模板 469；v0.6.1 为 2156=1687+469，新增 8 静态）；本地 Rust 1.100 英文 locale、`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、`cargo check/clippy --locked --features "perf screenshot"`、`screenshot` feature 构建与 `git diff --check` 通过；tag 的 main CI run 50031303286 最终三平台通过（macOS 经 runner 排队取消后重跑）；Release 工作流 run 50031317278（attempt 2）通过；顶栏按钮截图见上文，未做真实鼠标点击手测。

v0.6.1 测试与 CI（历史）：静态 `#[test]` 515 项（3 ignored；v0.6.0 为 514，新增 1 项应用测试 `t_icon_picker_小窗命令渲染与只读不改文档`；v0.5.2 为 472，v0.6.0 新增 42 = 属性 13 + 多选 8 + patterns 8 + 克隆 6 + 过滤 7）；**Windows 本机/CI 511 passed、3 ignored（运行 514 项）**；**Linux Ubuntu 与 macOS CI 510 passed、3 ignored（运行 513 项）**（平台专属测试使 Linux/Windows 运行总数相差 1）；本地 Rust 1.100 英文 locale、`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、`screenshot` feature 编译与 `git diff --check` 通过；`8e2c442` 仅版本号/锁文件、尚无单独 CI（本机英文 locale 510/3）。测试数历史：T78 后 106→111、批次 18 后 168→208、批次 19 至 071d880 为 414、T70 合入（537f912）+25→439、T57 合入（593162b/95cf252）+9→448、T59/T60 合入（5b8a9c5）+13→461（共 464）；v0.5.1 新增 7 项后静态 471 项，Windows 467/3（470 项）、Linux/macOS 466/3（469 项）；v0.5.2 新增 T46 1 项后静态 472 项，Windows 468/3（471 项）、Linux/macOS 467/3（470 项）；v0.6.0 新增 42 项后静态 514 项（Windows 510/3 运行 513 项、Linux/macOS 509/3 运行 512 项）；v0.6.1 新增 1 项应用测试后静态 515 项（Windows 511/3 运行 514 项、Linux/macOS 510/3 运行 513 项）；i18n 当前 2156 条（静态 1687 + 模板 469；v0.6.0 为 2147=1678+469，新增 9 静态、0 模板；v0.5.2 为 1876=1489+387，新增 271；v0.5.0 实际 1867 条=1485+382，旧 1833 为多行 `(` 元组漏数的行数口径，已纠正）。CI：当前 `main`/`origin/main` 为 `b44b796`；其 main CI run 50004141601（attempt 1）三平台全部通过（Ubuntu/macOS 510/3、Windows 511/3）；v0.6.1 已正式发布（2026-12-17T07:47:22Z，北京时间 2026-12-17 15:47:22；tag 指向 `b44b796`；发布工作流 run 50002169503 首次尝试 attempt 1 一次成功，无失败重试）；功能集成 CI `9bb85c8` 49973133437、`af602cd` 49973885069、`0785b97` 49974243840、`cf708e9` 49975586176 均三平台通过；`2e17244` 的 run 49976366508（attempt 1）、`f2cb685` 的 run 49982159462（attempt 1）、`f8a57a3` 发布后文档 run 49983892813 保留；`8e2c442` 仅版本号/锁文件、尚无单独 CI；v0.6.1 资产与校验和/验收记录见上。历史：`74756be` CI run 49970620695 attempt 1 三平台通过、v0.5.2 发布工作流 run 49969713132 attempt 1 一次成功；`f89c303` run 49961554866 attempt 1、`da4607a` run 49898139558 attempt 1、`808abeb` run 49889660487 attempt 1、`8ff1bcc` run 49881307455、`ec33d2f` run 49875694075 attempt 2（attempt 1 macOS 因 runner 排队 15 分钟取消，基础设施；同提交 Release run 49874608103 成功）、`5b8a9c5` run 49870461025、`78fc9fb` run 49864295200 三平台通过；T57 期间 `593162b` 失败→`95cf252` 修复；`537f912` 失败→`4033b85` 修复；T05 run 49793894294 通过。v0.6.0 发布工作流 run 49980316902 最终成功但非一次成功：attempt 1 Android 在 `Assemble Android debug APK` 因 Maven Central HTTP 429 失败、同 attempt 其他平台与上传成功且 Release 未发布、tag 未移动；attempt 2 重跑失败作业后 Android 与 Publish 成功（仅历史，不套用到 v0.6.1）；v0.6.0 资产/校验和/验收与 CI 49982159462 保留。本地 `main`/`origin/main` 为 `b44b796`；本次只改文档，不改变 tag 发布代码 `b44b796` 或资产。Android：v0.6.1 Android debug APK 为 versionCode 9/versionName 0.6.1，已随 v0.6.1 发布（仍 debug 签名且未带 OFL 文件）；v0.6.0 APK 为 versionCode 8/versionName 0.6.0、v0.5.2 APK 为 versionCode 7/versionName 0.5.2（历史保留）；2026-12-16 真机反馈中文软键盘输入与候选提交可用（诊断包 versionCode 2，随后移除诊断浮层）；IME 删除/光标等限制仍待验证。

原版 FreeMind 1.0.1 交叉验证（T05）已通过，该提交的 GitHub Actions CI run 49793894294 在 ubuntu / windows / macos 三平台通过；样例来源与结果见 [T05_REAL_FREEMIND.md](freemind-rs-plan/T05_REAL_FREEMIND.md)。

覆盖：树操作（移动/同级排序/子树粘贴/展开祖先/搜索）、层级编辑（插入父节点/升一级/降一级，保留 ID 与引用）、多选（Ctrl/Shift 同父范围）、框选与范围命令（Shift+空白拖动屏幕矩形、缩放平移后命中、Ctrl 追加、全选/选同级/直接孩子/整分支）与批量改色/删除（一次撤销、只删最上层）、批量移动复制（多选整组拖动移动/Ctrl 整组复制、忽略根与祖先去重、按文档顺序、插入共同父节点、循环/非法落点整组拒绝、剪贴板 CRLF 换行归一化、一次撤销）、删除但保留孩子（顺序与位置、引用确认、箭头清理、一次撤销）、复制与排序（纯文字复制、Ctrl+D 快速复制、Ctrl 拖动复制、同级/子节点文字/自然数/日期稳定排序）、拆分与合并（按光标拆分与组合字符/emoji 边界、合并相邻同级、备注预览、引用重映射、拒绝非相邻/多链接）、快速录入（Insert 加子、Shift+Enter 上方兄弟、直接键入与 IME 候选保护、UTC 时间插入、Esc 取消空节点）、查找替换（T06：范围切换与命中计数、单个/全部替换、标题优先、空查询与无变化不改文档、富文本降级确认与标题/备注互不覆盖、`Ctrl+H`/`Ctrl+F` 切换）、高级查找（T22：整图/当前分支含折叠隐藏后代、区分大小写与正则及非法表达式恢复、结果列表顺序与上下跳转、临时展开与折叠恢复、撤销/保存不写入临时展开）、多文档与标签页（T24/T25：标签页状态隔离、标签栏点击/拖动/固定/关闭/新建/恢复、`Ctrl+Tab`/`Ctrl+Shift+Tab`/`Ctrl+W`/`Ctrl+Shift+T`、关闭未保存标签可取消、退出逐个保存、会话 JSON 还原顺序/固定/活动页/缩放平移、重复打开复用、最近与收藏分开保存）、历史版本（全 ID 快照、按来源保留上限与只清理本应用生成文件、按 ID 对比新增/删除/修改/移动、单分支恢复含冲突拒绝与箭头重映射、间隔配置）、`.mm` 解析与往返、ID/LINK/arrowlink 保留、NODE/NOTE 原文保留、未知 map/node XML 与属性、保存风险拦截（取消 / 另存副本 / 明确保存）、GBK 兼容、OPML/Markdown/剪贴板导入、JSON/CSV 导入（字段与顺序、引号换行、错误行号、编码、往返保存）、TXT/结构化 HTML/目录树（T52：缩进层级、编码严格识别与有损导入、HTML 有限结构、目录只读预览/深度/节点上限/跳过循环与符号链接）、XMind 只读导入（T54：JSON/XML 字段映射、多画布、自实现 ZIP/DEFLATE 与上限校验、未支持内容报告、预览确认与取消不改图）、统一导出与高清位图（T55/T56：范围/折叠/备注与备注附录、分支另存 .mm、插入导图只读源与一步撤销、导出设置重置、旧版导出默认语义、离屏 PNG/JPEG 尺寸/透明/编码/超限可行尺寸、窗口大小无关、CLI 选项与分支标识）、双向与逻辑图布局、折行与自定义样式导出、离线 HTML（T58：结构/自包含、恶意内容转义、空标题与深树、错误路径、样本冒烟）、渲染优化（T69：视口裁剪、子树包围盒、树边端点裁剪、缩略图网格去重、增量布局与文字/缩略图跨帧缓存、大纲与独占大纲虚拟化、增量布局与旧全量逐位一致、拖拽落点/框选起点一致性与整帧渲染冒烟）、安全链接校验、撤销栈状态机、原子写与失败/重试路径（关闭取消、保存失败不关闭窗口、切换文件备份、临时文件命名）、草稿恢复（备份扫描/来源区分/按副本恢复/损坏拒绝）、外部修改/删除/第二实例冲突与同路径复用及 `samples/` 样本库往返。样本库说明见 [samples/README.md](samples/README.md)。

批次 21 五项 P1 功能新增 42 项测试并覆盖：属性表布局/显示模式/尺寸截断/导出与 PDF 分页（`attributes` 及 model/mm/layout/canvas/export/export_pdf/app/ui/undo 等 13 项）；多选批量外观/图标、过滤隐藏与选区刷新、根/一级规则、只读/撤销/资源（8 项）；patterns 1.0.1/旧 0.8 解析生成、应用语义、异常文件保护、存储回退、脚本不执行与英文资源（8 项）；克隆持久化 hook 往返、完整克隆重开同步、受保护类型保留/警告/编辑拒绝、复制粘贴剥离（6 项）；V-01 新条件、属性比较、NOT/嵌套、选区、显示后代/视图展开不改文档折叠、预设 JSON/`.mmfilter` 往返与错误处理、面板渲染（7 项）。批次 21 时 i18n 2147 条（静态 1678 + 模板 469；v0.5.2 为 1876=1489+387，新增 271）。这些测试未替代真实鼠标/硬件/FreeMind GUI 手工验证，相关限制见上文 P1 功能条目、TODO 批次 21、COMPATIBILITY 与 TEST_PLAN。

v0.6.1 新增 1 项应用测试 `t_icon_picker_小窗命令渲染与只读不改文档`：`Alt+I` 默认快捷键与无默认冲突、命令非 mutating、命令开关、单选/多选/无选区渲染、只读打开/查看、渲染与开关不改 map_rev/undo/dirty/选区、小窗保持打开；图标点击/移除最后/清空/导入底层语义由既有 T36/T37/E-01 测试覆盖；小窗通过 egui 无头帧渲染冒烟（无真实鼠标点击手测；eframe 截图已置入 README），`screenshot` feature 编译通过。v0.6.1 时 i18n 2156 条（静态 1687 + 模板 469；v0.6.0 为 2147=1678+469，新增 9 静态、0 模板）。

自动回归（T78）另覆盖：UTF-8 BOM 与 GB18030 四字节解码、固定种子随机树操作不变量与两次写回解析对照、OPML/Markdown 空标题与转义、SVG 空布局与文本转义、400 层深树导出布局、导出入口错误路径（不支持格式/缺失输入/输出不可写）及每个样本的 OPML/Markdown 冒烟。每批必跑命令、覆盖地图与未验证项见 [TEST_PLAN.md](freemind-rs-plan/TEST_PLAN.md)。

批次 19 功能整合另覆盖：属性、时间与条件过滤（T40/T41/T23：属性增删改/顺序/重名/批量赋值、CREATED/MODIFIED 只更新受影响节点、过滤条件 AND/OR、预设保存、过滤视图与投影/只读/导出联动）、富文本标题与常驻备注（T27/T28：局部字体/链接/列表/表格保存、未知片段保留、备注草稿隔离与只读守卫、简单表格预览与复杂表格只读）、媒体与附件（T29–T31：图片入口/暂存/显示缓存/放大/缺图回退、另存迁移、未引用清理预览、ZIP 打包与安全解包）、外观/连线云框/图标（T32/T35/T36/T37：外观字段、虚线/云框、94 个内置图标、自定义位图图标、导出对齐与只读守卫）、格式刷/导图主题/模板（T33/T34：复制套用/按层级/清除、主题分离与自定义、模板副本）、链接/箭头/克隆（T38/T39/T42：多链接往返与清理、链接跳转/历史、箭头形状与失效目标、克隆同步/解除/冲突保留/运行期关系）、层级折叠/专注只读/独占大纲（T46–T49）、命令表/快捷键/首选项/命令面板（T61/T62：冲突检测、上下文、坏配置回退、只读禁用原因）、中文交互/中文检索/多语言（T71–T73：IME 保护、字体回退、拼音/简繁/自然排序、英文资源与回退）、分屏与跨图拖放（T26：焦点隔离、复制子树与资源迁移/回滚、会话还原、标签页维护）、内存与异步（T70：后台打开/保存/导出、uid+map_rev 代际校验与取消、结构共享增量撤销、`--perf-t70`、媒体/图标/克隆/缓存/分屏/多语言集成）。

T57、T59/T60 与发布验收另覆盖：T57 矢量 PDF（单页、文字 ToUnicode 可选中/复制、边/云框/节点形状/内置图标/箭头/徽标/折叠标记/备注附录为矢量、富文本图片/自定义图标为位图 XObject、范围/折叠/备注/主题、GUI/CLI/命令表 `export.pdf`/T70 异步、`--export pdf`、i18n 新增 9 条）由 `export_pdf::tests::t57_*`、`app::tests::t57_*`、`commands::tests::t57_*` 等 9 项测试覆盖；Xpdf 4.05 / Poppler 23.13.0 / MuPDF(PyMuPDF) / pypdf(strict) 打开与中文提取通过，MuPDF 检查 6 份样例文本/图片/绘制越出页面为 0，600dpi 中文/图形清晰，`pdffonts` 显示嵌入子集 + ToUnicode。T59/T60 打印：T59 预览/多页 PDF/虚拟打印既有覆盖；T60 Windows 切片（winspool/ShellExecuteW `"printto"`）与 Linux/macOS CUPS（808abeb：`lpstat -a`/`lpstat -d`、`lp -d <queue> -P <pages> -- <tmp.pdf>`、队列名保守白名单、逐项 argv 无 shell、错误提示与 UI 诊断、提交返回后清理临时 PDF）由 v0.5.1 新增 7 项（print_unix 6 + app 1）覆盖；T60 在 v0.5.1 标记 `[x]` 带限制：真实物理打印机/CUPS 命令未在本机/CI 实际执行（测试用假执行器；Linux CI 另有 Unix-only 真实 Command 执行器/缺失命令测试）、Windows `printto` 未实测、CUPS 同步 `lpstat` 可能阻塞 UI、队列名白名单拒绝非 ASCII/额外标点、CUPS 返回即视为文件已接收并清理临时 PDF、提交 OS 后不可取消；Android/非 Windows 非 Unix 仍仅打印到文件。T46 画布折叠控件修复（`f89c303`，已随 v0.5.2 发布）：展开但仍有未过滤子节点时显示 `−` 并可点击收起，折叠时显示隐藏子节点数；叶子节点及子节点全被过滤隐藏的节点不显示；悬停提示“折叠/展开节点”，命中区域与绘制一致；由回归测试 `t46_展开节点也有折叠控件而叶子与过滤后无可见子节点不显示` 覆盖（新增 1 项；当前静态 472/3 ignored，Windows 468/3、Linux/macOS 467/3；CI run 49961554866 三平台通过）；不改变 `hidden_children` 导出标记、过滤/折叠状态、只读与撤销。T79/T80/T81 保持 `[x]`（T81 仅 Windows 安装包范围；v0.5.2 已正式发布并完成再发布验收：发布工作流 run 49969713132 attempt 1 一次成功、Windows 便携包本地干净中文路径冒烟通过、资产/校验和核验完成；v0.5.0/v0.5.1 历史验收与资产记录保留；详细资产/校验和见 TODO/CHANGELOG）；T80 本地验证（95cf252 上 448/3、Clippy 1.100、release build、actionlint）与安装生命周期证据保留。当前 i18n 1876 条（静态 1489 + 模板 387；T60 Unix +4/+5）；v0.5.0 实际 1867 条（1485+382；旧文档 1833 为多行 `(` 元组漏数的行数口径，已纠正）。

性能基线（开发用，不进入默认二进制）：T68 通过 `perf` feature 提供 `--perf` / `--perf-gui` 子命令，并由 [perf-baseline.ps1](freemind-rs-plan/perf-baseline.ps1) 驱动 1k/10k/50k/100k 宽树/深树的启动、打开、搜索、拖拽帧与 120 步撤销内存测量；T70 追加 `--perf-t70`（`undo old|new <wide|deep> <节点数>`、`ops <wide|deep> <节点数>`），比较整图撤销与结构共享增量撤销的工作集/耗时。当前机器结果、失败点、限制与复现命令见 [PERF_BASELINE.md](freemind-rs-plan/PERF_BASELINE.md)。构建：`cargo build --release --locked --features perf`。该工具不改变默认构建。批次 17 视口裁剪、树边裁剪批量提交、缩略图网格去重与 T69 增量布局、文字/缩略图跨帧缓存、大纲虚拟化均已完成并通过正确性测试；T69 的 3 项 `#[ignore]` 性能基准在最新整合后未重跑（沿用分支此前同机数据）。T70 已实现结构共享增量撤销（100k 宽/深树 120 步工作集约 8.2GiB → 约 162MiB，旧模式在 110/120 步预算停止）与后台异步打开/保存/导出（异步保存 UI 提交阻塞约 133ms → 约 36ms，Windows 实测；部分保存路径仍同步、两处 UI 整图克隆约 36ms、撤销 pop 约 63–67ms、取消为协作式且存在极小写序竞争、Linux/macOS 性能未测）；未实现仅脏子树重排。完整前后数据、剩余项与限制见 [CHANGELOG.md](freemind-rs-plan/CHANGELOG.md) 与 TODO。

## 许可证

本项目代码采用 [MIT](LICENSE) © 2026 jjoji9600-lang。

T57 随包字体 Noto Sans SC Regular GB2312 子集采用 **SIL OFL 1.1**（原文见 `assets/fonts/OFL-NotoSansSC.txt`）；三平台便携包与 Windows 安装包已随 v0.6.1 附带 `licenses/OFL-NotoSansSC.txt`（v0.6.0/v0.5.2/v0.5.1/v0.5.0 同样附带），Android APK 内未带该许可文件。T57 新增的 `pdf-writer`、`ttf-parser`、`subsetter` 及传递依赖 `ryu` 均为 MIT OR Apache-2.0。字体与依赖详情见上文「PDF 导出依赖与随包字体许可」及 [assets/fonts/README.md](assets/fonts/README.md)。
