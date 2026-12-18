# freemind-rs 历史版本发布归档

本文档归档 **v0.6.4 及更早版本**的发布验收记录、发布资产表与 SHA-256、Windows 安装包历史说明，以及历史测试与 CI 记录。当前正式发布 **v0.6.5** 的发布状态、资产表与验收见 [README.md](README.md)（2026-12-18T13:17:04Z，tag `f5d7528b98593112a2281c484a007d888d8cec1e`）；v0.6.4 及更早历史记录归档于本文档。英文对应文档见 [RELEASES_EN.md](RELEASES_EN.md)，当前英文说明见 [README_EN.md](README_EN.md)。

- 归档版本：v0.6.4、v0.6.3、v0.6.2、v0.6.1、v0.6.0、v0.5.2、v0.5.1、v0.5.0、v0.4.0。
- 当前正式发布：v0.6.5（2026-12-18T13:17:04Z，tag `f5d7528b98593112a2281c484a007d888d8cec1e`），见 README。
- 最新归档版本：v0.6.4（2026-12-18T00:33:25Z，tag `57eb40a9cadea5812539768387fb7e5efbd4eb64`）。

## 历史发布验收

以下为 v0.6.4、v0.6.3、v0.6.2、v0.6.1、v0.6.0、v0.5.2 发布时的发布状态与验收记录（原文保留）。

