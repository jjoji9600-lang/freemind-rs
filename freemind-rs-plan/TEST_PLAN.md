# freemind-rs 验收与自动回归测试计划

本文件按 T78 建立，与 `../freemind-rs-TODO.md`、[兼容矩阵](COMPATIBILITY.md)、[变更记录](CHANGELOG.md)、[性能基线](PERF_BASELINE.md) 配套。它记录当前自动化覆盖、每批必跑项与仍未验证的部分；任务是否完成仍以 TODO 勾选和交接记录为准。

## 每批必跑

在仓库根目录依次执行，任一失败都先记录再修复，不隐藏失败、不跳过失败用例：

```powershell
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo check --locked --features screenshot
# perf 相关改动或发版前另跑：
#   cargo clippy --locked --features perf --all-targets -- -D warnings
#   cargo check --locked --features "perf screenshot"
#   cargo test --locked --features perf
git diff --check
```

`.github/workflows/ci.yml` 在 Linux 上运行 fmt 与 clippy，并在 ubuntu / windows / macos 三平台运行 `cargo test --locked`。`f89c303` 的 main CI run 49961554866（attempt 1）三平台全部通过（Ubuntu/macOS 467 passed/3 ignored，运行 470 项；Windows 468 passed/3 ignored，运行 471 项）；`eb78791` 仅版本号/锁文件、尚无单独 CI（本机英文 locale 468/3）；当前本地 `main` 为 `eb78791`、`origin/main` 仍为 `f89c303`（尚未推送）；v0.5.2 尚未打 tag/未发布；当前正式发布仍为 v0.5.1（2026-12-16T20:31:51Z，tag 指向 `da4607a`；发布工作流 run 49896732520 attempt 1 一次成功；历史保留）；T79/T80/T81 维持 `[x]`（T81 仅 Windows 安装包范围；v0.5.1 再发布验收完成；v0.5.2 再发布/再验收待发布后更新）；T60 在 v0.5.1 已发布并标记 `[x]` 带限制；T46 已 `[x]` 并补 `f89c303` 画布折叠控件修复；T73 可选离线拼写检查未实现。历史：T05 提交 `a59d91f` 的 CI run 49793894294 三平台通过；`537f912` 的 run 49850174225 三平台 Test job 曾失败，已在 `4033b85` 修复；T57 期间 `593162b` 的 run 49856942144 曾失败，`95cf252` 修复后 Ubuntu/Windows 通过、macOS 因排队 15 分钟无 runner 被取消（基础设施，不是断言失败）；`78fc9fb` 的 CI run 49864295200、`5b8a9c5` 的 CI run 49870461025、`da4607a` 的 run 49898139558 attempt 1、`ec33d2f` 的 run 49875694075 attempt 2 三平台通过（attempt 1 macOS 因排队 15 分钟无 runner 取消，基础设施；同提交 Release run 49874608103 成功）；v0.5.0 已正式发布（2026-12-16T18:43:58Z，tag 指向 `ec33d2f`；历史保留）；v0.5.0 最终资产与发布记录保留。

## 自动化覆盖地图

