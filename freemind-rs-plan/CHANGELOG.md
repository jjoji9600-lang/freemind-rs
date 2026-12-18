# freemind-rs 开发交接记录

> 仓库随本次任务提供的配套文档只有 `AGENTS.md` 与 `../freemind-rs-TODO.md`；ROADMAP.md / COMPATIBILITY.md / TEST_PLAN.md / CHANGELOG.md 模板未随附。本文件从 2026-12-15 起按批次记录交接；`COMPATIBILITY.md` 为 T10 补建的兼容矩阵。任务状态以 `../freemind-rs-TODO.md` 为准。

## 2026-12-18 · 正式发布 v0.6.5（Android/窄屏底部状态栏适配、版本升级、发布文档整理）

> **v0.6.5 已正式发布（非草稿/非预发布），发布时间 2026-12-18T13:17:04Z（北京时间 2026-12-18 21:17:04）；tag 指向 `f5d7528b98593112a2281c484a007d888d8cec1e`；发布工作流 run 50302009327（attempt 1）一次成功（Windows/macOS/Linux/Android 构建打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish 全部通过）；tag 的 main CI run 50301994747（attempt 1）三平台全部通过（Windows 520 passed/3 ignored，运行 523 项；Ubuntu/macOS 519 passed/3 ignored，运行 522 项；Linux job 的 `perf`/`screenshot` 特性检查已实际执行并成功）；`SHA256SUMS` 500 B / `a71144366b0b143610d6f60dfb1f2a62eba38bfe575b61fb8dcbb7c539e2346b`；本次发布后文档提交仅改文档与趋势图，不改变 tag 发布代码 `f5d7528` 或资产；v0.6.4（tag `57eb40a`，2026-12-18T00:33:25Z）及更早历史发布记录、资产表与全部 SHA-256 保留在 [RELEASES](../RELEASES.md)/[RELEASES_EN](../RELEASES_EN.md)。**

### 发布结果

- GitHub Release [v0.6.5](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.5) 已正式发布（非草稿/非预发布），发布时间 **2026-12-18T13:17:04Z**（北京时间 2026-12-18 21:17:04）；v0.6.5 tag 指向 `f5d7528b98593112a2281c484a007d888d8cec1e`（短 `f5d7528`，预发布文档提交）。
- 发布工作流 **run 50302009327**（attempt 1）**一次成功**：Windows、macOS、Linux、Android 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过，无失败重试；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- tag 的 main CI **run 50301994747**（attempt 1）三平台全部通过：Windows **520 passed/3 ignored**（运行 523 项），Ubuntu/macOS **519 passed/3 ignored**（运行 522 项）；静态 `#[test]` **524 项**（3 ignored；v0.6.4 发布时 523，新增 1 项底栏布局回归测试）；Linux job 的 `perf`/`screenshot` 特性检查已实际执行并成功。
- 本次发布后文档提交仅改文档与趋势图，不改变 tag 发布代码 `f5d7528` 或资产；发布前准备记录（`f5d7528` 预发布文档、`d518cd6` 发布前文档）作为历史保留，详见下方 Android/窄屏底部状态栏适配历史章节。

### v0.6.5 发布资产（实际下载核验）

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,454,818 | `6eff963120fe99d5cbf211954f046e6231c0a21634967af3c40c343b33fa951e` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.5-windows-x86_64-setup.exe` | 6,779,069 | `3c13d38c498cdf96c279934ff0c493fd2f14eb4ccb81d9c72217cb79d4d658f2` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 7,139,146 | `edefdc970f355a1637644424ccc9918e1f5082425700e602ff5ec0f294081349` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 5,231,103 | `404ce0b5c64eb4cde1336e7af04bed8431af0509e3c4212c0c9dadd3114f77f7` |
| Android（调试 APK） | `freemind-rs-0.6.5-android-debug.apk` | 21,621,197 | `7c0d8882742ab28553139acaa97d459e2071e09de5e512bd5453124537ebeb15` |
| 校验和文件 | `SHA256SUMS` | 500 | `a71144366b0b143610d6f60dfb1f2a62eba38bfe575b61fb8dcbb7c539e2346b` |

- 资产已下载核验：大小/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 一致；`SHA256SUMS` 500 B，SHA-256 `a71144366b0b143610d6f60dfb1f2a62eba38bfe575b61fb8dcbb7c539e2346b`。
- Windows zip/Linux tar.gz/macOS zip 均含程序、`README.md`（83,042 B；v0.6.4 为 82,240 B，v0.6.3 为 79,374 B）、`LICENSE`（1,071 B）、`demo.mm`（1,816 B）、`licenses/OFL-NotoSansSC.txt`（4,387 B）；Windows 便携包在干净中文路径（含中文和空格）实际冒烟通过（`--help` exit 0、`--export html` exit 0 生成 33,122 B 离线 HTML，含 `<html`；本地提取复验）；Windows exe 8,902,656 B、Linux 二进制 13,697,960 B、macOS 二进制 7,978,768 B；便携包 exe 与安装器提取的 32×32 图标一致（logo；PNG 2,633 B / SHA-256 `2A1E6BA6DDAB61557A88CE57D87FCA833BC58870CB881A9EC18F1841B981CF85`）；Windows exe/安装包 NotSigned；Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器。
- Android APK：`versionCode 13` / `versionName "0.6.5"`，仍为 debug 签名、未带 OFL 文件；包含 10 个 `ic_launcher`/`ic_launcher_round` mipmap 条目（5 档×2）与 `lib/arm64-v8a/libfreemind_rs_android.so`、`lib/x86_64/libfreemind_rs_android.so`；仅 legacy PNG 启动图标（未加自适应图标）；构建自 tag `f5d7528`（含 `532e48d` 底部状态栏修复）。

### 提交与版本

- 发布代码链：`532e48d`（Android/窄屏底部状态栏适配，仅 `src/ui/menus.rs`，+286/−91，+1 项布局测试）、`d518cd6`（发布前文档）、`2cbce47`（版本升级至 0.6.5 / versionCode 13）、`f5d7528`（v0.6.5 预发布文档，tag 指向）；发布后文档提交仅改文档与趋势图。
- 版本：`Cargo.toml`/`android/rust/Cargo.toml` 为 `0.6.5`；`Cargo.lock`/`android/rust/Cargo.lock` 中 `freemind-rs`/`freemind-rs-android` 为 `0.6.5`；`android/app/build.gradle` 为 `versionCode 13`/`versionName "0.6.5"`。

### 功能与工程改动（v0.6.5 包含）

- **Android/窄屏底部状态栏适配（`532e48d`）**：Android（含横屏）或逻辑宽度 <960dp 使用紧凑底栏，桌面宽屏保留键盘提示/统计/缩放原布局；手机隐藏桌面键盘快捷键提示；活动提示（连线/状态/克隆/警告）单独整行换行；左侧节点/可见计数（分屏附分屏焦点）可截断；右侧固定 206dp 控件组 `-` 42×38dp、百分比 48×38dp、`+` 42×38dp、`适应` 56×38dp（间距 6dp）；底栏上下增加 4dp 呼吸空间，系统手势安全区仍由 `apply_safe_area` 叠加。新增 1 项布局回归测试 `紧凑底栏在安卓与窄屏启用且缩放控件不挤压统计区`。
- **版本升级（`2cbce47`）**：`Cargo.toml`/`Cargo.lock` 与 `android/rust` 升至 0.6.5；Android `versionCode 13` / `versionName "0.6.5"`。
- **继承内容**：v0.6.4 的应用图标与安全加固已包含在 v0.6.5 中（无新改动）。
- **发布文档整理（`d518cd6`/`f5d7528`）**：README/README_EN 归档 v0.6.4 及更早发布记录至 RELEASES/RELEASES_EN，更新当前发布/资产/测试口径、Android 底栏说明与版本记录；发布后文档提交只改文档与趋势图。

### 测试、i18n 与 CI

- 静态 `#[test]` **524 项**（3 ignored；v0.6.4 发布时 523，新增 1 项底栏布局回归测试 `紧凑底栏在安卓与窄屏启用且缩放控件不挤压统计区`）；Windows **520 passed/3 ignored**（运行 523 项）；Linux Ubuntu 与 macOS **519 passed/3 ignored**（运行 522 项）；i18n **2164 条**（静态 1695 + 模板 469；与 v0.6.4 同值）。
- 本地验证：全量测试 520 passed/3 ignored、`cargo fmt --all -- --check`、默认 Clippy、`perf screenshot` 特性 check、`git diff --check` 通过；临时 392dp 窄窗口（约手机宽度）与默认 1280dp 宽窗口截图回归通过（底栏无键盘提示、无叠字/裁切，活动提示单独整行，统计与 `- 34% + 适应` 按钮完整）；本机无 adb 连接的 Android 设备，未另行真机复测；APK 由 Release 工作流从 tag `f5d7528` 构建并核验内容。
- CI/发布：tag main CI run 50301994747（attempt 1）三平台通过；Release run 50302009327（attempt 1）一次成功；v0.6.4 发布时结果（Windows 519/3、Linux/macOS 518/3）与更早历史保留在归档。

### 限制

- 未做独立安全审计；本机无 adb 设备，未另行真机复测；macOS 便携包仍是裸二进制，Finder 文件图标仍为系统默认（运行时 Dock 图标已设置）；Android 仅 legacy PNG 启动图标，未加自适应/主题图标；Windows exe/安装包仍未签名；Android APK 未带 OFL 许可文件；不声称全量 FreeMind 兼容或真实硬件/GUI 已验证。
- v0.6.4 及更早各项限制见 README、TODO 与 CHANGELOG 历史章节。


## 2026-12-18 · Android/窄屏底部状态栏适配（v0.6.5 发布前历史记录，已并入 v0.6.5）

> 代码提交 `532e48d`（仅改 `src/ui/menus.rs`）。本段为 v0.6.5 发布前历史记录：记录时当前正式发布仍为 v0.6.4，尚未推送/发布，未改版本号、发布资产或 tag；现已并入 v0.6.5，发布事实见顶部章节。

### 改动

- **紧凑底栏触发条件**：Android（含横屏）或逻辑宽度 <960dp 使用紧凑底栏；桌面宽屏保留键盘快捷键提示、节点统计/模式/分屏与缩放的原单行布局。
- **消除叠字与裁切**：手机底栏不再显示桌面键盘快捷键提示；连线模式/操作状态/克隆/兼容性警告等活动提示单独整行换行；节点/可见计数（分屏时附分屏焦点）占左侧可用宽度并允许截断，不与右侧控件重叠。
- **触屏控件**：右侧固定 206dp 控件组：`-` 42×38dp、缩放百分比 48×38dp、`+` 42×38dp、`适应` 56×38dp（间距 6dp）；底栏上下额外增加 4dp 呼吸空间，底部系统手势安全区仍由 `apply_safe_area` 叠加。
- **回归测试**：新增 1 项布局回归测试 `紧凑底栏在安卓与窄屏启用且缩放控件不挤压统计区`，覆盖 Android 横竖屏/窄桌面启用紧凑、宽桌面保持原布局、392dp 与 360dp 宽度统计区非负且控件不超宽。

### 验证

- 全量测试 **520 passed / 3 ignored**（静态 **524**，较 v0.6.4 的 523 新增 1 项）；`cargo fmt --all -- --check`、默认 Clippy、`perf screenshot` 特性 check、`git diff --check` 通过。
- 临时 392dp 窄窗口（约手机宽度）截图验证：底栏无键盘提示、无叠字/裁切，活动提示单独整行，统计与 `- 34% + 适应` 按钮完整；恢复默认 1280dp 宽窗口后截图回归正常。
- 本机当前无 `adb` 连接的 Android 设备，未做真机复测，也未重建 Android APK/Android Rust 库；记录时待后续发布时跑三平台 CI、构建并验收 APK；现已并入 v0.6.5。

## 2026-12-18 · 正式发布 v0.6.4（安全加固、应用图标补齐、发布文档整理）

> **v0.6.4 已正式发布（非草稿/非预发布），发布时间 2026-12-18T00:33:25Z（北京时间 2026-12-18 08:33:25）；tag 指向 `57eb40a9cadea5812539768387fb7e5efbd4eb64`；发布工作流 run 50191029390（attempt 1）一次成功（Android/Linux/Windows/macOS 构建打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish 全部通过）；tag 的 main CI run 50190989971（attempt 1）三平台全部通过（Windows 519 passed/3 ignored，运行 522 项；Ubuntu/macOS 518 passed/3 ignored，运行 521 项；Linux job 的 `perf`/`screenshot` 特性检查已实际执行并成功）；`SHA256SUMS` 500 B / `ddd005ff81e8cace6b0ad2526d6a548582f99dedf9d4c30e1510e0ae962bffb9`；本次发布后文档提交仅改文档与趋势图，不改变 tag 发布代码 `57eb40a` 或资产；v0.6.3（tag `e3fbbc8`，2026-12-17T14:20:33Z）及更早历史发布记录、资产表与全部 SHA-256 保留在 [RELEASES](../RELEASES.md)/[RELEASES_EN](../RELEASES_EN.md)。**

### 发布结果

- GitHub Release [v0.6.4](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.4) 已正式发布（非草稿/非预发布），发布时间 **2026-12-18T00:33:25Z**（北京时间 2026-12-18 08:33:25）；v0.6.4 tag 指向 `57eb40a9cadea5812539768387fb7e5efbd4eb64`（短 `57eb40a`，预发布文档提交）。
- 发布工作流 **run 50191029390**（attempt 1）**一次成功**：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过，无失败重试；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- tag 的 main CI **run 50190989971**（attempt 1）三平台全部通过：Windows **519 passed/3 ignored**（运行 522 项），Ubuntu/macOS **518 passed/3 ignored**（运行 521 项）；静态 `#[test]` **523 项**（3 ignored；v0.6.3 发布时 519，新增 4 项安全回归测试）；Linux job 的 `perf`/`screenshot` 特性检查已实际执行并成功。
- 本次发布后文档提交仅改文档与趋势图，不改变 tag 发布代码 `57eb40a` 或资产；发布前准备记录（`57eb40a` 预发布文档、`3ad6be8`/`3aeb2eb` 发布前文档）作为历史保留，详见下方历史章节。

### v0.6.4 发布资产（实际下载核验）

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,454,272 | `dadf52de965588d65f513145777e381e0b74e4a44549653d01737b72df31c23d` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.4-windows-x86_64-setup.exe` | 6,778,190 | `dd7b392f066899577863ad2709124a2850575dcd9f576627a974fbb72b2ce414` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 7,135,884 | `b9690fd65d7f8f847f94f3ee3d5580b38a2674f0b006c4edfac8f28cbceec151` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 5,229,966 | `e48e3c9dc7d213e460700d649cc865e9bf0b3a96ad0f9e3ac844303f1d691c09` |
| Android（调试 APK） | `freemind-rs-0.6.4-android-debug.apk` | 21,618,589 | `653ffae6080a8a705a5255e8c9e26f84a75876c21a891c749c60a58835b98b2d` |
| 校验和文件 | `SHA256SUMS` | 500 | `ddd005ff81e8cace6b0ad2526d6a548582f99dedf9d4c30e1510e0ae962bffb9` |

- 资产已下载核验：大小/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 一致；`SHA256SUMS` 500 B，SHA-256 `ddd005ff81e8cace6b0ad2526d6a548582f99dedf9d4c30e1510e0ae962bffb9`。
- Windows zip/Linux tar.gz/macOS zip 均含程序、`README.md`（82,240 B；v0.6.3 为 79,374 B）、`LICENSE`（1,071 B）、`demo.mm`（1,816 B）、`licenses/OFL-NotoSansSC.txt`（4,387 B）；Windows 便携包在干净中文路径（含中文和空格）实际冒烟通过（`--help` exit 0、`--export html` exit 0 生成 33,122 B 离线 HTML，含 `<html`；本地提取复验）；Windows exe 8,900,096 B、macOS 二进制 7,978,752 B、Linux 二进制 13,695,400 B；便携包 exe 与安装器提取的 32×32 图标一致（logo；PNG 2,633 B / SHA-256 `2A1E6BA6DDAB61557A88CE57D87FCA833BC58870CB881A9EC18F1841B981CF85`）；Windows exe/安装包 NotSigned；Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器。
- Android APK：`versionCode 12` / `versionName "0.6.4"`，包含 10 个 `ic_launcher`/`ic_launcher_round` mipmap 条目（5 档×2）与 `lib/arm64-v8a/libfreemind_rs_android.so`、`lib/x86_64/libfreemind_rs_android.so`；仅 legacy PNG 启动图标，未加自适应图标。

### 提交与版本

- 发布代码链：`6ce6494`（安全加固，6 文件 +590/−118）、`8732567`（应用图标补齐）、`3ad6be8`/`3aeb2eb`（发布前文档）、`e3b8d80`（版本升级至 0.6.4）、`57eb40a`（v0.6.4 预发布文档，tag 指向）；发布后文档提交仅改文档与趋势图。
- 版本：`Cargo.toml`/`android/rust/Cargo.toml` 为 `0.6.4`；`Cargo.lock`/`android/rust/Cargo.lock` 中 `freemind-rs`/`freemind-rs-android` 为 `0.6.4`；`android/app/build.gradle` 为 `versionCode 12`/`versionName "0.6.4"`。

### 功能与工程改动（v0.6.4 包含）

- **安全加固（`6ce6494`）**：图片/缩略图/自定义图标/富文本纹理缓存有界化与锁中毒恢复，图片缓存命中跳过重复读盘/base64 解码；`percent_decode`/data URI 按原始字节安全处理；资源 ZIP 条目数 10,000/单条 64 MiB/总 256 MiB 上限、DEFLATE 有界读取与声明大小校验；Windows 外链改用 `ShellExecuteW`；打印 `printto` 参数校验与 24h 临时 PDF 清理；i18n 模板预编译。
- **应用图标补齐（`8732567`）**：使用用户提供的 logo 生成 `assets/app-icon.png`（512×512，236,037 B）、`assets/app-icon.ico`（16–256 多尺寸，127,667 B）与 `assets/app-icon.rc`（资源 ID 1）；Windows `build.rs`+`embed-resource` 内嵌 exe 图标，安装器 `SetupIconFile`、快捷方式 `IconFilename`，`with_icon` 设置运行时窗口/任务栏（macOS 运行时 Dock 图标）；Android Manifest `android:icon`/`roundIcon` + 5 档 mipmap legacy PNG；根与 `android/rust` 的 `Cargo.lock` 已同步；便携包与安装器提取的 32×32 图标一致。
- **发布文档整理（`3ad6be8`/`3aeb2eb`/`57eb40a`）**：README/README_EN 归档 v0.6.3 及更早发布记录至 RELEASES/RELEASES_EN，更新当前发布/资产/测试口径与项目结构说明，记录应用图标章节；发布后文档提交只改文档与趋势图。

### 测试、i18n 与 CI

- 静态 `#[test]` **523 项**（3 ignored；v0.6.3 发布时 519，新增 4 项安全回归测试：`percent_decode面对中文与非法百分号不panic`、`zip解压拦截超限声明与deflate伪造大小炸弹`、`t60_windows打印参数校验与过期临时pdf清理`、`data_uri非ascii与含百分号中文路径不panic且图片缓存有界淘汰`）；Windows **519 passed/3 ignored**（运行 522 项）；Linux Ubuntu 与 macOS **518 passed/3 ignored**（运行 521 项）；i18n **2164 条**（静态 1695 + 模板 469；与 v0.6.3 同值）。
- 本地验证：`cargo fmt --all -- --check`、默认与 `perf`/`screenshot` 特性 Clippy、`cargo test --locked`、`cargo check --features "perf screenshot"` 与 `git diff --check` 通过；Windows debug/release exe 与本地构建安装器（0.6.3 测试版本）提取图标一致，截图冒烟 exit 0；Android 本地 `processDebugResources`/`assembleDebug` 成功，APK 含 10 个图标条目。
- CI/发布：tag main CI run 50190989971（attempt 1）三平台通过；Release run 50191029390（attempt 1）一次成功；v0.6.3 发布时结果（Windows 515/3、Linux/macOS 514/3）保留在历史归档。

### 限制

- 未做独立安全审计；macOS 便携包仍是裸二进制：运行时 Dock 图标已设置，Finder 文件图标仍为系统默认；Android 仅 legacy PNG 启动图标，未加自适应/主题图标；Windows exe/安装包仍未签名；Android APK 未带 OFL 许可文件；不声称全量 FreeMind 兼容或真实硬件/GUI 已验证。
- v0.6.3 及更早各项限制见 README、TODO 与 CHANGELOG 历史章节。


## 2026-12-18 · 应用图标补齐（v0.6.4 发布前历史记录，已并入 v0.6.4）

> 代码提交 `8732567`；图标采用用户提供的 logo，裁切深色圆角方形主体并去除浅色背景/投影。本段为 v0.6.4 发布前历史记录：记录时尚未发布、当前正式发布仍为 v0.6.3，其资产不含该图标；现已并入 v0.6.4，发布事实见顶部章节。

### 图标资产

- `assets/app-icon.png`（512×512，236,037 B）与 `assets/app-icon.ico`（16/24/32/48/64/128/256，127,667 B）：窗口/任务栏、文档与 Windows 资源；`assets/app-icon.rc` 定义资源 ID 1。
- Android `res/mipmap-{mdpi,hdpi,xhdpi,xxhdpi,xxxhdpi}/ic_launcher.png` 与 `ic_launcher_round.png`（48–192 px，legacy PNG）。

### 平台接入

- **运行时**：`src/lib.rs` 新增 `app_icon()`，`ViewportBuilder::with_icon(app_icon())` 从内嵌 PNG 读取；Windows 标题栏/任务栏、Linux X11 窗口图标生效，macOS 由 eframe 在运行时设置 Dock 图标。
- **Windows exe**：新增 `build.rs`，在 Windows 上使用 `embed-resource` 编译 `assets/app-icon.rc`，把 ICO 以资源 ID 1 嵌入 exe；新增 `[target.'cfg(windows)'.build-dependencies] embed-resource = "3"`，根 `Cargo.lock` 与 `android/rust/Cargo.lock` 同步依赖。
- **安装器**：`packaging/windows/freemind-rs.iss` 增加 `SetupIconFile=..\..\assets\app-icon.ico`，开始菜单/桌面快捷方式增加 `IconFilename`；`build-installer.ps1` 校验图标文件存在。
- **Android**：`AndroidManifest.xml` 增加 `android:icon`/`android:roundIcon`；新增 5 档圆角/圆形启动图标 PNG（未加 API 26+ 自适应图标）。

### 验证

- Windows debug/release 构建通过；从 `target/debug/freemind-rs.exe` 与本地构建的安装器（6,780,461 B）提取的 32×32 图标相同（SHA-256 一致），均为提供的 logo；`EFRAME_SCREENSHOT_TO` 截图冒烟 exit 0。
- Android 本地 `:app:processDebugResources`、`:app:assembleDebug` 成功，APK 包含 10 个 ic_launcher 图标条目；`cargo metadata --locked`（android/rust）通过。
- 全量测试 519 passed/3 ignored（静态 523，未变）；fmt、默认 Clippy、`perf screenshot` 特性 check 与 `git diff --check` 通过。

### 限制

- macOS 便携包仍是未打包的裸二进制：运行时 Dock 图标已设置，但 Finder 文件图标仍为系统默认；如要 Finder 图标需后续改用 `.app` 包，本次未改发布布局。
- Android 仅添加 legacy PNG 启动图标，未添加自适应/主题图标；Windows exe/安装器仍未签名；安装器完整安装生命周期未在本次重跑，仅验证构建与图标提取。
- 记录时图标补齐与安全加固均尚未发布；现已并入 v0.6.4；v0.6.3 及更早历史发布记录保留。

## 2026-12-18 · 安全与健壮性加固（v0.6.4 发布前历史记录，已并入 v0.6.4）

> **状态（历史）：v0.6.4 发布前记录。** 这批修复在 v0.6.3 发布后进入 `main`：代码提交 `6ce6494`，后续文档提交仅改文档；记录时未改版本号、发布资产或 tag，当前正式发布仍为 v0.6.3。现已并入 v0.6.4，发布事实见顶部章节。Windows 本机全量测试 **519 passed/3 ignored**（静态 **523** 项；较 v0.6.3 的 519 新增 4 项安全回归测试）；Linux/macOS 预计 **518 passed/3 ignored**（记录时待推送后 CI 实跑核实）；`cargo fmt --all -- --check`、默认与 `perf`/`screenshot` 特性 Clippy、`cargo test --locked`、`cargo check --features "perf screenshot"` 与 `git diff --check` 通过。记录时尚未推送、尚未触发远端 CI 或发布；v0.6.4 的 CI 与发布结果待发布后回填。

### 改动摘要

- **图片/图标/纹理缓存**：`src/rich.rs` 的图片与缩略图缓存改为带条目/字节预算与最近使用淘汰（图片 128 项/128 MiB、缩略图 512 项/96 MiB），富文本纹理缓存 512 项上限；`src/icons.rs` 自定义图标缓存 256 项上限，命中时跳过读盘与解码，二次纹理缓存同样限容；图片缓存命中后不再重复读盘/base64 解码。图片与缩略图缓存锁中毒时使用 `into_inner()` 恢复（保留 v0.6.3 的图片锁修复并扩展到缩略图）。
- **百分号/data URI 安全处理**：`src/media.rs` 的 `percent_decode` 改为按原始字节做十六进制解码，避免 `%` 后接多字节 UTF-8 时在非字符边界切片 panic（并供 `rich.rs` 复用）；`decode_data_uri` 按字节检查 `data:` 前缀，避免对非 ASCII 字符串切片。
- **ZIP 解包防护**：`src/media.rs` 资源 ZIP 解包新增条目数上限 10,000、单条目解压 64 MiB、总解压 256 MiB；压缩方式 0 校验存储/声明大小一致，DEFLATE 使用 `take` 限制读取并核对实际解压大小；中央目录/本地头偏移改用 checked 算术与边界检查，防压缩炸弹与越界读取。
- **Windows 外链与打印边界**：`src/platform.rs` 打开本地文件/目录从 `cmd /C start` 改为 `ShellExecuteW("open", ...)`，避免 shell 元字符二次解析并拒绝 NUL 路径；`src/print.rs` 校验 `printto` 设备参数中的引号/控制字符，提交前清理 24 小时前历史临时打印 PDF（非 PDF 保留）。
- **i18n 模板预编译**：`src/i18n.rs` 动态英文模板首次使用时预编译为片段表，匹配改为借用切片、首尾字面量预剪枝，并新增英文占位符数不超过中文模板捕获数的资源校验，降低重复切分/堆分配。
- **新增回归测试（4 项）**：`media` 2 项（`percent_decode面对中文与非法百分号不panic`、`zip解压拦截超限声明与deflate伪造大小炸弹`）、`print` 1 项（`t60_windows打印参数校验与过期临时pdf清理`）、`rich` 1 项（`data_uri非ascii与含百分号中文路径不panic且图片缓存有界淘汰`）；`icons`/`i18n` 另补充了缓存命中与模板校验断言。

### 限制与未决

- 记录时仅完成本地测试/静态检查与 diff 审阅，未做独立安全审计，未在 Linux/macOS 实跑；CI 与发布待后续决定。
- 记录时当前正式发布仍为 v0.6.3；该批修复现已并入 v0.6.4，并已重新升版本/补发布文档；三平台 CI 与资产待发布后验收回填。

## 2026-12-17 · 正式发布 v0.6.3（ui 拆分、健壮性修复、CI 可选特性检查与发布文档整理）

> **v0.6.3 已正式发布（非草稿/非预发布），发布时间 2026-12-17T14:20:33Z（北京时间 2026-12-17 22:20:33）；tag 指向 `e3fbbc8c41c3f7adb0993c0834c0edcde97fb3f9`；发布工作流 run 50071000028（attempt 1）一次成功（Android/Linux/Windows/macOS 构建打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish 全部通过）；tag 的 main CI run 50070985325（attempt 1）三平台全部通过（Ubuntu/macOS 514 passed/3 ignored，运行 517 项；Windows 515 passed/3 ignored，运行 518 项；Linux job 的 `perf`/`screenshot` 特性检查已实际执行并成功）；`SHA256SUMS` 500 B / `3621fe7b48635cd66a664f9f7bd0c21f5f1ab7e88365a1aef1bffd51cfd383a0`；本次发布后文档提交仅改文档，不改变 tag 发布代码 `e3fbbc8` 或资产；v0.6.2（tag `9f02482`，2026-12-17T10:47:18Z）及更早历史发布记录、资产表与全部 SHA-256 保留在 [RELEASES](../RELEASES.md)/[RELEASES_EN](../RELEASES_EN.md)。**

### 发布结果

- GitHub Release [v0.6.3](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.3) 已正式发布（非草稿/非预发布），发布时间 **2026-12-17T14:20:33Z**（北京时间 2026-12-17 22:20:33）；v0.6.3 tag 指向 `e3fbbc8c41c3f7adb0993c0834c0edcde97fb3f9`（短 `e3fbbc8`，发布前文档提交）。
- 发布工作流 **run 50071000028**（attempt 1）**一次成功**：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过，无失败重试；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- tag 的 main CI **run 50070985325**（attempt 1）三平台全部通过：Ubuntu/macOS **514 passed/3 ignored**（运行 517 项），Windows **515 passed/3 ignored**（运行 518 项）；静态 `#[test]` **519 项**（3 ignored）；Linux job 新增的 `perf`/`screenshot` 特性检查步骤已实际执行并成功。
- 本次发布后文档提交仅改文档，不改变 tag 发布代码 `e3fbbc8` 或资产。