> **发布状态**：最新正式发布为 **v0.6.4**（非草稿/非预发布；发布时间 2026-12-18T00:33:25Z，北京时间 2026-12-18 08:33:25；[Release v0.6.4](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.4)；tag 指向 `57eb40a9cadea5812539768387fb7e5efbd4eb64`）。发布工作流 run **50191029390**（attempt 1）**一次成功**：Android、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过，无失败重试。tag 的 main CI run **50190989971**（attempt 1）三平台全部通过：Windows **519 passed/3 ignored**（运行 522 项），Ubuntu/macOS **518 passed/3 ignored**（运行 521 项）；静态 `#[test]` 523 项（3 ignored；v0.6.3 发布时为 519，新增 4 项安全回归测试）；i18n 2164 条（静态 1695 + 模板 469；与 v0.6.3 同值）。本次发布后文档提交仅改文档与趋势图，不改变 tag 发布代码 `57eb40a` 或资产。当前正式发布为 v0.6.4；v0.6.3（tag `e3fbbc8`，2026-12-17T14:20:33Z）及更早历史发布记录、资产表与全部 SHA-256 保留在 [RELEASES.md](RELEASES.md)（英文：[RELEASES_EN.md](RELEASES_EN.md)）。
>
> **v0.6.4 验收**：资产大小/SHA-256 已与 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 核对一致；`SHA256SUMS` 为 500 B / `ddd005ff81e8cace6b0ad2526d6a548582f99dedf9d4c30e1510e0ae962bffb9`；Windows 便携包在干净中文路径（含中文和空格）实际冒烟通过（`--help` exit 0、`--export html` exit 0 并生成 33,122 B 离线 HTML，含 `<html`；本地提取复验）；Windows zip/Linux tar.gz/macOS zip 均含程序、README（82,240 B；v0.6.3 为 79,374 B）、`LICENSE`（1,071 B）、`demo.mm`（1,816 B）、`licenses/OFL-NotoSansSC.txt`（4,387 B）；便携包 exe 与安装器提取的 32×32 图标一致（logo；PNG 2,633 B / SHA-256 `2A1E6BA6DDAB61557A88CE57D87FCA833BC58870CB881A9EC18F1841B981CF85`）；Windows exe/安装包未签名（NotSigned），Android APK 为 `versionCode 12` / `versionName "0.6.4"`、仍 debug 签名且未带 OFL 文件，仅 legacy PNG 启动图标（未加自适应图标）；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；安装器仍由 Inno Setup 6.3+ 构建（要求 `assets/app-icon.ico` 存在）。发布时测试口径：静态 `#[test]` 523 项（3 ignored；v0.6.3 发布时 519，新增 4 项安全回归测试）；Windows 519 passed/3 ignored（运行 522 项）；Linux Ubuntu 与 macOS 518 passed/3 ignored（运行 521 项）；i18n 2164 条（静态 1695 + 模板 469；与 v0.6.3 同值）。内容：安全加固（缓存有界化/锁中毒恢复、`percent_decode`/data URI、ZIP 上限与声明校验、`ShellExecuteW` 外链、`printto` 校验/24h 临时 PDF 清理、i18n 模板预编译）与应用图标补齐（`assets/app-icon.*`、Windows exe/安装器/快捷方式/运行时、Android mipmap、macOS 运行时 Dock）。限制：未做独立安全审计；macOS 便携包 Finder 文件图标仍为系统默认（运行时 Dock 图标已设置）；Windows exe/安装包未签名；Android APK 未带 OFL 许可文件；不声称全量 FreeMind 兼容。
>
> **发布状态**：最新正式发布为 **v0.6.3**（非草稿/非预发布；发布时间 2026-12-17T14:20:33Z，北京时间 2026-12-17 22:20:33；[Release v0.6.3](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.3)；tag 指向 `e3fbbc8c41c3f7adb0993c0834c0edcde97fb3f9`）。发布工作流 run **50071000028**（attempt 1）**一次成功**：Android、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过，无失败重试。tag 的 main CI run **50070985325**（attempt 1）三平台全部通过：Ubuntu/macOS **514 passed/3 ignored**（运行 517 项），Windows **515 passed/3 ignored**（运行 518 项）；Linux job 新增的 `perf`/`screenshot` 特性检查步骤已实际执行并成功。本次发布后文档提交仅改文档，不改变 tag 发布代码 `e3fbbc8` 或资产。当前正式发布为 v0.6.3；v0.6.2（tag `9f02482`，2026-12-17T10:47:18Z）及更早历史发布记录、资产表与全部 SHA-256 保留在 [RELEASES.md](RELEASES.md)（英文：[RELEASES_EN.md](RELEASES_EN.md)）。
>
> **v0.6.3 验收**：资产大小/SHA-256 已与 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 核对一致；`SHA256SUMS` 为 500 B / `3621fe7b48635cd66a664f9f7bd0c21f5f1ab7e88365a1aef1bffd51cfd383a0`；Windows 便携包在干净中文路径实际冒烟通过（`--help` 退出码 0、`--export html` 退出码 0 并生成 33,122 B 离线 HTML，demo/LICENSE/OFL 存在；本地提取复验）；Windows zip/Linux tar.gz/macOS zip 均含程序、README（79,374 B；v0.6.2 为 106,507 B）、LICENSE、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows exe/安装包未签名（NotSigned），Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过。发布时测试口径：静态 `#[test]` 519 项（3 ignored；v0.6.2 发布时 518，新增 1 项 `import` 测试 `t54_截断中央目录不panic`）；Windows 515 passed/3 ignored（运行 518 项）；Linux Ubuntu 与 macOS 514 passed/3 ignored（运行 517 项）；i18n 2164 条（静态 1695 + 模板 469；v0.6.2 同为 2164，v0.6.1 为 2156=1687+469）。内容：`src/ui.rs` 拆分为 `src/ui/` 7 个子模块；`rich.rs`/`import.rs` 健壮性修复与新增 `t54_截断中央目录不panic`；Linux CI 检查 `perf`/`screenshot` 可选特性。限制：既有真实鼠标点击手测、Android 真机手势/SAF、Linux/macOS 性能等未验证项保留；不声称全量 FreeMind 兼容。
>
> **发布状态**：最新正式发布为 **v0.6.2**（非草稿/非预发布；发布时间 2026-12-17T10:47:18Z，北京时间 2026-12-17 18:47:18；[Release v0.6.2](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.2)；tag 指向 `9f02482f9dc38a4447bc45b6d1e628d9c6f3351b`）。发布工作流 run **50031317278** 最终成功但非一次成功：attempt 1 中 Android/Linux/Windows 构建与 Windows 测试成功，macOS 构建因 runner 排队被取消、Publish 跳过；重跑失败作业（attempt 2）后 Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过（仅历史记录，不计为一次成功）。tag 的 main CI run **50031303286** 最终三平台全部通过（Windows/Ubuntu 自 attempt 1 通过；macOS 测试因 runner 排队被取消，重跑后通过；Ubuntu/macOS 513 passed/3 ignored，运行 516 项；Windows 514 passed/3 ignored，运行 517 项）。本次发布后文档提交仅改文档，不改变 tag 发布代码 `9f02482` 或资产。当前正式发布为 v0.6.2；v0.6.1（tag `b44b796`，2026-12-17T07:47:22Z）及 v0.6.0/v0.5.2/v0.5.1/v0.5.0 历史发布记录、资产表与全部 SHA-256 保留。
>
> **v0.6.2 验收**：资产大小/SHA-256 已与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 核对一致；`SHA256SUMS` 为 500 B / `0f4431f1988480d8e1d184e6cb01eca3dbb475c8f394e2c06080479da00ec7e7`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html` 生成 33,122 B 离线 HTML、demo/LICENSE/OFL 存在；本地提取复验）；Windows zip/Linux tar.gz/macOS zip 均含程序、README（106,507 B；v0.6.1 为 99,914 B）、LICENSE、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows exe/安装包未签名（NotSigned），Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过。发布时测试口径：静态 `#[test]` 518 项（3 ignored；v0.6.1 为 515，新增 3 项 `fold_levels` 测试）；Windows 514 passed/3 ignored（运行 517 项）；Linux Ubuntu 与 macOS 513 passed/3 ignored（运行 516 项）；i18n 2164 条（静态 1695 + 模板 469；v0.6.1 为 2156=1687+469，新增 8 静态）。功能：顶栏/视图菜单「逐层收起 / 逐层展开」按钮；`src/app.rs` 模块化拆分。限制：逐层按钮未做真实鼠标点击手测（顶栏截图由 eframe 帧缓冲捕获）、无默认快捷键；v0.6.1 图标小窗与 v0.6.0 既有功能限制保持不变；不声称全量 FreeMind 兼容。
>
> **v0.6.1 验收（历史）**：资产大小/SHA-256 已与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 核对一致；`SHA256SUMS` 500 B / `0afd18f440daacd1675d12663c9474817e6a5ffa6c92956fce5667857c6f814b`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Windows zip/Linux tar.gz/macOS zip 均含程序、README（99,914 B；v0.6.0 为 88,884 B）、LICENSE、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows exe/安装包未签名（NotSigned），Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过。测试口径保持静态 `#[test]` 515 项（3 ignored；v0.6.0 为 514，新增 1 项应用测试 `t_icon_picker_小窗命令渲染与只读不改文档`；v0.5.2 为 472）；Windows 本机/CI 511 passed/3 ignored（运行 514 项）；Linux Ubuntu 与 macOS CI 510 passed/3 ignored（运行 513 项）；i18n 2156 条（静态 1687 + 模板 469；v0.6.0 为 2147=1678+469，新增 9 静态、0 模板；v0.5.2 为 1876=1489+387；v0.5.0 实际 1867 条，旧 1833 已纠正）。T36/T37/T40 等既有状态保持；T46 与批次 21 五项 P1 功能、批次 22 图标选择小窗均 `[x]` 带限制并已随 v0.6.1 发布；T57/T59/T60/T79/T80/T81 保持 `[x]`（原有限制不变；T81 仅 Windows 安装包范围；v0.6.1 再发布/再验收已更新）；T73 可选离线拼写检查未实现。限制保留：图标小窗未做真实鼠标点击手测（截图由 eframe 帧缓冲捕获；仅无头渲染冒烟与领域测试，需用户实际点测）、无方向键/Enter/底部实时名称描述条、单击保持打开、首次右上不随节点锚定、无 Esc/最近使用/收藏、调色板高度上限 240 滚动、顶部旧「图标」下拉被小窗开关取代；v0.6.0 全部既有功能限制不变，不声称全量 FreeMind 兼容或真实 GUI/硬件已验证。
>
>
> **v0.6.0 发布验收（历史）**：资产大小/SHA-256 已与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 核对一致；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Windows zip/Linux tar.gz/macOS zip 均含程序、README（88,884 B）、LICENSE、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows exe/安装包未签名（NotSigned），Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装生命周期由 run 49980316902 attempt 2 的 Verify Windows installer lifecycle 在 Publish 前验证通过。测试口径保持静态 514 项 `#[test]`（3 ignored）；Windows 本机/CI 510 passed、3 ignored（运行 513 项）；Linux Ubuntu 与 macOS CI 509 passed、3 ignored（运行 512 项）；i18n 当前 2147 条（静态 1678 + 模板 469；v0.5.2 为 1876=1489+387；v0.5.0 实际 1867 条，旧 1833 已纠正）。T46 与 N-01/N-02/N-03/N-04/E-01/V-01 均 `[x]` 带限制；T57/T59/T60/T79/T80/T81 保持 `[x]`（T81 仅 Windows 安装包范围；v0.6.0 再发布/再验收已更新）；T73 可选离线拼写检查未实现；相关限制与未验证项见下文及待验证记录。
>
> **v0.5.2 发布验收（历史）**：资产大小/SHA-256 已与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 核对一致；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL）；Windows zip/Linux tar.gz/macOS zip 均含程序、README（71,908 B）、LICENSE、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows exe/安装包未签名（NotSigned），Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装生命周期由发布工作流 run 49969713132 的 Verify Windows installer lifecycle 验证通过。v0.5.2 发布时静态 `#[test]` 472 项（3 ignored）；Windows 468 passed/3 ignored（运行 471 项）；Linux Ubuntu 与 macOS 467 passed/3 ignored（运行 470 项）；i18n 1876 条（静态 1489 + 模板 387；v0.5.0 实际 1867 条，旧 1833 已纠正）。T46 折叠修复 `f89c303` 已随 v0.5.2 发布；T57/T59/T60 `[x]` 带限制；T79/T80/T81 保持 `[x]`（T81 仅 Windows 安装包范围；v0.5.2 再发布/验收已更新）；T73 可选离线拼写检查未实现。