| 范围 | 位置 / 代表测试 | 覆盖内容 |
| --- | --- | --- |
| 样本库 | `mm::tests::样本库全部可解析并往返稳定`；`export::tests::t78_导出入口错误与样本冒烟` | `samples/` 至少 6 个 `.mm` 样本逐个解析、两次往返、无保存风险；每个样本再经 OPML/Markdown 无头导出。 |
| 编码 | `mm::tests::兼容_gbk_编码`、`mm::tests::t78_utf8_bom与gb18030四字节` | GBK 中文、UTF-8 BOM、非法 UTF-8 回退 GB18030（含四字节字符与 emoji）。 |
| 树操作不变量 | `model::tests::t78_树操作不变量与往返稳定`；T01/T07/T18/T19 模型测试 | 固定种子 180 步混合操作（增删、插入父节点、升降级、排序、移动、复制子树）；每步检查 ID 唯一、父子/索引一致、`find` 命中同一对象、节点计数一致，并验证两次写回解析后的文字与层级稳定。 |
| 保存失败与数据安全 | `t15_*`、`t12_*`、`t13_*`、`t14_*` 及 T02/T04 测试 | 写入/替换失败保留旧文件、只读目标、失败后可重试、关闭取消、切换文件、临时文件、保存冲突、草稿恢复、历史快照与有损保存保护。 |
| 导出边界 | `export::tests`（T78 新增 3 项 + 既有 5 项） | 空标题、引号/尖括号/和号转义、空布局 SVG 占位、400 层深树导出、导出入口错误（不支持格式、输入缺失、输出不可写）以及样本 OPML/Markdown 冒烟。 |
| 编辑与界面命令 | `app::tests` 的 T02、T04、T07–T09、T12–T19 等 | 键盘事件注入（Insert/Shift+Enter/IME/直接键入/Ctrl+Shift+F）、多选与批量、层级编辑、保存与冲突、历史、拆分/合并预览与引用重映射等；截图见 `../target/*-shot.png` 与 `CHANGELOG.md`。 |
| 框选与范围命令（T20） | `app::tests::t20_范围命令明确区分全选同级孩子与整分支`、`t20_框选按屏幕矩形命中且缩放平移后仍准确` | 全选/选同级/直接孩子/整分支及根叶边界；框选在缩放平移后按屏幕矩形命中、反向拖动、只命中目标节点、Ctrl 追加保留原主选；Shift+空白拖动为框选，普通空白/中键平移未变。 |
| 批量移动复制（T21） | `app::tests::t21_*`（6 项） | 批量复制/剪切忽略根、祖先去重、文档顺序、粘贴唯一 ID 与一次撤销；共同父节点归组/方向/取消/根拒绝；整组移动去重与顺序；循环落点不改文档、不产生撤销且保留重做栈；整组 Ctrl 复制；CRLF 系统文本仍走内部子树粘贴。 |
| 查找替换（T06） | `app::tests::t06_*`（6 项） | 搜索范围 Title/Note/Both 与命中计数、默认 `search` 保持“标题+备注”；「替换当前」标题优先且每次只替换一处、逐次定位到当前/下一命中；「全部替换」不区分大小写并一次撤销；空查询与替换无变化不写文档、不产生撤销、活动编辑中拒绝；`Ctrl+H` 展开替换行与 `Ctrl+F` 切回仅查找（注入键盘事件）；富文本标题/带格式备注降级前需确认、保留 head/body 外框、替换标题与备注互不覆盖、撤销恢复。 |
| 高级查找（T22） | `model::tests::t22_*`（3 项）、`app::tests::t22_*`（5 项） | 整图/当前分支（含折叠隐藏后代）与默认兼容；区分大小写、正则与非法表达式错误恢复；结果标签/仅备注命中；结果列表顺序与上下跳转；搜索跳转临时展开并在关闭/清空/隐藏结果/切分支恢复、手动折叠不被覆盖；撤销快照与保存剔除临时展开；正则/区分大小写/当前分支禁用替换。 |
| 渲染优化（T69，已完成） | `layout::tests` 2 项、`canvas::tests` 10 项、`t69_*` 缓存/虚拟化/联调测试；`src/perf.rs` 同机基准 | 视口裁剪遍历与全量扫描一致且保持文档顺序、父节点在视口外仍遍历到可见子节点、宽树只访问画布附近节点；右键升降级判定与模型等价；树边端点/包围盒裁剪与贝塞尔采样提前停止；缩略图 2px 网格去重槽位；拖拽落点/框选起点与全量判定一致；画布整帧渲染冒烟；增量布局（`layout_cached_into`）、文字测量跨帧缓存、缩略图跨帧缓存、大纲面板/独占大纲虚拟化；与旧全量布局逐位一致、过滤/投影/主题/图标/克隆/媒体/字体版本变化失效；3 项 `#[ignore]` 基准在最新整合后未重跑（沿用批次 17 同机数据）。 |
| 内存与异步（T70，已完成） | `app::tests::t70_*`（17 项，含分屏 4、i18n 1）、`undo::tests`（5 项）、`async_task::tests`（3 项）；`--perf-t70` | 后台打开/保存/导出/分支另存；标签页 uid + `map_rev` 代际校验，取消/关闭/切页/编辑/重开/换焦点丢弃旧结果；异步保存保留 T12/T14/T22/T29–T31/T37 语义，资源迁移/缺失图标等回退同步；结构共享 `UndoStack`（120 步，保留 map 级状态/克隆组/折叠覆盖/过滤隐藏约定）；100k 宽/深树 120 步撤销工作集约 8.2GiB→约 162MiB（旧模式在 110/120 步预算停止）；异步保存 UI 提交阻塞约 133ms→约 36ms（Windows 实测）；限制见下方未验证项。 |
| 属性与时间记录（T40/T41） | `model/mm/app::tests::t40_*`、`t41_*` | 属性增删改/顺序/重名覆盖或允许追加/批量赋值/旧重复键保留；CREATED/MODIFIED 毫秒与旧秒级解析、编辑只更新受影响节点、浏览/搜索/导出/另存迁移不改时间、只读阻止写入。 |
| 条件过滤（T23） | `model/app::tests::t23_*`（含与 T32/T36/T46/T47 联动） | 图标/颜色/时间/属性条件、AND/OR、预设 JSON、应用显示匹配项及祖先、清除还原；过滤视图下投影/专注/只读/导出联动；切换标签页/导入替换清理瞬态。 |
| 富文本标题与常驻备注（T27/T28） | `t27_*`、`t28_*`、`rich::tests`、`app/export` 集成测试 | 局部字体/链接/列表/表格解析与保存、未知片段保留、FreeMind 1.0.1 重开样例；常驻备注面板草稿绑定/切换不串写/取消恢复/只更新 note 与 note_html/简单表格预览/复杂表格只读/只读与大纲守卫。 |
| 媒体与附件（T29–T31） | `media::tests`（9 项）及 `rich/app/export` 集成测试 | 本地/拖入/粘贴截图入口与文字优先、未命名暂存与保存落盘、缩放/缩略图缓存/放大/缺图/重定位、附件列表、另存资源迁移与引用改写、未引用清理预览、Stored/Deflate ZIP 打包与安全解包、导出/重开尺寸一致。 |
| 外观、连线云框、内置与自定义图标（T32/T35/T36/T37） | `t32_*`、`t37_*` 及 `theme/export/app` 相关测试 | 外观字段/一键重置/导出对齐/未知属性保留、连线虚线点线与线宽、云框填色形状、94 个内置图标（75+19）检索排序移除、自定义位图图标导入/暂存/缺失回退/资源迁移、只读守卫。 |
| 格式刷、导图主题与模板（T33/T34） | `app::tests::t33_*`、`t34_*`、`export::tests::t34_*` | 复制/套用/按层级/批量清除与一步撤销、不改文字链接备注、只读；界面深浅与导图主题分离、自定义三色、离线 HTML 不跟随主题、四种模板新建副本不改模板。 |
| 链接、箭头与克隆（T38/T39/T42） | `model/mm/canvas/app/export::tests::t38_*`、`t39_*`、`t42_*` | 多链接往返/链接管理/图内与跨图跳转/前进后退/外部确认；箭头方向/颜色/形状/倾斜回读、折叠恢复、失效目标 T04、导出一致；克隆创建/同步/解除/禁止嵌套重叠/冲突保留/运行期关系。 |
| 折叠、专注只读与独占大纲（T46–T49；T46 补画布折叠控件修复 `f89c303`） | `app::tests::t46_*`–`t49_*`（含 `t46_展开节点也有折叠控件而叶子与过滤后无可见子节点不显示`） | 展开至 N 层/递归/折叠其他/仅路径/恢复；画布折叠控件（`f89c303`）：`FreemindApp::has_fold_control` 在已折叠且有隐藏子节点或展开但仍有未过滤子节点时显示控件（展开 `−` 可点击收起，折叠显示隐藏子节点数），叶子及子节点全被过滤隐藏的节点不显示；悬停提示“折叠/展开节点”，命中区域与绘制一致；不改 `hidden_children` 导出标记、过滤/折叠状态、只读或撤销；专注临时根/面包屑/上级/Home/F11/只读；独占大纲改名/Enter/Tab/Shift+Tab/多行粘贴/拖动排序/批量备注与画布同步/退出后 Tab 恢复。 |
| 命令表、首选项与命令面板（T61/T62） | `commands::tests::t61_*`、`app::tests::t61_*`/`t62_*` | 命令表唯一/默认 FreeMind 方案无冲突、覆盖/重置/冲突阻断、全局与画布上下文、快捷键事件分发；首选项持久化/坏配置逐项回退/应用与取消；命令面板搜索/执行/禁用原因。 |
| 中文交互、检索与多语言（T71–T73） | `text/app/i18n/zh` 的 `t71_*`–`t73_*` | IME 候选保护/焦点释放/标点折行/中英混排/emoji 字素/字体回退/GBK 路径/缩放命中；拼音全拼首字母/简繁/自然排序不改原文；系统语言检测/偏好/1867 条英文资源（含 T57 新增 9 条、T59/T60 新增 55 条）/缺翻译回退/切换语言不改文档与缓存；英文 locale 下异步状态与 `--perf-t70` 帮助测试。 |
| 分屏与跨图拖放（T26） | `app::tests::t26_*`（含分屏/拖放/资源/会话/只读/多语言联动） | 焦点切分、标签页维护、跨图复制常规/多选/根级落点与源根拒绝、图片与自定义图标迁移/唯一名/失败回滚、状态按文档隔离、分屏会话还原、与其他功能联动；固定 50/50 与限制见下方。 |
| 离线 HTML（T58） | `export::tests::t58_*`（6 项）；headless Chrome/CDP 37 项检查（产物 `target/t58-cli`）；CLI 冒烟 | 单文件自包含结构与离线自包含、静态大纲/交互导图标记；恶意内容严格转义不产生可执行内容；转义函数边界；空标题与深树；无头导出 html 与错误路径；样本库离线 HTML 冒烟。 |
| JSON/CSV 导入（T53） | `import::tests::t53_*`（11 项） | JSON/CSV 正常导入与顺序、CSV 引号换行、表头顺序大小写与未知列、重复 ID/缺父/成环/多根/无根/非法输入/字段类型约束报行号、JSON 对象包装与行号定位、字节编码与标题兜底、往返保存重开保持中文引号换行与顺序。 |
| 多文档与标签页（T24/T25） | `app::tests::t24_*`（2 项）、`app::tests::t25_*`（8 项） | 标签页文档状态隔离（地图/布局/路径/脏标记/撤销重做/选区/搜索/备注与富文本编辑/待确认对话框/缩放平移/草稿历史时间戳/磁盘指纹/跨实例锁）；标签页栏点击、拖动排序、固定排最前且拒绝关闭与限制排序、× 关闭、新建与恢复最近关闭；`Ctrl+Tab` / `Ctrl+Shift+Tab`、`Ctrl+W`、`Ctrl+Shift+T`（注入快捷键事件）；关闭未保存标签可取消/保存/丢弃；多个未保存标签退出全部保存或中止；会话 JSON 保存/还原顺序、固定、活动页、各页缩放/平移，跳过缺失或损坏文件；再次打开已打开文件切换标签页不重复加载；最近打开与收藏夹分开保存。 |
| TXT / 结构化 HTML / 目录树（T52） | `import::tests::t52_*`（7 项）、`app::tests::t52_*`（2 项） | TXT 缩进（空格 1 列 / Tab 4 列）与多顶层标题兜底；编码严格识别与有损解码；HTML 嵌套列表/链接/实体、标题层级/段落/空内容；目录预览排序/深度（默认 8，后端上限 64；UI 滑杆 0–16）/截断、跳过循环与符号链接、真实文件系统只读；编码失败取消不改图、有损强制导入；目录预览确认后才导入、取消不改图。 |
| XMind 只读导入（T54） | `import::tests::t54_*`（4 项）、`app::tests::t54_xmind_*`（1 项） | 自实现 Deflate 块解压与 ZIP 容器错误/边界；XMind JSON 与 XML 字段映射、多画布、未支持报告（主题样式/标签/标记/图片/内部链接等）；多画布预览、确认与取消不改图。 |
| 统一导出与高清位图（T55/T56） | `export::tests::t55_*`/`t56_*`（7 项）、`app::tests::t55_*`/`t56_*`（7 项）、`lib::tests::t55_*`（2 项） | 导出范围全图/选中分支；折叠 Preserve（旧版默认）/Current/Expanded；备注与 SVG/位图备注附录；分支另存 `.mm` 与内部链接清理；插入导图只改当前文档、源只读、一步撤销；导出设置窗口与多标签页重置；旧版三参数默认语义；离屏 PNG/JPEG 尺寸、透明/白底、编码与超限可行尺寸提示；窗口大小无关；CLI 选项解析与分支标识（先序序号/文件内 ID/唯一标题）。 |
| 矢量 PDF（T57，已完成带限制；已随 v0.5.0 发布） | `export_pdf::tests::t57_*`（7 项）、`app::tests::t57_*`（1 项）、`commands::tests::t57_*`（1 项）共 9 项；Xpdf 4.05 / Poppler 23.13.0 / MuPDF(PyMuPDF) / pypdf(strict) 验证记录 | 单页矢量 PDF；文字 Type0+CIDFontType2+Identity-H+ToUnicode 可选中/复制、放大清晰；边/云框/节点形状/内置图标/箭头/徽标/折叠标记/备注附录为矢量，富文本图片/自定义图标为位图 XObject；范围/折叠/备注/主题、T70 异步；GUI「PDF 文档…」默认「思维导图.pdf」、CLI `--export pdf`、命令表 `export.pdf`（只读可用、无默认快捷键）；随包 Noto Sans SC GB2312 子集（1,512,149 字节，SIL OFL 1.1）运行时二次子集嵌入，系统回退仅 fsType 允许的 TrueType(glyf)；6 份样例 MuPDF 越界 0、600dpi 清晰、`pdffonts` 嵌入子集+ToUnicode；i18n +9（当前共 1867 条）。 |
| 打印预览与系统打印（T59/T60；T59 已完成带限制，T60 在 v0.5.1 已发布并标记 `[x]` 带限制；v0.5.1 包含 Windows 切片与 Linux/macOS CUPS（808abeb）） | v0.5.1 新增 7 项（print_unix 6 + app 1）；当前 v0.5.2 静态 472 项/3 ignored，Windows 468/3（471 项）、Linux/macOS 467/3（470 项）；i18n 当前 1876 条（T60 Unix +4 静态/+5 模板；v0.5.0 实际 1867 条，旧 1833 已纠正）；`f89c303` 的 CI run 49961554866（attempt 1）三平台通过；v0.5.1 发布工作流 run 49896732520 attempt 1 一次成功；历史 CI run 49889660487/49898139558 三平台通过 | T59：A4/A3、横竖、毫米边距、单页适配与多页拼接、同一 PrintPlan 驱动真实每页位图预览/多页 PDF 输出/页码校验、文件→打印预览 Ctrl+P、命令表、T70 异步、虚拟打印文件、默认“打印固定全图+全部展开”；T60 Windows 切片：winspool 枚举设备/默认、页码范围、取消（后台生成/写盘前；提交 OS 后无法取消）、无打印机/设备不存在/提交失败提示、虚拟打印=写多页 PDF、ShellExecuteW `"printto"` 交默认 PDF 关联程序；T60 Linux/macOS CUPS（808abeb）：`lpstat -a` 枚举队列、`lpstat -d` 默认、`lp -d <queue> -P <pages> -- <tmp.pdf>` 分页提交（PDF 已按用户范围筛选为 1..N；`-P` 限制输出页）；队列名保守白名单、逐项 argv 无 shell；lpstat/lp 缺失、启动失败、非零退出、信号终止、无队列/无默认、无设备/空页数等错误提示与 UI CUPS 诊断；临时 PDF 在提交返回后清理；取消仍只保证提交前；Android/非 Windows 非 Unix 仅打印到文件；T60 限制：真实物理打印机/真实 CUPS 命令未实测（假执行器；Linux CI 另有 Unix-only 真实 Command 执行器/缺失命令测试）、Windows printto 未实测、CUPS 同步 lpstat 可能阻塞 UI、队列名白名单拒绝非 ASCII/额外标点、CUPS 返回即视为已接收、提交 OS 后不可取消。 |
| 打包安装与发布校验（T80/T81，已完成 `[x]`；T81 仅 Windows 安装包范围） | v0.5.1 发布工作流 run 49896732520（attempt 1）一次成功；三平台便携包 CI 干净中文路径 smoke、Windows 便携包本地干净中文路径 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验/上传均通过；实际 v0.5.1 资产大小/SHA-256 见「2026-12-17 发布 v0.5.1」；v0.5.1 tag `da4607a` 的 main CI run 49898139558 attempt 1 三平台通过；T80 `[x]`、T81 `[x]` | `packaging/` 与 `release.yml`：Windows 可选按用户安装包 `freemind-rs-0.5.1-windows-x86_64-setup.exe`、三平台便携包、`SHA256SUMS`、`licenses/OFL-NotoSansSC.txt`；Windows zip/setup、Linux/macOS zip 与 Android debug APK 均已发布；Linux/macOS 无安装器（**不是全平台安装包**）；Windows exe/安装包未签名（NotSigned；SmartScreen 提示）、macOS 便携包未签名、Android 仍 debug 签名且 APK 未带 OFL 许可文件；本机完整安装生命周期曾因 SmartScreen 提示中断（已清理、无安装），CI 生命周期成功；本机历史 pkg-dev 证据（`95cf252` 448/3、Clippy 1.100、release build、actionlint、本地 6 步）保留；v0.5.0 资产校验与发布保持；v0.5.1 已正式发布并完成再发布验收（发布工作流 run 49896732520 attempt 1 一次成功；Windows zip 4,980,801 B、setup 6,150,521 B、Linux 6,777,724 B、macOS 4,889,702 B、APK 20,943,547 B、SHA256SUMS 500 B；校验和/验收见 CHANGELOG 顶部与「发布 v0.5.1」）；v0.5.2 尚未发布，新资产/校验和/再验收待发布后更新。 |
| 富文本、图片与 SVG（T27/T28/T29–T31） | `rich::tests`、`export::tests`、`t02_*`、`t27_*`、`t28_*`、`media::tests`、T29–T31 集成测试及截图 | 富文本原文保留、NOTE/NODE 互不覆盖、局部字体/链接/列表/表格与未知片段保留、常驻备注面板草稿隔离与只读守卫、图片入口/暂存/显示缓存/缺图/资源迁移/ZIP、SVG 节点/图标/备注/箭头；T05 与 T27 样例均以 FreeMind 1.0.1 重开验证（Freeplane 验收不新增）。 |
| 性能基线（T68） | `src/perf.rs`（`perf` feature）、`perf-baseline.ps1`、`PERF_BASELINE.md` | 宽树/深树 1k/10k/50k/100k 的启动、打开、搜索、布局、无头拖拽重排帧、GUI 拖拽更新帧与 120 步撤销峰值内存；单独进程隔离失败点，默认 6 GiB 安全预算，100k 完整撤销另用 8 GiB 补测。不是自动回归门禁，不进入默认二进制。 |

