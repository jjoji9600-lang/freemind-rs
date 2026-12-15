# freemind-rs 样本库

本目录是 **T11** 的样本库。所有文件都是为本仓库验收而手写的**合成样本**，不是 FreeMind / Freeplane 原版导出文件；目前尚未用 FreeMind 1.0.1 原版打开验证，相关互操作验收见 TODO 的 **T05**。

| 文件 | 版本号 | 编码 | 覆盖内容 |
| --- | --- | --- | --- |
| `freemind-0.8.0-basic.mm` | `0.8.0` | UTF-8 | 基础节点、字体、图标、折叠与左右分支 |
| `freemind-0.9.0-rich.mm` | `0.9.0` | UTF-8 | `richcontent TYPE="NODE"`（粗体、颜色、链接、`<head>` 样式）、NOTE 列表、图标、云框、连线 |
| `freemind-1.0.1-arrowlinks.mm` | `1.0.1` | UTF-8 | 节点 ID、内部 `LINK="#ID_target"`、`arrowlink`、节点未知属性、未知子元素 |
| `freeplane-1.9.0-extras.mm` | `freeplane 1.9.0` | UTF-8 | Freeplane 版本号、`<attribute_registry>`、`<attribute_layout>`、`<hook>`、`<attribute>` 与未知节点属性（扩展仅保留，不执行） |
| `complex-1.0.1.mm` | `1.0.1` | UTF-8 | 复杂图：多分支、字体/颜色/云框/边、富文本节点、备注列表、属性、内部链接、箭头、未知扩展 |
| `gbk-0.9.0.mm` | `0.9.0` | GBK | GBK 编码回退（由 Python 以 `gbk` 编码生成） |

说明：

- 生成来源：本仓库开发过程中为 T01–T04/T11 验收构造；没有复制或改写 FreeMind/Freeplane 自带文件。
- `samples/gbk-0.9.0.mm` 之外的文件均为 UTF-8；保存时统一写出 UTF-8。
- 这些样本不包含真实个人信息或真实业务数据。
- 自动测试见 `src/mm.rs` 的 `样本库全部可解析并往返稳定`：逐个解析、写回、再解析，核对节点数量、版本号与保存风险。