## 历史发布版本记录

版本：`Cargo.toml` / `android/rust/Cargo.toml` 为 `0.6.4`，`Cargo.lock` / `android/rust/Cargo.lock` 中 `freemind-rs` / `freemind-rs-android` 为 `0.6.4`，Android `android/app/build.gradle` 为 `versionCode 12` / `versionName "0.6.4"`；v0.6.4 已正式发布（2026-12-18T00:33:25Z，北京时间 2026-12-18 08:33:25；tag 指向 `57eb40a9cadea5812539768387fb7e5efbd4eb64`）；发布时当前正式发布为 v0.6.4；v0.6.3 及更早历史记录与资产表见本文档下文；发布后文档提交仅改文档与趋势图，不改变 tag 发布代码或资产。

版本：`Cargo.toml` / `android/rust/Cargo.toml` 为 `0.6.3`，`Cargo.lock` / `android/rust/Cargo.lock` 中 `freemind-rs` / `freemind-rs-android` 为 `0.6.3`，Android `android/app/build.gradle` 为 `versionCode 11` / `versionName "0.6.3"`；v0.6.3 已正式发布（2026-12-17T14:20:33Z，北京时间 2026-12-17 22:20:33；tag 指向 `e3fbbc8c41c3f7adb0993c0834c0edcde97fb3f9`）；发布时当前正式发布为 v0.6.3；v0.6.2 及更早历史记录与资产表见本文档下文；发布后文档提交仅改文档，不改变 tag 发布代码或资产。

## 历史发布资产

以下为 v0.6.4、v0.6.3、v0.6.2、v0.6.1、v0.6.0、v0.5.2、v0.5.1、v0.5.0、v0.4.0 的发布资产表与 SHA-256（原文保留）。

### 历史发布：v0.6.4 资产（2026-12-18T00:33:25Z，tag 57eb40a）