### v0.6.3 发布资产（实际下载核验）

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,080,824 | `f467e667115ed8e8c0db06bf083cb8a079effc86cbffef22b8ec548a1308110e` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.3-windows-x86_64-setup.exe` | 6,215,241 | `82f82541f934a5bd017d97b3cea2410f2bd8868de4efb523196c31fecdc2248b` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,895,113 | `12d023c9529b10a8f09c9f24bab9127c9adca5433560d1f153f31faac173cbe2` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,984,402 | `04aa42b2ca5154c16000bff752629f20351fb56f4d7dc83c7adf43859b0436c0` |
| Android（调试 APK） | `freemind-rs-0.6.3-android-debug.apk` | 21,402,139 | `39f4da0652f5d242ba20608f5833e01e39b85b4f44cab0cdb25da45430a96e0a` |
| 校验和文件 | `SHA256SUMS` | 500 | `3621fe7b48635cd66a664f9f7bd0c21f5f1ab7e88365a1aef1bffd51cfd383a0` |

- 资产已下载核验：大小/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 一致；`SHA256SUMS` 500 B，SHA-256 `3621fe7b48635cd66a664f9f7bd0c21f5f1ab7e88365a1aef1bffd51cfd383a0`。
- Windows zip/Linux tar.gz/macOS zip 均含程序、`README.md`（79,374 B；v0.6.2 为 106,507 B）、`LICENSE`、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help` exit 0、`--export html` exit 0 生成 33,122 B 离线 HTML、demo/LICENSE/OFL 存在；本地提取复验）；Windows exe/安装包 NotSigned；Android APK 仍 debug 签名且未带 OFL 文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器。

### 提交与版本

- 发布代码链：`f90208e`（`src/ui.rs` 10,669→1,201 行，按界面区域拆分为 `src/ui/` 7 个子模块：`menus/search_filter/outline/panels/dialogs/settings/windows`）、`767f007`（`rich.rs` 锁中毒 `into_inner`；`import.rs` ZIP 中央目录 9 字段显式 `ok_or_else` 并新增 `t54_截断中央目录不panic`；`ci.yml` Linux 新增 `perf`/`screenshot` 特性 check）、`961b8cd`（README 历史发布归档到 `RELEASES*.md`、TODO 旧口径与项目结构同步）、`0303608`（版本升级至 0.6.3，Android `versionCode 11`/`versionName "0.6.3"`）、`e3fbbc8`（发布前文档，v0.6.3 tag 指向）；发布后文档提交仅改文档。
- 版本：`Cargo.toml`/`android/rust/Cargo.toml` 为 `0.6.3`；`Cargo.lock`/`android/rust/Cargo.lock` 中 `freemind-rs`/`freemind-rs-android` 为 `0.6.3`；`android/app/build.gradle` 为 `versionCode 11`/`versionName "0.6.3"`。

### 功能与工程改动（v0.6.3 包含）

- **UI 拆分（`f90208e`）**：`src/ui.rs` 从 10,669 行降至 1,201 行，按界面区域拆为 `src/ui/` 7 个子模块：`menus.rs`（顶栏/标签栏/文件/编辑/视图菜单与底部状态栏）、`search_filter.rs`（搜索条/条件过滤）、`outline.rs`（大纲/专注条/独占大纲编辑）、`panels.rs`（右侧属性样式面板/底部备注面板）、`dialogs.rs`（导出设置/打印预览/链接窗口）、`settings.rs`（属性管理器/命令面板/首选项/图标小窗）、`windows.rs`（其余窗口调度）；公开路径与行为不变。
- **健壮性（`767f007`）**：`src/rich.rs` 图片/富文本相关锁在中毒时使用 `into_inner`；`src/import.rs` ZIP 中央目录解析对 9 个字段显式 `ok_or_else`，截断/损坏输入不 panic；新增跨平台测试 `t54_截断中央目录不panic`（静态测试 518→519）。
- **CI（`767f007`）**：Linux job 新增 `perf`/`screenshot` 可选特性检查，随 v0.6.3 tag CI 实际执行并成功。
- **文档（`961b8cd` 及后续）**：README/README_EN 归档 v0.6.2 及更早发布验收/资产表/SHA-256 与安装包历史至 RELEASES/RELEASES_EN；同步 ui 拆分项目结构、TODO 旧口径与当前测试/CI 口径；v0.6.2 及更早历史保留。

### 测试、i18n 与 CI

- 静态 `#[test]` **519 项**（3 ignored；v0.6.2 发布时 518，新增 1 项 `import` 测试 `t54_截断中央目录不panic`）；Windows **515 passed/3 ignored**（运行 518 项）；Linux Ubuntu 与 macOS **514 passed/3 ignored**（运行 517 项）；i18n **2164 条**（静态 1695 + 模板 469；v0.6.2 同为 2164，v0.6.1 为 2156=1687+469）。
- 本地验证：`cargo fmt --all -- --check`、默认与可选特性 Clippy、`cargo test --locked`、可选特性 `cargo check` 通过；Linux CI 的 `perf`/`screenshot` 特性检查通过。
- CI/发布：tag main CI run 50070985325（attempt 1）三平台通过；Release run 50071000028（attempt 1）一次成功；v0.6.2 发布时结果（Windows 514/3、Linux/macOS 513/3）保留在历史归档。

### 限制

- 未做真实鼠标点击手测、Android 真机手势/SAF、Linux/macOS 性能等既有未验证项保留；不声称全量 FreeMind 兼容或真实硬件/GUI 已验证。
- 本次无新增功能限制；v0.6.2 及更早各项限制见 README、TODO 与 CHANGELOG 历史章节。

## 2026-12-17 · 正式发布 v0.6.2（逐层收起/逐层展开按钮与 app.rs 模块化拆分、发布验收）

> **v0.6.2 已正式发布（非草稿/非预发布），发布时间 2026-12-17T10:47:18Z（北京时间 2026-12-17 18:47:18）；tag 指向 `9f02482f9dc38a4447bc45b6d1e628d9c6f3351b`；发布工作流 run 50031317278 最终成功但非一次成功（attempt 1 中 Android/Linux/Windows 构建与 Windows 测试成功，macOS 构建因 runner 排队被取消、Publish 跳过；重跑失败作业 attempt 2 后全部通过）；tag 的 main CI run 50031303286 最终三平台全部通过（Windows/Ubuntu 自 attempt 1 通过；macOS 测试因 runner 排队被取消，重跑后通过）；`SHA256SUMS` 500 B / `0f4431f1988480d8e1d184e6cb01eca3dbb475c8f394e2c06080479da00ec7e7`；本次发布后文档提交仅改文档，不改变 tag 发布代码或资产；v0.6.1（tag `b44b796`）及 v0.6.0/v0.5.2/v0.5.1/v0.5.0 历史记录、资产表与全部 SHA-256 保留。**

### 发布结果

- GitHub Release [v0.6.2](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.2) 已正式发布（非草稿/非预发布），发布时间 **2026-12-17T10:47:18Z**（北京时间 2026-12-17 18:47:18）；v0.6.2 tag 指向 `9f02482f9dc38a4447bc45b6d1e628d9c6f3351b`。
- 发布工作流 **run 50031317278**：attempt 1 中 Android/Linux/Windows 构建与 Windows 测试成功，macOS 构建因 runner 排队被系统取消、Publish 跳过（基础设施，不是断言失败）；重跑失败作业（attempt 2）后 macOS 构建、Windows/Linux/macOS 便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部成功；不计为一次成功。
- tag 的 main CI **run 50031303286**：Windows/Ubuntu 在 attempt 1 通过，macOS 测试因 runner 排队被取消，重跑后三平台全部通过：Ubuntu/macOS **513 passed/3 ignored**（运行 516 项），Windows **514 passed/3 ignored**（运行 517 项）；静态 `#[test]` **518 项**（3 ignored）。
- 本次发布后文档提交仅改文档，不改变 tag 发布代码 `9f02482` 或资产。

### v0.6.2 发布资产（实际下载核验）

| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,089,814 | `31db46e697249e774c6d1a3d9f89e3a6227d517b59a5f3c37d6c67f2a79204b2` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.2-windows-x86_64-setup.exe` | 6,221,740 | `1aa6eb3515d0ddd87fe9217eccece5f97fb53ba777ef218e380109202b69a37b` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,899,404 | `b73420479b66ba24b5354187f811850dcf1091c68bf629ac233fc8173d403aae` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,994,668 | `ed0cb58789a1d8bb36603ac7f70ad6950e77362023adc30ce2bb9daaff8051d5` |
| Android（调试 APK） | `freemind-rs-0.6.2-android-debug.apk` | 21,401,931 | `e8ac99acdc623cc0fb164c099cbe23097264896655b5aaab48a15a924b7caf1c` |
| 校验和文件 | `SHA256SUMS` | 500 | `0f4431f1988480d8e1d184e6cb01eca3dbb475c8f394e2c06080479da00ec7e7` |

- 资产已下载核验：大小/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 一致；`SHA256SUMS` 500 B，SHA-256 `0f4431f1988480d8e1d184e6cb01eca3dbb475c8f394e2c06080479da00ec7e7`。
- Windows zip/Linux tar.gz/macOS zip 均含程序、`README.md`（106,507 B；v0.6.1 为 99,914 B）、`LICENSE`、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html` 生成 33,122 B 离线 HTML、demo/LICENSE/OFL 存在）；Windows exe/安装包 NotSigned；Android APK 仍 debug 签名且未带 OFL；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过。

### 提交与版本

- 发布代码链：`2a99c58`（app.rs 模块化拆分与结构文档）、`ef0d838`（逐层收起/展开按钮、命令、i18n 与测试）、`585dee1`（版本升级至 0.6.2）、`9f02482`（发布前 README/README_EN 与截图，v0.6.2 tag 指向）；发布后文档提交仅改文档。
- 版本：`Cargo.toml` / `android/rust/Cargo.toml` 为 `0.6.2`；`Cargo.lock` / `android/rust/Cargo.lock` 中 `freemind-rs` / `freemind-rs-android` 为 `0.6.2`；`android/app/build.gradle` 为 `versionCode 10` / `versionName "0.6.2"`；Android debug APK 为 versionCode 10/versionName 0.6.2。

### 功能：逐层收起/逐层展开按钮（v0.6.2 新增）

- 顶栏「适应窗口」后与「视图」菜单新增「逐层收起」「逐层展开」两个按钮（「视图」菜单同时保留「折叠全部/展开全部」）；对齐 FreeMind 1.0.1 `UnfoldAll` 的 Alt+滚轮阶段算法（`FoldOneStage` / `UnfoldOneStage`），无需 Alt+滚轮。
- 逐层收起每次从最外层（最深可见层）向内收起一层；逐层展开每次从最内侧（最浅折叠边界）向外展开一层；作用于整张导图，根节点始终展开；复用 `MindMap::fold_to_level` 的“深度 < N 展开、深度 ≥ N 折叠”语义。
- 每次实际改变折叠状态只产生一条撤销；无变化时不写撤销/脏标记；只读拒绝；改变折叠状态时清空搜索临时展开备份；统一命令表新增 `CommandId::FoldOneLevel` / `UnfoldOneLevel`（`Category::Edit`、`CommandContext::Canvas`、`is_mutating`，默认不绑定快捷键），命令面板/命令搜索可调用。
- 新增 `src/app/tests/fold_levels.rs` 3 项测试：逐层阶段推进与根展开、撤销/搜索临时展开/只读/单层无操作、统一命令分发与命令表元数据；顶栏按钮截图 `assets/fold-level-buttons.png` 由 eframe 帧缓冲捕获；未做真实鼠标点击手测；无默认键盘快捷键。
- i18n 新增 8 条静态英文资源（按钮、悬停说明、只读守卫、成功/无可收起状态），总计 2164 条（静态 1695 + 模板 469；v0.6.1 为 2156=1687+469）。

### 工程重构（v0.6.2 包含）

- `src/app.rs` 从 41,911 行降至 4,290 行：按领域拆出 11 个生产子模块（`view/files/imports/edit/attributes/relations/search/drag/input/tabs/panes`），测试拆到 `src/app/tests.rs`（共享辅助与核心测试）与 12 个功能子模块；113 个私有方法提升为 `pub(in crate::app)` 以保持子模块互访；公开 `crate::app::*` 路径、行为与测试口径不变；README/README_EN 项目结构与 `app.rs` 顶部说明已更新。
- 该重构随 v0.6.2 一并发布，但本身不改变版本行为；此前重构提交未单独发版。

### 测试、i18n 与 CI

- 测试口径：静态 `#[test]` **518 项**（3 ignored；v0.6.1 为 515，新增 3 项 `fold_levels` 测试）；Windows 本机/CI **514 passed/3 ignored**（运行 517 项）；Linux Ubuntu 与 macOS CI **513 passed/3 ignored**（运行 516 项）；`fold_levels` 3 项均为跨平台测试。
- i18n：**2164 条**（静态 1695 + 模板 469；v0.6.1 为 2156=1687+469，新增 8 静态、0 模板）。
- 本地验证：Rust 1.100 英文 locale、`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`（514 passed/3 ignored）、`cargo check` / `cargo clippy`（`--features "perf screenshot"`）、`screenshot` feature 构建、`git diff --check` 通过；顶栏截图（1600×1025）确认「逐层收起」「逐层展开」位于「适应窗口」后且不遮挡其他按钮；未做真实鼠标点击手测。
- CI/发布：tag main CI run 50031303286 最终三平台通过（macOS 经 runner 排队取消后重跑）；Release run 50031317278 attempt 2 全部通过；attempt 1 的 macOS runner 排队取消仅作为基础设施历史记录保留。

## 2026-12-17 · 正式发布 v0.6.1（GitHub Release、批次 22 图标选择小窗、资产/CI 验收与发布后记录）

> **v0.6.1 已正式发布（非草稿/非预发布），发布时间 2026-12-17T07:47:22Z（北京时间 2026-12-17 15:47:22）；tag 指向 `b44b7968e0911326e37018b8cd7361e8408d9b0f`；发布工作流 run 50002169503 首次尝试（attempt 1）一次成功，无失败重试；当前 `main`/`origin/main` 为 `b44b796`，其 main CI run 50004141601（attempt 1）三平台全部通过；`SHA256SUMS` 500 B / `0afd18f440daacd1675d12663c9474817e6a5ffa6c92956fce5667857c6f814b`；本次发布后文档提交仅改文档，不改变 tag 发布代码 `b44b796` 或资产；v0.6.0（tag `f2cb685`，2026-12-17T05:13:38Z）及 v0.5.2/v0.5.1/v0.5.0 历史记录、资产表与全部 SHA-256 保留。**

### 发布结果

- GitHub Release [v0.6.1](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.1) 已正式发布（非草稿/非预发布），发布时间 **2026-12-17T07:47:22Z**（北京时间 2026-12-17 15:47:22）；v0.6.1 tag 指向 `b44b7968e0911326e37018b8cd7361e8408d9b0f`。当前正式发布改为 v0.6.1；v0.6.0（tag `f2cb685`，2026-12-17T05:13:38Z）、v0.5.2（tag `74756be`，资产/校验和表）、v0.5.1 与 v0.5.0 历史发布记录与资产表保留。
- 发布工作流 **run 50002169503 首次尝试（attempt 1）一次成功**：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过，无失败重试（v0.6.0 的 attempt 1 Maven 429 限流与 attempt 2 重试仅作为历史记录保留，不套用到本次）。
- 当前 `main`/`origin/main` 为 `b44b796`；其 main CI run **50004141601（attempt 1）三平台全部通过**（Ubuntu/macOS 510 passed/3 ignored，运行 513 项；Windows 511 passed/3 ignored，运行 514 项；静态 `#[test]` 515 项/3 ignored；i18n 2156=静态 1687+模板 469）。历史 CI：v0.6.0 相关 `2e17244` run 49976366508、`f2cb685` run 49982159462、`f8a57a3` 发布后文档 run 49983892813，功能集成 CI 49973133437/49973885069/49974243840/49975586176，以及 v0.5.2 的 74756be CI 49970620695 / Release 49969713132 等保留。
- 本次发布后文档提交仅改文档，不改变 tag 发布代码 `b44b796` 或资产。

### v0.6.1 发布资产（实际下载核验）

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,086,534 | `56f71ca4fae3dafbf0575f999815552bd3d222214734613938da7d67a70e6afe` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.1-windows-x86_64-setup.exe` | 6,218,129 | `2b1084d290e6c111511627c290de2455c5673d0e64d8e2944418ced0a98fdd76` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,896,262 | `d228626fbd74447fbc150e04795c49d4bd3e6be4c987fa99694fbcbf7d5156c5` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,990,914 | `6043d30ae64de54e436ccfc39d2f0fe372fe1066ba512072e22d3dc2b026f523` |
| Android（调试 APK） | `freemind-rs-0.6.1-android-debug.apk` | 21,380,987 | `b0d5e31f3b7c9421dbd7cae25a294e46b4c8f483ad50b43957397eceb8e7ab8e` |
| 校验和文件 | `SHA256SUMS` | 500 | `0afd18f440daacd1675d12663c9474817e6a5ffa6c92956fce5667857c6f814b` |

- 资产已下载核验：大小/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 一致；`SHA256SUMS` 500 B，SHA-256 `0afd18f440daacd1675d12663c9474817e6a5ffa6c92956fce5667857c6f814b`。
- Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、`README.md`（99,914 B；v0.6.0 为 88,884 B）、`LICENSE`、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Windows exe/安装包 NotSigned；Android APK 仍 debug 签名且未带 OFL；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过。v0.6.0 资产/校验和/验收记录保留。

### 提交与版本

- 提交 `a3e8dc4 feat: 新增 FreeMind 风格图标选择小窗（点选即用、Alt+I 开关）`（基 `f8a57a3`；只改 `src/app.rs`、`src/canvas.rs`（测试构造加字段）、`src/commands.rs`、`src/ui.rs`、`src/i18n_data.rs` 及 Cargo 版本/锁文件、`android/app/build.gradle`）；版本升级 `84a049a release: 升级版本至 0.6.1`。
- 版本 0.6.1：`Cargo.toml` / `android/rust/Cargo.toml` / 两个 `Cargo.lock` 的 `freemind-rs`、`freemind-rs-android` 为 `0.6.1`；Android `versionCode 9` / `versionName "0.6.1"`（v0.6.0 为 8 / 0.6.0）。
- 当前 `main`/`origin/main` 为 `b44b796`（已推送；v0.6.1 tag 提交）；当前正式发布为 v0.6.1（tag 指向 `b44b796`）；v0.6.0（tag `f2cb685`）/v0.5.2/v0.5.1/v0.5.0 历史发布记录、资产表与全部 SHA-256 保留。

### 功能：FreeMind 风格图标选择小窗（批次 22，`[x]` 带限制，v0.6.1 已发布）

- 参考 FreeMind 1.0.1 `IconSelectionPlugin` + `IconSelectionPopupDialog` 的 “Select Icon...” 小窗与默认 `Alt+I`（上游 `IconSelectionPlugin.properties.properties_key=alt I`）；此前图标入口是顶部「图标」下拉菜单/右侧样式面板内嵌区，点击菜单图标后菜单即关闭、只能重新打开。
- 顶部「图标」改为开关按钮，点击直接打开/关闭独立图标小窗；新增统一命令 `ShowIconPicker`（显示名“选择图标…”，key `icons.picker`，Category::Edit，Canvas 上下文，默认快捷键 `Alt+I`，命令面板/帮助/快捷键设置可见；不修改文档、不因只读被禁用、默认方案无冲突；再次触发切换小窗）。只读模式可打开查看，实际修改仍由既有守卫拒绝。
- 独立浮动小窗（egui Window，标题“选择图标 (Alt+I)”）：非模态、可移动、可调整大小、默认位于窗口右上区域；点击图标后不关闭、保持打开、可连续点选多个；带 X 关闭，也可用顶部按钮/`Alt+I` 开关；先收集点击动作、窗口闭包结束后再写地图，避免借用冲突。
- 小窗复用真实图标选择器 `icon_palette_ui`（支持按标识/名称检索、按分组/标识/名称排序、内置 94 个自绘图标 + 19 个扩展及自定义 `icons/` 图标、已选图标高亮、悬停名称/代码提示、滚动列表）；检索/排序状态用专属 scope（文档 uid 异或常量）与右侧面板隔离；非模态小窗不阻断画布操作，打开状态下可继续改选节点/大纲，下一帧更新当前节点与选区。
- 点击即增删沿用 E-01 多选批量语义：对明确选区全部选中节点，若全部已含该图标则统一移除、否则只给缺失节点添加；单选作用于当前节点；主选图标高亮；未知图标按原名匹配；一次撤销/touch；无变化不写撤销/不置脏；只读守卫；过滤隐藏节点遵循既有 E-01 守卫与刷新；点击后小窗保持打开。
- 小窗底部：移除最后图标（主选节点最后一个图标；多选时同步移除各选中节点中同名图标；主选无图标时禁用）、清除全部图标（主选/多选；无图标禁用）、导入自定义图标…（复用既有导入对话框/迁移/多选逻辑；只读禁用；沿用 PNG/JPG/GIF/WebP/BMP 校验、保存迁移与许可说明）、已选数量/多选统计与操作提示；未选择节点时仍可打开并显示引导，不 panic、不自动关闭、不修改文档；只读模式顶部显示提示、操作按钮禁用（调色板点击仍走既有守卫提示）。
- 保留：右侧样式面板的图标选择器/已选列表/排序移除、右键节点「图标」子菜单不变；顶部旧下拉菜单中的清除全部/导入自定义现在在小窗中提供（右侧面板与右键仍有清除等）；帮助页对应行与 README/README_EN 图标章节同步更新；新增 `FREEMIND_SCREENSHOT_ICON_PICKER=1` 启动钩子（仅 `screenshot` feature 构建生效；正常构建无影响，不写文档）。
- 限制：没有真实鼠标点击/屏幕截图验证（本机外部截屏脚本未成功；只有无头渲染冒烟和领域测试，需用户实际点测）；未实现 FreeMind 弹窗的方向键选择/Enter 确认/底部实时名称描述条（现有为悬停 tooltip 和检索/排序）；小窗单击后按设计保持打开而非自动关闭；首次默认位置在右上区域，不随选中节点锚定；未加 Esc 关闭/最近使用/收藏；调色板高度仍上限 240 滚动；顶部「图标」下拉菜单被小窗开关取代（清除/导入移入小窗与右侧/右键入口）；v0.6.0 全部既有功能限制保持不变，不声称全量 FreeMind 兼容或真实 GUI/硬件已验证。

### 测试、i18n 与 CI（v0.6.1 发布）

- 测试：静态 `#[test]` 515 项（3 ignored；v0.6.0 为 514，新增 1 项应用测试 `t_icon_picker_小窗命令渲染与只读不改文档`：`Alt+I` 与无默认冲突、非 mutating、命令开关、单选+多选渲染、无选区渲染、只读打开/查看、渲染与开关不改 `map_rev`/undo/dirty/选区、小窗保持打开）；Windows 本机/CI 511 passed/3 ignored（运行 514 项）；Linux Ubuntu 与 macOS CI 510 passed/3 ignored（运行 513 项）；图标点击/移除最后/清空/导入底层语义由既有 T36/T37/E-01 测试覆盖；小窗用 egui 无头帧渲染冒烟；fmt、Clippy（Rust 1.100，`--all-targets -D warnings`）、英文 locale 全量测试、`screenshot` feature 编译与 `git diff --check` 通过。
- i18n：2156 条（静态 1687 + 模板 469；v0.6.0 为 2147=1678+469，新增 9 静态、0 模板；v0.5.2 为 1876=1489+387）。
- CI：`main`/`origin/main` 为 `b44b796`，其 main CI run 50004141601（attempt 1）三平台全部通过（Ubuntu/macOS 510/3，运行 513 项；Windows 511/3，运行 514 项）；v0.6.1 发布工作流 run 50002169503 首次尝试（attempt 1）一次成功、无失败重试；v0.6.0 相关 CI 49976366508（2e17244）、49982159462（f2cb685）、49983892813（f8a57a3 发布后文档）及 v0.5.2 等历史记录保留。
- 状态与文档：v0.6.1 已正式发布，T36/T37/T40 等既有状态保持，T46、批次 21 五项 P1 功能与批次 22 图标选择小窗均 `[x]` 带限制并已随 v0.6.1 发布；T57/T59/T60/T79/T80/T81 原限制不变（T81 仅 Windows 安装包范围；v0.6.1 再发布/再验收已更新），T73 可选离线拼写检查未实现；T05–T78 既有状态不变（未做 P2/P3 的 `[?]`/`[~]` 不因本批改动）；v0.6.0/v0.5.2/v0.5.1/v0.5.0 历史发布记录、资产表与全部 SHA-256 保留；v0.6.1 发布时间/资产/校验和/验收记录见上；不声称全量 FreeMind 兼容或真实 GUI/硬件已验证。文档同步见 README、TODO、COMPATIBILITY、TEST_PLAN 与 packaging/README。

## 2026-12-17 · 正式发布 v0.6.0（GitHub Release、批次 21 P1 功能、资产/CI 验收与发布后记录）

> **本段为 v0.6.0 发布记录（历史）；当前正式发布为 v0.6.1，见顶部章节。**

### 发布结果

- GitHub Release [v0.6.0](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.0) 已正式发布（非草稿/非预发布），发布时间 **2026-12-17T05:13:38Z**（北京时间 2026-12-17 13:13:38）；v0.6.0 tag 指向 `f2cb685`。当前正式发布改为 v0.6.0；v0.5.2（tag `74756be`，资产/校验和表）、v0.5.1 与 v0.5.0 历史发布记录保留。
- 发布工作流 **run 49980316902 最终成功，但不是一次成功**：attempt 1 时 Android 作业在 `Assemble Android debug APK` 失败（Gradle 配置阶段访问 Maven Central 拉取 `kotlin-stdlib`/`httpmime` 等收到上游 HTTP 429 Too Many Requests）；同一 attempt 的 Linux/Windows/macOS 构建、便携包 smoke、Windows 安装生命周期与上传均成功，Release 未发布、tag 未移动。重跑失败作业（attempt 2）后 Android 构建、APK 上传与 Publish GitHub Release 全部成功，三平台产物与 `SHA256SUMS` 生成/校验/发布通过；Windows 安装生命周期由 attempt 2 在 Publish 前的 Verify Windows installer lifecycle 验证通过。
- v0.6.0 发布时 `main`/`origin/main` 为 `f2cb685`；其 CI run **49982159462（attempt 1）三平台全部通过**（Ubuntu 1m25s、macOS 1m48s、Windows 2m4s；Ubuntu/macOS 509 passed/3 ignored，运行 512 项；Windows 510 passed/3 ignored，运行 513 项）。历史 CI：`2e17244` 的 run 49976366508（attempt 1）三平台通过；功能集成 CI `9bb85c8` 49973133437、`af602cd` 49973885069、`0785b97` 49974243840、`cf708e9` 49975586176 均三平台通过；`74756be` CI run 49970620695 attempt 1、v0.5.2 发布工作流 run 49969713132、`f89c303` CI 49961554866、`da4607a` CI 49898139558 等保留。
- 本次发布后文档提交仅改文档，不改变 tag 发布代码 `f2cb685` 或资产。

### v0.6.0 发布资产（实际下载核验）

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 5,081,759 | `eae67aa20b25df3889e50b96ab5b162babacb36493993b2e7fd3d1e8b4eb3a72` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.6.0-windows-x86_64-setup.exe` | 6,216,181 | `4e8e7b84f2f022293b48ccbb3f5bb873036b95d8305c9e1331da0aea069cbf82` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,892,652 | `b8f946c2c4ec8a4d061796b5c1c67e6129df0e919f672b60427b396f54d31dc8` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,986,486 | `82229a32e8eec48f3b3463c3db03cbd5d1ca73bbd073f5b07fdb24cbe216f8b9` |
| Android（调试 APK） | `freemind-rs-0.6.0-android-debug.apk` | 21,376,139 | `1b7d6effc2f8b72e94575380fb37bbcf057b3e5fc18ef51ac15414fd3bddec5e` |
| 校验和文件 | `SHA256SUMS` | 500 | `059a808e820e7df3c87024fe578b9d571d6bad2e8d887f86e0bb009b227743df` |

- 资产已下载核验：大小/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 一致；`SHA256SUMS` 500 B，SHA-256 `059a808e820e7df3c87024fe578b9d571d6bad2e8d887f86e0bb009b227743df`。
- v0.5.2、v0.5.1 与 v0.5.0 历史资产表（各 5 个资产 + `SHA256SUMS`，完整 SHA-256）保留在下文历史章节。

### 内容、验证与发布结果

- Windows zip/Linux tar.gz/macOS zip 均含程序、`README.md`（88,884 B）、`LICENSE`、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Windows zip 在 CI 干净中文路径 smoke 与本地冒烟通过。
- Windows `freemind-rs.exe` 与安装包均 **未签名（NotSigned）**；Android APK 仍为 **debug 签名**且未带 OFL 许可文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器。
- Windows 安装生命周期由发布工作流 run 49980316902 attempt 2 在 Publish 前的 Verify Windows installer lifecycle 验证成功（安装/可选 `.mm` 关联/升级保留数据/取消关联/卸载清理且用户数据保留）；attempt 1 虽在 Android 作业受 Maven Central HTTP 429 限流失败，但同 attempt 的 Linux/Windows/macOS 构建、便携包 smoke、Windows 生命周期与上传成功，Release 未发布且 tag 未移动；重跑失败作业 attempt 2 后 Android 与 Publish 成功，**不是首次一次成功**。v0.5.2 发布工作流 run 49969713132 与 v0.5.1/v0.5.0 历史验证保留。

### 版本、P1 功能与验收

- 版本升级（`8e2c442`，包含在 v0.6.0 tag `f2cb685` 中）：`Cargo.toml`、`android/rust/Cargo.toml` 为 `0.6.0`；`Cargo.lock` 中 `freemind-rs`、`android/rust/Cargo.lock` 中 `freemind-rs` / `freemind-rs-android` 为 `0.6.0`；`android/app/build.gradle` 为 `versionCode 8` / `versionName "0.6.0"`；Android debug APK 为 `freemind-rs-0.6.0-android-debug.apk`，随 v0.6.0 发布（仍 debug 签名且未带 OFL）。
- 批次 21 五项 FreeMind 1.0.1 P1 功能（N-03/N-04 属性表与属性管理器 `9bb85c8`、E-01 多选批量编辑 `af602cd`、N-01 样式模式 `0785b97`、N-02 克隆关系持久化与兼容保护 `cf708e9`、V-01 条件过滤补全 `2e17244`）已随 v0.6.0 发布，均保持 `[x]` 带限制；各项实现细节与限制保留在下方「v0.6.0 发布前准备记录（历史）」、TODO 批次 21、README/COMPATIBILITY/TEST_PLAN。
- 测试：静态 `#[test]` 514 项（3 ignored；v0.5.2 为 472，新增 42 = 属性 13 + 多选 8 + patterns 8 + 克隆 6 + 过滤 7）；Windows 本机/CI 510 passed、3 ignored（运行 513 项）；Linux Ubuntu 与 macOS CI 509 passed、3 ignored（运行 512 项）；i18n 2147 条（静态 1678 + 模板 469；v0.5.2 为 1876=1489+387，新增 271；v0.5.0 实际 1867 条，旧 1833 已纠正；以源码解析为准）。
- 验收：**T79 发布验收、T80 打包验证、T81 安装和升级均保持 `[x]`**（T81 仅 Windows 安装包范围；v0.6.0 已正式发布并完成再发布验收：发布工作流 run 49980316902 attempt 1 Android HTTP 429 限流失败、attempt 2 重跑成功；v0.6.0 发布时 main CI run 49982159462 attempt 1 三平台全部通过；资产/校验和核验、Windows 便携包本地干净中文路径冒烟通过；v0.5.2/v0.5.1/v0.5.0 历史资产与验收记录保留）；T46 与 N-01/N-02/N-03/N-04/E-01/V-01 保持 `[x]` 带限制；T57/T59/T60 `[x]` 带限制；T73 可选离线拼写检查未实现；T05–T78 既有状态不变；无全量 FreeMind 兼容或真实硬件/真实 GUI 已验收声明。文档同步见 [README](../README.md)、[TODO](../freemind-rs-TODO.md)、[COMPATIBILITY](COMPATIBILITY.md)、[TEST_PLAN](TEST_PLAN.md) 与 [packaging/README.md](../packaging/README.md)。

