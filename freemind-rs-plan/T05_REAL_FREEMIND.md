# T05 原版 FreeMind 1.0.1 交叉验证

- 验收日期：2026-12-16
- 基线：`main` / `4542314049b584c0ef85d4aec06367c2b4badaad`，另加本轮未提交的 `mm.rs` / `model.rs` / `app.rs` / `export.rs` 修复。

## 环境与启动方式

- FreeMind 1.0.1，安装目录 `C:\Program Files (x86)\FreeMind`。
- 原版 `FreeMind.exe` 是 32 位启动器，找不到可用的 32 位 JRE；安装目录也未自带 JRE。
- 实测现有 JDK 21 需要 `-Djava.security.manager=allow` 才能启动 FreeMind 1.0.1，但主界面导图画布空白，**不适用于本机验收**。
- 改用 Temurin 64 位 JRE `8u514` 便携版（`C:\Users\cc\.jdks\temurin-8-jre\jdk8u514-b01-jre`）直接执行 `freemind.main.FreeMindStarter`，导图渲染正常。桌面快捷方式已备份并改为该 JRE 启动；公共开始菜单快捷方式因当前账户无管理员权限未改。

## 样例来源

1. 来源：FreeMind 1.0.1 安装包自带的真实模板 `C:\Program Files (x86)\FreeMind\accessories\mm2latex_latin1_TEMPLATE.mm`（实际内容为 UTF-8），原文件 SHA-256 `46EF57691B1BF668743E7BC30FC0D512D9662D2CB54D9CE66931F356613D10CE`。
2. 将副本在 FreeMind 1.0.1 中打开并接受旧格式转换；在 `Best Practices` 节点（ID `ID_1657343694`）上通过“手动编辑超链接…”添加本地链接 `#ID_769680777`（目标节点名 `Chapter 3.3 - use latex`），然后保存、关闭。
3. 由此得到的真实样例 SHA-256 `B5C555EAE6F61955D3153D3D26AE62B8231A02B45059E86E26202CB5C98CE443`：version 1.0.1，67 个节点且 67 个 ID，1 条内部链接，4 个 `richcontent TYPE="NODE"`、4 条 `TYPE="NOTE"` 备注、1 个 `<img src="show.png">`、3 个 `arrowlink`、10 个 `<attribute>`、3 个 `<linktarget>`、4 个 `<attribute_layout>`；图片文件 `show.png` 与样例同目录。

## freemind-rs 操作

- 使用本轮源码构建的 Release 版（测试 168 项通过）。
- 打开样例副本 `target/t05/rs-work/mm2latex-t05-rs-edit.mm`，通过“搜索”定位 `More to come ...`（ID `ID_527613947`），点击结果后按 `F2`，将文字改为 `More to come ... [T05 freemind-rs]`，按回车提交并 `Ctrl+S` 保存；应用状态显示已保存。
- 输出：`target/t05/rs-work/mm2latex-t05-rs-edit.mm`，SHA-256 `75C04FE888C3D04C2E7F9AD0C5F800D4A1FE894AC227D2F657CE698DFECBD808`，大小 19294 字节。

## 字段核对

对原样例与 freemind-rs 输出做 XML 语义逐项对比，并在 FreeMind 1.0.1 中重开输出：

| 项目 | 原样例 → freemind-rs 保存版 | 结果 |
| --- | --- | --- |
| 节点与 ID | 67/67 → 67/67，ID 集合完全一致 | 保留 |
| 内部链接 | `Best Practices` 的 `LINK="#ID_769680777"` 保留，目标节点存在 | 保留；FreeMind 重开无错误 |
| 富文本节点 / 图片 | 4 → 4；1 个 `img src="show.png"` → 1，资源同目录存在 | 保留 |
| 备注 | 4 → 4；纯文本与内嵌图片/链接结构对比一致 | 保留 |
| 箭头链接 | 3 → 3；3 个 `arrowlink` 的属性集合一致，含 `ID`、`STARTINCLINATION`、`ENDINCLINATION` | 保留 |
| 扩展属性 | 10 个节点属性、3 个 `linktarget`、4 个 `attribute_layout` 保留；67 个节点的 `CREATED`/`MODIFIED` 与根节点扩展属性保留 | 保留 |
| 目标节点文字 | `More to come ...` → `More to come ... [T05 freemind-rs]` | 预期修改 |
| 标题换行 | `ID_1323406791` 的换行在两版中均为 `\n` | 修复后保留 |
| `TEXT` 属性 | 63 个 → 67 个；4 个原本无 `TEXT` 的富文本节点（`ID_28353139`、`ID_41096153`、`ID_750910605`、`ID_798981776`）被补入由富文本推导的纯文本回退 | 预期兼容性归一化，无内容删除 |

其余 ID、节点属性、顺序、父子结构、属性与扩展子元素均未发现差异。

## 原版重开

- FreeMind 1.0.1 以 JRE 8 启动并打开 `target/t05/freemind-verify/mm2latex-t05-rs-saved.mm`；接受格式转换确认后正常显示，标题为 `mm2latex-t05-rs-saved.mm - FreeMind - 思维导图模式 模式 ...`，无 XML 解析错误。
- 在 FreeMind 的原版查找中搜索 `More to come ... [T05 freemind-rs]`，命中并高亮该节点，确认修改文本被原版读取。
- 额外尝试用 `Ctrl+Enter` 自动跟随本地链接时未得到可判别跳转的截图，因此不将该自动操作作为独立证据；内部链接按上述文件字段与目标节点核对。
- 本机证据：`target/t05/freemind-verify/freemind-reopen.png`、`target/t05/freemind-verify/freemind-reopen-target-search.png`。`target/` 产物不入库。

## 本轮发现并修复的问题

1. **arrowlink 扩展属性丢失**：原实现只认识 `DESTINATION`/`STARTARROW`/`ENDARROW`/`COLOR`，真实 FreeMind 箭头的 `ID`、`STARTINCLINATION`、`ENDINCLINATION` 会被列入保存风险并丢弃。现已为 `ArrowLink` 增加 `extra_attrs`，未知属性原样往返；新增 `mm::tests::t05_arrowlink_未知属性往返保留`。
2. **属性中的换行被规范化**：真实标题 `ID_1323406791` 含 `&#xa;`，Web/XML 解析器会把 XML 属性中的裸换行规范化为空格。现以 `esc_xml_attr` 将换行、回车、制表符写成字符引用（`&#10;` 等）；新增 `mm::tests::t05_换行标题经属性字符引用保持`。

## 检查命令

- `cargo fmt --all -- --check`：通过
- `cargo clippy --locked --all-targets -- -D warnings`：通过
- `cargo test --locked`：168 项通过、0 失败
- `git diff --check`：通过

## 限制

- 仅验证 FreeMind 1.0.1；其他版本不纳入本轮验收。
- 样例是 FreeMind 发行包里的 `mm2latex` 模板，非任意真实用户文件；未系统覆盖所有 FreeMind 扩展。
- 4 个原本无 `TEXT` 的富文本节点新增 `TEXT` 回退，这是现有实现的兼容性归一化，不是内容丢失。
- 原版 FreeMind 的 `FreeMind.exe` 32 位启动器仍未修复，当前使用 JRE 8 直接启动；公共开始菜单快捷方式需要管理员权限才能更新。
- 本轮改动未提交、未推送；当前已发布的最新版本仍为 v0.4.0，不包含这两处写回修复。