从 [Releases v0.6.4](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.4) 下载。实际资产大小与 SHA-256（已核对 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 一致；`SHA256SUMS` 为 500 B，SHA-256 `ddd005ff81e8cace6b0ad2526d6a548582f99dedf9d4c30e1510e0ae962bffb9`）：

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,454,272 | `dadf52de965588d65f513145777e381e0b74e4a44549653d01737b72df31c23d` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.4-windows-x86_64-setup.exe` | 6,778,190 | `dd7b392f066899577863ad2709124a2850575dcd9f576627a974fbb72b2ce414` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 7,135,884 | `b9690fd65d7f8f847f94f3ee3d5580b38a2674f0b006c4edfac8f28cbceec151` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 5,229,966 | `e48e3c9dc7d213e460700d649cc865e9bf0b3a96ad0f9e3ac844303f1d691c09` |
| Android（调试 APK） | `freemind-rs-0.6.4-android-debug.apk` | 21,618,589 | `653ffae6080a8a705a5255e8c9e26f84a75876c21a891c749c60a58835b98b2d` |
| 校验和文件 | `SHA256SUMS` | 500 | `ddd005ff81e8cace6b0ad2526d6a548582f99dedf9d4c30e1510e0ae962bffb9` |

- Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、`README.md`（82,240 B；v0.6.3 为 79,374 B）、`LICENSE`（1,071 B）、`demo.mm`（1,816 B）与 `licenses/OFL-NotoSansSC.txt`（4,387 B）；Windows 便携包在干净中文路径（含中文和空格）实际冒烟通过（`--help` exit 0、`--export html` exit 0 生成 33,122 B 离线 HTML，含 `<html`；本地提取复验）；便携包 exe 与安装器提取的 32×32 图标一致（logo；PNG 2,633 B / SHA-256 `2A1E6BA6DDAB61557A88CE57D87FCA833BC58870CB881A9EC18F1841B981CF85`）；Android APK 仍为 **debug 签名**且**未带 OFL 许可文件**。
- Windows `freemind-rs.exe`（8,900,096 B）与安装包均**未签名（NotSigned）**，首次运行/安装可能出现 SmartScreen 提示；macOS 便携包未签名（二进制 7,978,752 B；首次运行前按需执行 `xattr -dr com.apple.quarantine freemind-rs`）；Linux 二进制 13,695,400 B。
- 发布工作流 run 50191029390（attempt 1）一次成功：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- 校验：`sha256sum -c SHA256SUMS` / `shasum -a 256 -c SHA256SUMS`，或 `python packaging/generate_checksums.py <资产目录> --check`。
- 详细验收记录、历史本地验证与限制见 [CHANGELOG.md](freemind-rs-plan/CHANGELOG.md)、[TEST_PLAN.md](freemind-rs-plan/TEST_PLAN.md) 与 [packaging/README.md](packaging/README.md)。
- 更早版本（v0.6.3 及更早）的发布验收、资产表与 SHA-256、安装包历史说明及历史测试记录见本文档下文。

### 历史发布：v0.6.3 资产（2026-12-17T14:20:33Z，tag e3fbbc8）

从 [Releases v0.6.3](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.3) 下载。实际资产大小与 SHA-256（已核对 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 一致；`SHA256SUMS` 为 500 B，SHA-256 `3621fe7b48635cd66a664f9f7bd0c21f5f1ab7e88365a1aef1bffd51cfd383a0`）：

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,080,824 | `f467e667115ed8e8c0db06bf083cb8a079effc86cbffef22b8ec548a1308110e` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.3-windows-x86_64-setup.exe` | 6,215,241 | `82f82541f934a5bd017d97b3cea2410f2bd8868de4efb523196c31fecdc2248b` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,895,113 | `12d023c9529b10a8f09c9f24bab9127c9adca5433560d1f153f31faac173cbe2` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,984,402 | `04aa42b2ca5154c16000bff752629f20351fb56f4d7dc83c7adf43859b0436c0` |
| Android（调试 APK） | `freemind-rs-0.6.3-android-debug.apk` | 21,402,139 | `39f4da0652f5d242ba20608f5833e01e39b85b4f44cab0cdb25da45430a96e0a` |
| 校验和文件 | `SHA256SUMS` | 500 | `3621fe7b48635cd66a664f9f7bd0c21f5f1ab7e88365a1aef1bffd51cfd383a0` |

- Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、`README.md`（79,374 B；v0.6.2 为 106,507 B）、`LICENSE`、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help` exit 0、`--export html` exit 0 生成 33,122 B 离线 HTML，demo/LICENSE/OFL 存在；本地提取复验）；Android APK 仍为 **debug 签名**且**未带 OFL 许可文件**。
- Windows `freemind-rs.exe` 与安装包均**未签名（NotSigned）**，首次运行/安装可能出现 SmartScreen 提示；macOS 便携包未签名（首次运行前按需执行 `xattr -dr com.apple.quarantine freemind-rs`）。
- 发布工作流 run 50071000028（attempt 1）一次成功：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- 校验：`sha256sum -c SHA256SUMS` / `shasum -a 256 -c SHA256SUMS`，或 `python packaging/generate_checksums.py <资产目录> --check`。
- 详细验收记录、历史本地验证与限制见 [CHANGELOG.md](freemind-rs-plan/CHANGELOG.md)、[TEST_PLAN.md](freemind-rs-plan/TEST_PLAN.md) 与 [packaging/README.md](packaging/README.md)。
- 更早版本（v0.6.2 及更早）的发布验收、资产表与 SHA-256、安装包历史说明及历史测试记录见本文档下文。

### 历史发布：v0.6.2 资产（2026-12-17T10:47:18Z，tag 9f02482）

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
- 更早版本（v0.6.1 及更早）的发布验收、资产表与 SHA-256、安装包历史说明及历史测试记录见本文档下文。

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

## Windows 可选按用户安装包历史记录（v0.6.4 及更早）

以下为 v0.6.4 及更早版本的安装包大小、SHA-256、发布工作流与本地验证历史。

### v0.6.4 发布时安装包说明（历史原文）

`freemind-rs-0.6.4-windows-x86_64-setup.exe`（6,778,190 B，SHA-256 `dd7b392f066899577863ad2709124a2850575dcd9f576627a974fbb72b2ce414`）由 Inno Setup 6.3+ 构建（脚本优先复用已安装版本，否则下载固定 6.7.3 并校验 SHA-256）；安装器通过 `SetupIconFile`、快捷方式通过 `IconFilename` 使用应用图标（v0.6.4 新增，构建要求 `assets/app-icon.ico` 存在）；便携包与安装器提取的 32×32 图标一致。Linux/macOS 仍只提供便携包，**不是全平台安装包**。安装包行为与限制：

- 按当前用户安装到 `%LOCALAPPDATA%\Programs\freemind-rs`，仅写 HKCU，不请求管理员权限。
- 桌面快捷方式与 `.mm` 关联默认都不勾选；勾选 `.mm` 关联时，仅在系统无默认 `.mm` 程序时设为默认，否则只登记“打开方式”，不覆盖既有默认程序；升级时可取消关联。
- 升级保留 `AppId`、安装目录、用户偏好（`%APPDATA%\freemind-rs`）与用户地图；卸载只移除程序文件、自身快捷方式和关联登记，不删除用户偏好或地图。
- 安装向导为英文、任务描述为中文。`freemind-rs.exe` 与安装包均**未签名**（可能出现 SmartScreen 提示）；Android APK 仍为 debug 签名。
- v0.6.4 的 Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流 run 50191029390（attempt 1）在 Publish 前验证通过。v0.6.3 及更早版本的安装包大小/SHA-256、发布工作流与本地验证历史见下文。

### v0.6.3 发布时安装包说明（历史原文）

`freemind-rs-0.6.3-windows-x86_64-setup.exe`（6,215,241 B，SHA-256 `82f82541f934a5bd017d97b3cea2410f2bd8868de4efb523196c31fecdc2248b`）由 Inno Setup 6.3+ 构建（脚本优先复用已安装版本，否则下载固定 6.7.3 并校验 SHA-256）。Linux/macOS 仍只提供便携包，**不是全平台安装包**。安装包行为与限制：

- 按当前用户安装到 `%LOCALAPPDATA%\Programs\freemind-rs`，仅写 HKCU，不请求管理员权限。
- 桌面快捷方式与 `.mm` 关联默认都不勾选；勾选 `.mm` 关联时，仅在系统无默认 `.mm` 程序时设为默认，否则只登记“打开方式”，不覆盖既有默认程序；升级时可取消关联。
- 升级保留 `AppId`、安装目录、用户偏好（`%APPDATA%\freemind-rs`）与用户地图；卸载只移除程序文件、自身快捷方式和关联登记，不删除用户偏好或地图。
- 安装向导为英文、任务描述为中文。`freemind-rs.exe` 与安装包均**未签名**（可能出现 SmartScreen 提示）；Android APK 仍为 debug 签名。
- v0.6.3 的 Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流 run 50071000028（attempt 1）在 Publish 前验证通过。v0.6.2 及更早版本的安装包大小/SHA-256、发布工作流与本地验证历史见下文。

### v0.6.2 发布时安装包说明（历史原文）

当前 v0.6.2 的 `freemind-rs-0.6.2-windows-x86_64-setup.exe`（大小与 SHA-256 见上表）由 Inno Setup 6.3+ 构建（脚本优先复用已安装版本，否则下载固定 6.7.3 并校验 SHA-256）。Linux/macOS 仍只提供便携包，**不是全平台安装包**。安装包行为与限制：

- 按当前用户安装到 `%LOCALAPPDATA%\Programs\freemind-rs`，仅写 HKCU，不请求管理员权限。
- 桌面快捷方式与 `.mm` 关联默认都不勾选；勾选 `.mm` 关联时，仅在系统无默认 `.mm` 程序时设为默认，否则只登记“打开方式”，不覆盖既有默认程序；升级时可取消关联。
- 升级保留 `AppId`、安装目录、用户偏好（`%APPDATA%\freemind-rs`）与用户地图；卸载只移除程序文件、自身快捷方式和关联登记，不删除用户偏好或地图。
- 安装向导为英文、任务描述为中文。`freemind-rs.exe` 与安装包均**未签名**（可能出现 SmartScreen 提示）；Android APK 仍为 debug 签名。
- v0.6.2 的 Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流 run 50031317278 attempt 2 在 Publish 前验证通过。v0.6.1 及更早版本的安装包大小/SHA-256、发布工作流与本地验证历史见下文。

### v0.6.1 及更早

`freemind-rs-0.6.1-windows-x86_64-setup.exe`（6,218,129 B，SHA-256 `2b1084d290e6c111511627c290de2455c5673d0e64d8e2944418ced0a98fdd76`）已随 v0.6.1 发布；v0.6.0 的 6,216,181 B、v0.5.2 的 `freemind-rs-0.5.2-windows-x86_64-setup.exe`（6,152,916 B）与 v0.5.1 的 `freemind-rs-0.5.1-windows-x86_64-setup.exe`（6,150,521 B）历史保留；Linux/macOS 仍只提供便携包，**不是全平台安装包**。安装包使用 Inno Setup 6.3+ 构建（脚本优先复用已安装版本，否则下载固定 6.7.3 并校验 SHA-256）。行为与限制：

- 按当前用户安装到 `%LOCALAPPDATA%\Programs\freemind-rs`，仅写 HKCU，不请求管理员权限。
- 桌面快捷方式与 `.mm` 关联默认都不勾选；勾选 `.mm` 关联时，仅在系统无默认 `.mm` 程序时设为默认，否则只登记“打开方式”，不覆盖既有默认程序；升级时可取消关联。
- 升级保留 `AppId`、安装目录、用户偏好（`%APPDATA%\freemind-rs`）与用户地图；卸载只移除程序文件、自身快捷方式和关联登记，不删除用户偏好或地图。
- 安装向导为英文、任务描述为中文。`freemind-rs.exe` 与安装包均**未签名**（可能出现 SmartScreen 提示）；Android APK 仍为 debug 签名。
- CI run 50002169503（v0.6.1 发布工作流）首次尝试（attempt 1）一次成功，Verify Windows installer lifecycle 在 Publish 前通过（安装/可选 `.mm` 关联/升级保留数据/取消关联/卸载清理且用户数据保留；无失败重试）；v0.6.0 发布工作流 run 49980316902 attempt 1 Android 因 Maven Central HTTP 429 失败、同 attempt 三平台便携包 smoke/Windows 生命周期/上传成功但未发布 Release/未移 tag，重跑失败作业 attempt 2 后 Android 与 Publish 成功（历史保留）；v0.5.2 发布工作流 run 49969713132、v0.5.1 run 49896732520、v0.5.0 run 49874608103 历史验证保留；本地曾完成 6 步安装/关联/升级到测试版本 99.0.0/取消关联/卸载验证，另一次本机完整生命周期因 SmartScreen 交互提示中断（已清理、无安装）。Windows 安装包 6,218,129 B / SHA-256 `2b1084d290e6c111511627c290de2455c5673d0e64d8e2944418ced0a98fdd76`；Linux/macOS 安装包未做。

## 历史测试与 CI 记录

以下为从 [README.md](README.md)「测试」章节移出的 v0.6.4 及更早版本测试与 CI 记录（原文保留）；当前测试口径见 README。文中提到的功能、限制与待验证项见 [README.md](README.md) 与 [freemind-rs-TODO.md](freemind-rs-TODO.md)。

v0.6.4 发布时测试与 CI（历史）：静态 `#[test]` **523** 项（3 ignored；v0.6.3 发布时为 519，此后新增 4 项安全回归测试：`percent_decode面对中文与非法百分号不panic`、`zip解压拦截超限声明与deflate伪造大小炸弹`、`t60_windows打印参数校验与过期临时pdf清理`、`data_uri非ascii与含百分号中文路径不panic且图片缓存有界淘汰`；v0.6.2 发布时为 518，新增 `t54_截断中央目录不panic` 与 3 项 `fold_levels` 测试）；**Windows 519 passed、3 ignored（运行 522 项）**；**Linux Ubuntu 与 macOS 518 passed、3 ignored（运行 521 项）**；i18n 2164 条（静态 1695 + 模板 469；与 v0.6.3 相同）。本地 `cargo fmt --all -- --check`、默认与可选特性 Clippy、`cargo test --locked` 与可选特性 `cargo check` 通过；tag `57eb40a` 的 main CI run 50190989971（attempt 1）三平台全部通过，Linux job 的 `perf`/`screenshot` 特性检查步骤已实际执行并成功；Release 工作流 run 50191029390（attempt 1）一次成功。v0.6.3 发布时结果为 Windows 515 passed/3 ignored（运行 518 项）、Linux Ubuntu 与 macOS 514 passed/3 ignored（运行 517 项），详见本文档。