## 2026-12-17 · v0.6.0 发布前准备记录（历史）：批次 21 P1 功能、版本升级至 0.6.0

> **本段为 v0.6.0 发布前记录（历史；v0.6.0 已于 2026-12-17 正式发布，见顶部章节）。** 本地 `main` 原为 `8e2c442`（在 `2e17244` 后仅升级版本至 0.6.0；包含批次 21 五项功能 `9bb85c8`/`af602cd`/`0785b97`/`cf708e9`/`2e17244`），`origin/main` 仍为 `2e17244`（版本升级与本次文档尚未推送）；本次只改文档，不改变发布代码、版本或资产。v0.6.0 **尚未打 tag/尚未发布**；当时正式发布仍为 **v0.5.2**（2026-12-17T03:47:21Z，tag 指向 `74756be`；发布工作流 run 49969713132 attempt 1 一次成功；其 CI run 49970620695 attempt 1 三平台通过）；v0.5.2/v0.5.1/v0.5.0 历史发布记录、资产表与全部 SHA-256 保留；v0.6.0 发布日期、资产/校验和与最终发布验收待发布后补。

### 五项 FreeMind 1.0.1 P1 功能（批次 21；均 `[x]` 带限制；发布前记录，v0.6.0 已发布）

- **N-03/N-04 属性表显示与属性管理器**（`9bb85c8`，基 `eb814a7`；新增 `src/attributes.rs` + model/mm/layout/canvas/export/export_pdf/app/ui/undo/i18n/lib；新增 13 测试）：画布与 SVG/PNG/JPEG/PDF/打印按同一规则在节点下方绘制两列属性表并参与布局高度/边界/视口裁剪；显示模式遵循 `attribute_registry` 的 `SHOW_ATTRIBUTES`（`extended` 全部[默认]、`selected` 仅 VISIBLE、`hide` 隐藏）、`attribute_layout` 列宽及注册表字号/默认值（12/75），过滤/折叠/缓存一致。读写 `attribute_registry`（`RESTRICTED`/`SHOW_ATTRIBUTES`/`FONT_SIZE`/`<attribute_name VISIBLE RESTRICTED>`/`<attribute_value>`）与节点 `attribute_layout`，保留未知属性和扩展；旧文件无注册表时保存不新增；纳入撤销/快照。属性管理器支持显示模式/字号/全局限制属性名/新增或选择属性名/可见性/受限值/允许值/重命名/删除（同步节点同名属性）；全局限制或属性受限值在属性面板编辑/批量赋值/行内校验，受限值下拉；右侧属性面板与视图菜单提供入口，只读禁用。限制：画布属性表只读（不支持单元格内联编辑/列宽拖拽/右键菜单）；未实现从其它已加载导图导入属性（`ImportAttributesDialog`）/独立 `AssignAttributeDialog` 批量赋值对话框/`el__show_icon_for_attributes` 属性提示图标；旧文件已有越界值不清除、移除允许值不改写已有值；注册表保存遵循 FreeMind 可见/受限过滤规则，其余属性生态细节未覆盖；无真实鼠标手测。
- **E-01 多选批量编辑**（`af602cd`，基 `9bb85c8`；改 app/ui/canvas/i18n/i18n_data；新增 8 测试）：明确多选（≥2）时外观/图标动作批量作用于全部选中节点（`action_target_ids`）：文字色、背景、形状、边框色/宽/线型、最大宽度/折行、内边距、字体族/字号/粗斜体、云框色/形状、连线色/线型/宽度及一键重置；图标统一切换（全有→全移除，否则仅补缺失）、索引移除/排序同步选区同名图标、清空、自定义图标仅补缺失；右键菜单图标/云框/分支方向与顶部菜单/面板接入；根节点参与外观/图标/重置批量，分支方向仅一级子节点。一次操作仅一次撤销/一次 touch；无变化不写撤销/不置脏；只读守卫；主选节点回显与选区顺序保留；T41 仅实际变化节点更新时间；过滤隐藏节点不修改且匹配/选区刷新；混合云框开启仅补缺失保留已有云/形状；面板 6 个滑块改 `SliderClamping::Edits` 防止首帧量化回写；选中数文案和 3 静态+28 模板英文资源。限制：链接/LINK/箭头/备注/富文本/属性/克隆/解除/格式刷来源复制、重命名/富文本编辑仍按主选/单节点；面板只回显主选、不显示混合值“部分”；根节点写 edge 属性但不渲染（分支方向跳过根/非一级）；无自动化 UI 交互测试（领域/右键分发/资源/多选截图验证）。
- **N-01 物理样式/格式模式 patterns**（`0785b97`，基 `af602cd`；新增 `src/patterns.rs` + app/commands/ui/i18n_data/lib；新增 8 测试）：读写 FreeMind 1.0.1 `patterns.xml` 全部 schema 字段（背景色/文字色/样式/文字、字体名称/粗斜体/字号、图标、连线色/线型/宽度、`pattern_child`、`pattern_script`），兼容旧 0.8 结构；严格校验/转义、限制大小/深度/节点数，损坏/未知元素报错且不破坏原库/原文件。应用语义：不存在不修改、存在无值清除/恢复默认、有值设置；图标仅缺失追加；保留文字（除非 `pattern_node_text`）、链接、备注/富文本、属性、箭头等；`pattern_child` 递归直接孩子（折叠不递归）；`pattern_script` 仅解析/保留不执行并提示；无变化不写撤销/时间戳/不脏；有变化单条撤销+touch。本应用文件为 `<配置目录>/patterns.xml`（含 `prefs.config_path_override` 同目录），缺失且默认路径时只读回退 `~/.freemind/patterns.xml`，本应用文件损坏时拒绝应用内置默认并提示；管理窗口支持新建/复制/删除/改名/编辑全部字段/保存/重新加载/导入/导出/恢复内置默认，打开屏蔽全局快捷键、关闭不自动保存；18 个命令槽 `ApplyPattern(u8)` 进入统一命令表，可改绑/冲突检测/只读禁用原因，默认快捷键槽 1..9 `Ctrl+Alt+1..9`、槽 10..18 `Ctrl+Shift+Alt+1..9`；编辑菜单“样式模式”子菜单列前 18 个与管理入口。限制：FreeMind 1.0.1 schema 不含云框/边框/内边距（仍由 T32/T33 管）；多选暂只应用主选（`apply_pattern_to_targets` 已预留批量）；管理窗口导入/导出文件选择器与按钮点击无真实鼠标手测；只读模式阻止应用样式到文档，但不阻止编辑 `patterns.xml` 偏好文件；内置默认样式集为项目自建示例，不复制 FreeMind GPL 内容；未在真实 FreeMind GUI 做双向手工互操作。
- **N-02 克隆关系持久化与 FreeMind 兼容保护**（`cf708e9`，基 `0785b97`；新增 `src/clone_persist.rs` + model/mm/app/ui/i18n/i18n_data/export/lib；新增 6 测试，旧 2 项持久化限制测试改为新语义）：按 FreeMind 1.0.1 `ClonePlugin`/`PermanentNodeHookAdapter`/`NodeAdapter` 结构解析/生成 `<hook NAME="accessories/plugins/ClonePlugin.properties"><Parameters CLONE_ID=… CLONE_IDS=ID_a,ID_b, CLONE_ITSELF="true|false"/></hook>`；完整克隆（`CLONE_ITSELF=true`）加载时恢复运行期 CloneGroup（含 clone_id），重开后仍双向同步；保存由克隆组生成兼容 hook，成员即使无原 ID 也分配文件 ID，`CLONE_IDS` 为当前成员；解除/删除成员后剩余 ≥2 成员保留组与 CLONE_ID，组<2 或冲突解除不再写 hook；签名不含已消费 hook 原文；复制/剪切/普通粘贴/插入导图/克隆镜像/分支另存导出剥离 FreeMind 克隆 hook。不支持类型保护：children-only（`CLONE_ITSELF=false`）、嵌套/重叠、根参与、同节点多 hook/归属冲突、成员缺失/ID 歧义、缺 CLONE_ID、malformed 均不建立同步、原 hook 原文完整保留在 `extra_xml`；加载状态栏持续警告、每次保存进入现有 `save_risks` 确认；`ensure_writable` 对受保护克隆子树（成员/后代/祖先/根）拒绝修改并提示，内联编辑提交/克隆相关命令也拒绝；保存/另存为仍可用（受只读限制）。限制：未运行真实 FreeMind Java 或 GUI 鼠标手测（依据上游源码与 FreeMind 风格 `.mm` fixture）；children-only/嵌套只做保留 hook+提示/确认+保护，不维持同步、未实现分离的 children-only 运行期语义；编辑保护在 app 层选区/内联提交，直接模型 API 或画布拖放/全局替换等未以受保护节点为选区的目标型路径可能绕过，由原样保留 hook+每次保存风险确认兜底，未做真实拖放测试；克隆组不支持根/嵌套/重叠，冲突或失效时运行期解除且不再写 hook；同步只覆盖内容/外观，不同步折叠/位置/成员时间戳/文件内 ID；未知 hook 扩展按 malformed 保留。
- **V-01 条件过滤补全**（`2e17244`，基 `cf708e9`；新增 `src/filter.rs`，model 旧类型重导出 + app/ui/layout/canvas/undo/i18n_data/lib；新增 7 测试）：新条件：节点文字包含/等于/不等于/大于/大于等于/小于/小于等于（`ignore_case`，空“包含”不匹配）；图标不包含（`*`=无图标）；属性不存在；属性比较（与 `AttributeCompare`/FreeMind `CompareConditionAdapter` 语义：均可按 int 则整数比较；条件为数值时实际值也必须数值按 double，否则不匹配；“不等于”对非数值也不匹配；其余字符串 UTF-16 顺序，`ignore_case` 近似 Java `compareToIgnoreCase`；属性缺失不匹配）；按当前选区（应用时快照，空选区不匹配，重应用刷新）；单条件 NOT/整体 NOT；嵌套 AND/OR Group；原有图标/颜色/时间/属性存在/相等保留。显示匹配节点的后代（匹配节点后代可见、祖先/根始终显示、无匹配仅根）；展开过滤节点仅视图层（Node 运行期 `filter_unfolded`，布局/画布/大纲/可见性使用 `is_folded_for_view()`，不改文档 `folded`/内容/脏/撤销/保存 XML；清理/快照/导出/跨图复制清运行期标记）；应用/清除过滤不写文档、不产生撤销。预设 JSON 扩展新条件/`negate`/`show_descendants`/`unfold_ancestors`（旧 JSON 缺字段默认 false；未知/错误操作、嵌套>48、条件>1024 安全返回 None）；`.mmfilter` 导出/导入 FreeMind 条件元素（`node_contains_condition`、`ignore_case_node_contains_condition`、`node_compare_condition`、`icon_contained_condition`、`icon_not_contained_condition`、`attribute_exists_condition`、`attribute_not_exists_condition`、`attribute_compare_condition`、`negate_condition`、`conjunct_condition`、`disjunct_condition`）；导出纯 ASCII（非 ASCII 数字字符引用）、读取 UTF-8 失败回退 GB18030；多顶层条件按 OR；深层嵌套保留 Group；损坏/未知/超限报错不改当前过滤；面板增加 `.mmfilter` 加载/保存与整体 NOT/显示后代/视图展开复选框、单条件 NOT、新条件按钮/编辑控件、预设摘要 NOT/选项；新增英文资源。限制：嵌套 Group 在面板只读摘要（可整体删除/NOT，不能逐项编辑）；`.mmfilter` 多顶层条件按 OR 映射而非 FreeMind 条件库逐个选用；选区/颜色/时间/任意图标/不含任意图标无法用 `.mmfilter` 表达，导出返回明确错误（这些仅由本应用预设 JSON 持久化）；选区是应用时快照，不随之后改选实时刷新；Java `Double.parseDouble` 特殊语法与完整 Unicode `compareToIgnoreCase` 仅近似；视图展开开启时常规折叠按钮视觉可能暂不变化，需重应用/关闭选项，文档折叠值本身不改；无真实 GUI 鼠标/截图手测，文件选择器点击流程未自动化。

### 版本、测试、CI 与 i18n（v0.6.0 准备）

- 版本：`Cargo.toml`、`android/rust/Cargo.toml` 为 `0.6.0`；`Cargo.lock` 中 `freemind-rs`、`android/rust/Cargo.lock` 中 `freemind-rs` / `freemind-rs-android` 为 `0.6.0`；`android/app/build.gradle` 为 `versionCode 8` / `versionName "0.6.0"`（`8e2c442`，仅版本号/锁文件，尚无单独 CI，待发布流程）。
- 测试：静态 `#[test]` 514 项（3 ignored；v0.5.2 为 472，新增 42 = 属性 13 + 多选 8 + patterns 8 + 克隆 6 + 过滤 7）；Windows 本机/CI 510 passed、3 ignored（运行 513 项）；Linux Ubuntu 与 macOS CI 509 passed、3 ignored（运行 512 项）；平台专属测试使 Linux/Windows 运行总数相差 1。i18n 2147 条（静态 1678 + 模板 469；v0.5.2 为 1876=1489+387，新增 271；v0.5.0 实际 1867 条，旧 1833 已纠正；新增构成：属性 +56 静态、多选 +3 静态/+28 模板、patterns +60 静态/+36 模板、克隆 +4 静态/+2 模板、过滤 +其余，静态合计 +189、模板合计 +82，以源码解析为准）。
- CI：`2e17244` 的 run 49976366508（attempt 1）三平台全部通过（Windows 510/3、Ubuntu/macOS 509/3）；功能集成 CI：`9bb85c8` run 49973133437、`af602cd` run 49973885069、`0785b97` run 49974243840、`cf708e9` run 49975586176 均三平台通过；`8e2c442` 仅版本号/锁文件、尚无单独 CI（待发布流程）。历史：v0.5.2 tag `74756be` 的 CI run 49970620695 attempt 1 三平台通过、发布工作流 run 49969713132 attempt 1 一次成功；`f89c303` 的 CI run 49961554866（attempt 1）三平台通过；`da4607a` CI 49898139558、`808abeb` 49889660487、`8ff1bcc` 49881307455、`ec33d2f` 49875694075 attempt 2/Release 49874608103、`5b8a9c5`、`78fc9fb` 等历史记录保留。
- 状态与文档：批次 21 五项功能均 `[x]` 带限制、发布前尚未随版本发布（当时正式发布为 v0.5.2，tag 指向 `74756be`；当时本地 `main` 为 `8e2c442`、`origin/main` 仍为 `2e17244`；本次只改文档）；T57/T59/T60/T79/T80/T81 保持 `[x]`（原有限制不变；T81 仅 Windows 安装包范围；v0.6.0 新资产/发布验收随后已更新（见顶部发布记录））；T46 折叠修复已随 v0.5.2 发布；T73 可选离线拼写检查未实现；T05–T78 既有状态不变（未做 P2/P3 的 `[?]`/`[~]` 不因本批改动）；v0.5.1/v0.5.0 历史发布记录与资产表保留。对应说明见 [README](../README.md)、[TODO](../freemind-rs-TODO.md)、[COMPATIBILITY](COMPATIBILITY.md)、[TEST_PLAN](TEST_PLAN.md) 与 [packaging/README.md](../packaging/README.md)；不声称全量 FreeMind 兼容或真实硬件/真实 GUI 已验收。

## 2026-12-17 · 正式发布 v0.5.2（GitHub Release、资产/CI 验收与发布后记录）

> **本段为 v0.5.2 发布记录（历史）；当前正式发布为 v0.6.1，见顶部章节。**

### 发布结果

- GitHub Release [v0.5.2](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.2) 已正式发布（非草稿/非预发布），发布时间 **2026-12-17T03:47:21Z**（北京时间 2026-12-17 11:47:21）；v0.5.2 tag 指向 `74756be`。当前正式发布改为 v0.5.2；v0.5.1（tag 指向 `da4607a`，资产表与校验和）和 v0.5.0 历史发布记录保留。
- 发布工作流 **run 49969713132（attempt 1）一次成功**：Android、Windows、Linux、macOS 四构建 job 与 Publish GitHub Release 全部成功；Windows/Linux/macOS 便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验/上传均成功；未发生首发失败或移标签。
- v0.5.2 发布时 `main`/`origin/main` 为 `74756be`；其 CI run **49970620695（attempt 1）三平台全部通过**（macOS 1m54s、Ubuntu 1m20s、Windows 1m44s；Ubuntu/macOS 467 passed/3 ignored，运行 470 项；Windows 468 passed/3 ignored，运行 471 项）。历史 CI：`f89c303` 的 run 49961554866（attempt 1）三平台全部通过（Ubuntu/macOS 467/3、Windows 468/3）；`da4607a` 的 run 49898139558 attempt 1、`808abeb` 的 run 49889660487 attempt 1、`8ff1bcc` 的 run 49881307455、`ec33d2f` 的 run 49875694075 attempt 2（attempt 1 macOS 因 runner 排队 15 分钟取消，基础设施；同提交 Release run 49874608103 成功）、`5b8a9c5` 的 run 49870461025、`78fc9fb` 的 run 49864295200 三平台通过记录保留。
- 本次发布后文档提交仅改文档，不改变 tag 发布代码 `74756be` 或资产。

### v0.5.2 发布资产（实际下载核验）

| 资产 | 文件 | 大小（字节） | SHA-256 |
| --- | --- | ---: | --- |
| Windows x64 便携包 | `freemind-rs-windows-x86_64.zip` | 4,983,358 | `3c743834e8c854961763e42a28870eb6528342ea5ac780829e2ad28e692eb08f` |
| Windows x64 可选按用户安装包 | `freemind-rs-0.5.2-windows-x86_64-setup.exe` | 6,152,916 | `9a2e05ec529943c4d00e78693ed986b3f573807b9767ba0a6aeae5f3b2ac772b` |
| Linux x64 便携包 | `freemind-rs-linux-x86_64.tar.gz` | 6,780,326 | `bc970f274888228a16e1805699cefb4b226d8c97def664257320e7d677373fe2` |
| macOS (Apple Silicon) 便携包 | `freemind-rs-macos-arm64.zip` | 4,893,294 | `6c44b9b65f16c041bbc7b3ac91501090733ac87d4309a241e372c402f7f8f5e8` |
| Android（调试 APK） | `freemind-rs-0.5.2-android-debug.apk` | 20,960,187 | `77047fc990f4d2148aaec94d1bfa17e50e9776ad9d94ae7097b347ab26fac3c1` |
| 校验和文件 | `SHA256SUMS` | 500 | `389e2c07835c6662b083f85459fd30a704a8ac5cc735cb96644dd0ad53cf5b6e` |

- 资产已下载核验：大小/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、GitHub API digest 一致；`SHA256SUMS` 500 B，SHA-256 `389e2c07835c6662b083f85459fd30a704a8ac5cc735cb96644dd0ad53cf5b6e`。
- v0.5.1 实际资产表（5 个资产 + `SHA256SUMS`，完整 SHA-256）与 v0.5.0 历史资产表保留在下文历史章节。

### 内容、验证与发布结果

- Windows zip/Linux tar.gz/macOS zip 均含程序、`README.md`（71,908 B）、`LICENSE`、`demo.mm`、`licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL）；Windows zip 在 CI 干净中文路径 smoke 通过。
- Windows `freemind-rs.exe` 与安装包均 **未签名（NotSigned）**；Android APK 仍为 **debug 签名**且未带 OFL 许可文件；T81 仍仅 Windows 安装包范围，Linux/macOS 无安装器。
- Windows 安装生命周期由发布工作流 run 49969713132 的 Verify Windows installer lifecycle 验证成功（安装/可选 `.mm` 关联/升级保留数据/取消关联/卸载清理且用户数据保留）；v0.5.1 发布工作流 run 49896732520 与 v0.5.0 发布工作流 run 49874608103 记录保留。

### 版本、T46 与验收

- 版本升级（`eb78791`，包含在 v0.5.2 tag `74756be` 中）：`Cargo.toml`、`android/rust/Cargo.toml` 为 `0.5.2`；`Cargo.lock` 中 `freemind-rs`、`android/rust/Cargo.lock` 中 `freemind-rs` / `freemind-rs-android` 为 `0.5.2`；`android/app/build.gradle` 为 `versionCode 7` / `versionName "0.5.2"`。
- T46 折叠修复 `f89c303` 已随 v0.5.2 发布：此前画布用 `nb.hidden_children > 0` 判断是否绘制/响应折叠标记，而该字段只对已折叠节点大于 0，导致展开节点没有可点击控件、无法在画布上收起节点；现 `FreemindApp::has_fold_control` 在“已折叠且有隐藏子节点”或“展开但仍有未过滤子节点”时都显示控件：展开显示 `−`（点击收起），折叠显示隐藏子节点计数；叶子节点及子节点全被过滤隐藏的节点不显示；新增悬停提示“折叠/展开节点”；命中区域与绘制条件一致。仅改 `src/canvas.rs` + 回归测试 `t46_展开节点也有折叠控件而叶子与过滤后无可见子节点不显示`，无其它行为变化；不改变 `hidden_children` 导出标记、过滤/折叠状态、只读或撤销。
- 测试：静态 `#[test]` 472 项（3 ignored；v0.5.1 为 471，新增 1 项 T46 回归测试）；Windows 本机/CI 468 passed、3 ignored（运行 471 项）；Linux Ubuntu 与 macOS CI 467 passed、3 ignored（运行 470 项）；i18n 仍 1876 条（静态 1489 + 模板 387；本次悬停提示复用既有“折叠/展开节点”资源，未新增；v0.5.0 实际 1867 条，旧 1833 已纠正）。
- 验收：**T79 发布验收、T80 打包验证、T81 安装和升级均保持 `[x]`**（T81 仅 Windows 安装包范围；v0.5.2 已正式发布并完成再发布验收：发布工作流 run 49969713132 attempt 1 一次成功、v0.5.2 发布时 main CI run 49970620695 attempt 1 三平台全部通过、资产/校验和核验、Windows 便携包本地干净中文路径冒烟通过；v0.5.1/v0.5.0 历史资产与验收记录保留）；T46 已 `[x]` 并补修复且已随 v0.5.2 发布；T57/T59/T60 维持 `[x]` 带限制；T73 可选离线拼写检查未实现；T05–T78 既有状态不变。

## 2026-12-17 · 版本 0.5.2 发布前准备记录（历史）：T46 展开节点折叠控件修复、版本升级至 0.5.2

> **本段为 v0.5.2 发布前记录（历史；v0.5.2 已于 2026-12-17 正式发布，见顶部章节）。** 本地 `main` 原为 `eb78791`（包含折叠修复 `f89c303` 与版本升级 `eb78791`），`origin/main` 原为 `f89c303`；发布前只改文档，不改变发布代码、版本或资产。发布前 v0.5.2 尚未打 tag/尚未发布；当前正式发布为 v0.5.2（v0.5.1/v0.5.0 历史保留）。

### T46 画布折叠控件修复（`f89c303`）

- commit `f89c303`（`fix(T46): 展开的有子节点也显示画布折叠控件`）：此前画布用 `nb.hidden_children > 0` 判断是否绘制/响应折叠标记，而该字段只对已折叠节点大于 0，导致展开节点没有可点击控件、用户无法在画布上收起节点；现 `FreemindApp::has_fold_control` 在“已折叠且有隐藏子节点”或“展开但仍有未过滤子节点”时都显示控件：展开显示 `−`（点击收起），折叠显示隐藏子节点计数；叶子节点及子节点全被过滤隐藏的节点不显示；新增悬停提示“折叠/展开节点”；命中区域与绘制条件一致。仅改 `src/canvas.rs` + 回归测试 `t46_展开节点也有折叠控件而叶子与过滤后无可见子节点不显示`，无其它行为变化；不改变 `hidden_children` 导出标记、过滤/折叠状态、只读或撤销。

### 版本升级至 0.5.2（`eb78791`，待发布）

- `Cargo.toml`、`android/rust/Cargo.toml` 为 `0.5.2`；`Cargo.lock` 中 `freemind-rs`、`android/rust/Cargo.lock` 中 `freemind-rs` / `freemind-rs-android` 为 `0.5.2`；`android/app/build.gradle` 为 `versionCode 7` / `versionName "0.5.2"`（提交 `eb78791`，仅版本号/锁文件，尚无单独 CI）。

### 测试、CI 与 i18n

- 静态 `#[test]` 472 项（3 ignored；v0.5.1 为 471，新增 1 项 T46 回归测试）；Windows 本机/CI 468 passed、3 ignored（运行 471 项）；Linux Ubuntu 与 macOS CI 467 passed、3 ignored（运行 470 项）；`f89c303` 的 CI run **49961554866**（attempt 1）三平台全部通过（Ubuntu/macOS 467/3、Windows 468/3）；`eb78791` 仅版本号/锁文件、尚无单独 CI，本机英文 locale 468/3。
- i18n 仍 1876 条（静态 1489 + 模板 387；本次悬停提示复用既有“折叠/展开节点”资源，未新增；v0.5.0 实际 1867 条，旧 1833 已纠正）。
- 历史 CI：`da4607a` run 49898139558 attempt 1 三平台通过、`808abeb` run 49889660487 attempt 1、`8ff1bcc` run 49881307455、`ec33d2f` run 49875694075 attempt 2（attempt 1 macOS 因 runner 排队 15 分钟取消，基础设施；同提交 Release run 49874608103 成功）、`5b8a9c5` run 49870461025、`78fc9fb` run 49864295200 三平台通过；`593162b` 失败→`95cf252` 修复（当时 macOS 因 runner 排队取消）、`537f912` 失败→`4033b85` 修复、T05 run 49793894294 通过记录保留。

### 状态

- T57/T59/T60/T79/T80/T81 维持 `[x]`（原有限制不变；T81 仅 Windows 安装包范围；v0.5.1 再发布验收记录保留；v0.5.2 再发布/再验收待发布后更新）；T46 已 `[x]` 并补此修复；T73 可选离线拼写检查未实现；T05–T78 既有状态不变；v0.5.1/v0.5.0 历史发布记录保留。

## 2026-12-17 · 正式发布 v0.5.1（GitHub Release、资产/CI 验收与发布后记录）

> **本段为 v0.5.1 发布记录（历史）；当前正式发布为 v0.6.1，见顶部章节。** 顶部同时保留 v0.5.2 发布前准备记录（历史）。

### 发布结果

- GitHub Release [v0.5.1](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.1) 已正式发布（非草稿/非预发布），发布时间 **2026-12-16T20:31:51Z**（北京时间 2026-12-17 04:31:51）；v0.5.1 tag 指向 `da4607a`；v0.5.1 发布时 `main`/`origin/main` 为 `da4607a`（已推送）；本次发布后文档提交仅改文档，不改变 tag 发布代码 `da4607a`、版本或资产。`v0.5.0` 历史发布记录与资产表保留（tag `ec33d2f`，2026-12-16T18:43:58Z）。
- 发布工作流 **run 49896732520（attempt 1）一次成功**：Android、Windows、Linux、macOS 四构建 job 与 Publish GitHub Release 全部成功；Windows/Linux/macOS 便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验/上传均成功；**未发生首发失败或移 tag**。
- v0.5.1 tag `da4607a` 的 main CI：run **49898139558（attempt 1）三平台全部通过**（Ubuntu/macOS 466 passed、3 ignored，运行 469 项；Windows 467 passed、3 ignored，运行 470 项；Linux：fmt + Clippy + test；Windows/macOS：test）。
- 历史 CI：`808abeb` 的 run 49889660487（attempt 1）三平台通过（Ubuntu/macOS 466/3、Windows 467/3）；`8ff1bcc` 的 run 49881307455 三平台通过；`ec33d2f` 的 run 49875694075 attempt 2 三平台通过（attempt 1 的 macOS 因排队 15 分钟无 runner 被系统取消，基础设施；同提交 Release run 49874608103 成功）；`5b8a9c5` run 49870461025、`78fc9fb` run 49864295200 三平台通过；`593162b` 失败→`95cf252` 修复（当时 macOS 因 runner 排队取消）、`537f912` 失败→`4033b85` 修复、T05 run 49793894294 通过记录保留。
- 测试与资源：静态 `#[test]` 471 项（3 ignored）；Windows 本机/CI 467 passed、3 ignored（运行 470 项）；Linux Ubuntu 与 macOS CI 466 passed、3 ignored（运行 469 项；Ubuntu/macOS 运行 `print_unix::tests::t60_unix_真实命令执行器执行与缺失命令 ... ok`）；本地 fmt/Clippy（Rust 1.100）/英文 locale 通过。i18n 当前 1876 条（静态 1489 + 模板 387；T60 Unix +4 静态/+5 模板）；v0.5.0 实际 1867 条（1485+382）；旧文档 1833 为多行 `(` 元组漏数的行数口径，已纠正；旧 1833 仅作更正说明保留。