## T78 新增的回归

- `model::tests::t78_树操作不变量与往返稳定`：用固定种子混合调用模型公开操作，每步断言结构不变量并做两次序列化/解析对照。
- `mm::tests::t78_utf8_bom与gb18030四字节`：补足 BOM 与 GB18030 四字节解码。
- `export::tests::t78_空标题与xml转义边界`：空标题/空节点、OPML 属性转义、Markdown 空节点占位、SVG 文本转义与空布局。
- `export::tests::t78_深树导出与布局可完成`：400 层链导出 OPML/Markdown、完成布局与 SVG。
- `export::tests::t78_导出入口错误与样本冒烟`：无头导出的不支持格式、缺失输入、输出不可写路径，以及样本库 OPML/Markdown 全量冒烟。

当前 v0.5.2 测试结果与发布状态：静态 `#[test]` 472 项（3 ignored；v0.5.1 为 471，新增 1 项 T46 折叠控件回归测试 `t46_展开节点也有折叠控件而叶子与过滤后无可见子节点不显示`）；Windows 本机/CI 468 passed、3 ignored（运行 471 项）；Linux Ubuntu 与 macOS CI 467 passed、3 ignored（运行 470 项；平台专属测试使 Linux/Windows 总数相差 1；v0.5.1 时 Ubuntu/macOS 运行 `print_unix::tests::t60_unix_真实命令执行器执行与缺失命令 ... ok`）；本地 Rust 1.100 英文 locale、`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked` 与 `git diff --check` 通过；`eb78791` 仅版本号/锁文件、尚无单独 CI，本机英文 locale 468/3。测试数历史：T78 后 106→111，T20 111→113，T21 113→119，T06 119→125，批次 17 后 125→162，Android 安全区/触屏/T05 互操作 +6→168，批次 18 后 168→208，批次 19 至 071d880 为 414 passed/3 ignored（共 417），T70 合入（537f912）+25→439/3（共 442），T57 合入（593162b/95cf252）+9→448/3（共 451），T59/T60 合入（5b8a9c5）+13→461/3（共 464）；v0.5.1 新增 7 项后静态 471 项（Windows 467/3 运行 470 项、Linux/macOS 466/3 运行 469 项）；v0.5.2 新增 T46 1 项后静态 472 项（Windows 468/3 运行 471 项、Linux/macOS 467/3 运行 470 项）；i18n 当前 1876 条（静态 1489 + 模板 387；v0.5.0 实际 1867 条=1485+382，旧 1833 为多行 `(` 元组漏数的行数口径，已纠正；本次悬停提示复用既有“折叠/展开节点”资源，未新增）。CI：`f89c303` 的 run 49961554866（attempt 1）三平台全部通过（Ubuntu/macOS 467/3、Windows 468/3）；历史：`da4607a` 的 run 49898139558 attempt 1 三平台通过、`808abeb` 的 run 49889660487 attempt 1、`8ff1bcc` 的 run 49881307455、`ec33d2f` 的 run 49875694075 attempt 2（attempt 1 macOS 因 runner 排队 15 分钟取消，基础设施；同提交 Release run 49874608103 成功）、`5b8a9c5` run 49870461025、`78fc9fb` run 49864295200 三平台通过；`537f912` 失败→`4033b85` 修复；T57 期间 `593162b` 失败→`95cf252` 修复（当时 macOS 因 runner 排队取消）；T05 run 49793894294 通过。本地 `main` 为 `eb78791`、`origin/main` 仍为 `f89c303`（`eb78791` 与本次文档提交尚未推送）；本次只改文档，不改变发布代码、版本或资产；当前正式发布仍为 v0.5.1（2026-12-16T20:31:51Z，北京时间 2026-12-17 04:31:51；tag 指向 `da4607a`；发布工作流 run 49896732520 attempt 1 一次成功；v0.5.0 历史保留）；v0.5.1 资产表与全部 SHA-256 保留；v0.5.2 尚未打 tag/未发布，新资产/校验和/验收待发布后更新。Android：v0.5.1 APK 为 versionCode 6/versionName 0.5.1（已发布）；v0.5.2 已升至 versionCode 7/versionName 0.5.2，APK 尚未发布；2026-12-16 真机反馈中文软键盘输入与候选提交可用（诊断包 versionCode 2，随后移除诊断浮层）；IME 删除/光标等限制仍待验证。