v0.6.3 发布时测试与 CI（历史）：静态 `#[test]` **519** 项（3 ignored；v0.6.2 发布时为 518，此后新增 1 项 `import` 测试 `t54_截断中央目录不panic`；v0.6.1 为 515，v0.6.2 发布时新增 3 项 `fold_levels` 测试：逐层推进、撤销/只读/搜索备份、命令分发）；**Windows 515 passed、3 ignored（运行 518 项）**；**Linux Ubuntu 与 macOS 514 passed、3 ignored（运行 517 项）**；i18n 2164 条（静态 1695 + 模板 469；v0.6.1 为 2156=1687+469，新增 8 静态）。本地 `cargo fmt --all -- --check`、默认与可选特性 Clippy、`cargo test --locked` 与可选特性 `cargo check` 通过；tag `e3fbbc8` 的 main CI run 50070985325（attempt 1）三平台全部通过，Linux job 的 `perf`/`screenshot` 特性检查步骤已实际执行并成功；Release 工作流 run 50071000028（attempt 1）一次成功。v0.6.2 发布时结果为 Windows 514 passed/3 ignored（运行 517 项）、Linux Ubuntu 与 macOS 513 passed/3 ignored（运行 516 项），详见本文档。

v0.6.2 发布时测试与 CI（历史）：静态 `#[test]` 518 项（3 ignored；v0.6.1 为 515，v0.6.2 发布时新增 3 项 `fold_levels` 测试：逐层推进、撤销/只读/搜索备份、命令分发）；Windows 514 passed/3 ignored（运行 517 项）；Linux Ubuntu 与 macOS 513 passed/3 ignored（运行 516 项）；i18n 2164 条（静态 1695 + 模板 469；v0.6.1 为 2156=1687+469，新增 8 静态）。本地 Rust 1.100 英文 locale、`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、`cargo check/clippy --locked --features "perf screenshot"`、`screenshot` feature 构建与 `git diff --check` 通过；tag `9f02482` 的 main CI run 50031303286 最终三平台通过（macOS 经 runner 排队取消后重跑）；Release 工作流 run 50031317278（attempt 2）通过；顶栏按钮截图见 [README.md](README.md)「逐层收起与逐层展开」，未做真实鼠标点击手测。

v0.6.1 测试与 CI（历史）：静态 `#[test]` 515 项（3 ignored；v0.6.0 为 514，新增 1 项应用测试 `t_icon_picker_小窗命令渲染与只读不改文档`；v0.5.2 为 472，v0.6.0 新增 42 = 属性 13 + 多选 8 + patterns 8 + 克隆 6 + 过滤 7）；**Windows 本机/CI 511 passed、3 ignored（运行 514 项）**；**Linux Ubuntu 与 macOS CI 510 passed、3 ignored（运行 513 项）**（平台专属测试使 Linux/Windows 运行总数相差 1）；本地 Rust 1.100 英文 locale、`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`、`screenshot` feature 编译与 `git diff --check` 通过；`8e2c442` 仅版本号/锁文件、尚无单独 CI（本机英文 locale 510/3）。测试数历史：T78 后 106→111、批次 18 后 168→208、批次 19 至 071d880 为 414、T70 合入（537f912）+25→439、T57 合入（593162b/95cf252）+9→448、T59/T60 合入（5b8a9c5）+13→461（共 464）；v0.5.1 新增 7 项后静态 471 项，Windows 467/3（470 项）、Linux/macOS 466/3（469 项）；v0.5.2 新增 T46 1 项后静态 472 项，Windows 468/3（471 项）、Linux/macOS 467/3（470 项）；v0.6.0 新增 42 项后静态 514 项（Windows 510/3 运行 513 项、Linux/macOS 509/3 运行 512 项）；v0.6.1 新增 1 项应用测试后静态 515 项（Windows 511/3 运行 514 项、Linux/macOS 510/3 运行 513 项）；i18n 当前 2156 条（静态 1687 + 模板 469；v0.6.0 为 2147=1678+469，新增 9 静态、0 模板；v0.5.2 为 1876=1489+387，新增 271；v0.5.0 实际 1867 条=1485+382，旧 1833 为多行 `(` 元组漏数的行数口径，已纠正）。CI：当前 `main`/`origin/main` 为 `b44b796`；其 main CI run 50004141601（attempt 1）三平台全部通过（Ubuntu/macOS 510/3、Windows 511/3）；v0.6.1 已正式发布（2026-12-17T07:47:22Z，北京时间 2026-12-17 15:47:22；tag 指向 `b44b796`；发布工作流 run 50002169503 首次尝试 attempt 1 一次成功，无失败重试）；功能集成 CI `9bb85c8` 49973133437、`af602cd` 49973885069、`0785b97` 49974243840、`cf708e9` 49975586176 均三平台通过；`2e17244` 的 run 49976366508（attempt 1）、`f2cb685` 的 run 49982159462（attempt 1）、`f8a57a3` 发布后文档 run 49983892813 保留；`8e2c442` 仅版本号/锁文件、尚无单独 CI；v0.6.1 资产与校验和/验收记录见上。历史：`74756be` CI run 49970620695 attempt 1 三平台通过、v0.5.2 发布工作流 run 49969713132 attempt 1 一次成功；`f89c303` run 49961554866 attempt 1、`da4607a` run 49898139558 attempt 1、`808abeb` run 49889660487 attempt 1、`8ff1bcc` run 49881307455、`ec33d2f` run 49875694075 attempt 2（attempt 1 macOS 因 runner 排队 15 分钟取消，基础设施；同提交 Release run 49874608103 成功）、`5b8a9c5` run 49870461025、`78fc9fb` run 49864295200 三平台通过；T57 期间 `593162b` 失败→`95cf252` 修复；`537f912` 失败→`4033b85` 修复；T05 run 49793894294 通过。v0.6.0 发布工作流 run 49980316902 最终成功但非一次成功：attempt 1 Android 在 `Assemble Android debug APK` 因 Maven Central HTTP 429 失败、同 attempt 其他平台与上传成功且 Release 未发布、tag 未移动；attempt 2 重跑失败作业后 Android 与 Publish 成功（仅历史，不套用到 v0.6.1）；v0.6.0 资产/校验和/验收与 CI 49982159462 保留。本地 `main`/`origin/main` 为 `b44b796`；本次只改文档，不改变 tag 发布代码 `b44b796` 或资产。Android：v0.6.1 Android debug APK 为 versionCode 9/versionName 0.6.1，已随 v0.6.1 发布（仍 debug 签名且未带 OFL 文件）；v0.6.0 APK 为 versionCode 8/versionName 0.6.0、v0.5.2 APK 为 versionCode 7/versionName 0.5.2（历史保留）；2026-12-16 真机反馈中文软键盘输入与候选提交可用（诊断包 versionCode 2，随后移除诊断浮层）；IME 删除/光标等限制仍待验证。