### v0.5.1 发布资产（实际下载核验）

字节数与 SHA-256 以 `SHA256SUMS` 为准；`generate_checksums.py --check` 与 GitHub API digest 一致；`SHA256SUMS` 为 500 B，SHA-256 `0c68057a5cdd511d8e6f8472b7c76feac902f4ff312ff098dc4e9378c6a4f457`。

| 资产 | 字节数 | SHA-256 |
| --- | ---: | --- |
| `freemind-rs-windows-x86_64.zip` | 4,980,801 | `61c204456acc299b755d6f36f810593f167ab5f40184066560f44e8be8ef030a` |
| `freemind-rs-0.5.1-windows-x86_64-setup.exe` | 6,150,521 | `f38438bcccd54f4ab802ff38b50ff0e493865faafb25de1d53451a1f8562d52c` |
| `freemind-rs-linux-x86_64.tar.gz` | 6,777,724 | `86c3116f54dfed7849bff46c37a0a154f6c8b3d25a0baa5c82b86de7b3d2323a` |
| `freemind-rs-macos-arm64.zip` | 4,889,702 | `24625bf34a58fc75969ea23f000645669cae69a3d2855d859ee438543d7b2e71` |
| `freemind-rs-0.5.1-android-debug.apk` | 20,943,547 | `ce9cc8c6b013bf1932c81a3047c3fc54cd3962ee567d220f8f58409aa90b5d8e` |
| `SHA256SUMS` | 500 | `0c68057a5cdd511d8e6f8472b7c76feac902f4ff312ff098dc4e9378c6a4f457` |

- 内容、签名与验证：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README（65,460 B）、LICENSE、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows exe 与安装包**未签名（NotSigned）**（SmartScreen 提示），macOS 便携包未签名；Android APK 仍 debug 签名且**未带 OFL 许可文件**；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL）；Verify Windows installer lifecycle 由 run 49896732520 通过；Linux/macOS 无安装器；T81 仅 Windows 安装包范围，**不是全平台安装包**。

### 版本、T60 与验收

- 版本升级（`3f2ce55`，包含在 v0.5.1 tag `da4607a` 中）：`Cargo.toml`、`android/rust/Cargo.toml` 为 `0.5.1`；`Cargo.lock` 中 `freemind-rs`、`android/rust/Cargo.lock` 中 `freemind-rs` / `freemind-rs-android` 均为 `0.5.1`；`android/app/build.gradle` 为 `versionCode 6` / `versionName "0.5.1"`。
- **T60 系统打印 `[x]`（带限制）**：Windows 切片（5b8a9c5 起）保留 winspool 枚举设备/默认、页码范围、取消（后台生成/写盘前；提交 OS 后无法取消）、无打印机/设备不存在/提交失败提示、虚拟打印=多页 PDF、ShellExecuteW `"printto"` 交默认 PDF 关联程序；Linux/macOS CUPS（808abeb，新 `src/print_unix.rs` 1182 行 + print.rs/app.rs/ui.rs/lib.rs/i18n_data.rs，无新依赖、未改 Cargo 版本）：`lpstat -a` 枚举队列、`lpstat -d` 默认、`lp -d <queue> -P <pages> -- <tmp.pdf>` 分页提交（PDF 已按用户范围筛选为 1..N；`-P` 限制输出页）；队列名保守白名单、逐项 argv 无 shell；lpstat/lp 缺失、启动失败、非零退出、信号终止、无队列/无默认、无设备/空页数等均有错误提示与 UI CUPS 诊断；临时 PDF 在提交返回后清理；取消仍只保证提交前（T70 契约；交给 lp/OS 后无法取消）；Android/非 Windows 非 Unix 仍仅打印到文件。
- T60 限制/未验证（保留）：真实物理打印机和真实 CUPS 命令未在本机/CI 实际执行（测试用假执行器；Linux CI 另有 Unix-only 真实 Command 执行器/缺失命令测试）；Windows ShellExecute `printto` 仍未实测；CUPS 同步 `lpstat` 可能阻塞 UI；队列名白名单拒绝非 ASCII/额外标点；CUPS 返回即认为文件已被接收故随后清理临时 PDF；提交 OS 后不可取消；T59 固定全图全部展开、跨页缝可能切开节点、每页 360px 缩略图连续重建、真实鼠标按钮未逐一点击手测（截图/离屏渲染验证）等限制保留；Windows 切片既有临时打印 PDF 留在 `%TEMP%\freemind-rs-print` 不自动清理的记录保留，CUPS 路径在提交返回后清理。
- 验收：**T79 发布验收、T80 打包验证、T81 安装和升级均保持 `[x]`**（T81 仅 Windows 安装包范围；v0.5.1 已重新发布并完成再发布验收：发布工作流 run 49896732520、v0.5.1 tag `da4607a` 的 main CI run 49898139558 attempt 1、资产大小/SHA-256 与 `SHA256SUMS`/digest 核验、Windows 便携包本地干净中文路径冒烟均通过；v0.5.0 历史资产与验收记录保留）；T57/T59 `[x]`（带限制）；T60 `[x]`（带限制）；T73 可选离线拼写检查未实现；T05–T78 既有状态不变。T79 限制保留：T05（`a59d91f`）FreeMind 1.0.1 原版互操作与 T27 此前原版重开验证、本次未重跑完整原版 GUI 重开、T69/T70 性能沿用此前实测（最终整合后未重跑基准）；不新增 Freeplane 验收声明。

## 2026-12-17 · 正式发布 v0.5.0（GitHub Release、资产/CI 验收与发布后记录）

> **本段为 v0.5.0 发布记录（历史；当前正式发布为 v0.6.1，见顶部章节）**。v0.5.1 历史发布记录见上文；T60 在 v0.5.0 发布时仅有 Windows 切片、当时为 `[~]`，Linux/macOS CUPS 后续于 808abeb 完成并在 v0.5.1 标记 `[x]`；旧文档 i18n 1833 已纠正为 v0.5.0 实际 1867。

### 发布结果

- GitHub Release [v0.5.0](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.0) 已正式发布（非草稿/非预发布），发布时间 **2026-12-16T18:43:58Z**（北京时间 2026-12-17 02:43）；v0.5.0 tag 指向 `ec33d2f`，v0.5.0 发布时 `main`/`origin/main` 为 `ec33d2f`（已推送；`dc0d041` 前次文档提交已在历史中）；本次发布后文档提交仅改文档，不改变 `ec33d2f` 发布代码、tag 或资产。
- 发布工作流 **run 49874608103 成功**：Android（修复后）、Windows、Linux、macOS 四构建 job 与 Publish GitHub Release 全部成功；三平台便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验与上传均成功。
- 首发 run 49873126951 仅 Android 因 `android/rust/Cargo.lock` 缺少 T57 新依赖（`--locked`）失败；Linux/Windows/macOS 构建与烟测通过但未创建 Release；修复 `ec33d2f` 同步 Android 锁文件（含 hanconv/pinyin/pdf-writer/ryu/subsetter 等），在未发布任何资产前将 v0.5.0 tag 从 `dc0d041` 移到 `ec33d2f` 重跑成功。
- 最终 main CI run 49875694075：attempt 2 三平台 Test 全部通过（Linux：fmt + Clippy + test；Windows/macOS：test）；attempt 1 的 macOS Test 曾因排队 15 分钟无 runner 被系统取消（基础设施，不是断言失败），重试（attempt 2）成功；同提交 Release run 49874608103 成功。已确认通过历史 CI：`5b8a9c5` run 49870461025、`78fc9fb` run 49864295200 三平台通过；`593162b` 失败→`95cf252` 修复（macOS 因 runner 排队取消）、`537f912` 失败→`4033b85` 修复、T05 run 49793894294 通过均保留。
- 本地 Rust 1.100 英文 locale：**461 passed / 3 ignored**（共 464 项）；i18n 1867 条。v0.4.0 历史发布记录保留。

### v0.5.0 发布资产（实际下载核验）

字节数与 SHA-256 以 `SHA256SUMS` 为准；`generate_checksums.py --check` 与 GitHub API digest 一致；`SHA256SUMS` 为 500 B，SHA-256 `acaf7daf108145b209cac04befc1970e28b4bd4417c904ff70b8b8787459dfb5`。

| 资产 | 字节数 | SHA-256 |
| --- | ---: | --- |
| `freemind-rs-windows-x86_64.zip` | 4,977,492 | `236978d0b03af1b896b81ae36ca560ea024f9f0cf991b086f6e18d64b5e7bc9d` |
| `freemind-rs-0.5.0-windows-x86_64-setup.exe` | 6,146,757 | `384eb940935ec53ae3ce84438f2ed1872872df7ca9c8aa733e344c2c3f9afeb0` |
| `freemind-rs-linux-x86_64.tar.gz` | 6,770,294 | `e11f5c9e9015f446927185500f0c5e91353bb1fcb3ded45a99f3d854d26e44c7` |
| `freemind-rs-macos-arm64.zip` | 4,878,097 | `0b80643f11d56d6993e8f3ee667b50e61856b58500cb525dda3d2faa2ebb19d7` |
| `freemind-rs-0.5.0-android-debug.apk` | 20,940,347 | `9f86547d14a1e4d49bada846920cdd9ac222dd773979c7602b05f7d8f4a07b07` |
| `SHA256SUMS` | 500 | `acaf7daf108145b209cac04befc1970e28b4bd4417c904ff70b8b8787459dfb5` |

- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README、LICENSE、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows exe 与安装包**未签名（NotSigned）**（SmartScreen 提示），macOS 便携包未签名；Android APK 仍 debug 签名且**未带 OFL 许可文件**。Linux/macOS 无安装器（T81 仅 Windows 可选按用户安装包范围，**不是全平台安装包**）。
- 验证：三平台便携包在 CI 干净中文路径 smoke 通过（`--help`/`--export html`）；Windows 便携包本地干净中文路径 smoke 通过；CI run 49874608103 的 Verify Windows installer lifecycle 通过（安装/可选 `.mm` 关联/升级保留数据/取消关联/卸载清理且用户数据保留）；本机 release 构建/便携包冒烟/安装包构建/校验和生成通过；本机一次完整安装生命周期因 SmartScreen 交互提示中断（已清理、无安装）；本机历史 pkg-dev 验证（`95cf252` 上 448/3、Clippy 1.100、release build、actionlint、本地 6 步安装生命周期）保留作历史证据。

### 验收与未完成项

- **T79 发布验收 `[x]`**：记录三平台 CI/Release 结果、T05（`a59d91f`）FreeMind 1.0.1 原版互操作与 T27 此前原版重开验证；本次未在 v0.5.0 上重新执行完整原版 GUI 重开（限制）。性能沿用 T69 此前实测数据（最终整合后未重跑基准），T70 实测 100k 120 步撤销约 8.2GiB→162MiB、异步保存 UI 提交约 133ms→36ms。已知限制与签名状态已记录；自动回归 461/3 通过。
- **T80 打包验证 `[x]`**：三平台便携包 CI 冒烟、Windows 本地中文路径冒烟、资产字节数/SHA-256 与 `SHA256SUMS`/GitHub digest 核验、包内容与许可证/签名状态检查完成。**T81 安装和升级 `[x]`（仅 Windows 安装包范围）**：CI 生命周期验证通过，含安装/可选 `.mm` 关联/升级保留数据/取消关联/卸载清理；Linux/macOS 仅便携包、无安装器；安装包与程序未签名；向导英文、任务说明中文。
- T57 矢量 PDF、T59 打印预览保持 `[x]`（带限制）；**T60 系统打印保持 `[~]` 未完整**（真实物理打印机未验证、非 Windows 仅打印到文件、提交 OS 后无法取消、临时打印 PDF 留在 `%TEMP%\freemind-rs-print`、真实鼠标未手测等）；T73 可选离线拼写检查未实现；T05–T78 既有状态不变。
- 最终 CI：`ec33d2f` 的 main CI run 49875694075：attempt 2 三平台 Test 全部通过（Linux：fmt + Clippy + test；Windows/macOS：test）；attempt 1 的 macOS Test 曾因排队 15 分钟无 runner 被系统取消（基础设施，不是断言失败），重试（attempt 2）成功；同提交 Release run 49874608103 成功；v0.4.0 历史记录与资产保留。

## 2026-12-17 · 版本 0.5.0 发布准备（发布前记录；正式发布见顶部章节）：T57 矢量 PDF、T59/T60 打印、T80/T81 打包安装与发布校验和、版本升级至 0.5.0

> **历史记录（发布前）**：本段为 v0.5.0 发布前准备记录；v0.5.0 已于 2026-12-17 正式发布，最终状态见顶部「正式发布 v0.5.0」章节。

> 当前 `main`/`origin/main` 为 `5b8a9c5`（已推送；T57、T59/T60、T80/T81 打包切片与 0.5.0 版本号均已合入）。版本号已升级为 `0.5.0`（`Cargo.toml`/`Cargo.lock`、`android/rust/Cargo.toml`/`Cargo.lock`；`android/app/build.gradle` 为 `versionCode 5` / `versionName 0.5.0`），但**尚未打 tag、尚未发布**；当前最新正式发布仍为 v0.4.0，v0.5.0 资产尚不可用，发布时再更新发布记录、资产表与校验和。历史 v0.4.0 发布记录保留。已获用户继续推进授权，发布另行记录。T57 已完成并带限制；T59 打印预览已完成并带限制；T60 系统打印仅部分完成（Windows 切片已合入；真实设备未测、非 Windows 系统打印未实现，保持 `[~]`）；T79 发布验收与 T80/T81 打包安装尚待发布后验证，未标为完成。此前批次 19 段落中的“当前 main/CI”均为该批完成时记录，不代表本批状态。

### 完成

- **版本升级至 0.5.0（待发布）**：`Cargo.toml`/`Cargo.lock`、`android/rust/Cargo.toml`/`Cargo.lock` 升级为 0.5.0；Android `versionCode 5` / `versionName 0.5.0`。尚未打 tag、未发布；v0.4.0 仍是最新正式发布，历史记录与资产说明保留。
- **T57 矢量 PDF（已勾选，带限制）**：基于 `95cf252` 修复后代码，单页矢量 PDF；边/连线、云框、节点形状、内置图标、箭头、徽标、折叠标记与备注附录为矢量路径；文字采用 Type0+CIDFontType2+Identity-H+ToUnicode，可选中/复制、放大清晰；富文本图片与自定义图标为位图 XObject。接入 T55/T56 范围/折叠/备注选项、主题、富文本/表格/图片/备注/箭头/图标；GUI 文件→导出「PDF 文档…」默认文件名「思维导图.pdf」，CLI `--export pdf`，命令表 `export.pdf`（无默认快捷键、只读可用），T70 异步导出；`filter hidden` 仍按完整文档导出；i18n 新增 9 条；新增 9 项测试（`export_pdf::tests::t57_*` 7 项、`app::tests::t57_*` 1 项、`commands::tests::t57_*` 1 项）。
  - 验证：Xpdf 4.05 / Poppler 23.13.0 / MuPDF(PyMuPDF) / pypdf(strict) 打开与中文提取通过；MuPDF 检查 6 份样例的文本/图片/绘制越出页面为 0；600dpi 中文/图形清晰；`pdffonts` 显示嵌入子集 + ToUnicode；页面单边上限 14400pt，超限整体等比缩小不裁切。
  - 限制：PDF 导出仍为单页、无导出内部分页（打印分页由 T59 打印预览提供，已合入 main）；无 PDF 链接注解或标题元数据；自定义图标为位图（受 T37 导入限制）；富文本 `font-family` 统一使用嵌入 Noto Sans SC，粗体/斜体为合成；生僻字/emoji 无允许回退字体时跳过且无 UI 缺字提示；不支持 CFF 轮廓系统回退；`--scale`/`--width`/`--height`/`--transparent` 对 PDF 无效。
- **T59 打印预览（已勾选，带限制；已合入 `5b8a9c5`）**：A4/A3、横竖、毫米边距、单页适配与多页拼接；同一 `PrintPlan` 驱动真实每页位图预览、多页 PDF 输出与页码校验；文件→打印预览 `Ctrl+P`、命令表、T70 异步、虚拟打印文件；默认“打印固定全图+全部展开”。
- **T60 系统打印（仅部分完成，保持 `[~]`，未完整；已合入 `5b8a9c5`）**：Windows 切片——winspool 枚举设备/默认、页码范围、取消（后台生成/写盘前；提交 OS 后无法取消）、无打印机/设备不存在/提交失败提示；虚拟打印=写多页 PDF 文件已验证；系统打印=ShellExecuteW `"printto"` 交默认 PDF 关联程序，未验证真实物理打印机（需系统 PDF 程序支持 printto；本机无物理打印机）；非 Windows 仅支持打印到文件。
  - 打印限制：固定全图全部展开、跨页缝可能切开节点、每页 360px 缩略图连续重建、临时打印 PDF 留在 `%TEMP%\freemind-rs-print` 不自动清理、真实鼠标按钮未逐一点击手测（截图/离屏渲染验证）；T60 真实设备未测、非 Windows 系统打印未实现、提交 OS 后不可取消。
  - 打印测试与资源：T59/T60 新增 13 项测试；i18n 新增 55 条（含 T57 后共 1867 条，英文覆盖）。
- **T80/T81 打包与安装（Windows 切片已交付，待发布验证；T80 保持 `[~]`、T81 保持 `[?]`，未标完成）**：`a6e3977` 在 `release.yml` 保留原 `v*` tag / `workflow_dispatch` 与四类资产（Windows/Linux/macOS 便携包、Android debug APK），新增 Windows 可选按用户安装包 `freemind-rs-<版本>-windows-x86_64-setup.exe`、三平台便携包干净中文路径冒烟（`--help`/`--export html`）、Windows 安装生命周期验证、`SHA256SUMS` 生成/`--check`/`sha256sum -c` 后随资源上传；三平台便携包与 Windows 安装包新增 `licenses/OFL-NotoSansSC.txt`；脚本与说明在 `packaging/`（新增 `packaging/README.md`）。
  - 安装器（Inno Setup 6.3+；脚本自动校验下载 6.7.3 或复用已装版本）：安装到 `%LOCALAPPDATA%\Programs\freemind-rs`，仅 HKCU，无管理员权限；桌面快捷方式与 `.mm` 关联默认不勾选；勾选关联时仅在系统无默认 `.mm` 程序时设默认，否则只加“打开方式”，不覆盖既有默认；升级保留 AppId/目录/用户偏好与地图；卸载只移除程序文件/自身快捷方式与关联登记，不删 `%APPDATA%\freemind-rs` 或用户地图；向导英文、任务说明中文。
  - 本地验证：pkg-dev 在 `95cf252` 上 `cargo test` 448 passed / 3 ignored、Clippy 1.100、release build、actionlint 通过；便携包冒烟通过；安装/关联/升级到测试版本 99.0.0/取消关联/卸载 6 步全过且模拟用户偏好与地图哈希不变；校验和生成/检查通过；宿主状态已清理。**实际 GitHub Release 工作流尚未运行**，需 v0.5.0 发布后验证。
  - 限制：Linux/macOS 安装包未做；Windows exe/安装包未签名（SmartScreen 提示）、Android 仍为 debug 签名；APK 未带 OFL 许可文件；T80/T81 发布后还需实际资产/干净环境/安装升级核验；T79 发布验收未完成。

### 依赖与字体许可

- T57 新增纯 Rust 依赖：`pdf-writer 0.16.0`、`ttf-parser 0.25.1`、`subsetter 0.2.6`（关闭 `variable-fonts`，仅 TrueType `glyf` 路径），传递依赖 `ryu 1.0.23`；均为 MIT OR Apache-2.0，无新增系统库；release 二进制约增加 1.64MB。T59/T60 未新增 Cargo 依赖。
- 随包字体：`assets/fonts/NotoSansSC-Regular-gb2312.ttf.gz`（Noto Sans SC Regular，GB2312 全部汉字 + Latin 常用区，gzip 压缩 TTF，1,512,149 字节；SIL OFL 1.1，`assets/fonts/OFL-NotoSansSC.txt` 随包）；运行时按用字二次子集化嵌入；系统回退仅允许 `fsType` 许可嵌入的 TrueType(glyf) 字体。
- 三平台便携包与 Windows 安装包在 v0.5.0 发布时附 `licenses/OFL-NotoSansSC.txt`；Android APK 内未改（仍缺该许可文件，限制）。

### 验证与 CI

- 本地：`cargo test --locked` **461 passed、3 ignored**（共 464 项；ignored 为 `t69_大纲面板帧耗时基准`、`t69_增量布局性能基准`、`t69_文字测量缓存性能基准`，不计入通过）；Rust 1.100 英文 locale 本地 461 passed / 3 ignored；fmt/clippy/diff check 通过。测试数：168 基线 + 批次 18 的 40（208）+ 后续新增 256（含 T70 的 25、T57 的 9、T59/T60 的 13；其中 3 项 ignored）= 464；i18n 共 1867 条（T57 +9、T59/T60 +55）。
- CI 历史：T05 `a59d91f` 的 run 49793894294 三平台通过；`537f912` 的 run 49850174225 三平台 Test job 曾失败（英文 locale 下部分中文断言 + Linux Clippy 新 lint），`4033b85` 修复；T57 期间 `593162b` 的 run 49856942144 因「字体许可_子集嵌入与缺字回退」跨平台假设失败（Linux 无系统回退字体、Windows 未用字体 Ref(0)），`95cf252` 修复后 Ubuntu/Windows 通过、macOS 因排队 15 分钟无 runner 被取消（基础设施，不是断言失败）；`78fc9fb` 的 run 49864295200 三平台全部通过；`5b8a9c5` 的 run **49870461025** 三平台全部通过（Linux：fmt + Clippy + test；Windows/macOS：test）。
- 待发布与未完成：尚未打 v0.5.0 tag/发布，v0.5.0 资产与校验和文件尚不可用；T79 发布验收、T80/T81 实际 GitHub Release 工作流/安装升级/干净环境核验未完成；T60 仅部分完成（真实物理打印机未验证、非 Windows 只支持打印到文件、提交 OS 后无法取消）；T73 可选离线拼写检查未实现。

## 2026-12-17 · 批次 19（功能整合）：T40/T41/T23、T26–T42、T46–T49、T61/T62、T69、T70、T71–T73

> 本批在 `4d54a6f` 之后合入，当前 `main`/`origin/main` 为 `4033b85`（已推送）；已发布的 v0.4.0 不包含 T05 及本批，尚无新版本发布。T57 矢量 PDF、T59/T60 打印（依赖 T57）、T79/T80/T81 发布验收未完成；T73 可选离线拼写检查未实现；T43–T45、T50/T51、T63–T67、T74–T77 等未做项保持原状态。远端 CI：T05（`a59d91f`）run 49793894294 三平台通过；`537f912` 的 run 49850174225 三平台 Test job 曾失败（Windows 日志 427 passed / 12 failed / 3 ignored；英文系统语言 locale 下部分断言中文状态文案失败，另有 Linux Clippy 新 lint），已在 `4033b85` 修复（测试默认语言固定为简体中文并适配 Rust 1.100 Clippy，本地中英文 locale 均 439 passed/3 ignored）；`4033b85` 的 CI run 49852573142 三平台通过（Linux：fmt + Clippy + test；Windows/macOS：test）。已获用户继续推进授权，发布另行记录。

### 完成

- **T40 自定义属性（已勾选）**：节点 `<attribute NAME VALUE>` 编辑器支持增删改、上下调整顺序、同名覆盖或允许重名追加（`AttributeDuplicatePolicy`）、批量赋值到当前选区（一次撤销，只作用选中节点）；旧文件的重复属性键原样保留，撤销与保存重开一致；只读守卫。
- **T41 时间记录（已勾选）**：节点 `CREATED` / `MODIFIED` 原值读写与显示；解析为 UTC 毫秒（明显小于毫秒量级的旧正数按秒换算，非法/空值忽略）；编辑只更新受影响节点，浏览、搜索、导出与另存迁移不改时间，导入旧时间戳不覆盖；只读不写；`model`/`mm`/`app` 有 `t41_*` 测试。
- **T23 条件过滤（已勾选）**：条件为图标（指定/任意）、颜色（文字/背景/任一，忽略大小写与首尾空白）、创建/修改时间（N 天内/早于 N 天）、自定义属性（键存在或键值完全相等），支持 AND/OR；预设以单行 JSON 存偏好（删除/加载/覆盖）；应用后仅显示匹配项及祖先，清除后恢复；过滤只改视图，不写文档/撤销栈，批量操作只作用明确选中节点，导出包含被过滤隐藏节点；切换标签页/新建/打开/导入替换会清理瞬态；测试 `t23_*`（含与 T32/T36/T46/T47 联动）。
- **T27 富文本标题（已勾选）**：解析/绘制/编辑局部字体族（等宽/宋体/楷体/雅黑等）、颜色、粗斜体、下划线、删除线、链接、嵌套有序/无序列表与表格；工具栏增加局部字体、链接、有序/无序列表；保存保留表格、未知 HTML 片段与 `<head>`/`<body>` 外框，不因无已知样式静默降级；样例 `t27-richtext.mm` 已由 FreeMind 1.0.1 重开核对。限制：非完整所见即所得，复杂表格编辑不完整。
- **T28 常驻备注面板（已勾选）**：底部可收起富文本备注面板，保留原备注弹窗；草稿按节点 ID 绑定，切换选区/标签页不串写；取消/收起恢复已保存备注；保存只更新 `note`/`note_html`、不触碰标题 `rich_html`/`LINK`；简单表格实时预览，复杂表格只读；只读/过滤/专注/独占大纲守卫；`show_notes_panel` 偏好持久化。限制：复杂表格只读、非完整所见即所得；仍不能替代完整富文本编辑器。
- **T29–T31 媒体与附件（已勾选）**：T29 本地选图、拖入、粘贴截图（文字剪贴板优先）；未命名图片内存暂存，保存时写入 `images/` 相对路径，同名自动加序号；T30 宽高属性按原图比例、缩略图分档缓存、放大查看、缺图占位与重新定位，SVG/PNG/JPEG 导出与重开尺寸一致；T31 `图片与附件` 列表、另存迁移相对/外部资源并改写引用（不删外部原件）、未引用 `images/` 清理先预览再移入备份目录、Stored/Deflate ZIP 打包与安全解包（拒绝路径越界与覆盖）。`media.rs`/`app.rs`/`export.rs`/`rich.rs` 集成；限制：远程 `http(s)` 图片仍不下载；ZIP 只是资源打包/解包，不改变 `.mm` 工作格式。
- **T32 节点外观（已勾选）、T35 连线与云框（已勾选）、T36 内置图标映射（已勾选）**：T32 字体族/字号/粗斜体、文字/背景/边框颜色（HEX/RGB）、气泡/叉形、边框与线宽、折行/最大宽度、内边距、一键重置，画布与 SVG/PNG/JPEG 对齐，重开复现支持项，未知属性保留；T35 连线形状、虚线/点线、线宽，云框填色/形状，未知样式保留，导出与界面一致；T36 覆盖 FreeMind 1.0.1 全部 75 个内置图标标识并保留 19 个本地扩展（共 94，8 组），支持检索/排序/移除，未知名称与顺序保留。只读模式阻止样式/图标/连线/云框写入。
- **T37 自定义图标（已勾选）**：导入 PNG/JPEG/GIF/WebP/BMP 位图图标（≤2MB、≤1024×1024），存入地图 `icons/`，支持暂存、缺失回退通用图形、随 T31 资源迁移与打包；不阻塞打开/保存。限制：不支持 SVG/ICO；未清理未引用自定义图标。
- **T33 格式刷（已勾选）、T34 导图主题与内容模板（已勾选）**：T33 复制节点外观、套用到选区、按层级套用、批量清除，一步撤销且不改文字/链接/备注，只读禁用；无持久化格式规则集。T34 界面深浅与导图主题分离；主题经典/商务/彩色/打印/自定义；自定义仅画布背景、根节点填充、主色三色（其余分支色由主色派生）；导图主题进入画布与 SVG/PNG/JPEG，离线 HTML 导出不跟随；模板会议/项目/学习/SWOT 每次新建副本、不改模板，模板正文中文回退可读。
- **T38 链接导航（已勾选）、T39 箭头编辑（已勾选）、T42 克隆节点（已勾选）**：T38 主 `LINK` 外新增 `<freemind-rs-links>` 多链接扩展、链接管理窗口、图内/跨图 `#ID`、相对文件/目录、外部资源确认、缺失提示、跨标签页前进/后退历史；限制：FreeMind 1.0.1 重存后附加链接丢失，仅主 `LINK` 保留，外部打开未自动化验证。T39 起止箭头方向/颜色/形状（CUBIC_CURVE/LINE/FLOW 等）/起止倾斜控制点编辑回读，保留 `DESTINATION` 与未知扩展属性（含 T05 箭头 ID），折叠后恢复，失效目标交 T04，画布与 SVG/PNG/JPEG 导出一致；限制：无画布拖拽手柄、部分 `SHAPE` 可能被 FreeMind 忽略。T42 克隆与普通复制分开，双向同步子树并重映射内部链接/箭头/额外链接，解除后独立，禁止嵌套/重叠，冲突/丢失/成环/镜像校验失败时解除并保留各成员原数据；限制：关系仅运行期保存、不写 `.mm`，重开独立，不同步折叠/位置/成员时间戳。
- **T46 层级折叠 / T47 专注与只读 / T48 大纲录入 / T49 大纲批量（已勾选）**：T46 展开至 1–4 层、递归展开当前分支、折叠其他、仅显示当前路径、恢复原状态，隐藏节点不丢；T47 临时根、面包屑、上级/全图、Home、F11 全屏、只读（禁止修改/撤销重做/保存，保留导航、选择、复制、搜索、导出，偏好持久化）；T48/T49 独占大纲、行内改名、Enter 新增、Tab/Shift+Tab 降升、多行粘贴、拖动排序、批量备注，与画布选择/折叠/撤销栈同步，退出后画布 Tab 正常。
- **T61 命令表与快捷键（已勾选）、T62 首选项与命令面板（已勾选）**：统一命令表（60+ 命令）供菜单/快捷键/帮助(F1)/命令面板共用，默认 FreeMind 兼容方案；首选项 Ctrl+, 可逐命令改绑单一组合（覆盖全部默认别名），冲突组合不执行并提示，可重置；全局/画布上下文分离；首选项配置节点/界面字号、折行宽度、备份间隔、历史版本、视图/主题/语言，草稿只在应用后写回，坏配置逐项回退并诊断；命令面板 Ctrl+Shift+P 搜索/执行并显示禁用原因。限制：细粒度样式/图标/链接/模板内容操作仍走面板/窗口，未逐一建立 CommandId/快捷键；macOS 物理修饰键未实机手测。
- **T71 中文交互（已勾选）、T72 中文检索（已勾选）、T73 多语言（已勾选）**：T71 IME 候选确认不误提交/取消、编辑焦点释放、中文标点避头尾、中英混排与 emoji 字素簇、中文字体首选/回退链、中文路径/GBK 打开与 UTF-8 保存，125/150/200% 缩放输入/命中测试；T72 全拼/首字母（默认开启）、可选简繁归一化（默认关闭）、自然排序（默认关闭），`xmgl` 可找到“项目管理”，不修改原文，兼容 T22/T23/标签页；T73 系统语言检测（环境变量优先，Windows 回退系统语言；中文→简中、其它→英文、无信息→简中）、偏好持久化、1769 条英文资源覆盖主要 UI/错误（含 T70 异步/基准提示），英文缺失回退中文可读，切换语言不改文档/备注/搜索/撤销栈/缓存/快捷键。限制：低层解析/导出错误、内置图标具体名称、模板正文、离线 HTML 内嵌 UI 等仍中文回退；可选离线拼写检查未实现；真实 IME/鼠标未逐项手测。
- **T69 渲染优化（已勾选）**：在批次 17 的视口裁剪（子树包围盒、树边端点/包围盒裁剪与批量提交、布局容器预分配、缩略图 2px 网格去重）基础上，完成增量布局（节点测量 128 位指纹、复用测量结果/工作区和输出容器）、跨帧文字测量缓存（按文本/字体族/字号/折行宽度/字体版本）、缩略图跨帧形状缓存、大纲面板与独占大纲虚拟化；缓存按文档/上下文隔离，过滤、投影、主题、图标、克隆、媒体、字体版本等变化及时失效；增量布局与旧全量逐位一致，导出与命中不变；`t69_*` 覆盖正确性与联调。限制：未实现仅脏子树重排；3 项 `#[ignore]` 性能基准在最新整合后未重跑（沿用分支此前同机数据）。
- **T26 分屏与跨图拖放（已勾选）**：左右窗格各显示一个标签页文档，点击窗格或 F6 切换焦点，焦点窗格决定菜单/快捷键/搜索/撤销/保存/关闭/导出；标签栏切换焦点窗格文档、标签页右键可显示于另一窗格/关闭分屏；固定/拖动跟随 uid、关闭标签页维护窗格互异；分屏状态随会话保存/还原（含另一窗格文档与焦点侧）；跨图拖放默认复制整棵子树（源图不变、目标一次撤销，支持常规落点/多选顶层组/根级落点、源根拒绝，新运行期 ID、清文件内 ID/箭头），图片与自定义图标复制到目标 `images/`/`icons/`（唯一名、不覆盖、失败整体回滚），不迁移节点 LINK 相对附件。限制：固定 50/50（6px 缝，无拖动分隔条、无每窗格独立标签栏）；跨图只复制不移动；分屏会话不保存未命名页内容/选区/撤销栈（沿用 T25）；仅 Windows 桌面验证。
- **T70 内存与异步（已勾选）**：`async_task.rs` 用 `std::thread` + `mpsc` 实现后台打开/保存/导出/分支另存（无新增依赖）；任务携带发起标签页 uid 与 `map_rev`，完成时校验标签页仍存在、版本未变、未取消，否则丢弃，绝不写回新/已关闭文档；关闭标签页取消任务、切页/编辑/重开/换焦点后旧结果丢弃；异步保存保留 T12 冲突、T14 历史、T22 搜索折叠、T29–T31 媒体、T37 自定义图标语义，资源迁移/缺失图标等路径回退同步 `write_file`；`undo.rs` 以结构共享增量快照替代整图克隆（记录/64 项子节点块/引用计数，最多 120 步，保留 map 级状态、克隆组、T22 折叠覆盖/过滤隐藏约定）；`--perf-t70 undo old|new <wide|deep> <节点数>` 与 `ops` 基准；100k 宽/深树 120 步撤销工作集约 8.2GiB→约 162MiB（旧模式在 110/120 步预算停止），异步保存 UI 提交阻塞约 133ms→约 36ms（Windows 实测）；新增 25 项测试（app 17，含分屏 4 与 i18n 整合 1；undo 5；async_task 3），T70 状态/错误走多语言资源。限制：保存副本/未命名首次保存/资源迁移/缺失图标/风险冲突确认等保存路径仍同步；两处 UI 整图克隆（100k 约 36ms）、撤销 pop 约 63–67ms；取消为协作式并存在极小写序竞争；性能仅 Windows 实测，Linux/macOS 未测。