2026-12-16 发布：v0.4.0 GitHub Actions 构建成功（Ubuntu/Windows/macOS 桌面 + Ubuntu Android debug APK）；CI 三平台通过；Android APK（versionCode 4 / versionName 0.4.0，arm64-v8a + x86_64，v2 签名）已下载校验，SHA-256 `7A9CDD17DE4BE07485BAA17BCB4AC219D3E50D08BA4D8DB0F2C4977F28D587A4`。

## 2026-12-17 发布 v0.5.0

- 发布：GitHub Release [v0.5.0](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.0) 已正式发布（非草稿/非预发布），发布时间 2026-12-16T18:43:58Z（北京时间 2026-12-17 02:43）；v0.5.0 tag 指向 `ec33d2f`；v0.5.0 发布时 `main`/`origin/main` 为 `ec33d2f`（已推送；v0.5.1 已发布，见下节）；此发布后文档更新仅改文档，不改变发布代码、tag 或资产；v0.4.0 历史记录保留。
- 发布工作流：run 49874608103 **成功**（Android 修复后、Windows、Linux、macOS 四构建 job 与 Publish GitHub Release 全部成功；三平台便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验/上传均成功）。首发 run 49873126951 仅 Android 因 `android/rust/Cargo.lock` 缺少 T57 新依赖（`--locked`）失败，Linux/Windows/macOS 构建与烟测通过但未创建 Release；修复 `ec33d2f` 同步 Android 锁文件（含 hanconv/pinyin/pdf-writer/ryu/subsetter 等），在未发布任何资产前将 v0.5.0 tag 从 `dc0d041` 移到 `ec33d2f` 重跑成功。
- 最终 CI：`ec33d2f` 的 main CI run 49875694075：attempt 2 三平台 Test 全部通过（Linux：fmt + Clippy + test；Windows/macOS：test）；attempt 1 的 macOS Test 曾因排队 15 分钟无 runner 被系统取消（基础设施，不是断言失败），重试（attempt 2）成功；同提交 Release run 49874608103 成功；已确认通过历史 CI：`5b8a9c5` run 49870461025、`78fc9fb` run 49864295200 三平台通过；`593162b` 失败→`95cf252` 修复（macOS 因 runner 排队取消）、`537f912` 失败→`4033b85` 修复、T05 run 49793894294 通过均保留。
- 实际资产（下载核验；字节数/SHA-256 以 `SHA256SUMS` 为准，`generate_checksums.py --check` 与 GitHub API digest 一致；`SHA256SUMS` 500 B / `acaf7daf108145b209cac04befc1970e28b4bd4417c904ff70b8b8787459dfb5`）：
  - `freemind-rs-windows-x86_64.zip`：4,977,492 B，SHA-256 `236978d0b03af1b896b81ae36ca560ea024f9f0cf991b086f6e18d64b5e7bc9d`
  - `freemind-rs-0.5.0-windows-x86_64-setup.exe`：6,146,757 B，SHA-256 `384eb940935ec53ae3ce84438f2ed1872872df7ca9c8aa733e344c2c3f9afeb0`
  - `freemind-rs-linux-x86_64.tar.gz`：6,770,294 B，SHA-256 `e11f5c9e9015f446927185500f0c5e91353bb1fcb3ded45a99f3d854d26e44c7`
  - `freemind-rs-macos-arm64.zip`：4,878,097 B，SHA-256 `0b80643f11d56d6993e8f3ee667b50e61856b58500cb525dda3d2faa2ebb19d7`
  - `freemind-rs-0.5.0-android-debug.apk`：20,940,347 B，SHA-256 `9f86547d14a1e4d49bada846920cdd9ac222dd773979c7602b05f7d8f4a07b07`
- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README、LICENSE、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows exe 与安装包**未签名（NotSigned）**（SmartScreen 提示），macOS 便携包未签名；Android APK 仍 debug 签名且**未带 OFL 许可文件**；Linux/macOS 无安装器（T81 仅 Windows 安装包范围，**不是全平台安装包**）。
- 验证：三平台便携包 CI 干净中文路径 smoke 通过（`--help`/`--export html`）；Windows 便携包本地干净中文路径 smoke 通过；CI run 49874608103 Verify Windows installer lifecycle 通过（安装/可选 `.mm` 关联/升级保留数据/取消关联/卸载清理且用户数据保留）；本机 release 构建/便携包冒烟/安装包构建/校验和生成通过；本机一次完整安装生命周期因 SmartScreen 交互提示中断（已清理、无安装）；历史本地 pkg-dev 验证（`95cf252` 上 448/3、Clippy 1.100、release build、actionlint、本地 6 步）保留作历史证据。
- 验收：T79 发布验收、T80 打包验证、T81 安装和升级均 `[x]`（T81 仅 Windows 安装包范围；T79 记录 T05/T27 原版互操作证据，本次未在 v0.5.0 重跑完整原版 GUI 重开，T69/T70 性能沿用此前实测）；T57、T59 `[x]`（带限制）；**T60 保持 `[~]` 未完整**；T73 可选离线拼写检查未实现；T05–T78 既有状态不变。测试 461 passed/3 ignored（共 464 项），i18n 1867 条（v0.5.0 实际；旧 1833 已纠正）。v0.5.0 发布时 T60 仅有 Windows 切片；T60 Unix 后续于 808abeb 完成并在 v0.5.1 标记 `[x]`，见下方 v0.5.1 发布章节。

## 2026-12-17 发布 v0.5.1

- 发布：GitHub Release [v0.5.1](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.1) 已正式发布（非草稿/非预发布），发布时间 **2026-12-16T20:31:51Z**（北京时间 2026-12-17 04:31:51）；v0.5.1 tag 指向 `da4607a`；v0.5.1 发布时 `main`/`origin/main` 为 `da4607a`（已推送）；本次发布后文档提交仅改文档，不改变 tag 发布代码 `da4607a`、版本或资产；v0.5.0 历史发布记录与资产表保留（tag `ec33d2f`，2026-12-16T18:43:58Z）。
- 发布工作流：run **49896732520**（attempt 1）**一次成功**（Android、Windows、Linux、macOS 四构建 job 与 Publish GitHub Release 全部成功；Windows/Linux/macOS 便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验/上传均成功）；未发生首发失败或移 tag。v0.5.1 tag `da4607a` 的 main CI：run **49898139558**（attempt 1）三平台全部通过（Ubuntu/macOS 466 passed/3 ignored，运行 469 项；Windows 467 passed/3 ignored，运行 470 项）；v0.5.1 测试口径保持静态 `#[test]` 471 项（3 ignored）；i18n 1876 条（静态 1489 + 模板 387；v0.5.0 实际 1867，旧 1833 已纠正）。
- 版本升级（`3f2ce55`，包含在 v0.5.1 tag `da4607a` 中）：`Cargo.toml`、`android/rust/Cargo.toml` 为 `0.5.1`；`Cargo.lock`/`android/rust/Cargo.lock` 中 `freemind-rs`/`freemind-rs-android` 为 `0.5.1`；`android/app/build.gradle` 为 `versionCode 6` / `versionName "0.5.1"`。
- 实际资产（下载核验；字节数/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 一致；`SHA256SUMS` 500 B / `0c68057a5cdd511d8e6f8472b7c76feac902f4ff312ff098dc4e9378c6a4f457`）：
  - `freemind-rs-windows-x86_64.zip`：4,980,801 B，SHA-256 `61c204456acc299b755d6f36f810593f167ab5f40184066560f44e8be8ef030a`
  - `freemind-rs-0.5.1-windows-x86_64-setup.exe`：6,150,521 B，SHA-256 `f38438bcccd54f4ab802ff38b50ff0e493865faafb25de1d53451a1f8562d52c`
  - `freemind-rs-linux-x86_64.tar.gz`：6,777,724 B，SHA-256 `86c3116f54dfed7849bff46c37a0a154f6c8b3d25a0baa5c82b86de7b3d2323a`
  - `freemind-rs-macos-arm64.zip`：4,889,702 B，SHA-256 `24625bf34a58fc75969ea23f000645669cae69a3d2855d859ee438543d7b2e71`
  - `freemind-rs-0.5.1-android-debug.apk`：20,943,547 B，SHA-256 `ce9cc8c6b013bf1932c81a3047c3fc54cd3962ee567d220f8f58409aa90b5d8e`
- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README（65,460 B）、LICENSE、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL）；Windows exe 与安装包**未签名（NotSigned）**（SmartScreen 提示），macOS 便携包未签名；Android APK 仍 debug 签名且**未带 OFL 许可文件**；Linux/macOS 无安装器；T81 仅 Windows 安装包范围，**不是全平台安装包**。
- T60 系统打印（v0.5.1 已发布并标记 `[x]` 带限制）：Windows 切片（5b8a9c5 起）保留 winspool/ShellExecuteW `"printto"` 路径；Linux/macOS CUPS（808abeb，新 `src/print_unix.rs` 1182 行 + print.rs/app.rs/ui.rs/lib.rs/i18n_data.rs，无新依赖、未改 Cargo 版本）：`lpstat -a` 枚举队列、`lpstat -d` 默认、`lp -d <queue> -P <pages> -- <tmp.pdf>` 分页提交（PDF 已按用户范围筛选为 1..N；`-P` 限制输出页）；队列名保守白名单、逐项 argv 无 shell；lpstat/lp 缺失、启动失败、非零退出、信号终止、无队列/无默认、无设备/空页数等错误提示与 UI CUPS 诊断；临时 PDF 在提交返回后清理；取消仍只保证提交前（T70 契约；交给 lp/OS 后无法取消）；Android/非 Windows 非 Unix 仍仅打印到文件。限制/未验证：真实物理打印机和真实 CUPS 命令未在本机/CI 实际执行（测试用假执行器；Linux CI 另有 Unix-only 真实 Command 执行器/缺失命令测试）；Windows ShellExecute `printto` 仍未实测；CUPS 同步 `lpstat` 可能阻塞 UI；队列名白名单拒绝非 ASCII/额外标点；CUPS 返回即认为文件已被接收故随后清理；提交 OS 后不可取消；T59 固定全图全部展开、跨页缝可能切开节点、每页 360px 缩略图连续重建、真实鼠标按钮未逐一点击手测（截图/离屏渲染验证）等限制保留；Windows 切片既有临时打印 PDF 留在 `%TEMP%\freemind-rs-print` 不自动清理的记录保留，CUPS 路径在提交返回后清理。
- 验收：T79 发布验收、T80 打包验证、T81 安装和升级均保持 `[x]`（T81 仅 Windows 安装包范围；v0.5.1 已重新发布并完成再发布验收：发布工作流 run 49896732520 attempt 1 一次成功、v0.5.1 tag `da4607a` 的 main CI run 49898139558 attempt 1 三平台通过、资产/校验和核验与 Windows 便携包本地干净中文路径冒烟通过；T79 记录 T05（`a59d91f`）/T27 原版互操作证据，本次未重跑完整原版 GUI 重开，T69/T70 性能沿用此前实测）；T57/T59 `[x]`（带限制）；T60 `[x]`（带限制）；T73 可选离线拼写检查未实现；T05–T78 既有状态不变。

## 2026-12-17 v0.5.2 准备中（未发布）

- 当前状态：本地 `main` 为 `eb78791`（含折叠修复 `f89c303` 与版本升级 `eb78791`），`origin/main` 仍为 `f89c303`（均未推送）；本次只改文档，不改变发布代码、版本或资产。v0.5.2 **尚未打 tag/尚未发布**；当前正式发布仍为 **v0.5.1**（2026-12-16T20:31:51Z，tag 指向 `da4607a`；发布工作流 run 49896732520 attempt 1 一次成功）；v0.5.1 资产表、全部 SHA-256 与 v0.5.0 历史保留；v0.5.2 新资产、校验和与验收待发布后更新。
- T46 修复（`f89c303 fix(T46): 展开的有子节点也显示画布折叠控件`）：此前画布用 `nb.hidden_children > 0` 判断是否绘制/响应折叠标记，而该字段只对已折叠节点大于 0，导致展开节点没有可点击控件、无法在画布上收起节点；现 `FreemindApp::has_fold_control` 在“已折叠且有隐藏子节点”或“展开但仍有未过滤子节点”时都显示控件：展开显示 `−`（点击收起），折叠显示隐藏子节点计数；叶子节点及子节点全被过滤隐藏的节点不显示；新增悬停提示“折叠/展开节点”；命中区域与绘制条件一致。仅改 `src/canvas.rs` + 回归测试 `t46_展开节点也有折叠控件而叶子与过滤后无可见子节点不显示`，无其它行为变化；不改变 `hidden_children` 导出标记、过滤/折叠状态、只读或撤销。
- 版本升级（`eb78791`）：`Cargo.toml`、`android/rust/Cargo.toml` 为 `0.5.2`；`Cargo.lock`/`android/rust/Cargo.lock` 中 `freemind-rs`/`freemind-rs-android` 为 `0.5.2`；`android/app/build.gradle` 为 `versionCode 7` / `versionName "0.5.2"`（仅版本号/锁文件，尚无单独 CI）。
- 测试与 CI：静态 `#[test]` 472 项（3 ignored；v0.5.1 为 471，新增 1 项 T46 回归测试）；Windows 本机/CI 468 passed、3 ignored（运行 471 项）；Linux Ubuntu 与 macOS CI 467 passed、3 ignored（运行 470 项）；`f89c303` 的 CI run 49961554866（attempt 1）三平台全部通过（Ubuntu/macOS 467/3、Windows 468/3）；`eb78791` 仅版本号/锁文件、尚未推送、尚无单独 CI，本机英文 locale 468/3；i18n 仍 1876 条（静态 1489 + 模板 387；提示复用既有资源，未新增；v0.5.0 实际 1867 条，旧 1833 已纠正）。历史 CI：`da4607a` run 49898139558 attempt 1、`808abeb` run 49889660487 attempt 1、`8ff1bcc` run 49881307455、`ec33d2f` run 49875694075 attempt 2（attempt 1 macOS 因 runner 排队 15 分钟取消，基础设施；同提交 Release run 49874608103 成功）、`5b8a9c5` run 49870461025、`78fc9fb` run 49864295200 三平台通过；`593162b` 失败→`95cf252` 修复（当时 macOS 因 runner 排队取消）、`537f912` 失败→`4033b85` 修复、T05 run 49793894294 通过记录保留。
- 验收状态：T46 已 `[x]` 并补此修复；T57/T59/T60/T79/T80/T81 维持 `[x]`（原有限制不变；T81 仅 Windows 安装包范围；v0.5.1 验收记录保留；v0.5.2 再发布/再验收待发布后更新）；T73 可选离线拼写检查未实现；T05–T78 既有状态不变；v0.5.1/v0.5.0 历史记录保留。

## T05 真实 FreeMind 1.0.1 交叉验证