批次 21 五项 P1 功能新增 42 项测试并覆盖：属性表布局/显示模式/尺寸截断/导出与 PDF 分页（`attributes` 及 model/mm/layout/canvas/export/export_pdf/app/ui/undo 等 13 项）；多选批量外观/图标、过滤隐藏与选区刷新、根/一级规则、只读/撤销/资源（8 项）；patterns 1.0.1/旧 0.8 解析生成、应用语义、异常文件保护、存储回退、脚本不执行与英文资源（8 项）；克隆持久化 hook 往返、完整克隆重开同步、受保护类型保留/警告/编辑拒绝、复制粘贴剥离（6 项）；V-01 新条件、属性比较、NOT/嵌套、选区、显示后代/视图展开不改文档折叠、预设 JSON/`.mmfilter` 往返与错误处理、面板渲染（7 项）。批次 21 时 i18n 2147 条（静态 1678 + 模板 469；v0.5.2 为 1876=1489+387，新增 271）。这些测试未替代真实鼠标/硬件/FreeMind GUI 手工验证，相关限制见上文 P1 功能条目、TODO 批次 21、COMPATIBILITY 与 TEST_PLAN。

v0.6.1 新增 1 项应用测试 `t_icon_picker_小窗命令渲染与只读不改文档`：`Alt+I` 默认快捷键与无默认冲突、命令非 mutating、命令开关、单选/多选/无选区渲染、只读打开/查看、渲染与开关不改 map_rev/undo/dirty/选区、小窗保持打开；图标点击/移除最后/清空/导入底层语义由既有 T36/T37/E-01 测试覆盖；小窗通过 egui 无头帧渲染冒烟（无真实鼠标点击手测；eframe 截图已置入 README），`screenshot` feature 编译通过。v0.6.1 时 i18n 2156 条（静态 1687 + 模板 469；v0.6.0 为 2147=1678+469，新增 9 静态、0 模板）。