### 验证与依赖

- 本地：`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`（**439 passed、3 ignored**；共 442 项；ignored 为 `t69_大纲面板帧耗时基准`、`t69_增量布局性能基准`、`t69_文字测量缓存性能基准`，不计入通过）、`git diff --check` 通过；`4033b85` 固定测试默认语言与适配 Rust 1.100 Clippy 后，本地中英文 locale 均 439 passed、3 ignored。测试数：168 基线 + 批次 18 的 40（208）+ 后续新增 234（含 T70 的 25）= 442。
- 依赖（无额外新增系统库）：`flate2 1.1.11`（MIT OR Apache-2.0；纯 Rust miniz_oxide 后端，T31 ZIP；此前经 png 传递引入）、`pinyin 0.11.0`（MIT，T72，仅 plain 特性）、`hanconv 0.6.0`（MIT，T72，关闭默认特性）、`arboard 3.7.0`（MIT OR Apache-2.0，T29 剪贴板截图，仅非 Android 桌面，此前经 egui-winit 引入）。
- 远端 CI：T05 提交 `a59d91f` run 49793894294 三平台通过；`537f912` 的 run 49850174225 三平台 Test job 曾失败（英文 locale 下部分中文断言失败，另 Linux Clippy 新 lint），已在 `4033b85` 修复（测试默认简体中文 + Rust 1.100 Clippy）；`4033b85` 的 CI run 49852573142 三平台通过（Linux：fmt + Clippy + test；Windows/macOS：test）；T05 之后的本地功能仅 Windows 桌面验证。
- 未完成：T57 矢量 PDF（无内置中文字体、无 PDF/字体子集依赖，需后续决策）、T59/T60 打印（依赖 T57）、T79/T80/T81 发布验收、T73 可选离线拼写检查；T70 已完成；T43–T45、T50/T51、T63–T67、T74–T77 等保持原状态。