已用 FreeMind 1.0.1 对真实模板样例执行“freemind-rs 打开→改旁支→保存→原版重开”。样例来源、哈希、步骤与逐字段结果见 [T05_REAL_FREEMIND.md](T05_REAL_FREEMIND.md)。结果：67/67 节点 ID、内部链接、4 个富文本节点、4 条备注、1 张图片、3 个箭头（含原 ID/倾斜属性）、10 个属性、3 个 `linktarget`、4 个 `attribute_layout` 与节点 `CREATED`/`MODIFIED` 均保留；原版 FreeMind 1.0.1 重开正常并能搜索到修改文本；4 个原本无 `TEXT` 的富文本节点被补入纯文本回退。修复两个写回缺陷：arrowlink 未知属性保留、XML 属性换行使用字符引用（新增 2 项单测）。CI：T05 提交 `a59d91f` 的 GitHub Actions [run 49793894294](https://github.com/jjoji9600-lang/freemind-rs/actions/runs/49793894294) 在 ubuntu/windows/macos 三平台通过。

## T68 性能基线

T68 已完成并记录在 [PERF_BASELINE.md](PERF_BASELINE.md)：当前机器为 i7-8750H / 23.88 GiB / Windows 11 Build 26300，release 配置 `opt-level="z"` + LTO。可加载的 1k/10k/50k/100k 宽树与深树均完成无头与 GUI 测量。主要结论：100k 宽树 GUI 拖拽更新帧约 406 ms（仅 update，不含 GPU 呈现/垂直同步）；100k 完整 120 步撤销峰值工作集约 6.66 GiB，6 GiB 安全预算会停在 111 步；纯链超过 200 层被解析器拒绝，调试构建在 200 层深树解析时曾栈溢出（release 成功）。配套的基准脚本、原始日志位置、失败点和复现命令见该报告。基准数据是单机非独占测量，不是自动回归门禁。

批次 17 的 T69 部分优化后同机交错 3 轮结果（Windows 11，release `target\agent-render`，`perf` feature）：wide 100k GUI drag 平均约 495–514 ms → 63.0–63.4 ms，idle 534–591 → 60–64 ms；deep 100k drag 93.9–99.5 → 10.6–11.2 ms，idle 91–95 → 9.5–10.0 ms（约 8–9×）；headless wide layout 101.55 → 91.34 ms、drag_frame 118.39 → 104.78 ms，deep layout 94.49 → 83.42 ms、drag_frame 105.49 → 93.16 ms。本轮 before 受并行负载影响高于 T68 基线（405.7 / 89.0 ms），为非独占测量；after 明显低于 T68 基线。批次 19 的 T69 已完成增量布局、大纲虚拟化、跨帧文字测量缓存与缩略图跨帧缓存（正确性测试）；最新整合后未重跑上述 3 项 ignored 基准，沿用此前同机数据。T70 已完成结构共享增量撤销与异步打开/保存/导出：100k 宽/深树 120 步撤销工作集约 8.2GiB→约 162MiB（旧模式在 110/120 步预算停止），异步保存 UI 提交阻塞约 133ms→约 36ms（Windows 实测；限制见下方）。

## 失败处理

- 失败测试先保留输出与复现步骤，不通过删除、忽略或屏蔽断言来让套件变绿。
- 既有失败与新增失败分列；性能/外部环境类未验证项写入对应任务与交接，不伪装为通过。
- CI 命令与本地命令不一致时，以 `.github/workflows/ci.yml` 为准并在交接中说明。

## 尚未自动化或待验证

- T69/T70：T69 缓存/虚拟化已实现并测正确性；最新整合后未重跑 ignored 性能基准（沿用此前同机数据）；未实现仅脏子树重排。T70 已完成异步与增量撤销；限制：部分保存路径仍同步（保存副本/未命名首次保存/资源迁移/缺失图标/风险冲突确认）；两处 UI 整图克隆（100k 约 36ms）、撤销 pop 约 63–67ms；取消为协作式并存在极小写序竞争；性能仅 Windows 实测，Linux/macOS 未测；T68 的 200 层限制与调试栈溢出未在本批修复。
- T40/T41/T23：属性编辑器、时间显示/写入、条件过滤窗口均未真实鼠标手测；过滤只改变视图，导出包含隐藏节点；时间条件以当前时间计算 N 天内/早于 N 天。
- T27/T28：T27 非完整所见即所得、复杂表格编辑不完整；T28 复杂表格只读、简单表格预览；真实鼠标未手测；T27 样例仅以 FreeMind 1.0.1 重开验证，不新增 Freeplane 验收。
- T29–T31：远程 `http(s)` 图片仍不加载；ZIP 仅资源打包（Stored/Deflate）且解包拒绝越界/覆盖；真实鼠标/拖放/粘贴/另存/清理/ZIP 菜单未手测。
- T32/T35/T36/T37：自定义图标仅 PNG/JPEG/GIF/WebP/BMP、≤2MB、≤1024×1024，不支持 SVG/ICO，未清理未引用图标；T32/T35 未知样式保留；真实鼠标未手测。
- T33/T34：格式刷无持久化规则集；自定义导图主题仅画布背景/根节点填充/主色三色；离线 HTML 不跟随导图主题；模板正文中文回退；真实鼠标未手测。
- T38/T39/T42：附加链接在 FreeMind 1.0.1 重存后丢失（主 LINK 保留），外部打开未自动化验证；箭头无画布拖拽手柄，部分 SHAPE 可能被 FreeMind 忽略；克隆关系仅运行期、不写 `.mm`、重开独立、不同步折叠/位置/成员时间戳、不支持嵌套/重叠；真实鼠标未手测。
- T46–T49：层级折叠/专注/只读/独占大纲真实鼠标与 IME 未逐项手测；退出专注/大纲恢复视图；隐藏节点保留原树。 T46 画布折叠控件修复（`f89c303`）已由回归测试 `t46_展开节点也有折叠控件而叶子与过滤后无可见子节点不显示` 覆盖；仅 `src/canvas.rs` 与 1 项测试改动，不改变 `hidden_children` 导出标记、过滤/折叠状态、只读或撤销。
- T61/T62：细粒度样式/图标/链接/模板内容操作仍走面板/窗口，未逐一建立 CommandId/快捷键；macOS 物理修饰键未实机手测；真实鼠标未手测。
- T71–T73：可选离线拼写检查未实现；低层解析/导出错误、内置图标具体名称、模板正文、离线 HTML 内嵌 UI 等仍中文回退；真实中文 IME/鼠标未逐项手测；仅 Windows 桌面验证。
- T26：固定 50/50（6px 缝，无拖动分隔条、无每窗格独立标签栏）；跨图拖放只复制不移动、仅迁移图片与自定义图标、不迁移节点 LINK 相对附件；分屏会话不保存未命名页内容/选区/撤销栈（沿用 T25）；仅 Windows 桌面验证。
- T57：单页输出，无导出内部分页（打印分页由 T59 打印预览提供，已合入 main）；无 PDF 链接注解/标题元数据；自定义图标为位图（受 T37 限制）；富文本 `font-family` 统一使用 Noto Sans SC，粗体/斜体为合成；生僻字/emoji 无允许回退字体时跳过且无 UI 缺字提示；不支持 CFF 轮廓系统回退；`--scale`/`--width`/`--height`/`--transparent` 对 PDF 无效；filter hidden 按完整文档导出；Xpdf 4.05 / Poppler 23.13.0 / MuPDF(PyMuPDF) / pypdf(strict) 打开与中文提取通过，MuPDF 检查 6 份样例文本/图片/绘制越出页面为 0，600dpi 中文/图形清晰，`pdffonts` 显示嵌入子集 + ToUnicode；GUI 真实鼠标导出/文件对话框未手测。
- T79/T80/T81（v0.5.1 已正式发布并完成再发布验收 `[x]`）：v0.5.1 发布工作流 run 49896732520（attempt 1）一次成功；v0.5.1 tag `da4607a` 的 main CI run 49898139558（attempt 1）三平台通过；T80 三平台便携包 CI 冒烟、Windows 便携包本地干净中文路径冒烟、`SHA256SUMS` 与 GitHub digest 核对/包内容/许可证检查通过；T81 仅 Windows 安装包范围（发布工作流 Verify Windows installer lifecycle 通过；Linux/macOS 无安装器；安装包与程序未签名；向导英文/任务说明中文；Android APK 无 OFL）；T79 记录 T05（`a59d91f`）/T27 原版互操作证据与本次未在 v0.5.1 重跑完整原版 GUI 重开的限制、T69/T70 性能沿用此前实测（最终整合后未重跑基准）；本机完整安装生命周期曾因 SmartScreen 中断（已清理、无安装）；历史本地 pkg-dev 证据（`95cf252` 448/3 等）保留；v0.5.0 历史验收记录保留；v0.5.2 尚未发布，资产、打包与再验收待发布后更新；当前 `f89c303` CI run 49961554866 attempt 1 三平台通过，`eb78791` 仅版本号/锁文件、尚无单独 CI。
- T59/T60：v0.5.1 已发布；T59 已完成带限制（固定全图全部展开、跨页缝可能切开节点、每页 360px 缩略图连续重建、真实鼠标按钮未逐一点击手测（截图/离屏渲染验证）；Windows 切片既有临时打印 PDF 留在 `%TEMP%\freemind-rs-print` 不自动清理的记录保留）；T60 在 v0.5.1 标记 `[x]` 带限制（Windows 切片 + Linux/macOS CUPS 808abeb；真实物理打印机/真实 CUPS 命令未实测（测试用假执行器；Linux CI 另有 Unix-only 真实 Command 执行器/缺失命令测试）；Windows `printto` 未实测；CUPS 同步 `lpstat` 可能阻塞 UI；队列名白名单拒绝非 ASCII/额外标点；CUPS 返回即视为已接收并清理临时 PDF；提交 OS 后不可取消；Android/非 Windows 非 Unix 仍仅打印到文件）；当前 v0.5.2 测试静态 472 项/3 ignored（Windows 468/3 运行 471 项，Linux/macOS 467/3 运行 470 项）；i18n 当前 1876 条（v0.5.0 实际 1867 条，旧 1833 已纠正）。
- 未完成项：T73 可选离线拼写检查未实现；T43–T45、T50/T51、T63–T67、T74–T77 等保持未做；T60 已完成 `[x]` 带限制（未验证项见上）；当前本地 `main` 为 `eb78791`、`origin/main` 仍为 `f89c303`（尚未推送），v0.5.2 尚未打 tag/未发布；当前正式发布仍为 v0.5.1（2026-12-16T20:31:51Z，tag 指向 `da4607a`），发布工作流 run 49896732520 一次成功；`f89c303` CI run 49961554866（attempt 1）三平台通过，`eb78791` 仅版本号/锁文件、尚无单独 CI；v0.5.2 新资产/校验和/验收待发布后更新；v0.5.1/v0.5.0 历史记录保留。
- T20：真实鼠标 `Shift`+空白拖动框选、普通空白拖动平移与缩放后的实际手势未做 GUI 手测；框选几何、修饰键追加和范围命令已由测试覆盖。
- T21：真实鼠标多选拖动、右键/编辑菜单批量入口未做 GUI 手测/截图；拖拽幽灵仍只画锚点节点；系统剪贴板 CRLF 归一化与内部粘贴由测试覆盖，外部文本粘贴分支未改。
- T06：真实搜索栏按钮点击、替换输入框与范围下拉、富文本降级确认警示未做 GUI 手测/截图；`Ctrl+H`/`Ctrl+F` 由注入键盘事件覆盖，替换与富文本确认核心由 app 测试覆盖。替换固定为整图、不区分大小写的字面量匹配（不支持正则/区分大小写/仅整词）；T23 条件过滤与 T72 中文检索已完成（见上方覆盖与新增限制）。
- T22：真实搜索栏范围/选项下拉、结果列表条目点击、分支根提示与红色错误提示未做 GUI 手测/截图；核心由 model/app 测试覆盖。正则/区分大小写/当前分支启用时替换禁用为有意设计。
- T58：真实导出菜单点击与文件对话框未手测；富文本节点/备注按纯文本回退、不内嵌图片；Firefox/Safari/移动端/触摸双指未测；超大图在浏览器中的性能未测。
- T53：真实导入菜单点击与文件选择器未手测；未支持分号/Tab CSV、UTF-16、富字段；JSON 行号定位器若 schema 扩展需同步维护；标题换行的 `.mm` 属性写出已由 T05 改为字符引用（`&#10;` 等）。
- 批次 17 新增搜索/导入/导出界面（高级查找选项与结果列表、导出离线 HTML、导入 JSON/CSV）均未做真实 GUI 手工操作与截图。
- T24/T25：真实鼠标/触屏逐按钮操作（标签页切换、拖动排序、固定/关闭、`Ctrl+Tab`/`Ctrl+W`/`Ctrl+Shift+T` 手按）未逐项手测；仅 Windows 截图（工作树外 `D:\tmp\fm-wt\tabs\target\t25-tabs-shot.png`，不入库）；会话不还原选区/撤销栈/搜索；未命名/未保存标签重启为空页（靠草稿恢复）；仅活动标签自动草稿与定时历史；文本输入或模态时快捷键守卫；Android 真机标签栏/安全区未验证；固定标签不能直接关闭；会话仅空闲落盘，崩溃可能丢最后视图变化。
- T52：真实鼠标 GUI 未手测；TXT 不剥离 Markdown 符号；结构化 HTML 仅支持已列结构（嵌套列表、`h1`–`h6`、`p`、行内文字、`br`、`a href`、`title`），跳过 `script/style/svg`，不映射富文本/图片/表格，不保证复杂 HTML；不支持 UTF-16 等编码；目录不跟随符号链接/重解析点，循环检测依赖规范化祖先路径；目录预览深度默认 8、后端上限 64，UI 滑杆 0–16。
- T54：外部真实 XMind 8/2020/2024 导出样本未验证（测试使用 Python 生成夹具）；主题样式/标签/标记/图片/附件/任务/概要/边界/关系/内部链接/内嵌资源等不映射；备注按纯文本；ZIP/DEFLATE 未 fuzz；JSON 主题嵌套受 serde_json 递归限制；UI 真实鼠标未手测；**不承诺完整兼容**。
- T55/T56：T57 PDF 的限制见上方 T57 条；GUI 真实鼠标操作与原生文件对话框未手测；插入子树清 `file_id` 与箭头链接且内部箭头不重映射；非根分支另存不复制整图级未知 XML/属性；旧画布截图 PNG 路径保留但导出不再触发；离屏位图上限单边 16384 px/总计 3200 万像素/倍率 16（超限返回可行尺寸），无新增 Cargo 依赖。
- 真实系统中文输入法的预编辑显示与候选交互、真实 `Ctrl+Shift+K` 光标读取与鼠标拖动帧；目前由事件注入或命令级测试覆盖。
- 远端 CI：当前本地 `main` 为 `eb78791`、`origin/main` 仍为 `f89c303`（尚未推送）；`f89c303` 的 CI run 49961554866（attempt 1）三平台全部通过（Ubuntu/macOS 467/3、Windows 468/3）；`eb78791` 仅版本号/锁文件、尚无单独 CI（本机英文 locale 468/3）；v0.5.2 尚未打 tag/未发布；当前正式发布仍为 v0.5.1（2026-12-16T20:31:51Z，tag 指向 `da4607a`；发布工作流 run 49896732520 attempt 1 一次成功；v0.5.0 历史保留）。历史：T05 提交 `a59d91f` 的三平台 CI 已通过；`537f912` 的 CI run 49850174225 三平台 Test job 曾失败（英文 locale 下部分断言中文状态文案失败 + Linux Clippy 新 lint），已在 `4033b85` 修复；T57 期间 `593162b` 的 CI run 49856942144 曾失败（字体许可测试跨平台假设），`95cf252` 修复后 Ubuntu/Windows 通过、macOS 因排队 15 分钟无 runner 被取消（基础设施，不是断言失败）；`78fc9fb` run 49864295200、`5b8a9c5` run 49870461025 三平台全部通过；`808abeb` run 49889660487 attempt 1、`8ff1bcc` run 49881307455 三平台通过；`ec33d2f` run 49875694075 attempt 2 三平台通过（attempt 1 macOS 因排队 15 分钟无 runner 被取消，基础设施；同提交 Release run 49874608103 成功）；v0.5.0 发布工作流 run 49874608103 成功与首发 run 49873126951 失败后移 tag 的记录保留；本地功能仅 Windows 11 验证（T70 性能仅 Windows 实测；T57 验证工具/Xpdf/Poppler/MuPDF/pypdf 另见 T57 条）。