批次 19 功能整合另覆盖：属性、时间与条件过滤（T40/T41/T23：属性增删改/顺序/重名/批量赋值、CREATED/MODIFIED 只更新受影响节点、过滤条件 AND/OR、预设保存、过滤视图与投影/只读/导出联动）、富文本标题与常驻备注（T27/T28：局部字体/链接/列表/表格保存、未知片段保留、备注草稿隔离与只读守卫、简单表格预览与复杂表格只读）、媒体与附件（T29–T31：图片入口/暂存/显示缓存/放大/缺图回退、另存迁移、未引用清理预览、ZIP 打包与安全解包）、外观/连线云框/图标（T32/T35/T36/T37：外观字段、虚线/云框、94 个内置图标、自定义位图图标、导出对齐与只读守卫）、格式刷/导图主题/模板（T33/T34：复制套用/按层级/清除、主题分离与自定义、模板副本）、链接/箭头/克隆（T38/T39/T42：多链接往返与清理、链接跳转/历史、箭头形状与失效目标、克隆同步/解除/冲突保留/运行期关系）、层级折叠/专注只读/独占大纲（T46–T49）、命令表/快捷键/首选项/命令面板（T61/T62：冲突检测、上下文、坏配置回退、只读禁用原因）、中文交互/中文检索/多语言（T71–T73：IME 保护、字体回退、拼音/简繁/自然排序、英文资源与回退）、分屏与跨图拖放（T26：焦点隔离、复制子树与资源迁移/回滚、会话还原、标签页维护）、内存与异步（T70：后台打开/保存/导出、uid+map_rev 代际校验与取消、结构共享增量撤销、`--perf-t70`、媒体/图标/克隆/缓存/分屏/多语言集成）。

T57、T59/T60 与发布验收另覆盖：T57 矢量 PDF（单页、文字 ToUnicode 可选中/复制、边/云框/节点形状/内置图标/箭头/徽标/折叠标记/备注附录为矢量、富文本图片/自定义图标为位图 XObject、范围/折叠/备注/主题、GUI/CLI/命令表 `export.pdf`/T70 异步、`--export pdf`、i18n 新增 9 条）由 `export_pdf::tests::t57_*`、`app::tests::t57_*`、`commands::tests::t57_*` 等 9 项测试覆盖；Xpdf 4.05 / Poppler 23.13.0 / MuPDF(PyMuPDF) / pypdf(strict) 打开与中文提取通过，MuPDF 检查 6 份样例文本/图片/绘制越出页面为 0，600dpi 中文/图形清晰，`pdffonts` 显示嵌入子集 + ToUnicode。T59/T60 打印：T59 预览/多页 PDF/虚拟打印既有覆盖；T60 Windows 切片（winspool/ShellExecuteW `"printto"`）与 Linux/macOS CUPS（808abeb：`lpstat -a`/`lpstat -d`、`lp -d <queue> -P <pages> -- <tmp.pdf>`、队列名保守白名单、逐项 argv 无 shell、错误提示与 UI 诊断、提交返回后清理临时 PDF）由 v0.5.1 新增 7 项（print_unix 6 + app 1）覆盖；T60 在 v0.5.1 标记 `[x]` 带限制：真实物理打印机/CUPS 命令未在本机/CI 实际执行（测试用假执行器；Linux CI 另有 Unix-only 真实 Command 执行器/缺失命令测试）、Windows `printto` 未实测、CUPS 同步 `lpstat` 可能阻塞 UI、队列名白名单拒绝非 ASCII/额外标点、CUPS 返回即视为文件已接收并清理临时 PDF、提交 OS 后不可取消；Android/非 Windows 非 Unix 仍仅打印到文件。T46 画布折叠控件修复（`f89c303`，已随 v0.5.2 发布）：展开但仍有未过滤子节点时显示 `−` 并可点击收起，折叠时显示隐藏子节点数；叶子节点及子节点全被过滤隐藏的节点不显示；悬停提示“折叠/展开节点”，命中区域与绘制一致；由回归测试 `t46_展开节点也有折叠控件而叶子与过滤后无可见子节点不显示` 覆盖（新增 1 项；当前静态 472/3 ignored，Windows 468/3、Linux/macOS 467/3；CI run 49961554866 三平台通过）；不改变 `hidden_children` 导出标记、过滤/折叠状态、只读与撤销。T79/T80/T81 保持 `[x]`（T81 仅 Windows 安装包范围；v0.5.2 已正式发布并完成再发布验收：发布工作流 run 49969713132 attempt 1 一次成功、Windows 便携包本地干净中文路径冒烟通过、资产/校验和核验完成；v0.5.0/v0.5.1 历史验收与资产记录保留；详细资产/校验和见 TODO/CHANGELOG）；T80 本地验证（95cf252 上 448/3、Clippy 1.100、release build、actionlint）与安装生命周期证据保留。当前 i18n 1876 条（静态 1489 + 模板 387；T60 Unix +4/+5）；v0.5.0 实际 1867 条（1485+382；旧文档 1833 为多行 `(` 元组漏数的行数口径，已纠正）。