> 本批在独立 worktree 完成，经 lead 集成到本地 `main`（`4d54a6f`，最新 HEAD）。本地 `main` 相对 `origin/main`（`a59d91f`，T05）领先 7 个提交（`7141f9f`、`8cb017c`、`ae31351`、`710e58a`、`6036b3e`、`ce84ecd`、`4d54a6f`），**未推送、未发布新版**；已发布的 v0.4.0 不包含 T05 与本批。T05（`a59d91f`）已推送，GitHub Actions [CI run 49793894294](https://github.com/jjoji9600-lang/freemind-rs/actions/runs/49793894294) 的 ubuntu-latest / windows-latest / macos-latest 三个测试 job 均通过（`gh run view` 核对：conclusion=success，headSha=`a59d91f…`）；原版验证见下一条与 [T05_REAL_FREEMIND.md](T05_REAL_FREEMIND.md)。

### 完成

- **T24 文档状态隔离（已勾选）与 T25 标签页与会话（已勾选）**：
  - `Document` 按标签页独立持有地图、布局、布局/地图版本、行内编辑、视图缩放平移、选区（主选/多选/锚点）、撤销/重做栈、文件路径与脏标记、备注/富文本编辑器、待确认保存、磁盘指纹、跨实例锁、冲突、保留孩子删除、合并、历史窗口、搜索、草稿/历史时间戳与节点缓存；活动标签页仍保存在应用扁平字段中，切换时由 `stow_active_doc` / `load_active_doc` 整体移入/移出，互不串用。
  - `Tabs` / `TabEntry` / `ClosedTab`：稳定 uid、固定标记、文档快照、最近关闭栈与待确认关闭目标；固定标签页始终排在普通标签页之前。
  - 标签页栏（工具栏下方）：显示文件名或“未命名”、📌 固定标记、`*` 未保存标记；点击切换、拖动排序、右键固定/取消固定/关闭、× 关闭、＋ 新建、↺ 恢复最近关闭；固定标签页不能直接关闭，需先取消固定，且只能在固定组内排序。
  - 快捷键与菜单：`Ctrl+Tab` / `Ctrl+Shift+Tab` 循环切换，`Ctrl+W` 关闭当前标签页，`Ctrl+Shift+T` 恢复最近关闭的标签页；文件菜单提供「关闭标签页」「恢复关闭的标签页」「固定/取消固定当前标签页」。
  - 关闭未保存标签：弹出「关闭标签页」确认，可选「保存并关闭 / 不保存并关闭 / 取消」；「不保存并关闭」先尽力备份未保存内容，关闭后可通过恢复最近关闭重新打开（已保存文件从磁盘重读，未保存由快照恢复）。
  - 退出：`close_after_save` 逐个保存所有未保存标签页，任一失败（不可写、另存取消、待确认保存等）都会中止退出并保留窗口与脏状态；`discard_and_close` 只保存会话、不写文档。
  - 会话：`session.json`（用户配置目录，测试用 `session_path_override`；截图/无头验证不改真实会话）内容为版本 1 JSON：`active` 与 `tabs[{path, pinned, zoom, pan}]`；视图/标签布局签名变化且指针空闲时原子写入。启动 `restore_session` 还原顺序、固定分组、活动标签页与各页缩放/平移；缺失或损坏的文件跳过并在状态栏提示；未命名/未保存标签按原位置还原为空白页。
  - 再次打开已打开的文件会切换到已有标签页，不重复加载；最近打开（最多 10）与收藏夹（最多 20）分开保存与关联；帮助窗口补充标签页/会话说明。
  - 测试：`app::tests::t24_*`（2 项）与 `t25_*`（8 项）共 10 项：状态隔离、切换前提交行内编辑、Ctrl+Tab/Ctrl+W/Ctrl+Shift+T、关闭未保存标签取消/保存/丢弃并恢复、固定与拖动排序、会话保存还原、跳过缺失/损坏文件、多未保存标签退出、重复打开复用、收藏与最近文件分开。截图证据在工作树外 `D:\tmp\fm-wt\tabs\target\t25-tabs-shot.png`（仅 Windows，不入库）。
  - 限制：真实鼠标/触屏未逐按钮手测；仅 Windows 截图；会话不还原选区、撤销栈与搜索；未命名/未保存标签重启为空页（靠草稿恢复）；仅活动标签自动草稿与定时历史；文本输入或模态弹窗期间屏蔽标签页快捷键；Android 真机标签栏与安全区未验证；固定标签不能直接关闭；会话在空闲时落盘，崩溃可能丢失最后的视图变化。
- **T52 文本与目录导入（已勾选）**：
  - `import.rs` 新增 `from_txt` / `from_txt_bytes`：按行首缩进建立层级（空格 1 列、Tab 对齐到 4 列；空行忽略；行内容 trim 后作节点文字；仅 1 个顶层节点时作根，多个顶层节点用 `fallback_title` 兜底；深度上限 1024；空文本报错；不解析/不剥离 Markdown 标记）。
  - 新增 `from_html` / `from_html_bytes`：支持嵌套 `ul/ol/li`、`h1`–`h6` 标题层级与 `p` 段落，行内标签取文字（空白折叠）、`<br>` 转换行、`<a href>` 映射节点链接、`<title>` 作为多顶层兜底；跳过 `script/style/svg`；无结构报错；不映射富文本样式、图片与表格；不保证复杂 HTML。
  - 新增 `preview_directory`：只读扫描（不修改源目录）；`DirImportOptions { max_depth（默认 8，上限 64，0=只保留根目录）, include_files（默认 true）, max_nodes（默认 20000，硬上限 200000） }`；不跟随符号链接/重解析点，用规范化祖先路径跳过循环目录；目录先于文件、按名称不区分大小写排序；不可读项与截断分别记录在 `skipped`/`truncated`。
  - 编码：新增 `decode_text_import`（UTF-8 含 BOM 优先，无 BOM 回退 GB18030，UTF-16 BOM/非法字节报错）与 `decode_text_lossy`（用户确认后按 UTF-8/GB18030 有损替换 U+FFFD）。
  - 界面（T52 接线）：文件 → 导入新增「TXT 缩进大纲 (.txt)…」「结构化 HTML (.html)…」「目录树（预览后导入）…」。编码失败弹窗可取消，或按 UTF-8/GB18030 有损强制导入；取消/失败不改当前图与撤销栈。目录预览窗口显示只读提示、最大深度滑杆（0–16 层）、包含文件、目录/文件/节点统计、跳过与截断说明、前 500 行预览、刷新和「导入并替换当前导图 / 取消」；确认前当前图不变、源目录只读。
  - 测试：`import::tests` 7 项 + `app::tests` 2 项，共 9 项：TXT 缩进与多顶层兜底、编码识别与有损解码、HTML 嵌套列表/链接/实体、标题层级/段落/空内容、目录预览排序/深度/截断、跳过循环与符号链接、真实文件系统只读、编码失败取消不改图、预览确认才导入/取消不改图。
  - 限制：GUI 真实鼠标未手测；TXT 不剥离 Markdown 符号；HTML 仅支持已列结构；不支持 UTF-16 等编码；目录不跟随 symlink/reparse，循环检测依赖规范化祖先路径。
- **T54 XMind 只读导入（已勾选，不承诺完整兼容）**：
  - `import.rs` 新增 `xmind_list_sheets` / `from_xmind_sheet`、`XmindSheetInfo`、`XmindImport`、`XmindImportReport`、`XmindFormat`。
  - 支持格式：XMind 8 / XMind 2013 等旧格式 ZIP 内 `content.xml`（xmap-content 2.0）；XMind Zen / XMind 2020–2024 的 `content.json`（画布数组，也容忍 `{"sheets":[...]}` 包装）；同时存在两者时优先 `content.json` 并在 `warnings` 中说明。
  - 字段映射：`sheet` / `rootTopic` / `title`、`children type="attached"` / `children.attached` 层级、`href`（外部链接映射为节点链接；`xmind:#` 内部主题链接不映射并计入报告）、`notes/plain` / `notes.plain.content`（缺 plain 时取 `realHTML`/`html` 的纯文字）；根标题为空依次回退 `fallback_title`、画布标题、“未命名主题”；备注只写 `node.note`，不写 `note_html`/`rich_html`/`file_id`，运行期 `Node.id` 先序重编号。
  - ZIP/DEFLATE：自实现 ZIP（stored 0 / deflate 8）与 raw DEFLATE 解压，**无新增依赖**；不支持加密、ZIP64、分卷与其他压缩方法；解压输出上限 64 MiB、ZIP 条目上限 4096、CRC32/长度校验；只读取 `content.json` 或 `content.xml` 一个条目，不读取/不写回 `resources` 等条目；API 只接收字节切片，原文件只读。
  - 多画布与报告：列出每个画布的标题、可导入主题数与格式；选择画布后生成预览与 `XmindImportReport`（格式、画布标题/总数、节点数、`unsupported` 逐项计数、`warnings`）；未映射项（主题样式/布局、浮动主题、概要、标注、标签、标记、图片、附件、任务、评论、公式、富文本、边界、关系线、内部链接、内嵌资源等）逐项计入报告；即使无已知未支持项也明确“不保证与 XMind 完全兼容”。
  - 界面（lead 接线）：文件 → 导入「XMind 文件 (.xmind)…」→「导入 XMind（选择画布）」→「XMind 导入预览与报告」→「确认导入并替换当前导图 / 返回选择画布 / 取消」；确认前当前导图不变，取消不改图。
  - 测试：`import::tests` 4 项（Deflate 固定动态/存储块解压、XMind JSON 多画布/报告/字段、XMind XML 字段与报告、ZIP 容器错误与边界）+ `app::tests` 1 项（多画布预览/报告/确认与取消不改图），共 5 项。
  - 限制：**不承诺全兼容**；不映射主题样式/标签/标记/图片/任务/概要/边界/关系/内部链接等（逐项计入报告）；备注按纯文本；外部真实 XMind 8 / 2020 / 2024 导出样本未验证（测试使用 Python 生成夹具）；ZIP/DEFLATE 未 fuzz；JSON 主题嵌套受 serde_json 递归限制；UI 真实鼠标未手测。
- **T55 统一导出范围（已勾选）与 T56 高清位图（已勾选）**：
  - 导出模型：`export.rs` 新增 `ExportScope::{Whole, Branch(NodeId)}`、`ExportFold::{Preserve, Current, Expanded}`、`ExportOptions { scope, fold, include_notes, notes_appendix }`、`derive_export_map`（始终生成副本，不改原图）。`Preserve` 保持文档折叠原样（旧 CLI/`export_headless` 语义：SVG/位图按折叠隐藏后代并显示折叠标记，OPML/Markdown 列出全部节点，HTML 保留全部节点与初始折叠）；`Current` 保留折叠节点但裁剪其隐藏后代并清除折叠标记；`Expanded` 全部展开并清除折叠标记。`include_notes=false` 清空节点备注（含富文本备注原文）；`notes_appendix` 仅对 SVG/位图生效且需同时包含备注。
  - 分支与插入：`branch_map`/`branch_to_mm` 生成独立分支地图/文本（保留全部后代、备注与分支内部箭头；移除指向分支外的箭头；清除分支根的 `POSITION`；非根分支重建新图时不复制整图级未知 XML/属性）；App 新增「分支另存为 .mm…」（不修改当前文档）与「插入导图（.mm）…」（外部 `.mm` 作为子树插入当前主选节点下，无选区时插入根节点下，重新分配运行期 ID、清除 `file_id` 与箭头链接，内部箭头不重映射，源文件只读，可一步撤销，失败不改图/不留撤销）。
  - 导出设置窗口与界面：文件 → 导出菜单现为「PNG 图片…」「JPEG 图片…」「SVG 矢量图…」「OPML 大纲…」「Markdown 文档…」「离线 HTML 网页…」，分隔线后为「分支另存为 .mm…」「插入导图（.mm）…」。导出前先打开「导出设置」窗口：范围（全图 / 选中分支，选中分支按当前主选解析）、折叠处理（全部展开[默认] / 保持当前折叠）、包含备注（大纲备注、备注徽标与备注附录，默认开启；SVG/位图默认追加备注附录）、位图尺寸（按倍率[默认 2×，0.1–16] / 按宽度 / 按高度）、PNG 透明背景；确认后才选择保存路径并原子写入。导出只读取当前活动文档，不修改地图、撤销栈、选区、脏标记与路径；切换/关闭标签页、新建/打开/导入替换会收起并重置导出设置；多标签页只作用活动文档。
  - T56 离屏位图：`BitmapFormat::{Png, Jpeg}`、`BitmapSize::{Scale(f32), Width(u32), Height(u32)}`（默认 `Scale(2.0)`）、`BitmapOptions { size, transparent }`、`render_export_bitmap` / `encode_bitmap` / `export_bitmap_bytes`；在固定离屏 egui 上下文按目标倍率测量布局并绘制，输出与窗口大小、当前视图缩放/平移无关。PNG 支持透明背景（默认不透明，白底），JPEG 不支持 alpha、按白色合成（质量 90）；单边上限 16384 px、总像素上限 3200 万、倍率上限 16，超限返回含数值的错误（提示当前内容比例下可行的像素尺寸与倍率上限）；按宽/高模式迭代收敛到目标像素。旧画布截图 PNG 字段（`pending_png` 等）保留，但常规导出不再触发该路径（T56 新增标记 `BITMAP_MAX_SIDE`/`BITMAP_MAX_PIXELS`/`BITMAP_MAX_SCALE`）。
  - CLI：`--export <svg|opml|md|html|png|jpeg> <输入.mm> <输出> [选项]`（`export_map_to_file` 同时接受 `jpg`、`markdown` 别名）；新增 `--branch <标识>`（从 1 开始的先序序号 / 文件内 ID / 唯一节点标题，`resolve_branch_spec` 解析）、`--current-fold`、`--expanded`、`--no-notes`、`--notes-appendix`、`--scale <倍率>`、`--width <像素>`、`--height <像素>`、`--transparent`。旧三参数 `--export svg|opml|md|html` 与 `export_headless` 默认使用 `ExportOptions::legacy()`（全图、保持折叠原样、含备注、SVG 不追加备注附录），输出与旧版语义一致；`--notes-appendix` 默认关闭，需显式开启；未知选项或缺失取值返回退出码 2。
  - 测试（16 项）：export 7 项（`t55_全图分支折叠与备注选项`、`t55_分支另存mm与内部链接清理`、`t55_svg备注附录与折叠选项`、`t55_旧版导出默认语义保持不变`、`t56_离屏png尺寸内容与透明背景`、`t56_png_jpeg编码`、`t56_指定像素倍率与超限可行尺寸`）；app 7 项（`t55_分支另存不改当前文档`、`t55_插入导图只改目标图且可一步撤销`、`t55_导出设置字节覆盖格式与选项`、`t55_导出设置窗口渲染冒烟`、`t56_位图导出与窗口大小无关`、`t55_多标签页导出使用活动文档并重置导出设置`、`t55_多标签页插入导图只改当前文档且撤销栈隔离`）；lib 2 项（`t55_命令行导出选项解析`、`t55_分支标识解析`）。
  - 限制：**T57 矢量 PDF 未实现**（无内置中文字体、无 PDF/字体子集依赖，需后续决策）；GUI 鼠标操作与原生文件对话框未手测；插入子树清 `file_id` 与箭头链接且内部箭头不重映射；非根分支另存不复制整图级未知 XML/属性；旧画布截图 PNG 路径仍保留但导出不再触发；无新增 Cargo 依赖（位图编码沿用既有 `image`）。

### 验证

- 本地：`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`（**208 项通过**、0 失败）、`git diff --check` 均通过（lead 验证）。测试数 168 → 208：T24/T25 +10、T52 +9、T54 +5、T55/T56 +16。
- 依赖：**无新增 Cargo 依赖**（T54 的 ZIP/DEFLATE 为自实现，T24/T25 会话使用既有 `serde_json`，T56 位图编码沿用既有 `image`）。
- 远端 CI：T05 提交 `a59d91f` 的 [run 49793894294](https://github.com/jjoji9600-lang/freemind-rs/actions/runs/49793894294) 三平台通过（ubuntu/windows/macos；Linux 含 fmt 与 clippy）；T24/T25/T52/T54/T55/T56 仅本地验证，尚未推送，远端 CI 未运行。
- 截图：T24/T25 标签页截图证据在 `D:\tmp\fm-wt\tabs\target\t25-tabs-shot.png`（工作树外，不入库，仅 Windows）。

### 限制与未验证

- T24/T25：真实鼠标/触屏逐按钮操作与拖拽排序手势未手测；仅 Windows 截图；会话不还原选区/撤销栈/搜索；未命名/未保存标签重启为空页（靠草稿恢复）；仅活动标签自动草稿与定时历史；文本输入或模态期间屏蔽标签页快捷键；Android 真机标签栏/安全区未验证；固定标签不能直接关闭；会话空闲时落盘，崩溃可能丢最后视图变化。
- T52：GUI 真实鼠标未手测；TXT 不剥离 Markdown 符号；HTML 仅支持已列结构且不保证复杂 HTML；不支持 UTF-16 等；目录不跟随符号链接/重解析点，循环检测依赖规范化祖先路径。
- T54：主题样式/标签/标记/图片/附件/任务/概要/边界/关系/内部链接/内嵌资源等不映射；备注按纯文本；外部真实 XMind 导出样本未验证（Python 夹具）；ZIP/DEFLATE 未 fuzz；JSON 主题嵌套受 serde_json 递归限制；UI 未手测；不承诺完整兼容。
- T55/T56 限制：T57 矢量 PDF 未实现（无内置中文字体、无 PDF/字体子集依赖，需后续决策）；GUI 鼠标/原生文件对话框未手测；插入子树清 `file_id` 与箭头且内部箭头不重映射；非根分支另存不复制整图级未知 XML/属性；旧画布截图 PNG 路径保留但导出不再触发；无新增 Cargo 依赖。
- 三平台远端 CI 仅验证到 T05 提交；T24/T25/T52/T54/T55/T56 改动未推送、未发布新版，仅在 Windows 上本地验证。T57 仍未做（保持 `[?]`），T26 未做。

### 下一步

- 按 TODO 推进 T26 分屏与跨图拖放、T57 矢量 PDF 等可执行项；补充缺失的远程/真机与 GUI 手测；推送与发布待用户确认。

## 2026-12-16 · T05 真实 FreeMind 1.0.1 交叉验证

- 环境：FreeMind 1.0.1，安装于 `C:\Program Files (x86)\FreeMind`。原 `FreeMind.exe` 是 32 位启动器且未找到可用 JRE；JDK 21 加 `-Djava.security.manager=allow` 能启动，但导图画布空白，不采用。改用 Temurin 64 位 JRE 8u514 便携版直接启动；桌面快捷方式已备份并改为该 JRE 启动，公共开始菜单快捷方式因无管理员权限未改。
- 真实样例：复制 FreeMind 安装包 `accessories/mm2latex_latin1_TEMPLATE.mm`（原 SHA-256 `46EF57691B1BF668743E7BC30FC0D512D9662D2CB54D9CE66931F356613D10CE`），在 FreeMind 1.0.1 中接受 0.9.0→1.0.1 格式转换，为 `Best Practices`（`ID_1657343694`）添加本地链接 `#ID_769680777` 并保存；样例 SHA-256 `B5C555EAE6F61955D3153D3D26AE62B8231A02B45059E86E26202CB5C98CE443`，含 67 节点/ID、4 个富文本 NODE、4 条备注、3 个箭头、10 个属性、1 个图片、3 个 `linktarget`、4 个 `attribute_layout`。
- 执行：freemind-rs Release 打开样例副本，搜索 `More to come` 定位 `ID_527613947`，改为 `More to come ... [T05 freemind-rs]`，`Ctrl+S` 后应用状态显示已保存；输出 SHA-256 `75C04FE888C3D04C2E7F9AD0C5F800D4A1FE894AC227D2F657CE698DFECBD808`。
- 结果：FreeMind 1.0.1 重开输出（接受转换提示，无解析错误），原版查找命中修改文本。逐字段核对 67/67 节点 ID、内部链接、图文、备注、3 个箭头（含 ID、STARTINCLINATION、ENDINCLINATION）、10 个属性、`linktarget`、`attribute_layout`、节点 `CREATED`/`MODIFIED` 均保留；除目标文本修改外，仅 4 个原本无 `TEXT` 的富文本节点被补入纯文本回退。
- 修复：`ArrowLink` 增加 `extra_attrs`，保留箭头的未知属性；`mm.rs` 新增 `esc_xml_attr`，属性中的换行/回车/制表符以字符引用写出，修复 `ID_1323406791` 标题换行被规范化为空格的问题；新增 `mm::tests::t05_arrowlink_未知属性往返保留` 与 `t05_换行标题经属性字符引用保持`。检查：`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`（168 项通过）、`git diff --check` 均通过。详见 [T05_REAL_FREEMIND.md](T05_REAL_FREEMIND.md)。
- 限制：仅验证 FreeMind 1.0.1；其他版本不纳入本轮验收。自动 `Ctrl+Enter` 跟随本地链接未得到可判别跳转截图。改动未提交/未推送；已发布的 v0.4.0 不包含本轮修复。

## 2026-12-16 · 发布 v0.4.0（GitHub Actions：桌面三平台 + Android）

- GitHub Release [v0.4.0](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.4.0) 已发布，资产：Windows x64、Linux x64、macOS Apple Silicon、Android debug APK（`freemind-rs-0.4.0-android-debug.apk`）。
- Release workflow 新增 Ubuntu Android job：使用 GitHub runner 预装 Android SDK，通过 `sdkmanager` 安装 platform 36 / build-tools 36 / NDK 27.3，配合 JDK 21、Android Rust targets 与 cargo-ndk 4.1.2 构建双 ABI 原生库和 Gradle debug APK。首次运行因 `android-actions/setup-android@v3` 安装已下线的 legacy `tools` 包失败，改为直接使用预装 SDK 后通过；`android/gradlew` 补充可执行位。
- 修复 Ubuntu Clippy 因新版 Rust `float_literal_f32_fallback` 失败：`canvas.rs` / `rich.rs` / `ui.rs` 共 6 处 `Stroke::new` 字面量补 `_f32`；main CI 三平台通过。
- 版权与 Git 提交身份统一为 `jjoji9600-lang`（GitHub noreply 邮箱），历史提交与 `v0.2.0` 标签已重写并清理本地旧对象。
- 验证：从 Release 下载 Android APK 并校验：versionCode 4 / versionName 0.4.0、arm64-v8a + x86_64、v2 签名、无诊断浮层标记；SHA-256 `7A9CDD17DE4BE07485BAA17BCB4AC219D3E50D08BA4D8DB0F2C4977F28D587A4`。桌面三平台打包成功。T79/T80/T81 验收项仍未全部勾选（T05 原版互操作等仍待完成）。

## 2026-12-16 · Android：新增触屏双指缩放/平移与状态栏缩放按钮

- 问题：用户反馈 Android 上“没有缩放功能”。排查：画布此前只处理鼠标滚轮（`smooth_scroll_delta`）、快捷键与视图菜单，不读取 egui 的 `multi_touch()`；Android 单指触摸由 egui-winit 模拟成鼠标指针，不会产生缩放；底部“缩放 %”是只读标签。egui 0.31 已通过 `Event::Touch` 计算 `MultiTouchInfo`。
- 实现：`app.rs::zoom_about` 围绕触点中心缩放并限制在 0.15–4.0（`zoom_at` 复用）。`canvas.rs::canvas_ui` 通过 `handle_touch_canvas_gesture` 读取 `MultiTouchInfo`，按逐帧 `zoom_delta`（单帧限制 0.5–2.0）缩放、`translation_delta` 双指平移；第二指落下时取消已开始的单指节点拖动/框选/落点，并在双指手势期间直至所有触点抬起前抑制画布单指指针与缩略图交互，避免 egui-winit 模拟的首要触点误拖、误点或额外平移。手势仅在画布内起手、排除缩略图并处于非文字编辑状态时识别；桌面滚轮/快捷键/菜单缩放路径不变。
- 触屏入口：`ui.rs::bottom_bar` 在检测到触摸输入（`InputState::has_touch_screen()`）后，于缩放百分比旁显示 `+` / `-` / `适应` 按钮（复用 `zoom_by` / `fit_pending`）；帮助文本补充触屏说明。`android/app/build.gradle` 的 `versionCode` 升至 4。
- 验证：新增 `app::tests::围绕触点的缩放保持交点并限幅` 与 `canvas::tests::双指捏合缩放平移并抑制单指交互` 2 项测试（模拟触摸事件与首触点指针序列：2 倍捏合放大、首触点移动不额外平移、双指 20px 平移、抬手后解除抑制）。`cargo test --locked` **166 项通过**（`--features perf` 同为 166）；fmt、默认/perf clippy、screenshot/perf-screenshot check、wrapper fmt、`git diff --check` 通过。Android 双 ABI release 构建与 `gradlew assembleDebug` 通过；当前 APK 为 `freemind-rs-0.4.0-android-zoom.apk`（versionCode 4，v2 签名，仅含 arm64-v8a/x86_64 两个 `libfreemind_rs_android.so`，无诊断浮层标记，SHA-256 `343864BA10C94FA7B12B626B63EE2247C11E9EAB6B7D04310C46048BC9499EC2`）。触屏缩放与状态栏按钮尚待真机确认。

## 2026-12-16 · Android：真机确认输入与安全区生效，移除诊断浮层

- 用户反馈安装带诊断浮层的 APK（versionCode 2，`app-debug-ime-diag1.apk`）后可以正常输入。截图显示节点由“中心主题”更新为“中心主题可坎坎坷坷”，状态栏显示“已修改节点文字”；诊断浮层记录 IME 事件 `E2 P2 C2 D2`，说明 Android 候选输入已经进入 egui 并提交成功。同一截图显示顶部菜单栏位于系统状态栏下方、底部状态栏位于系统手势导航栏上方，安全区留白生效。
- 此前同目录多次交付都名为 `app-debug.apk` 且 `versionCode` 均为 1，存在选到旧安装包的可能；本次确认版本为 `versionCode 2`。后续交付统一使用唯一文件名并递增 `versionCode`。
- 清理：移除仅诊断用的核心库 `android-ime-debug` / 包装层 `ime-debug` feature、`src/android_debug.rs` 与应用内调试浮层；vendored winit 的 Android IME 功能代码保持不变。Android `versionCode` 升至 3，重新构建最终 debug APK：无诊断浮层标记、仅含两个 ABI 的 `libfreemind_rs_android.so`、签名校验通过；桌面 **164 项测试**通过，wrapper `--locked` release 构建通过。
- 仍待验证：IME 发起的删除/退格、光标与选区同步未处理；动作键不合成 Enter；其他输入法、物理键盘和键盘显隐。

## 2026-12-16 · 实验性 Android：修复候选选词后节点不更新

- 现象：用户装上接入基础 IME 的 APK 后，软键盘可弹出并输入组合文本，但选择候选词时节点没有反应。
- 根因：此前固定的 winit PR #4451 把 GameActivity `TextEvent` 全部映射为 `Preedit`，仅对 `TextAction` 发 `Commit`；实际 Android 输入法选词通常不发 `TextAction`。另外，egui 0.31 的 TextEdit 对没有前置 `Preedit` 的裸 `Commit` 不会可靠插入。
- 方案：删除 git 固定依赖，改为在 `android/rust/vendor/winit` vendored winit 0.30.13（Apache-2.0），新增 `src/platform_impl/android/ime.rs` 并修改 `mod.rs`。按上游 PR #4837 / #4736 的思路从 GameTextInput 快照跟踪已提交文本：候选选词和直接追加发出 `Preedit(新增后缀)` + `Commit(后缀)`，组合区保留 `Preedit`、取消组合清空预编辑、动作键提交剩余预编辑并收起软键盘。桌面根包仍使用 crates.io winit 0.30.13，根 Cargo.lock 未变；`android/rust/Cargo.lock` 改为记录本地 winit 路径。
- 验证：用桩类型直接编译新增 `ime.rs` 并跑断言测试（组合、两次候选提交、直接追加、取消组合、`finish`、英文整词提交、emoji 的 UTF-16 偏移均通过）；egui 0.31 事件级探针验证 `Preedit` + `Commit` 可靠落字；wrapper release 构建与 `gradlew assembleDebug` 通过，APK 仅含两个 ABI 的 `libfreemind_rs_android.so`。设备上的候选选词提交仍待复测。
- 限制：winit 0.30 没有 `Ime::DeleteSurrounding`，当前不处理 IME 发起的删除/退格、光标/选区同步；动作键不合成 Enter；未在真机验证。上游 0.30 具备等效支持后应删除 vendored 副本。

## 2026-12-16 · 实验性 Android：接入基础 IME 文本输入

- 问题：用户反馈 Android 上无法输入内容。根因是 winit 0.30.13 的 Android 后端只显示/隐藏软键盘，不处理 `android_activity::input::InputEvent::TextEvent` / `TextAction`，也不发出 `WindowEvent::Ime`，字符无法进入 egui。winit 上游 [PR #4451](https://github.com/rust-windowing/winit/pull/4451)（0.30.12 基线）补上了基础 Android IME 事件。
- 方案：新增独立 Cargo workspace `android/rust`，产出 cdylib `libfreemind_rs_android.so` 并直接导出 `android_main` 与 JNI 回调；在该 workspace 的 `[patch.crates-io]` 中把 winit 固定到 PR #4451 的提交 `ecb961694691ce80d066abb67784ace6713f9980`（仓库 `rib/winit`，Apache-2.0）。核心库 `[lib]` 改为 rlib，`android` feature 仍启用 eframe 的 GameActivity；桌面根包继续用 crates.io winit 0.30.13，根 Cargo.lock 不变。MainActivity / Manifest 动态库名改为 `freemind_rs_android`。`android/rust/Cargo.lock` 固定 git 源；android-activity 仍为 crates.io 0.6.1，且该版本已包含所需 TextEvent/TextAction API。
- 验证：桌面 `cargo test --locked` **164 通过**（`--features perf` 同）、fmt / 默认与 perf clippy / screenshot 与 perf-screenshot check / `git diff --check` 通过；`android/rust` 的 `cargo ndk -t arm64-v8a -t x86_64 ... build --release` 与 `gradlew assembleDebug` 通过；APK 仅含两个 ABI 的 `libfreemind_rs_android.so`，`android_main`、JNI 与 GameActivity 符号已核对。
- 风险与限制：临时依赖未合并的 winit PR，基线为 0.30.12，不包含 0.30.13 的 Android `KeyEvent::text` 等补丁；后续已改用上一节的 vendored winit 0.30.13 方案。设备上的软键盘输入（英文/中文、候选、退格、换行、键盘显隐）与物理键盘行为仍待复测。

## 2026-12-16 · 实验性 Android：修复系统栏遮挡菜单栏

- 背景：在 Android 15+ 强制 edge-to-edge 后，用户设备启动时顶部菜单栏与系统状态栏重叠，底部状态栏贴近手势导航区。
- 修复：`android/.../MainActivity` 在 `onCreate` 显式调用 `WindowCompat.setDecorFitsSystemWindows(false)`，并覆写 `onApplyWindowInsets` 读取 `systemBars() | displayCutout()`，通过 JNI `nativeSetSafeArea(left, top, right, bottom)` 将物理像素留白交给 Rust。`platform::safe_area_insets` 按 `pixels_per_point` 换算成逻辑点，`ui.rs` 的顶部/底部面板用 `Frame` 内边距避开系统栏；左右留白同样作用于这两个面板，桌面端恒为 0。
- 测试与验证：新增 2 项 `platform::tests`（安全区像素换算、面板边框叠加留白）；`cargo test --locked` **164 通过**（`--features perf` 同为 164），fmt、默认/perf clippy、screenshot/perf-screenshot check、Android arm64 clippy 通过；`cargo ndk -t arm64-v8a -t x86_64 ... --lib --features android --release` 与 `gradlew assembleDebug` 通过（当时入口；现已迁移到 `android/rust` 包装层）；新 JNI 符号与 APK manifest/native libs 已核对。修复后的 APK 尚待设备复测。
- 限制：IME/软键盘 insets 尚未纳入；顶部工具栏在窄屏仍横向溢出；状态栏图标明暗未与主题同步；侧栏与画布尚未针对横屏挖孔做左右避让。未提交/未推送。

## 2026-12-15 · 批次 17（团队并行）：T22 高级查找、T69 渲染优化（部分）、T58 离线 HTML、T53 JSON/CSV 导入

> 本批由团队并行推进，非自动轮次计数；共享界面接线（导入/导出菜单等）由 lead 统一完成。工作区改动未提交、未推送，等用户确认。T22/T58/T53 勾选 `[x]`，T69 仅完成部分，保持 `[~]`。

### 完成

- **T22 高级查找（已勾选）**：
  - 模型：新增 `SearchRange::{WholeMap, Branch}`（默认整图）、`SearchOptions { scope, case_sensitive, regex }`、`SearchPattern`（字面量/正则，正则只编译一次）与 `SearchResult { matches, occurrences, note_only, labels }`；`MindMap::search_advanced(query, options, branch_root)` 支持整图或分支子树（含折叠隐藏后代）、标题按 `node_title_plain`、按文档顺序返回、空查询返回空结果、非法正则返回中文 `Err` 且不 panic、不修改地图；`branch_root` 无效时回退整图；新增 `ancestor_ids` 供临时展开/恢复；旧 `search`/`search_in_scope` 保留。结果标签为标题 + 祖先路径（截断），仅备注命中带标记。
  - 搜索栏与结果列表：新增范围下拉「整图 / 当前分支」、分支根提示（当前分支根标题）、「区分大小写」「正则」复选框与非法表达式红色提示；计数错误时显示「表达式错误」且清空旧匹配。结果列表（`show_results`，默认展开）使用 `ScrollArea::show_rows` 虚拟滚动，最大高度 220、最大宽度 540，显示序号 + 标签 + 仅备注标记，点击条目跳转，当前项自动滚动定位。
  - 临时展开与恢复：搜索跳转经 `search_jump_to` 临时展开折叠祖先并记录到 `fold_backup`；关闭搜索（`close_search`，Esc/×/顶栏统一入口）、清空查询/条件变化、隐藏结果列表、切换分支/主选时恢复搜索前折叠；用户手动折叠/展开的节点会从备份移除，不被恢复逻辑覆盖。撤销快照（`map_snapshot_without_search_folds`）与保存剔除临时展开；撤销/重做恢复地图后若搜索仍开启则重新应用临时展开。搜索内部跳转保留本次分支根，主选变化后（`sync_search_selection`）清空旧分支根并按新主选刷新。
  - 替换联动：`replace_advanced_disabled` 在正则、区分大小写或当前分支任一启用时禁用「替换当前/全部替换」并在搜索栏提示；默认 T06 行为不变。
  - 测试：新增 8 项（model 3、app 5）：`model::tests::{t22_模型高级查找_默认兼容与分支隐藏后代, t22_模型大小写正则与错误提示, t22_模型结果标签与仅备注命中}`；`app::tests::{t22_默认行为兼容与分支范围含隐藏后代, t22_区分大小写与正则错误恢复, t22_结果列表顺序与上下跳转, t22_折叠临时展开与恢复, t22_撤销与保存不写入搜索临时展开}`；既有 `t06_*` 6 项继续通过。
- **T69 渲染优化（部分完成，保持 `[~]`）**：
  - `layout.rs`：`NodeBox` 新增 `pub subtree_bounds`（节点及全部可见后代的外接矩形，折叠时为节点自身矩形）；布局容器 `sizes`/`block_h`/`boxes` 按容量预分配。
  - `canvas.rs`：节点交互/右键循环由遍历全部 `layout.boxes` 且每节点 `MindMap::find`/`can_promote`/`can_demote` 的 O(N) 查询，改为按树遍历 + 子树包围盒视口裁剪，元数据直接取自 `&Node` 并跳过整棵屏幕外子树；节点绘制复用可见遍历；树边按端点/子树包围盒裁剪，收集后一次 `painter.extend` 批量提交；树边贝塞尔采样在离开画布后提前停止（保留可见部分）；拖拽落点与框选起点统一为子树/点裁剪遍历；箭头链为空时先判；缩略图非根节点按 2px 网格去重槽位。
  - 测试：新增 12 项（layout 2、canvas 10）：`layout::tests::{子树外接矩形包含自身与全部可见后代, 折叠后子树外接矩形收缩为节点自身矩形}`；`canvas::tests::{视口裁剪遍历与朴素过滤一致且保持文档顺序, 父节点在视口外时仍遍历到可见子节点, 宽树视口裁剪只访问画布附近节点, 右键菜单升降级判定与模型方法等价, 树边端点与包围盒裁剪, 树边贝塞尔采样在离开画布后提前停止且保留可见部分, 缩略图网格去重槽位计算, 拖拽落点与全量扫描一致且排除拖拽节点, 框选起点命中检测与全量矩形判定一致, 画布整帧渲染冒烟测试}`。
  - **同机基准**（Windows 11，非独占，交错 3 轮，release `target\agent-render`，`perf` feature）：wide 100k GUI drag 平均约 495–514 ms → 63.0–63.4 ms，idle 534–591 ms → 60–64 ms；deep 100k drag 93.9–99.5 ms → 10.6–11.2 ms，idle 91–95 ms → 9.5–10.0 ms（约 8–9×）；headless wide layout 101.55 → 91.34 ms、drag_frame 118.39 → 104.78 ms；deep layout 94.49 → 83.42 ms、drag_frame 105.49 → 93.16 ms。本轮 before 受并行负载影响（wide 约 495–514 ms，高于 T68 基线 405.7 ms；deep 约 93.9–99.5 ms，高于 89.0 ms），非独占测量；after 明显低于 T68 基线。
  - **未完成（保持 `[~]` 的原因）**：增量布局（需 app.rs 接口）、大纲虚拟化（ui.rs）、跨帧文字测量缓存（依赖 egui galley 缓存，text.rs 未改）、缩略图跨帧形状缓存（当前仅每帧网格去重）。
- **T58 离线 HTML（已勾选）**：
  - 新增 `src/offline_html.rs`：`to_offline_html` 生成单文件自包含 HTML——内联 CSS、Rust 侧服务端渲染的嵌套静态大纲、`<script type="application/json">` 数据与内联 vanilla JS（用 DOM API 绘制 SVG 交互导图）；支持离线查找、上下跳转、缩放/平移、适应窗口、折叠/展开与节点详情（备注/链接）。标题/备注/链接按纯文本处理，HTML 与 JSON 严格转义（`<`/`>`/`&`/U+2028/U+2029 转 `\uXXXX`）；CSP 为 `default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'`；JS 不使用 `innerHTML`/`eval`，链接只显示文本、不生成可点击 `href`，不执行导图内脚本或网络请求。
  - 导出入口：`export::to_html`、`export_headless` 支持 `"html"`；`main.rs` 注册 `mod offline_html`，CLI `--export html <输入.mm> <输出.html>`，帮助与错误文案列出 html。
  - 界面接线（lead）：`ExportKind::Html`、导出对话框过滤/内容类型、导出菜单「离线 HTML 网页…」，帮助/关于文案更新；未做真实点击。
  - 测试与冒烟：新增 6 项 `t58_*`：`t58_离线html基本结构与离线自包含`、`t58_恶意内容严格转义不产生可执行内容`、`t58_转义函数边界`、`t58_空标题与深树离线html`、`t58_无头导出html与错误路径`、`t58_样本库离线html冒烟`。成员另用 headless Chrome + CDP 执行 37 项检查通过（脚本与产物在 `target\t58-cli`，不在仓库源码）；lead CLI 冒烟生成约 31042 字节、2 个 `script`、无外部 http URL。
- **T53 JSON/CSV 导入（已勾选）**：
  - `import.rs` 新增 `from_json`/`from_json_bytes`/`from_csv`/`from_csv_bytes -> anyhow::Result<MindMap>`；schema 与规则集中在导入模块注释。
  - schema：`id` 必需（字符串或 JSON 整数，去首尾空白后非空且唯一）；`parent_id` 可选（缺省/null/空=根）；`order` 可选整数（同级升序稳定，缺省取记录 1 基序号）；`text` 必需字符串（除根外非空，原样保留仅统一换行，唯一根为空时用 JSON `title`/`fallback_title` 兜底）；`note` 可选（逐行 trim、去首尾空行、保留内部空行，空→None）。未知字段/列忽略。JSON 顶层支持数组或 `{"title":...,"nodes":[...]}`。
  - CSV：必须带表头、逗号分隔、RFC 4180 引号字段（逗号/换行/`""` 转义）；表头大小写与顺序不敏感，必需 `id,text`，可选 `parent_id,order,note`；完全空行忽略，数据行列数须与表头一致；行号按源物理行统计（字段内换行计入）。
  - 编码与错误：`*_bytes` 支持 UTF-8（含 BOM）优先、无 BOM 回退 GB18030/GBK，UTF-16 BOM 与无法解码明确报错；JSON 语法错误带行列；记录级错误（重复 ID、缺父、成环含自引用、多根、无根）带源行号，用轻量扫描器定位 JSON 记录起始物理行，CSV 报物理行；根必须恰好 1 条；控制字符按 XML 1.0 非法字符拒绝；层级上限 1024；外部 ID 不写入 `file_id`，运行期 `Node.id` 先序重编号 1..N；`note` 只写 `node.note`，不写 `note_html`/`rich_html`。
  - 测试：新增 11 项 `t53_*`：`t53_json_正常导入与顺序`、`t53_csv_正常导入与引号换行`、`t53_csv_表头顺序大小写与未知列`、`t53_重复id报行号`、`t53_缺父与成环报行号`、`t53_多根与无根报错`、`t53_非法输入报行号`、`t53_记录字段类型与文本约束报行号`、`t53_json_对象包装与行号定位`、`t53_字节编码与标题兜底`、`t53_往返保存重开保持中文引号换行与顺序`。
  - 界面接线（lead）：`ImportKind::{Json, Csv}`、菜单「JSON 数据 (.json)…」「CSV 表格数据 (.csv)…」、`load_structured_file`；未真实点击文件选择器。

### 依赖与许可

- 新增 `regex = "1"`（Cargo.lock 解析 1.13.2，T22 正则查找）与 `serde_json = "1"`（解析 1.0.157，T53 JSON 导入）；两者均为 **MIT OR Apache-2.0**、纯 Rust、无新增系统库。
- `Cargo.lock` 新增相关传递依赖：`aho-corasick`、`regex-automata`、`regex-syntax`、`itoa`、`zmij` 等；**未单独量化 release 二进制的体积增量**。

### 验证

`cargo fmt --all -- --check`、`cargo test --locked`（**162 通过**、0 失败）、`cargo test --locked --features perf`（162 通过）、默认与 `--features perf` 的 `cargo clippy --locked --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`cargo check --locked --features "perf screenshot"`、`git diff --check` 均通过；顺带修复 `import.rs` 一处 `while_let_loop` clippy 问题。测试总数 125 → 162（T22 +8、T69 +12、T58 +6、T53 +11）。

### 限制与未验证

- 未做真实 GUI 手工操作/截图：覆盖搜索栏按钮、范围/选项下拉与结果列表点击、导出菜单的「离线 HTML 网页…」、导入菜单的文件选择器与 JSON/CSV 加载、以及本批所有新增的界面警告提示；核心逻辑由 app/export/import 测试与整帧渲染冒烟覆盖。
- T22：正则/区分大小写/当前分支模式下替换禁用（有意设计）；默认 T06 替换仍为整图、不区分大小写的字面量匹配；T23 条件过滤未做。
- T69：仅完成视口裁剪、树边裁剪批量提交、布局预分配与缩略图网格去重；增量布局、大纲虚拟化、跨帧文字测量缓存、缩略图跨帧形状缓存未做，未做真实鼠标 GUI 手测/截图；基准为单机非独占交错 3 轮，before 受并行负载影响，不是自动回归门禁。
- T58：富文本节点/备注按纯文本回退，不内嵌图片；Firefox/Safari/移动端/触摸双指未测；超大图在浏览器中的性能未测；成员执行 rustfmt 曾按模块递归格式化 app.rs 两处空白，已由 lead 统一验证为纯格式改动。
- T53：未支持分号/Tab CSV、UTF-16、富字段；JSON 行号定位器若 schema 扩展需同步维护；标题换行写入 `.mm` 属性可能被严格 XML 外部解析器规范化（既有 `mm.rs` 行为，T05 另行覆盖）。
- T05 真实 FreeMind 1.0.1 互操作仍待原版环境；三平台远端 CI 未运行（改动未提交/推送）。

### 下一步

- 按 TODO 推进可执行的 P1/P2：T70 内存与异步评估、T23 条件过滤、T24–T26 多文档、T27/T28 富文本与备注面板等；T69 的增量布局（需 app.rs 接口）、大纲虚拟化（ui.rs）与跨帧缓存留待后续批次；T05 仍 blocked；提交/推送待用户确认。

## 2026-12-15 · 批次 16（第 14 轮）：T06 查找替换完成

### 完成

- **模型**：新增 `SearchScope::{Title, Note, Both}`（默认 `Both`）、`MindMap::search_in_scope` 与 `node_title_plain`（富文本标题取 `rich_html` 的显示纯文本，普通标题取 `text`）；既有 `MindMap::search` 保持默认“标题+备注”以兼容旧调用。查找、命中统计与替换共用同一标题文本来源。
- **搜索栏与快捷键**：`Ctrl+H`（`open_replace`）打开搜索栏并展开替换行，`Ctrl+F` 切回仅查找；范围下拉「标题+备注 / 仅标题 / 仅备注」切换后立即重新查找并跳转；命中显示“当前/节点数 · N 处”（同一节点多处分别计数），空查询显示 `0/0`，无匹配显示「无匹配」。编辑菜单新增「查找与替换 (Ctrl+H)」，活动节点编辑或确认弹窗期间与替换按钮一样禁用；顶栏提示与帮助窗口补充替换说明。
- **替换规则**：
  - 不区分大小写的字面量匹配/替换；`ci_match_ranges` / `replace_ci_literal` 逐字符小写并保留原串字节下标映射，Unicode 小写展开（如 `İ`）不产生下标错位，匹配不重叠。
  - 「替换当前」`replace_current`：只替换当前命中节点中按范围的第一处，同一节点标题与备注都命中时标题优先；替换后刷新命中并定位到当前或下一命中。
  - 「全部替换」`replace_all`：`plan_replace_all` 先计算全部变更、出现处数与富文本降级计数，再一次性写入并只产生一次撤销；状态栏报告“已替换 N 处（M 个节点）”。
  - 空查询、无匹配、替换文本与原文相同均不写文档、不产生撤销；活动节点编辑、备注/富文本编辑器、保存/草稿/冲突/保留孩子/合并/历史弹窗或关闭确认打开时拒绝替换（`replace_blocked`）。
  - 替换标题不触碰 `note`/`note_html`，替换备注不触碰标题 `rich_html`。
- **富文本降级确认（T02）**：标题 `rich_html` 或带格式备注（`html_body_has_formatting`）的替换会丢失格式时，先不改动并置 `confirm_lossy`，状态栏与搜索栏给出提示；用户再次点击「确认替换当前」或「确认全部替换」后才执行，按钮文案随之变为确认态。替换后保留原 `<head>`/`<body>` 外框，用 `rebuild_html` + 纯文本正文重建标题/备注 HTML；撤销可恢复。
- **测试（6 项，累计 125 项）**：`t06_搜索范围与命中计数`、`t06_单个替换按标题优先且每次只替换一处`、`t06_全部替换不区分大小写并一次撤销`、`t06_替换范围与空查询安全`、`t06_ctrl_h打开替换与ctrl_f切换查找`、`t06_富文本替换需确认且不越界覆盖另一字段`。覆盖范围与命中计数、标题优先与逐处替换、全部替换一次撤销、空查询/无变化/编辑中拒绝、快捷键切换、富文本确认与字段互不覆盖。

### 验证

`cargo fmt --all -- --check`、`cargo test --locked`（125 通过、0 失败）、默认与 `--features perf` 的 `cargo clippy --locked --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`cargo check --locked --features "perf screenshot"`、`git diff --check` 均通过；T06 无新增依赖。

### 限制与未验证

- 真实界面中搜索栏按钮点击、替换输入框输入、范围下拉选择与富文本确认警示未做 GUI 手测/截图；`Ctrl+H`/`Ctrl+F` 由注入键盘事件测试覆盖，替换核心由 app 测试覆盖。
- 替换采用不区分大小写的字面量匹配（不支持正则、大小写敏感或仅整词）；替换文本原样插入，不保留被替换文本的大小写形态。
- 同一节点标题与备注中的每处出现分别计数；折叠节点仍参与查找与替换，替换不改变折叠状态。
- T22 高级查找（分支范围、大小写、正则、结果列表）与 T23 条件过滤未做；T05 原版互操作仍待真实 FreeMind 环境。

### 下一步

- 按 TODO 推进 P1/P2 可执行项（如 T22 高级查找、T23 条件过滤、T27/T28 富文本与备注面板、T69/T70 性能优化）；T05 仍 blocked；提交/推送待用户确认。

## 2026-12-15 · 批次 15（第 13 轮）：T21 批量移动复制完成

### 完成

- **批量目标规则**（`batch_top_level_selected` / `top_level_ids`）：忽略根节点；去掉“祖先也在选区”的后代；按文档顺序返回；单节点选区走常数时间快路径。单选根节点复制保留原有“复制整树”行为，根参与多选时忽略根。
- **批量剪贴**：
  - 内部剪贴板从单节点改为 `Vec<Node>`，按文档顺序保存多个顶层子树；系统剪贴板文本为各子树缩进文字的换行连接。
  - `copy_selected` 批量复制（按顶层目标、不产生撤销）；`cut_selected` 批量剪切，只产生一次撤销；单选剪切保持原后继/父节点选区，多选剪切后选区落到第一个目标父节点。
  - `paste_into_selected` 一次粘贴全部顶层子树，按顺序插入、重分配唯一 ID、清文件内 ID 与箭头链接、选择全部新节点、只产生一次撤销；失败的插入路径回滚。
  - 内部粘贴与系统文本比较时统一 CRLF/LF 换行，Windows 上复制后的后续粘贴仍优先走内部子树路径，保留备注、样式等元数据；剪贴板为空或外部文本不同时沿用原外部大纲/Markdown 粘贴路径。
- **多选拖拽移动/复制**：
  - 拖动已选节点时保留多选，由 `drag_group_for` 取非根顶层目标；拖动未选节点仍恢复单选。落点计算跳过主拖拽节点及整组节点。
  - 移动按文档顺序摘除整组、修正目标下标后一次插回；复制按文档顺序逐棵调用 `insert_subtree`。两者各只产生一次撤销，移动保留 ID/子树/引用，复制清文件内 ID 与箭头并生成唯一 ID。
  - 目标落入任一源节点自身/子树、组内落点等非法情况在 `push_undo` 之前拒绝；测试固定“不改文档、不产生撤销、不丢重做栈”。移动目标父节点自动展开，根级分支方向沿用既有规则。
- **插入共同父节点**：
  - 编辑菜单按钮动态显示「插入共同父节点（N 个）」；右键菜单多选时显示共同父节点入口。
  - `insert_parent_node` 多选时在第一个目标原位置插入新父节点，按文档顺序挂入全部顶层目标，忽略根；首目标为根级子节点时新父节点继承其 `POSITION` 并清空子节点根级方向；保留节点 ID、文件内 ID、子树与引用。
  - 操作后进入新父节点编辑；Esc 取消会完整回滚到操作前（撤销栈清空），提交后成为普通节点；根节点只有选中时拒绝且不改文档。
- **界面入口**：编辑菜单复制/剪切/粘贴标签按多选数量与剪贴板数量动态变化；右键菜单多选时显示复制/剪切选中节点及共同父节点；右键动作在点击节点属于多选时保留整组选区；帮助窗口与 README 补充批量规则。
- **测试**：新增 6 项 T21 测试，覆盖批量复制去重/文档顺序/粘贴；批量剪切忽略根/去重/首目标父节点/一次撤销；共同父节点位置/方向/取消/根拒绝；整组移动去重、顺序与循环拒绝（不改文档、不丢重做栈）；整组 Ctrl 复制；剪贴板 CRLF 仍内部粘贴。旧 `t09_多选剪切只处理主节点` 已按 T21 语义替换为批量剪切测试。累计 **119 项通过**。

### 验证

`cargo fmt --all -- --check`、`cargo test --locked`（119 通过、0 失败）、默认与 `--features perf` 的 `cargo clippy --locked --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`cargo check --locked --features "perf screenshot"`、`git diff --check` 均通过；T21 无新增依赖。

### 限制与未验证

- 真实鼠标多选拖拽、右键/编辑菜单批量入口未做 GUI 手测或截图；多选拖拽幽灵仍只绘制锚点节点，未绘制整组堆叠/数量徽标。单元测试通过直接设置 `Dragging`/`DropTarget` 与选区验证核心移动、复制和拒绝路径。
- 批量操作忽略根节点的规则沿用 T09 批量删除语义；单选根复制的“复制整树”旧行为保留，后续若要统一为忽略根需产品决策。
- 外部文本粘贴分支保持既有行为（未改为批量原子选择），T21 的原子性保证覆盖内部剪贴板与多选拖拽路径。
- 未实现 T26 跨图拖放与 T49 大纲批量；这些依赖 T21 的任务仍待后续批次。

### 下一步

- P0 的 T20/T21 可执行项已完成，T05 仍 blocked（需真实 FreeMind 环境）；继续按 TODO 推进可执行的 P1/P2（如 T69/T70 等）。

## 2026-12-15 · 批次 14（第 12 轮）：T20 框选与范围命令完成

### 完成

- **范围命令**（编辑菜单「选择」）：
  - `全选 (Ctrl+A)`：选择整图全部节点（含根），若当前主选仍存在则保留；`Ctrl+Shift+A` 不触发。`select_all_nodes` 不产生撤销。
  - `选同级（全部兄弟）`：当前节点的全部同父兄弟（按文档顺序），主选不变；根节点没有同级，菜单禁用且命令给出状态。
  - `直接孩子（仅下一层）`：仅当前节点的直接孩子，不含孙级；主选落到第一个孩子；无孩子时保留当前选择。
  - `整分支（含自身及全部后代）`：当前节点及全部后代；与“直接孩子”和“选同级”区分明确。
  - 以上最后三项在无主选时安全返回；框选、范围选择都不写入撤销栈。
- **空白画布框选**：
  - 设计：空白处按住 `Shift` 拖动进入框选，**普通空白拖动仍平移，中键拖动平移不变**；框选起点若落在节点上则不开始框选，继续走节点拖拽/Shift 范围点选。
  - 框选矩形使用屏幕坐标；命中时对每个可见节点的布局框执行 `view.rect_to_screen` 再与矩形求交，因此缩放和平移后仍准确；只有当前布局中存在的可见节点（折叠子树/屏幕外仍按布局裁剪范围判断）参与。
  - 松开鼠标结算：普通框选替换选区（空框清空并显示状态），按住 `Ctrl/Cmd` 框选追加到原选区并保留原主选；主选取文档顺序第一个命中（追加时保留原主选）。拖动过程绘制半透明矩形与描边。
  - 新增 `Marquee` 状态与 `nodes_in_screen_rect`、`select_marquee`、`finish_marquee`；`reset_transient_state` 清理；右键菜单和原有平移/缩放路径未改动。未在框选期间抢占节点拖拽。
- **测试（2 项，累计 113 项）**：
  - `app::tests::t20_范围命令明确区分全选同级孩子与整分支`：全选含根并保留主选、选同级仅兄弟、直接孩子不含孙级、整分支含自身和后代、根/叶节点边界与不产生撤销记录。
  - `app::tests::t20_框选按屏幕矩形命中且缩放平移后仍准确`：不同缩放/平移下按新屏幕坐标命中同一叶节点、反向拖动矩形、只命中目标节点、`Ctrl` 框选追加且保留原主选。
- **验证**：`cargo fmt --all -- --check`、`cargo test --locked`（113 项通过、0 失败）、`cargo clippy --locked --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`git diff --check` 均通过。默认构建不编译 `perf` 工具；T68 的基准工具与报告未变。

### 限制与未验证

- 真实鼠标 `Shift`+空白拖动与空白拖动平移未做 GUI 手测/截图；命中与状态机由布局几何、修饰键事件测试及代码路径覆盖。手工验收步骤：在画布空白按住 Shift 划框（松开后选中相交节点，矩形随拖动出现）；不按 Shift 拖空白仍应平移；改缩放/平移后重复框选应仍命中同一节点；Ctrl+Shift 拖动应追加。
- 框选只作用于当前布局中的可见节点；折叠子树内的隐藏节点不会被框选，需要展开后选择。追加框选不改变原主选，空框替换会清空选区。
- 未实现 T21（批量移动/复制）；未新增快捷键给选同级/直接孩子/整分支（均走编辑菜单）。

### 下一步

- T21 批量移动复制（多选去重最上层、按文档顺序移动/剪贴、批量复制粘贴、插入共同父节点、阻止循环与原子失败）。

## 2026-12-15 · 批次 13（第 11 轮）：T68 性能基线完成

### 完成

- 新增 **`perf` Cargo feature**（不进入默认发布二进制、不新增 crate 依赖）：
  - `src/perf.rs`：`--perf <wide|deep|chain> <总节点数> [--write] [--budget-mib]` 无头模式，测生成、解析/打开、搜索、布局、拖拽落点重排帧、120 步撤销耗时与工作集峰值；`--perf-gui <形状> <节点数>` 在真实窗口中测启动/打开/空闲/拖拽状态整图更新帧，并通过注入 `Dragging` 保持拖拽态。
  - 树形状：宽树（根 + N-1 直接子节点）；深树因现有解析器 200 层硬限制，采用 200 节点脊 + 最深层扇出，使 1k–100k 总节点数均为可加载深树；另提供 `chain` 作为纯链深度失败点诊断。
  - 内存读取：Windows `K32GetProcessMemoryInfo` 工作集/峰值工作集；Linux `/proc/self/status` VmRSS/VmHWM；不引入额外 crate。撤销复制 120 个完整 `MindMap` 快照，与当前 `push_undo` 的 120 步上限一致。
  - 默认 6 GiB 撤销内存预算，超出即停止并报告完成步数，避免本机触发 OOM；可用 `--budget-mib 0` 取消限制或调高。
- 新增 `freemind-rs-plan/perf-baseline.ps1`：每个场景单独进程、带超时与 stdout/stderr 日志，APPDATA 隔离使 GUI 基准使用默认偏好；输出 `target/perf/summary.csv` 与 `target/perf/logs/*.txt`。
- 新增 `freemind-rs-plan/PERF_BASELINE.md`：记录机器、构建、形状、指标定义、完整结果表、失败点/风险和复现命令。
- **实测结论（当前机器 i7-8750H / 23.88 GiB / Win11 Build 26300；release opt-level z + lto）**：
  - 可加载的 1k/10k/50k/100k 宽/深树，无头与真实窗口场景全部 exit 0、无超时。
  - 启动（1 节点图，6 个独立进程样本）：冷启动 1161.85 ms；后续 5 次 285.75–364.28 ms，中位 343.75 ms。启动测量从 `run_native` 前到首个 `update` 入口，含窗口/GL/字体与应用构造，不含 exe 加载与打开文件。
  - 100k 宽树：无头打开 157.08 ms、搜索 19.43 ms、布局 93.65 ms、拖拽落点重排帧 111.30 ms；GUI 打开 202.98 ms、空闲更新帧 385.62 ms、拖拽更新帧均 405.70 ms（390.81–413.24）。GUI 帧只包住 `update`，不含 GPU 呈现/垂直同步。
  - 100k 深树：无头打开 171.55 ms、搜索 23.46 ms、布局 87.14 ms、拖拽重排帧 95.98 ms；GUI 打开 160.34 ms、空闲帧 89.77 ms、拖拽帧均 89.01 ms。
  - 120 步撤销：默认 6 GiB 预算下宽/深 100k 均于 111/120 步停止（峰值 6168.1 / 6169.2 MiB）；放宽到 8 GiB 补测后 120 步全部完成，峰值 6662.7 / 6663.8 MiB，耗时 3845.27 / 3711.78 ms。50k 峰值约 3337–3338 MiB，1k/10k 约 76–78 / 676–677 MiB。
  - 失败点：`--perf chain 1000` 与 `10000` 均 exit 1，报 `节点嵌套过深（超过 200 层），文件可能异常`；调试构建在 200 层深树解析阶段曾栈溢出，release 同形状成功。100k GUI 更新帧约 406 ms 表明绘制/遍历成本主导；6.66 GiB 撤销峰值支持 T70 增量撤销。
- 基准二进制构建到独立 `target\perf-target`：本机已有一个 8:12 启动的用户 release GUI 窗口占用 `target\release\freemind-rs.exe`，重新链接失败；未停止/修改该用户进程与文件。

### 验证

- 本批默认构建测试数不变：`cargo test --locked` **111 项通过、0 失败**。未新增/删除回归测试；`perf` 代码由 feature 隔离，默认测试不编译它。
- `cargo fmt --all -- --check`、默认 `cargo clippy --locked --all-targets -- -D warnings`、`cargo clippy --locked --features perf --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`cargo check --locked --features "perf screenshot"`、`git diff --check` 均通过。
- release perf 二进制构建命令：`cargo build --release --locked --features perf --target-dir target\perf-target`。

### 限制与未验证

- 基准是单机、非独占、单次运行（启动 6 次、GUI 拖拽 3 帧除外），含用户已打开的另一个 GUI 窗口；数值不应直接作为精确回归阈值。未在 Linux/macOS 上运行性能基准。
- 无头布局使用近似文字宽度且不加载系统字体；GUI 帧测的是应用 update 的 CPU 时间，不包含 GPU 呈现与 vsync；GUI 拖拽为状态注入，不是真实输入设备拖动。APPDATA 隔离与强制 outline/inspector 隐藏已在报告写明。
- 失败点未在本批修复：纯链 >200 层硬限制、调试构建 200 层解析栈溢出风险、100k 120 步撤销约 6.66 GiB 内存、100k GUI 更新帧约 406 ms。T69/T70 仍未实现。
- T05 真实 FreeMind 1.0.1 互操作仍 blocked。

### 下一步

- 结合本基线推进 T69（可视区裁剪/折叠跳过/缓存/增量布局/大纲虚拟化，需同机复测且命中与导出不变）与 T70（增量撤销与异步加载/保存/导出评估，报告内存与延迟），或按 TODO 选择其它 P1/P2 可执行项；T05 需真实 FreeMind 环境；提交/推送待用户确认。

## 2026-12-15 · 批次 12（第 10 轮）：T78 自动回归完成

### 完成

- 新增 5 项回归测试（累计 **111 项通过**）：
  - `model::tests::t78_树操作不变量与往返稳定`：固定种子 180 步混合操作（增子/兄弟、插入父节点、升降级、排序、同级移动、跨父移动、删除、保留孩子删除、复制子树、展开祖先）；每步检查 ID 唯一、父子关系与索引、`find` 指向同一对象、节点计数；随后序列化→解析→再序列化→再解析，对照文字与层级，并确认无保存风险。
  - `mm::tests::t78_utf8_bom与gb18030四字节`：UTF-8 BOM 剥离；GB18030 回退解析含四字节 CJK 扩展字符与 emoji。
  - `export::tests::t78_空标题与xml转义边界`：空根标题/空节点、OPML 的 note/link 属性转义、Markdown 空节点占位、SVG 文本转义（尖括号/和号/引号/emoji）与空布局占位。
  - `export::tests::t78_深树导出与布局可完成`：400 层链导出 OPML/Markdown、完成布局与 SVG（防止递归爆栈回归）。
  - `export::tests::t78_导出入口错误与样本冒烟`：不支持格式、缺失输入、输出不可写路径的错误；样本库全部 `.mm` 的 OPML/Markdown 无头导出冒烟。
- 保存失败、草稿恢复、外部修改、历史快照、样本往返、GBK 等既有自动化覆盖继续保留；本轮没有删除、跳过或放宽任何旧测试。
- 新增 `freemind-rs-plan/TEST_PLAN.md`：记录每批必跑命令、自动化覆盖地图、T78 新增回归、失败处理原则、未验证/手工项。测试覆盖从“各批零散记录”补成可执行的验收地图；同时修复 TODO 头部指向该文档的缺失链接。
- 每批本地检查已执行：`cargo fmt --all -- --check`、`cargo test --locked`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`git diff --check` 均通过；未隐藏失败、未使用跳过测试。`.github/workflows/ci.yml` 保持 fmt/clippy（Linux）+ 三平台测试；改动未提交/未推送，远端 CI 尚未运行。

### 限制与未验证

- T05 真实 FreeMind 1.0.1 交叉验证仍 blocked；本轮只做自解析/往返/导出和命令级测试，不代替原版互操作。
- T68 性能基线尚未产出（P1）；真实中文输入法、真实 `Ctrl+Shift+K` 光标读取、鼠标拖动帧等仍为手工未测项（见 TEST_PLAN.md）。
- 深树导出回归只覆盖 400 层；10 万节点深树的栈/内存失败点将在 T68 中单独记录。
- 本轮未新增 UI 截图。

### 下一步

- T68 性能基线（1k/10k/50k/100k 宽树与深树，启动/打开/搜索/拖动帧/120 步撤销峰值内存，记录机器与失败点），然后视结果决定 T69/T70。
- T05 原版交叉验证需真实 FreeMind 1.0.1 环境；随后按 TODO 继续 P1/P2 可执行项。

## 2026-12-15 · 批次 11（第 9 轮）：T17 拆分与合并完成

### 完成

- **按光标拆分**：
  - 内联编辑器使用稳定 `Id`，编辑中 `Ctrl+Shift+K` 读取 `TextEditState::cursor.char_range()` 的 primary 字符光标；只在文字内部拆分，光标位于开头/结尾或根节点时拒绝并保留编辑状态。
  - 新增 `grapheme_safe_split_index` / `safe_split_boundary`：组合记号、变体选择符、emoji 修饰符、keycap、标签、ZWJ 序列与区域指示符（成对）按字符簇边界对齐；优先向后找，找不到再向前找；中文与 emoji 不按字节切。
  - 原节点保留前半段、全部子树（顺序不变）、备注、LINK、属性、ID、箭头；新兄弟获得后半段，复制字体/颜色/背景/样式/图标/云框/连线样式，根级节点继承 `POSITION`，不复制备注、LINK、属性、ID、箭头。一次撤销；父节点会展开。
- **合并相邻同级**：
  - 编辑菜单与右键菜单入口；单选与下一个相邻同级合并；多选依赖 T08，要求同一父节点下连续同级（否则拒绝）；按文档顺序以第一个节点为保留节点，`Shift` 连续多选可用。右键合并在多选时保留已有选区。
  - 合并后文字以换行连接（空文字跳过）；子树按原顺序追加；图标去重合并、`attribute` 追加、扩展属性同名同值去重（同名不同值拒绝）、未知元素追加并调整子节点偏移；被合并节点的出站箭头追加到保留节点；视觉样式以第一个节点为准，`folded=false`。
  - **备注冲突预览**：多个节点都带非空备注时创建 `pending_merge`，窗口显示合并后的文字与备注、子节点/箭头/属性等追加计数，以及“原备注富文本格式丢失”提示；用户确认后才执行，取消/关闭不改树。只有一个备注来源时直接沿用（保留其 `note_html`），多个来源合并为纯文本、清空 `note_html`（保存时重建）。
  - **引用不悬空**：保留节点优先沿用自身 ID；否则接管第一个被合并节点的 ID；若仍无 ID 但有入边箭头则生成唯一 `ID_<runtime>`。所有存活节点指向被合并节点的箭头重定向到保留节点、`destination` 更新；本地 `LINK="#ID"` 同步改写；被合并节点的出站箭头保留。跨文件/外部引用无法自动更新（已列为限制）。
  - 拒绝：根节点、非连续/跨父级多选、含富文本节点、多个不同 LINK、同名不同值扩展属性；不静默丢弃这类信息。合并一次撤销。
- **测试（3 项，累计 106 项）**：
  - `app::tests::t17_按光标拆分保留子树样式与emoji边界`：使用编辑缓冲区而非已提交文字、中文+😀 按字符切分、保留子树/备注/ID、样式复制、重做撤销、光标在边界拒绝、根节点拒绝、ZWJ 家庭 emoji 内部光标对齐到完整序列之后。
  - `app::tests::t17_合并备注冲突先预览并重映射引用`：多选两个带格式备注的节点，确认预览计划（文字、备注、格式丢失、子节点计数）；取消不改树；确认后子树顺序、图标合并、ID、箭头与 LINK 重映射、一次撤销恢复。
  - `app::tests::t17_合并无备注直接执行_采纳id并拒绝非相邻`：单选与下一个同级直接执行、保留节点采纳被合并节点 ID 后引用仍有效、出站箭头；撤销；非相邻多选拒绝；多个不同 LINK 拒绝。
- **验证**：`cargo test --locked` **106 项通过**；`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`git diff --check` 均通过。
- **截图**：`target/t17-merge-preview-shot.png`（`FREEMIND_SCREENSHOT_MERGE_PREVIEW`，`samples/freemind-0.9.0-rich.mm`；窗口显示合并文字、备注冲突、后备注预览、子节点/箭头等计数、富文本格式丢失提示与取消/合并按钮；只打开预览，未执行合并）。
- **限制与未验证**：拆分只支持内联编辑普通节点，富文本节点需在富文本编辑器中处理；新兄弟不复制备注/链接/属性/ID/箭头；合并拒绝富文本节点、多个不同 LINK、冲突扩展属性；视觉样式以第一个节点为准（其它节点的颜色/字体/云框/连线样式不复制，图标会合并）；合并后备注若冲突会转为纯文本；跨文件引用无法自动更新；真实 `Ctrl+Shift+K` 光标读取尚未 GUI 手测（命令级单测覆盖光标边界；预览窗口已截图验证）。

### 下一步

- 剩余 P0：T68 性能基线、T78 自动回归；T05 需真实 FreeMind 1.0.1 环境人工交叉验证。

## 2026-12-15 · 批次 10（第 8 轮）：T16 快速录入完成

### 完成

- **上方插入兄弟**：新增 `MindMap::add_sibling(..., after=false)` 的 App 入口 `add_sibling_before_node`；`Shift+Enter`、编辑菜单、右键菜单可用；根节点下仍等价于添加子节点；新节点继承根级兄弟的 `POSITION`，一次撤销。
- **Insert 加子**：`Insert` 与 Tab 一样调用 `add_child_node`，编辑/右键/顶栏提示同步标注。
- **直接键入编辑**：
  - 新增 `typing_events` 与 `handle_direct_typing`/`begin_direct_typing`：无 Ctrl/Alt 的普通 `Event::Text`（排除纯空白）或 IME `Commit` 文本会编辑主选节点；文本追加到原文字末尾，`Esc`/取消回滚，原文字不写入；富文本节点不接管键入，提示 F2/双击。
  - 一旦开始编辑，后续按键由内联 TextEdit 处理，普通快捷键不回退；本帧的 Text/IME 事件被消费，避免新 TextEdit 重复插入。
  - `F` 原为“适应窗口”，与直接键入字母冲突：F 让位给直接键入，适应窗口改为 `Ctrl+Shift+F`；`Ctrl+F` 搜索保持不变；顶栏提示、视图菜单、帮助与 README 同步更新。
  - IME：任何 `Event::Ime`（如 Preedit）出现的帧都优先走直接键入处理并跳过全局快捷键，因此候选确认的 `Enter` 不会触发“添加兄弟/子节点”；`ImeEvent::Commit` 文本用于开始编辑。真实中文输入法的预编辑显示/候选交互未手测，当前实现从提交文本开始编辑。
- **插入时间**：`insert_current_time` 在编辑中追加到缓冲区（Esc 可丢弃），非编辑状态追加到主选节点文字并记一次撤销；格式 `YYYY-MM-DD HH:MM:SS UTC`；入口 `F5`、编辑菜单、右键菜单，明确标注 UTC。编辑中按 F5 不生效（全局快捷键在编辑时屏蔽），可用菜单完成。
- **Esc 取消不留空节点**：新节点（上方兄弟、Insert/Tab 子节点）的取消仍走 `cancel_edit`→`rollback_new_edit`；测试通过取消空节点验证原树/撤销栈恢复。真实 Esc 按键在编辑器 UI 处理，本轮用核心取消方法配合注入按键覆盖。
- **测试（2 项，累计 103 项）**：
  - `app::tests::t16_上方兄弟insert加子与中文候选不创建节点`：通过 `Context::run` 注入 egui 事件，覆盖 Shift+Enter 上方插入、Insert 加子、Esc/取消无空节点、IME Preedit+Enter 不创建节点、IME Commit 直接编辑。
  - `app::tests::t16_直接键入编辑与esc取消及插入时间`：覆盖 `f` 直接编辑而非适应窗口、文本直接键入与撤销、Ctrl+Shift+F 适应窗口/Ctrl+F 搜索、UTC 时间插入与撤销、编辑中插入时间只改缓冲区、空节点取消。
- **验证**：`cargo test --locked` **103 项通过**；`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`git diff --check` 均通过。
- **限制与产品决定**：直接键入采用“追加到原文字末尾”而非替换；富文本节点需 F2/双击；时间固定 UTC（不引入时区依赖/新依赖）；适应窗口从 `F` 改为 `Ctrl+Shift+F`；IME 仅从提交文本开始编辑，未验证预编辑在画布上的显示，真实输入法与真实按键未手测；编辑中 F5 不生效；F5/插入时间为 UTC。

### 下一步

- 剩余 P0：T17 拆分与合并、T68 性能基线、T78 自动回归；T05 需真实 FreeMind 1.0.1 环境人工交叉验证。

## 2026-12-15 · 批次 9（第 7 轮）：T19 复制与排序完成

### 完成

- **复制节点纯文字**：`copy_selected_text` 只复制主选节点自身 `TEXT` 到系统剪贴板，快捷键 `Ctrl+Shift+C`，编辑/右键菜单入口。复制后清空内部子树剪贴板并把 `clipboard_text` 更新为该文本，避免下一次 Ctrl+V 误用旧内部子树；测试覆盖“外部文本与上次复制相同也不误粘旧子树”。
- **快速复制分支**：`duplicate_selected_branch` 在选中节点之后插入同级副本（`Ctrl+D`，编辑/右键菜单）。副本经 `insert_subtree` 重新分配运行期 ID、清除文件内 ID 与箭头链接，因此不产生重复 ID；原节点与子树保持不变；一次撤销，根节点禁用，复制到非根层级时清除根级 `POSITION`。
- **Ctrl 拖动复制**：`Dragging` 新增 `copy`，画布拖拽开始时读取 Ctrl/Cmd，`finish_drag` 同时接受拖拽期间按下的 Ctrl/Cmd。复制路径不移动原节点，按三区落点（前/后/子节点/根左右）把克隆子树插入目标位置；根节点禁止复制；保留原分支，选中新副本，一次撤销并保持目标位置；移动路径原有阻止拖入自身子树逻辑只在非复制时生效。
- **同级排序**：
  - 模型新增 `ChildSort::{Text, Natural, Date}` 与 `MindMap::sort_children(parent, mode)`；使用稳定 `sort_by`，仅重排直接孩子，保持节点 ID、子树、`POSITION` 与折叠状态。
  - 文字排序忽略大小写；自然数排序按数字段数值比较（`A2` 在 `A10` 前，前导零数值相等时保持原序）；日期排序从节点文字中查找并校验 `YYYY-MM-DD` / `YYYY/MM/DD` / `YYYY.MM.DD` / `YYYY年M月D日`，缺日期或不合法日期排末尾；键相等保持原顺序。
  - App 层 `sort_siblings`（主选节点的同级）与 `sort_selected_children`（主选节点的孩子）；编辑/右键菜单提供“排序同级节点 / 排序子节点”三种方式；子节点少于两个时不修改；排序无变化时不留下撤销记录，实际变化时一次撤销并保持选择。
- **测试（4 项，累计 101 项）**：
  - `model::tests::t19_同级排序文字自然数与日期稳定`（三种排序、稳定顺序、日期格式、缺失日期末尾、子树保留、无变化返回 false）。
  - `app::tests::{t19_快速复制与ctrl拖动复制保持id唯一可撤销, t19_复制纯文字替换剪贴板且不改文档, t19_同级与子节点排序一次撤销并保持选择}`。
- **验证**：`cargo test --locked` **101 项通过**；`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`git diff --check` 均通过。
- **核对与限制**：本轮未新增 GUI 截图；排序/复制菜单项、`Ctrl+D`/`Ctrl+Shift+C` 与真实 Ctrl 拖动未做鼠标/按键手测（核心命令与拖拽结束逻辑由 app 测试覆盖）；快速复制只处理主选节点、根禁用；副本不继承文件内 ID/箭头链接（沿用 T01 复制规则）；排序仅升序，没有降序/自定义键；日期仅识别上述四种格式，取节点文字中第一个合法日期；T16/T17/T68/T78 未做；T05 待真实 FreeMind 环境；改动未提交、未推送。

### 下一步

- 剩余 P0：T16 快速录入、T17 拆分与合并、T68 性能基线、T78 自动回归；T05 需真实 FreeMind 1.0.1 环境人工交叉验证。

## 2026-12-15 · 批次 8（第 7 轮）：T18 删除但保留孩子完成

### 完成

- **模型**：新增 `MindMap::remove_node_keep_children(id)`：
  - 根节点返回 `None`；找到父节点与原下标，移除节点并把其直接孩子按原顺序插入原位置，返回被提升孩子的运行期 ID 列表（叶子为空列表）。
  - 被删节点是根的直接子节点时，被提升孩子继承其 `POSITION`（左右分支侧）；子树与顺序保持。
  - 清理其余节点（含被提升孩子）指向被删节点的箭头链接：运行期 `target` 等于该节点，或 `target` 未解析且 `DESTINATION` 等于其文件内 ID；不清理指向被保留孩子的箭头。
  - `LINK="#ID"` 不自动改写；由 App 层在删除前计数并提示。
- **App / 交互**：
  - 新增 `PendingKeepDelete` 与 `pending_keep_delete`；`keep_delete_ref_counts` 统计入边箭头（含未解析 destination）、被删节点自身箭头、其它节点 `LINK="#ID"` 本地链接。
  - `delete_selected_keep_children` 仅作用于主选节点；根节点提示禁用；无引用直接删除，有引用先设置确认状态且不修改地图。
  - `confirm_keep_delete` 先重新校验节点仍存在且非根，再执行；`cancel_keep_delete` 保留原树并提示；二者清空确认状态。
  - `perform_keep_delete` 一次 `push_undo`，调用模型方法；选中首个被提升孩子（无孩子则为父节点），`touch` 后更新状态；撤销快照包含被删节点、孩子与原箭头链接。
  - 入口：`Shift+Delete`、编辑菜单「删除节点但保留孩子」、右键菜单同项（新增 `ContextAction::DeleteKeepChildren`）。确认窗口说明入边/自身箭头与本地链接数量，按钮为“取消 / 删除并保留孩子”，关闭窗口等同取消；确认窗口打开时屏蔽画布快捷键并清理瞬态状态。
- **测试（3 项，累计 97 项）**：
  - `model::tests::t18_删除但保留孩子保持顺序位置与引用清理`（顺序、根级 `POSITION` 继承、子树保留、入边箭头清理、未解析 destination 清理、`LINK` 不改写、叶子空列表、根禁用）。
  - `app::tests::{t18_删除但保留孩子重要引用先确认并可撤销, t18_无引用直接删除保留孩子且根节点禁用}`（确认前不修改、取消、三种引用计数、一次撤销、选中首个提升孩子、根禁用、无引用直接删除）。
- **GUI 复核**：Windows screenshot 构建，通过 `FREEMIND_SCREENSHOT_KEEP_DELETE` 在 `complex-1.0.1.mm` 选中带孩子的 `ID_a`（有 B 指向它的 arrowlink），打开确认窗口；`target/keep-delete-shot.png` 显示入边箭头 1 条、“取消 / 删除并保留孩子”按钮与一次撤销说明。真实按钮/Shift+Delete 按键未手测；核心命令由测试覆盖，窗口与按钮状态由截图核对。
- **验证**：`cargo test --locked` **97 项通过**；`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo build --locked --features screenshot`、`git diff --check` 均通过。
- **限制与遗留**：只处理主选节点，不做多选批量；根节点禁用；`LINK="#ID"` 仅提示不自动清除/改写；无文件内 ID 的节点无法按 destination 统计未解析箭头；确认窗口只给计数与说明，不列出各引用来源；确认窗口不是操作系统级模态，打开期间菜单仍可能被点击；T19、T16、T17、T68、T78 未做；T05 待真实 FreeMind 环境；改动未提交、未推送。

### 下一步

- 剩余 P0：T19 复制与排序、T16 快速录入、T17 拆分与合并、T68 性能基线、T78 自动回归；T05 需真实 FreeMind 1.0.1 环境人工交叉验证。

## 2026-12-15 · 批次 7（第 6 轮）：T14 历史版本完成

### 完成

- **配置（T14）**：`AppPrefs` 新增 `history_interval_secs`（默认 300 秒，范围 1–86400）与 `history_limit`（默认 30，范围 1–200）。偏好解析/序列化拆出 `from_text`/`to_text`，历史窗口用 DragValue 修改并立即 `prefs.save()`；越界或非法值回退/钳制。
- **全 ID 快照**：
  - `mm::to_xml_with_all_ids` 与 `mm::all_ids` 为所有节点生成稳定 ID；普通 `mm::to_xml` 仍遵守 T01（只给已有 ID 或 arrowlink 目标写 ID），已有 t01 测试与新增 `mm::tests::t14_全量id历史快照不改普通保存规则` 双重覆盖。
  - 快照写入 `<备份目录>/history/history-<来源指纹>-<纳秒>.mm`，侧车 `.meta` 写入 `version=1`、`kind=history`、`source=<来源文件>`。只有带 `kind=history` 且来源匹配的 `.mm` 会被列出或清理；无元数据、其它来源、草稿备份均不参与。
  - 触发：保存成功后在 `write_file` 记录；定时 `tick_history` 在有未保存修改、`map_rev` 变化且达到配置间隔时记录；历史窗口“立即记录版本”可手动记录。与最新版本内容完全相同时跳过。打开文件不主动记录。
  - 保留上限：`prune_history_for_source` 按来源只保留最新 `history_limit` 个本应用快照，并清理对应 `.meta`；修改上限时立即清理当前来源一次。测试覆盖无元数据外来文件、其它来源历史与草稿备份不被误删。
- **按 ID 对比**：
  - 新增 `HistoryKind`（新增/删除/修改/移动）、`HistoryChange`、`HistoryVersion`、`HistoryView`，以及 `list_history_versions`、`diff_history_version`、`open_history_view`、`reload_history_view`、`select_history_version`、`refresh_history_diff_if_stale`。
  - 节点内容指纹包含文字、链接、样式、颜色、字体、图标、云框、连线、备注/富文本、未知属性/XML 与 arrowlink 目标字符串/属性；排除运行期 ID、文件 ID、父子结构、折叠、分支侧、保存风险与运行期箭头 target，避免结构变化误报“修改”。
  - 修改按内容指纹；移动按父节点变化或“同父节点下两边都存在的兄弟中的相对顺序变化”判定；仅兄弟新增/删除导致的下标平移不报移动。新增/删除按 ID 集合。根节点与“新增”节点标记不可恢复。
  - 历史窗口列出 UTC 时间与节点数；损坏版本仍列出并标“无法解析”、禁用对比；窗口打开期间文档变化时按 `map_rev` 刷新对比。
- **恢复单分支**：
  - `restore_history_branch(version_path, id, ctx)` 只接受非根节点；当前存在该稳定 ID 时替换其子树，否则按旧父节点和旧同级位置插回；根节点与新增节点拒绝。
  - 恢复前校验旧父节点在当前存在且不在将被替换的子树内，并检查旧子树稳定 ID 不与当前“被替换子树之外”的 ID 冲突；冲突时拒绝且不产生撤销记录。
  - 恢复使用新的运行期 ID 克隆旧子树，保留旧内容、子树、文件内 ID 与 `position`；推入一条撤销记录。恢复会保留快照里的全部节点 ID，因此原本没有显式 ID 的节点在恢复后可能获得历史 ID。
  - 箭头引用：子树内部箭头按旧→新运行期 ID 重映射；指向子树外的箭头按稳定 ID 重新绑定；外部指向被替换子树的原箭头按被替换前稳定 ID 改指向恢复后的节点，找不到则清空 target，再尝试按 destination 解析。测试覆盖外部入边、内部箭头与撤销后的原引用恢复。
  - UI：文件菜单“历史版本…”，窗口含来源、间隔/上限配置、“立即记录版本”、版本列表、按 ID 的变更列表（类型/文字/详情/悬停稳定 ID）与“恢复所选分支（可撤销）”；恢复不会自动写盘，状态栏与窗口提示。
- **新增测试（9 项，累计 94 项）**：
  - `mm::tests::t14_全量id历史快照不改普通保存规则`
  - `app::tests::{t14_历史配置偏好序列化往返与钳制, t14_历史快照按来源保留且不清理非本应用文件, t14_按id对比新增删除修改移动并刷新窗口, t14_恢复单分支恢复内容位置并可撤销, t14_恢复分支时稳定id冲突被拒绝, t14_恢复分支重映射外部箭头与撤销, t14_同父相对顺序变化判定为移动, t14_定时历史快照遵循间隔配置}`
- **GUI 复核**：Windows screenshot 构建，通过 `FREEMIND_SCREENSHOT_HISTORY` 钩子记录加载状态、制造一处修改与新增后打开历史窗口；`target/history-shot.png` 显示来源、300 秒/30 版配置、版本 #1、`[修改]` 与 `[新增]` 两行、可用的“恢复所选分支（可撤销）”按钮。真实鼠标点击配置/恢复按钮未手测；核心命令由 app 测试覆盖，窗口与按钮状态由截图核对。
- **验证**：`cargo test --locked` **94 项通过**；`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo build --locked --features screenshot`、`git diff --check` 均通过。
- **限制与遗留**：历史仅对已命名文件启用；保留上限按来源生效，其它来源的旧版本不会因当前文件操作而被清理；无显式 ID 的节点跨会话 ID 不稳定（依赖运行时遍历 ID），界面已提示；根节点/整图不支持按分支恢复；恢复后的节点若来自无 ID 节点会新增历史 ID；冲突只给拒绝提示，无合并预览；历史窗口恢复按钮未做真实点击手测；T05 原版互操作待真实环境；T16–T19、T68、T78 等未做；改动未提交、未推送。

### 下一步

- 剩余 P0：T18 删除但保留孩子、T16 快速录入、T17 拆分与合并、T19 复制与排序、T68 性能基线、T78 自动回归；T05 需真实 FreeMind 1.0.1 环境人工交叉验证。
- 之后按 TODO 推进 P1/P2；用户回来后确认提交/推送。

## 2026-12-15 · 批次 6（第 5 轮）：T08 多选与 T09 批量操作完成

### 完成

- **T08 多选**：
  - 选区状态：`FreemindApp` 新增 `multi_selected: Vec<NodeId>` 与 `selection_anchor: Option<NodeId>`，`selected` 仍是主选区。新增 `selected_ids`、`is_multi_selected`、`select_only`、`clear_selection`、`set_primary_selection`、`toggle_select_node`、`select_range_to`；`fix_selection` 在撤销/重做后过滤失效节点并去重。
  - 画布：普通点击单选；`Ctrl/Cmd+点击` 增减选区；`Shift+点击` 选择与锚点同父的连续兄弟（跨父节点或根节点退化为单选）；点多选节点时保留多选状态；`Delete`/右键批量入口见 T09。背景点击清空选区。
  - 大纲：`draw_outline_tree` 改为按完整选区高亮，并把 Ctrl/Shift 点击接入同一套选择 helper；折叠箭头仍单选并折叠。
  - 普通编辑：重命名/编辑主节点、提交与取消编辑保留多选；Tab 新建子节点仍作用于主选区并转到新节点单选；剪切只处理主选区节点并先转为单选，避免“复制一个、删除多个”；导航、搜索跳转、新建/加载等进入单选。右键普通动作选择被点击节点；快速配色/删除在多选且点击节点属于选区时作用于整批。
  - 测试（2 项）：`app::tests::{t08_ctrl点选与shift同父连续选择及单选恢复,t08_多选时普通编辑仍作用于主选区}`。
- **T09 批量操作**：
  - 批量删除：`delete_selected` 现在按完整选区删除；根节点始终忽略/不可删除；同时选中祖先与后代时只保留最上层非根节点；一次 `push_undo`；单选保持原后继选择，多选后选区落到首个目标的父节点。入口包括 Delete 键、工具栏删除、编辑菜单与右键“删除选中节点（N 个）”。
  - 批量改色：新增 `set_selected_background`，对完整选区设置背景色或恢复默认，一次撤销；入口为编辑菜单“批量改色（N 个）”与右键“批量改色/快速配色”（多选时作用于全部选中节点）。
  - 剪切：`cut_selected` 先单选主节点，再复制/删除，保证多选下不会复制主节点却删除整批。
  - 测试（3 项）：`app::tests::{t09_批量删除只删最上层且只产生一次撤销,t09_批量改色只产生一次撤销并保留其他节点,t09_多选剪切只处理主节点}`。
  - GUI 复核：Windows screenshot 构建，通过 `FREEMIND_SCREENSHOT_MULTISELECT` 钩子选中根下两个子节点并展开大纲，截图 `target/multiselect-shot.png`：画布两个节点均有选中描边，大纲两个条目同步高亮；真实鼠标 Ctrl/Shift 点击与快捷键未手测，选择 helper、命令逻辑与界面接线已由测试/截图核对。
- **验证**：`cargo test --locked` **85 项通过**；`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo build --locked --features screenshot`、`git diff --check` 均通过。
- **说明与遗留**：批量改色目前仅改背景色，未扩展批量文字色/图标/复制/移动；`Ctrl/Cmd+点击`、`Shift+点击` 的真实鼠标事件与快捷键未手测；根节点与后代同时选中时忽略根、删除其余最上层非根节点（已在测试中固定）；批量复制/剪切/移动（T21）未做；T14 历史版本与 T05 原版互操作待做/待环境；本批未提交、未推送。

### 下一步

- T14 历史版本（T13/T01 依赖已满足）：配置间隔与保留上限、按 ID 对比新增/删改/移动、恢复单分支、只清理本应用生成的过期版本。
- T05/T79 原版互操作与发布验收待环境；用户回来后确认提交/推送。

## 2026-12-15 · 批次 5（第 4 轮）：T12 外部修改与跨实例冲突完成

### 完成

- **T12 外部修改与重复打开**：
  - 磁盘基线：新增 `DiskState { path, hash }`；`load_file` 与成功写入后记录 64 位 FNV-1a 内容指纹（`remember_disk_state`）。保存前用 `check_external_conflict` 读取当前路径并与基线比较，检测外部改写或删除。
  - 跨实例编辑：通过标准库 `File::try_lock` 对备份目录下 `locks/<路径哈希>.lock` 加独占锁（`acquire_doc_lock`）；启动/打开时被其它实例占用会设置 `other_instance`，保存前再尝试获取；仍被占用则进入冲突。锁目录不可写时只依赖内容指纹，不阻塞普通保存。
  - 保存冲突：`save_document` / `save_as` / `confirm_pending_save` 在写入前检查冲突；有冲突时设置 `pending_conflict`（外部改写、删除、第二实例编辑）并默认不覆盖。`confirm_pending_save` 遇到等待风险确认期间出现的新冲突会恢复待保存提示。
  - 冲突处理：`cancel_conflict` 只取消不写入；`reload_conflicted_file` 重新加载外部版本，加载前若有未保存修改先 `backup_current`，备份失败则取消重载；`conflict_save_as` 清除冲突并复用“另存为”（`save_as` 拆出 `save_as_path` 便于测试/复用）；`ui.rs` 新增“保存冲突”窗口（取消 / 另存为… / 重新加载，删除场景禁用重新加载），无强制覆盖按钮；冲突窗口打开时屏蔽全局快捷键。
  - 同路径复用：`open_path_with_backup` 检测到目标即当前文件时直接沿用当前文档并提示，不再备份/重载，避免重复打开丢失未保存修改。
  - 测试（4 项）：`app::tests::{t12_外部改写时保存被拦截并可重新加载,t12_外部删除时保存被拦截且不重建,t12_第二实例编辑时拦截且释放锁后可保存,t12_同路径再次打开沿用当前文档}`。覆盖外部改写后的取消与重载（重载前备份并验证备份内容）、删除不重建、第二实例锁释放后保存成功、同路径复用不产生备份。
  - GUI 复核：Windows `screenshot` 构建，打开 `samples/freemind-0.9.0-rich.mm` 后用 `FREEMIND_SCREENSHOT_CONFLICT` 构造冲突状态，截图 `target/conflict-shot.png` 正确显示“保存冲突”窗口、两个冲突原因与取消/另存为/重新加载按钮；真实鼠标点击未手测，冲突检测、取消、重载与另存路径由测试覆盖。
- **验证**：`cargo test --locked` **80 项通过**；`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo build --locked --features screenshot`、`git diff --check` 均通过。
- **说明与遗留**：检测在保存前触发（非实时文件监听）；冲突窗口不提供“仍然覆盖”，需通过另存为保留当前修改；跨实例锁仅协调 freemind-rs 实例，不阻止其它程序改写（由内容指纹兜底）；锁文件保留在备份目录的 `locks/` 下（过期文件无害）；未做 Linux/macOS 上跨实例的 CI 实跑；另存为文件对话框本身未自动化。T05 原版互操作仍未验证；本批未提交、未推送。

### 下一步

- T14 历史版本（可复用 T13 的备份元数据、T12 的内容指纹/文件状态）；T08/T09 多选与批处理。
- T05/T79 原版互操作与发布验收待环境；用户回来后确认提交/推送。

## 2026-12-15 · 批次 4（第 3 轮）：T13 草稿恢复完成

### 完成

- **T13 草稿恢复**：
  - 备份扫描：`scan_drafts` 扫描备份目录下所有 `.mm`（含旧版 `backup-*.mm` 与 `autosave.mm`；无元数据的旧备份仍列出并标为“来源未知”）；每个条目记录文件、来源、修改时间（UTC）、节点数、预览与可恢复性；损坏的备份也会列出并标红，恢复按钮禁用。
  - 元数据与分离：`backup_current` 与定时 `tick_autosave` 写入旁边的 `<备份名>.meta`（`kind=named/unnamed`，已命名文件记录原始路径）；`backup_current` 改用纳秒时间戳并在文件名冲突时追加序号，避免短时间多次备份（尤其已命名/未命名文档连续备份）互相覆盖。未命名文档与已命名文件分开标记；旧备份无元数据时标为来源未知。
  - 启动恢复窗口：`check_startup_drafts` 在启动扫描一次，发现草稿即打开“草稿恢复”窗口；条目展示文件、时间、来源标签、节点数与预览，默认选中第一个可恢复项；损坏条目不显示恢复按钮并提示原因；关闭窗口/“稍后处理”不删除任何备份。文件菜单新增“恢复草稿…”（`reopen_draft_recovery`）可手动重新扫描；草稿恢复窗口打开时屏蔽画布快捷键。
  - 按副本恢复（`restore_draft`）：从备份重新解析后加载为**无文件路径、未保存**的新文档（用户需另存），不写入或覆盖原文件，也不删除备份；当前文档有未保存修改时先 `backup_current`，备份失败则取消恢复；扫描后备份损坏/消失时拒绝恢复并保留当前文档。恢复前未保存修改的安全备份路径会在状态栏提示。
  - 测试（5 项）：`app::tests::{t13_时间格式化为utc,t13_草稿扫描区分已命名未命名与旧备份,t13_启动列出草稿并按副本恢复不覆盖原文件,t13_损坏草稿拒绝恢复且不删除备份,t13_恢复前备份当前未保存修改}`。
  - GUI 复核：Windows，`screenshot` feature 构建，使用 `target/draft-demo` 内“已命名草稿 / 未命名草稿 / 损坏备份”三份文件；实际截图 `target/draft-recovery-shot.png` 正确显示文件、UTC 时间、来源、节点数、预览及损坏提示。窗口由 `FREEMIND_SCREENSHOT_DRAFTS_DIR` 调试钩子挂载测试目录，真实按钮点击未手工重放，恢复/拒绝/保留备份行为由 app 测试覆盖。
- **验证**：`cargo test --locked` **76 项通过**；`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`git diff --check` 均通过。
- **说明与遗留**：时间显示为 UTC（不引入额外时间依赖）；旧版无元数据备份只能标为“来源未知”；恢复后的副本必须用户另存，不自动生成副本文件；备份的保留上限、过期清理属于 T14；定时 autosave 的元数据写入与 `backup_current` 共用同一路径，未单独做 120 秒计时触发的测试。T05 原版互操作仍未验证；本批未提交、未推送。

### 下一步

- T12 外部修改与重复打开、T14 历史版本（T13 已完成，可复用备份元数据与 `backup_root`）、T08/T09 多选与批处理。
- T05/T79 原版互操作与发布验收待环境；用户回来后确认提交/推送。

## 2026-12-15 · 批次 3（第 2 轮）：T15 收尾并完成

### 完成

- **T15 异常写入收尾**：
  - 备份目录可测化：`FreemindApp` 新增 `backup_root: Option<PathBuf>` 与 `backup_dir()`（默认仍为系统临时目录下 `freemind-rs-backup`）；`backup_current` 与 `tick_autosave` 统一使用该入口。测试中把 `backup_root` 指向 `target` 下的可写目录，绕开本机 `cargo test` 进程写系统临时目录被拒（`PermissionDenied`）的环境限制，使“切换文件前备份未保存内容”的核对成为强制断言。
  - 关闭确认：新增 `cancel_close_dialog` 与 `close_after_save`。取消/关闭确认窗口会保留脏状态并提示“已取消退出，未保存修改仍在”；“保存并退出”只有保存成功才设置 `allow_close` 并关闭确认窗口，保存失败（例如目标目录不存在）时窗口与脏状态都保留。`src/ui.rs` 中关闭确认弹窗的两个入口已改为调用这两个方法。
  - 临时文件命名：抽出 `atomic_temp_path`，格式为 `.<目标文件名>.tmp-<pid>-<纳秒>`；新增测试核对文件位于目标同目录、点号开头并带进程号。`write_file_atomic` 仍只做临时文件 + rename，失败清理临时文件，不回退直接覆盖。
  - 新增/强化 2 项测试：`app::tests::{t15_临时文件名可识别,t15_关闭取消与保存失败都不会关闭窗口}`；`t15_切换文件保留旧文件并加载新文件` 改为强制验证备份路径与备份内容。
  - T15 现已在 TODO 勾选 `[x]`；全部 7 项 `t15_*` 测试通过。
- **验证**：`cargo test --locked` 71 项通过；`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo check --locked --features screenshot`、`git diff --check` 均通过。
- **说明与遗留**：Windows 专用的只读/占用测试只在 Windows 运行（本机已通过）；关闭确认弹窗及“保存并退出”按钮未做真实鼠标点击手测，行为由 app 方法测试覆盖；`close_after_save` 在保存风险/另存为取消返回 false 时保留确认窗口，尚未单独写测试。T05 原版互操作仍未验证；本批未提交、未推送。

### 下一步

- T13 草稿恢复（复用 `backup_root`/备份文件，补启动列表、预览与按副本恢复）；T12 外部修改与重复打开；T14 历史版本；T08/T09 多选与批处理。
- T05/T79 原版互操作与发布验收待环境；用户回来后确认提交/推送。

## 2026-12-15 · 批次 2：T07 完成、T15 部分加固

### 完成

- **T07 层级编辑**：
  - 模型：新增 `MindMap::can_insert_parent / can_promote / can_demote` 与 `insert_parent / promote_node / demote_node`（`src/model.rs`）。`insert_parent` 让新父节点占据原节点同级位置并接管子树，根级子节点的 `POSITION` 移交给新父节点保持左右分支侧；`promote_node` 成为父节点之后的兄弟，升到根级时继承原父节点的 `POSITION`；`demote_node` 挂为前一个同级节点的最后一个子节点，从根级降级时清除根级 `POSITION`。三者都保留子树、顺序、运行期 id、`file_id`、箭头链接与链接字符串；`move_node` 不重建节点。
  - 应用层：新增 `insert_parent_node`（新父节点直接进入命名编辑，提交一次撤销、空名/取消回滚且不污染状态）、`promote_selected`、`demote_selected`；无效操作不产生撤销记录（`src/app.rs`）。
  - 界面：编辑菜单、节点右键菜单增加「插入父节点」（根节点禁用）、「升一级 (Alt+←)」「降一级 (Alt+→)」（按 `can_*` 禁用）；`Alt+← / Alt+→` 快捷键；帮助窗口与 README 同步（`src/ui.rs`、`src/canvas.rs`、`README.md`）。
  - 测试（5 项）：`model::tests::{t07_插入父节点保持顺序分支侧与引用,t07_升一级保留子树顺序id与引用,t07_降一级挂到前一个同级并保持引用}`、`app::tests::{t07_层级命令产生单次撤销且无效操作不产生撤销,t07_插入父节点取消编辑回滚且不污染状态}`。均包含保存/重开后的 ID/链接/引用核对。
  - 说明：本轮未做真实鼠标点击/按键手测，菜单/右键/快捷键为代码接入，命令与禁用判定由上述单测覆盖。
- **T15 异常写入（部分）**：
  - 问题：原 `write_file_atomic` 在 `rename` 失败后会退化为 `fs::write` 直接覆盖目标，替换被拒绝时可能削弱“旧文件完整”的保证。
  - 修改：现在只在同目录写临时文件 `.<name>.tmp-<pid>-<纳秒>`，再用一次 `rename` 替换；写入临时文件失败与替换失败都会清理临时文件并返回错误，不再直接覆盖目标；错误状态明确提示“原文件未改动，可重试”（`src/app.rs`）。
  - 测试（5 项）：`app::tests::{t15_替换失败保留旧内容并清理临时文件,t15_写入失败保持脏状态并可重试,t15_切换文件保留旧文件并加载新文件}`（跨平台），以及 Windows 下 `t15_替换权限被占用时旧文件不被直接覆盖且可重试`、`t15_只读目标失败后保持原文件且可重试`。验证了旧文件保留、临时文件清理、脏标记保持、失败后可重试。
  - 批次 2 结束时仍未闭环（T15 当时保持 `[~]`，已在批次 3 收尾并勾选 `[x]`）：关闭取消未做自动化/真实点击验证；切换文件时备份未保存内容的验证受本机环境限制——DSH 环境中 `cargo test` 子进程写系统临时目录被拒绝（`PermissionDenied`），只在状态栏出现备份路径时核对备份内容；Windows 专用只读/占用测试未在 Linux/macOS 运行。

### 验证

- `cargo fmt --all -- --check`：通过。
- `cargo test --locked`：**69 项通过、0 失败**（批次 1 的 59 项 + 批次 2 新增 10 项）。
- `cargo clippy --locked --all-targets -- -D warnings`：通过。
- `cargo check --locked --features screenshot`：通过。
- `git diff --check`：通过。
- 本批未提交、未推送（AGENTS.md 与用户要求）；网络/代理状态未变。

### 下一步

- T15 收尾（关闭取消、备份目录可测化）与 T13 草稿恢复可一起处理临时目录/备份路径问题；T12 外部修改与 T14 历史版本仍在 P0 队列。
- T08/T09 多选与批处理（P0）；T05/T79 原版互操作与发布验收待环境。
- 用户回来后确认提交/推送。

## 2026-12-15 · 批次 1：T00 / T10 / T11 / T01 / T02 / T03 / T04

### 环境与基线（T00）

- 仓库：`D:\tmp\freemind-rs`；remote `origin` = `https://github.com/jjoji9600-lang/freemind-rs.git`；分支 `main`；基线 HEAD `b2f307006529c975ee293adf8b336a65d2478ec5`（工作区起始干净）。
- 工具链：`rustc 1.96.0 (ac68faa20 2026-05-25)`、`cargo 1.96.0 (30a34c682 2026-05-25)`。
- 原有测试：`cargo test --locked` **48 项通过、0 失败**；`cargo fmt --all -- --check` 通过；`cargo clippy --locked --all-targets -- -D warnings` 通过；`git diff --check` 通过。
- 网络环境：本机 Clash 节点故障（`vless-reality-vision-us` 延迟检测 504；GitHub TLS EOF），因此本地 cargo 命令临时通过 rsproxy 镜像源参数执行；未改动用户代理配置。推送与提交按 AGENTS.md 及用户要求暂缓。
- T00 代码核查要点：
  - `src/mm.rs::parse` / `write_node`：解析保留节点 `extra_attrs`；但在写出时只有当存在 arrowlink 或 `serialize_ids` 时才写 `ID`，且会给**所有**节点补 ID，导致无箭头文件的 `LINK="#ID_A"` 在保存后悬空（T01）。
  - NOTE 只保存纯文本、写出时重建为 `<p>` 段落；NODE 原文已保留于 `rich_html`（T02）。
  - map 级未知属性及 map/node 级未知元素会被丢弃（T03）。
  - `arrowlink` 目标无法解析时保存时被静默跳过，缺少 `DESTINATION` 的 arrowlink 解析时被丢弃，没有保存前风险提示（T04）。
  - `NodeId` 为运行期自增 id；`MindMap::insert_subtree` 会重分配运行期 id 并清空 `file_id` 与 `arrowlinks`；`resolve_arrowlinks` 在解析后建立目标映射。

### 完成

- **T01 保留节点 ID**：`mm.rs::emitted_ids` 只为已有 `file_id` 的节点或被 arrowlink 引用的目标节点分配 ID；不再批量补 ID；无 ID 目标被 arrowlink 引用时生成 `ID_<运行期 id>`；悬空 arrowlink 保留原 `DESTINATION`；复制子树经 `insert_subtree` 清除旧 `file_id`，不产生重复 ID。测试：`t01_已有id不依赖箭头且保存保持内部链接`、`t01_箭头目标自动获得id而其他节点不补`、`t01_复制子树不产生重复id`。
- **T02 保留富文本原文**：`Node.note_html` 保存 NOTE 原始 HTML，`note` 仍为纯文本显示；`note_output_html` 在原文与显示文本一致时写回原文；`rich::rebuild_html` 在编辑正文时保留原 `<head>`/`<body>` 外框与属性；备注纯文本编辑在会丢失格式时先给出警告，再次确认才保存（`ui.rs` + `app.rs::note_edit_loses_formatting/apply_note_edit`）；NODE 与 NOTE 互不覆盖。测试：`t02_富文本与备注原文保留且互不覆盖`、`t02_备注编辑需确认且不覆盖标题富文本`、`重建富文本保留head与body属性`、`备注格式检测与段落生成`。
- **T03 保护未知 XML**：`MindMap.extra_attrs`、`extra_xml_before/after`，`Node.extra_xml: Vec<ExtraXml>`（记录 `after_children` 以保持相对子节点的位置）；解析用 `read_element_raw` / `raw_empty` 原样保留未知 map/node 元素（含自闭合、嵌套、未知 TYPE 的 `richcontent`）；`write_extra_xml` 按相对子节点位置写回；连续保存两次不重复。测试：`t03_未知xml与属性往返且幂等`。
- **T04 有损保存保护**：`SaveRisk` + `Node.save_risks` + `MindMap::save_risks()` 汇总解析时未保留内容（已知子元素的未知属性、重复的 cloud/edge/richcontent、缺少 BUILTIN/NAME/VALUE/DESTINATION 的元素）与当前无法解析目标的 arrowlink 数量；`risky_save_guard` 拦截保存并弹出风险窗口，默认不写文件，提供「取消」「另存为副本…」「仍然保存」；取消保持原文件字节与脏状态，另存副本不改原文件并把当前文档切到副本，明确保存后清理解析阶段风险，`save_risks` 中动态悬空 arrowlink 仍会提示；无风险文件直接保存。测试：`t04_保存风险统计与悬空箭头保留`、`t04_有损保存默认拦截且可取消或另存副本`。
- **T10 模块盘点**：新增 `freemind-rs-plan/COMPATIBILITY.md`，记录菜单、快捷键、右键、CLI、数据模型、读写、测试、CI 七类入口与兼容矩阵。
- **T11 样本库**：新增 `samples/` 下 6 个合成样本（FreeMind 0.8.0 / 0.9.0 / 1.0.1、Freeplane 1.9.0、GBK、复杂图）与 `samples/README.md`（标明全部为合成、非原版导出）。测试：`mm::tests::样本库全部可解析并往返稳定`。

### 验证

- `cargo fmt --all -- --check`：通过。
- `cargo test --locked`：**59 项通过、0 失败**（起始 48 项 + 本批 11 项）。
- `cargo clippy --locked --all-targets -- -D warnings`：通过。
- `cargo check --locked --features screenshot`：通过。
- 命令行导出手动验证（2026-12-15，本地构建）：`samples/freemind-0.9.0-rich.mm` → SVG（含 6 个 `<tspan>`）、`samples/complex-1.0.1.mm` → OPML、`samples/gbk-0.9.0.mm` → Markdown，均生成成功。
- GUI 复核（Windows，`screenshot` feature 构建；`EFRAME_SCREENSHOT_TO` + 调试 env 钩子，不修改用户地图）：
  - 风险窗口：打开 `target/risk-demo.mm` 触发保存，实际截图为 `target/save-risk-shot.png`；显示 2 类风险共 2 处（font 未知属性 COLOR、无法解析目标的 arrowlink）与「取消 / 另存为副本… / 仍然保存」按钮；自动测试覆盖取消不改文件、副本不改原文件、确认后写入。
  - 备注降级确认：打开 `samples/freemind-0.9.0-rich.mm` 的富文本备注，实际截图为 `target/note-confirm-shot.png`；显示橙色格式丢失提示与「确认丢失格式并保存」按钮；测试覆盖未确认不修改、确认后保留 `<head>` 并重建正文。
  - 说明：上述弹窗由 `#[cfg(feature = "screenshot")]` 调试环境变量驱动状态，未以真实鼠标点击逐按钮重放；按钮行为由 app 层单元测试与截图界面共同核对。

### 未验证 / 遗留风险

- **T05** 未验证：当前环境没有 FreeMind 1.0.1 原版，未做真实原版打开/保存互操作；“原版重开”不能由自解析代替。样本全部为合成样本。
- 本批未提交、未推送（AGENTS.md 与用户要求）；本地 `main` 在 `origin/main` 之前已有图标与富文本两个旧提交，本批改动还在工作区。远端 CI 因此未实跑。
- 已知子元素的未知属性仍不保留，只在保存前作为风险提示；未知元素与已知元数据的交错顺序不能完全保持（相对子节点位置保留）。
- 保存风险弹窗的「另存为副本」会将当前文档路径切换到副本（原文件保持不变），README 已说明；如希望保留当前路径，可后续调整交互。
- 备注窗口仍为纯文本编辑（有格式备注保存前确认）；T28 富文本备注常驻面板/表格未做。
- 本批未新增依赖；T01–T04 之外的数据安全（T12–T15）、层级编辑（T07）、多选/批量（T08/T09）、自动回归扩展（T78）等尚未实施。

### 下一步

- 继续 P0：T12（外部修改/重复打开）、T13（草稿恢复）、T15（异常写入失败路径）、T07（层级编辑）、T08/T09（多选与批量操作），随后 T16–T21；按批次更新清单、补测试与交接。
- T05 / T79 原版互操作与发布验收待真实 FreeMind 环境；T68 性能基线可在后续批次补测。
- 用户回来后确认提交/推送（待推送内容：既有 5d80a38、b2f3070 + 本批未提交改动）。
