# 打包与安装验证（T80 / T81）

本目录是 freemind-rs 发布打包的可复现脚本与验证说明。**v0.6.5 已正式发布**（2026-12-18T13:17:04Z，北京时间 2026-12-18 21:17:04；tag 指向 `f5d7528b98593112a2281c484a007d888d8cec1e`；[Release v0.6.5](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.5)）；发布工作流 run 50302009327（attempt 1）一次成功；tag main CI run 50301994747（attempt 1）三平台全部通过。v0.6.5 实际资产/校验和/验收见 [README](../README.md) 与 [CHANGELOG](../freemind-rs-plan/CHANGELOG.md)；v0.6.4（tag `57eb40a`，2026-12-18T00:33:25Z）及更早历史发布记录、资产表与全部 SHA-256 归档于 [RELEASES](../RELEASES.md)/[RELEASES_EN](../RELEASES_EN.md)；下方 v0.6.4 及更早的“当前正式发布”表述为历史记录。
当前切片覆盖 **Windows 可选安装包**、**三平台便携包的干净环境冒烟** 与 **SHA256SUMS 校验和**；当前正式发布为 v0.6.5（资产与校验和见 README/CHANGELOG 与第 2/6 节）；v0.6.5 包含 Android/窄屏底部状态栏适配与版本升级，v0.6.4 的应用图标/安全加固包含在其中（无新改动）；v0.6.4 及更早历史记录保留；既有未验证项（真实鼠标点击手测、Android 真机复测/SAF、Linux/macOS 性能等）保留。
Linux / macOS 仍没有安装包，Android 仍沿用原有 debug APK 构建。

> **v0.6.5 发布说明**：Android/窄屏底部状态栏适配（`532e48d`，仅 `src/ui/menus.rs`，+286/−91）与版本升级至 0.6.5（`versionCode 13`）。Android（含横屏）或逻辑宽度 <960dp 使用紧凑底栏，桌面宽屏保留键盘提示/统计/缩放原布局；手机隐藏桌面键盘快捷键提示，活动提示整行换行，左侧统计可截断，右侧固定 206dp 控件组 `-`/百分比/`+`/`适应`，底栏上下 4dp 呼吸空间并保留系统手势安全区；新增 1 项布局回归测试 `紧凑底栏在安卓与窄屏启用且缩放控件不挤压统计区`。v0.6.5 已发布，实际资产/校验和/验收见第 2/6 节与 README/CHANGELOG；v0.6.4 的应用图标与安全加固包含在 v0.6.5 中且无新改动（记录已归档于 RELEASES/CHANGELOG）；本机无 adb 设备，未另行真机复测，APK 由 Release 工作流从 tag `f5d7528` 构建并核验内容。

## 1. 现状与交付范围

| 项目 | 状态 | 说明 |
| --- | --- | --- |
| 既有四类发布资产 | 已随 v0.6.5 发布（v0.6.4 及更早历史保留） | Windows x64 zip、Linux x64 tar.gz、macOS ARM zip、Android debug APK，名称不变 |
| Windows 便携 zip | 已随 v0.6.5 发布（未签名） | `freemind-rs-windows-x86_64.zip`（5,454,818 B）；解压即用；含随包字体 OFL 许可文本 |
| Windows 安装包（可选） | 已随 v0.6.5 发布（未签名） | `freemind-rs-0.6.5-windows-x86_64-setup.exe`（6,779,069 B），按当前用户安装，版本取自 `Cargo.toml`；安装器使用应用图标 |
| SHA256SUMS | 已实现并随 v0.6.5 发布 | 发布 job 统一生成并上传，覆盖当次全部发布资产；v0.6.5 校验和见第 2/6 节；v0.6.4 及更早历史校验和保留 |
| Linux / macOS 安装包 | **未做** | 仅 Windows 安装切片；Linux/macOS 只有便携包，不声称全平台安装器完成 |
| Android APK | 不变 | 仍为 debug 签名、实验性构建；未带字体 OFL 许可文件 |
| 代码签名 | 未做 | `freemind-rs.exe` 与 Windows 安装包都未做 Authenticode 签名（NotSigned）；不伪造签名状态 |
| 现有代码测试 | 当前 v0.6.5 静态 524 项（3 ignored；v0.6.4 发布时 523，新增 1 项底栏布局回归测试 `紧凑底栏在安卓与窄屏启用且缩放控件不挤压统计区`）；Windows 520 passed/3 ignored（运行 523 项）；Linux Ubuntu 与 macOS 519 passed/3 ignored（运行 522 项） | 打包脚本不涉及 `src/`；v0.6.5 发布工作流 run 50302009327（attempt 1）一次成功；tag main CI run 50301994747（attempt 1）三平台通过，Linux job 的 `perf`/`screenshot` 特性检查已实际执行并成功；i18n 2164 条（静态 1695 + 模板 469；与 v0.6.4 同值）；v0.6.4 及更早测试/CI 历史见 CHANGELOG 与 RELEASES |
| v0.5.1（历史，已正式发布） | 2026-12-16T20:31:51Z，tag 指向 `da4607a`；发布工作流 run 49896732520 attempt 1 一次成功；v0.5.1 tag `da4607a` 的 CI run 49898139558 attempt 1 三平台通过 | v0.5.1 发布时 `main`/`origin/main` 为 `da4607a`（已推送）；本次发布后文档提交仅改文档，不改变 tag 发布代码或资产；v0.5.0 历史资产与发布记录保留；T81 仍仅 Windows 安装包范围 |
| v0.5.2（历史，已正式发布） | 2026-12-17T03:47:21Z，北京时间 2026-12-17 11:47:21；tag 指向 `74756be`；发布工作流 run 49969713132 attempt 1 一次成功；v0.5.2 发布时 main CI run 49970620695 attempt 1 三平台全部通过（macOS 1m54s、Ubuntu 1m20s、Windows 1m44s） | v0.5.2 发布时 `main`/`origin/main` 为 `74756be`（已推送）；T46 折叠修复 `f89c303` 已随 v0.5.2 发布；v0.5.2 新资产与校验和见第 2/6 节；v0.5.1/v0.5.0 历史保留；本次发布后文档提交仅改文档，不改变 tag 发布代码 `74756be` 或资产 |
| v0.6.0（历史，已正式发布） | 2026-12-17T05:13:38Z，北京时间 2026-12-17 13:13:38；tag 指向 `f2cb685`；发布工作流 run 49980316902 最终成功但非一次成功（attempt 1 Android 在 Assemble Android debug APK 因 Maven Central HTTP 429 失败、attempt 2 重跑成功；仅历史）；v0.6.0 发布时 main CI run 49982159462 attempt 1 三平台通过 | v0.6.0 发布时 `main`/`origin/main` 为 `f2cb685`；v0.6.0 资产/校验和/验收见第 2/6 节历史及 CHANGELOG；v0.6.0/v0.5.2/v0.5.1/v0.5.0 历史保留；本次 v0.6.1 发布后文档提交仅改文档，不改变 tag 发布代码 `b44b796` 或资产 |
| v0.6.1（历史） | 2026-12-17T07:47:22Z，北京时间 2026-12-17 15:47:22；tag 指向 `b44b7968e0911326e37018b8cd7361e8408d9b0f`；发布工作流 run 50002169503 首次尝试（attempt 1）一次成功、无失败重试（Android/Linux/Windows/macOS 构建打包、便携包冒烟、Windows 安装生命周期、上传与 Publish 全部通过）；当前 `main`/`origin/main` 为 `b44b796`，其 CI run 50004141601（attempt 1）三平台全部通过（Ubuntu/macOS 510/3、Windows 511/3） | v0.6.1 实际资产/校验和/验收见第 2/6 节（README 99,914 B；v0.6.0 为 88,884 B）；T36/T37/T40 等既有状态保持，T46、批次 21 五项 P1 功能与批次 22 图标选择小窗 `[x]` 带限制并已随 v0.6.1 发布；T57/T59/T60/T79/T80/T81 保持 `[x]`（原有限制不变；T81 仅 Windows 安装包范围；v0.6.1 再发布/再验收已更新）；T73 可选离线拼写检查未实现；v0.6.0/v0.5.2/v0.5.1/v0.5.0 历史保留；本次发布后文档提交仅改文档，不改变 tag 发布代码 `b44b796` 或资产 |
| v0.6.2（历史，已正式发布） | 2026-12-17T10:47:18Z，北京时间 2026-12-17 18:47:18；tag 指向 `9f02482f9dc38a4447bc45b6d1e628d9c6f3351b`；发布工作流 run 50031317278 attempt 2 成功（attempt 1 macOS runner 排队取消后重跑）；tag main CI run 50031303286 最终三平台通过（macOS 经 runner 排队取消后重跑） | v0.6.2 实际资产/校验和/验收见 README 与 CHANGELOG；新增逐层收起/逐层展开按钮与 app.rs 模块化拆分；测试静态 518/3 ignored（Windows 514/3、Linux/macOS 513/3）；i18n 2164；实际资产见 README/CHANGELOG |
| v0.6.3（历史，已正式发布，归档） | 2026-12-17T14:20:33Z，北京时间 2026-12-17 22:20:33；tag 指向 `e3fbbc8c41c3f7adb0993c0834c0edcde97fb3f9`；发布工作流 run 50071000028（attempt 1）一次成功；tag main CI run 50070985325（attempt 1）三平台通过（Ubuntu/macOS 514 passed/3 ignored，运行 517 项；Windows 515 passed/3 ignored，运行 518 项） | v0.6.3 实际资产/校验和/验收见 README、CHANGELOG 与第 2/6 节；包含 `src/ui.rs` 拆分为 `src/ui/` 7 个子模块、`rich.rs`/`import.rs` 健壮性修复、Linux CI `perf`/`screenshot` 特性检查、README 历史发布归档到 RELEASES/RELEASES_EN；测试静态 519/3 ignored；i18n 2164；v0.6.2 及更早历史记录、资产表与 SHA-256 保留 |
| v0.6.4（历史，已正式发布，归档） | 2026-12-18T00:33:25Z，北京时间 2026-12-18 08:33:25；tag 指向 `57eb40a9cadea5812539768387fb7e5efbd4eb64`；发布工作流 run 50191029390（attempt 1）一次成功；tag main CI run 50190989971（attempt 1）三平台通过（Windows 519 passed/3 ignored，运行 522 项；Ubuntu/macOS 518 passed/3 ignored，运行 521 项） | v0.6.4 实际资产/校验和/验收见 README、CHANGELOG 与第 2/6 节；包含安全加固（`6ce6494`）、应用图标补齐（`8732567`）、发布文档整理（`3ad6be8`/`3aeb2eb`/`57eb40a`）；测试静态 523/3 ignored；i18n 2164；v0.6.3 及更早历史记录、资产表与 SHA-256 保留 |
| v0.6.5（当前正式发布） | 2026-12-18T13:17:04Z，北京时间 2026-12-18 21:17:04；tag 指向 `f5d7528b98593112a2281c484a007d888d8cec1e`；发布工作流 run 50302009327（attempt 1）一次成功；tag main CI run 50301994747（attempt 1）三平台通过（Windows 520 passed/3 ignored，运行 523 项；Ubuntu/macOS 519 passed/3 ignored，运行 522 项） | v0.6.5 实际资产/校验和/验收见 README、CHANGELOG 与第 2/6 节；包含 Android/窄屏底部状态栏适配（`532e48d`）、版本升级（`2cbce47`）、发布文档整理（`d518cd6`/`f5d7528`）；v0.6.4 应用图标与安全加固包含其中（无新改动）；测试静态 524/3 ignored；i18n 2164；v0.6.4 及更早历史记录、资产表与 SHA-256 保留 |

T57 起程序内嵌 Noto Sans SC 字体（SIL OFL 1.1，见 `assets/fonts/README.md`）。
为避免发布包缺失字体许可声明，三平台便携包与 Windows 安装包均已随 v0.5.2 携带（v0.5.1/v0.5.0 同样携带）
`licenses/OFL-NotoSansSC.txt`（Android APK 的打包不在本切片内，未改，仍缺该许可文件）。

安装包文件名中的 `<版本>` 由 `packaging/windows/build-installer.ps1` 从仓库根 `Cargo.toml` 的
`[package] version` 读取后传给 Inno Setup 编译器，脚本与工作流中不硬编码发布版本。
`-TestVersionOverride` 只供本地/CI 的升级路径测试临时构建高版本安装包，不会回写 `Cargo.toml`，
CI 正式产物不使用该参数。

## 2. 发布资产与校验和

v0.6.5 实际发布资产（当前正式发布；`release.yml` 的 release job 汇总后上传，完整字节数/SHA-256 见第 6 节；README 83,042 B；v0.6.4 及更早历史资产与校验和见第 6 节与 [RELEASES](../RELEASES.md)）：

- `freemind-rs-windows-x86_64.zip`（5,454,818 B；便携；含 `licenses/OFL-NotoSansSC.txt`）
- `freemind-rs-0.6.5-windows-x86_64-setup.exe`（6,779,069 B；Windows 安装包）
- `freemind-rs-linux-x86_64.tar.gz`（7,139,146 B；便携；含 `licenses/OFL-NotoSansSC.txt`）
- `freemind-rs-macos-arm64.zip`（5,231,103 B；便携；含 `licenses/OFL-NotoSansSC.txt`）
- `freemind-rs-0.6.5-android-debug.apk`（21,621,197 B；Android debug，未带 OFL 许可文件）
- `SHA256SUMS`（500 B；`<sha256>  <文件名>`，LF 换行，按文件名排序；SHA-256 `a71144366b0b143610d6f60dfb1f2a62eba38bfe575b61fb8dcbb7c539e2346b`）

资产下载后已核验：字节数/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check` 及 GitHub API digest 一致。

校验方式：

```bash
# Linux / macOS（发布 job 已自动执行一次）
sha256sum -c SHA256SUMS
# 或
shasum -a 256 -c SHA256SUMS

# 跨平台（脚本自带 --check，不需要 sha256sum）
python packaging/generate_checksums.py <资产目录> --check
```

生成脚本 `packaging/generate_checksums.py` 用 Python 分块计算 SHA-256，三平台一致；
生成时不会把 `SHA256SUMS` 自身计入，`--check` 会同时检查缺失文件、哈希不符与未列入校验和的多余文件。
本地重新生成：`python packaging/generate_checksums.py <资产目录>`。

## 3. Windows 安装包行为（T81）

脚本：`packaging/windows/freemind-rs.iss`（要求 Inno Setup 6.3+；安装脚本优先复用已安装版本，
否则下载固定 6.7.3 并校验 SHA-256）；构建脚本：`packaging/windows/build-installer.ps1`；
工具安装：`packaging/windows/install-inno-setup.ps1`。

- **按用户安装**：`PrivilegesRequired=lowest`，默认安装到 `%LOCALAPPDATA%\Programs\freemind-rs`，
  只写 HKCU 与当前用户目录，不请求管理员权限、不写 HKLM。
- **安装内容**：`freemind-rs.exe`、示例 `demo.mm`、`README.md`、`LICENSE` 与
  `licenses\OFL-NotoSansSC.txt`（便携 zip 内容一致 + 字体许可）。
  安装向导界面为英文（官方 Inno Setup 6.7.3 未附简体中文语言文件），任务说明为中文；不影响应用界面语言。
- **可选任务（均默认不勾选）**：
  - `创建桌面快捷方式`：默认不创建；开始菜单快捷方式始终创建，卸载时删除。
  - `.mm` 关联：仅当用户勾选时才登记。
- **`.mm` 关联与回退规则**：
  - 在 HKCU 下登记 ProgID `FreemindRs.mm`（打开命令 `"<安装目录>\freemind-rs.exe" "%1"`）与
    `Software\Classes\.mm\OpenWithProgids\FreemindRs.mm`，让资源管理器“打开方式”出现本程序。
  - **不覆盖已有默认程序**：仅当 HKCU 没有 `.mm` 的 `UserChoice`、且系统（`HKCR\.mm` 合并视图）
    没有其他默认程序时，才把 `HKCU\Software\Classes\.mm` 的默认值写为 `FreemindRs.mm`；
    已有默认程序时只登记“打开方式”，原默认程序保持不变。
  - **可取消**：再次运行安装器/升级时取消勾选该任务，安装器会主动撤销本程序此前留下的 ProgID、
    `OpenWithProgids` 值与“仅指向本程序”的默认值（Inno 6.7 对同一 AppId 采用原地更新并追加卸载日志，
    不会先运行旧卸载器，因此取消关联由安装器代码显式清理）；不触碰其他程序登记与 `UserChoice`。
  - **卸载回退**：卸载器只移除本程序自己的 ProgID、`OpenWithProgids` 值和仍指向本程序的 `.mm` 默认值，
    其他程序的关联、Windows 设置中由用户选择的默认程序都不动。
- **升级保留数据**：固定 `AppId` 与 `UsePreviousAppDir/UsePreviousGroup/UsePreviousTasks`；
  升级沿用原安装目录，不读写 `%APPDATA%\freemind-rs\`（`prefs.txt`、`session.json`，见 `src/app.rs` 的
  `config_dir`）与用户地图文档。Inno 安装器不管理这些用户数据。
- **卸载只删程序文件**：删除安装目录中由安装器安装的文件/目录、开始菜单快捷方式（及可选桌面快捷方式）、
  卸载项与本程序关联登记；不删除 `%APPDATA%\freemind-rs`、用户地图/备份与其他用户文件。
- **签名状态**：`freemind-rs.exe` 与安装包均**未签名**。Windows 首次运行可能出现 SmartScreen 提示；
  安装包内写入的 `VersionInfo` 只是版本元数据，不是数字签名。
- **进程/权限**：`CloseApplications=yes` 在覆盖升级时请求关闭正在运行的本程序，`RestartApplications=no`；
  安装器向导中的“运行 freemind-rs”选项在静默安装（`/VERYSILENT`）下跳过，不会阻塞自动化。

## 4. 本地可重复验证

环境要求：Windows 10/11 x64、PowerShell 7+（Windows PowerShell 5.1 亦可，脚本文件为 UTF-8 BOM）、
Rust 工具链、Python 3.9+；构建安装包需要 Inno Setup 6.3+（脚本可自动下载固定 6.7.3 并按用户安装）。

```powershell
# 1) 构建 release 可执行文件
cargo build --release --locked

# 2) 构建 Windows 便携 zip（与 release.yml 一致；也可手工解压已下载 zip 后用 verify_package.py 验证）
New-Item -ItemType Directory -Force package/licenses | Out-Null
Copy-Item target/release/freemind-rs.exe, assets/demo.mm, README.md, LICENSE package/
Copy-Item assets/fonts/OFL-NotoSansSC.txt package/licenses/
Compress-Archive -Path package/* -DestinationPath freemind-rs-windows-x86_64.zip -Force
python packaging/verify_package.py freemind-rs-windows-x86_64.zip --work-root <临时目录>

# 3) 准备 Inno Setup（若已装 6.3+ 会跳过下载）并构建安装包（输出在仓库根目录）
./packaging/windows/install-inno-setup.ps1
./packaging/windows/build-installer.ps1
# 产物：freemind-rs-<Cargo.toml 版本>-windows-x86_64-setup.exe

# 4) 端到端验证安装 / 关联 / 升级 / 取消关联 / 卸载（只操作临时目录与当前用户自己的 HKCU 项）
./packaging/windows/test-installer.ps1 `
  -Installer (Get-ChildItem freemind-rs-*-windows-x86_64-setup.exe | Select-Object -First 1).FullName `
  -WorkRoot <临时目录> -Keep

# 5) 校验和（对任意发布资产目录）
python packaging/generate_checksums.py <资产目录>
python packaging/generate_checksums.py <资产目录> --check
```

说明：

- `verify_package.py` 也可验证已解压/已安装目录：`python packaging/verify_package.py --dir <目录>`。
  它在干净临时目录内的中文空格路径下解压，检查唯一可执行文件、`demo.mm`（FreeMind XML）、`README.md`、
  `LICENSE`（MIT）、`OFL-NotoSansSC.txt`（SIL Open Font License）非空且内容匹配，运行 `--help`
  （退出码 0，输出含 `freemind-rs` 与 `--export`），再以 `--export html` 从包内示例导出到中文文件名/路径
  并检查 HTML 非空；全程超时保护、不启动 GUI。
- `test-installer.ps1` 的步骤与断言：
  1. 把安装包复制到中文/空格临时路径，静默安装到中文路径（勾选 `associate_mm`）；校验程序文件
     （含字体许可文本）、卸载项 `DisplayVersion`、`--help`/`--export` 冒烟、开始菜单快捷方式、
     ProgID/打开方式登记，以及既有 `.mm` 默认程序未被覆盖（或原本没有默认程序时写入了本程序）；
  2. 构建并用高版本测试安装包（默认 `99.0.0`）原地升级，校验版本更新、用户数据与关联保留；
  3. 再次运行安装器并用 `/TASKS=""` 取消关联，校验本程序登记被移除、默认关联回退、用户数据保留；
  4. 重新勾选关联，确认登记恢复；
  5. 静默卸载，校验程序文件/安装目录/快捷方式/卸载项/关联登记全部移除，
     而模拟的 `%APPDATA%\freemind-rs\prefs.txt`、`session.json` 与地图文档哈希不变。
  结束时自动兜底卸载并清理本测试创建的 HKCU 登记与开始菜单快捷方式；如测试前已存在同名快捷方式会先备份后恢复。
- 受限/沙箱环境下，启动安装器与写临时文件可能受宿主策略限制；把 `-WorkRoot` / `--work-root` 指到
  允许执行与写入的临时目录即可（脚本不依赖固定盘符或作者机器路径）。

## 5. CI 验证（release.yml）

`release.yml` 保留原有 `push: tags: v*` 与 `workflow_dispatch` 触发方式及 `contents` 权限结构，
在原三平台 `build` job 中追加：

1. `actions/setup-python@v5`（3.12）；原 `cargo test --locked` 与 `cargo build --release --locked` 不变。
2. Windows：`install-inno-setup.ps1`（优先复用已安装 Inno Setup 6.3+，GitHub windows runner 当前预装
   6.7.1；缺失时下载固定 6.7.3 并校验 SHA-256）→ `build-installer.ps1` 构建安装包。
3. 各平台打包后运行 `verify_package.py` 对相应便携包（含 `licenses/OFL-NotoSansSC.txt`）做干净中文路径冒烟。
4. Windows：`test-installer.ps1` 执行完整安装/关联/升级/取消关联/卸载生命周期验证。
5. Windows artifact 同时上传便携 zip 与安装包；Linux/macOS/Android artifact 与名称不变。
6. `release` job 增加 checkout 与 Python 后，先 `generate_checksums.py dist` 再 `--check` 与
   `sha256sum -c` 复核，最后仍由 `softprops/action-gh-release@v2` 上传 `dist/*`（含 `SHA256SUMS`）。

**v0.6.1 发布工作流（run 50002169503）实际验证**：run 50002169503 首次尝试（attempt 1）一次成功、无失败重试：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过。当前 `main`/`origin/main` 为 `b44b796`，其 CI run 50004141601（attempt 1）三平台全部通过（Ubuntu/macOS 510/3、Windows 511/3）。v0.6.1 资产与 SHA256SUMS 生成/校验/发布通过（见第 6 节）。以下为历史 v0.6.0 与 v0.5.2/v0.5.1/v0.5.0 的 CI 验证记录。

**v0.6.0 历史发布工作流（run 49980316902）实际验证**：run 49980316902 最终成功但**非一次成功**：attempt 1 时 Android 作业在 `Assemble Android debug APK` 失败（Gradle 配置阶段访问 Maven Central 拉取 `kotlin-stdlib`/`httpmime` 等收到上游 HTTP 429 Too Many Requests；同一 attempt 的 Linux/Windows/macOS 构建、便携包 smoke、Windows 安装生命周期与上传均成功，Release 未发布、tag 未移动）；重跑失败作业（attempt 2）后 Android 构建、APK 上传与 Publish GitHub Release 全部成功，三平台产物与 `SHA256SUMS` 生成/校验/发布通过；Windows 安装生命周期由 attempt 2 在 Publish 前 Verify Windows installer lifecycle 验证通过。v0.6.0 发布时 `main`/`origin/main` 为 `f2cb685`；其 CI run 49982159462（attempt 1）三平台全部通过（Ubuntu 1m25s、macOS 1m48s、Windows 2m4s；Ubuntu/macOS 509/3、Windows 510/3）。以下为 v0.5.2 与历史 v0.5.1/v0.5.0 的 CI 验证记录。

**v0.5.2 历史发布工作流（run 49969713132）实际验证**：`run 49969713132`（attempt 1）**一次成功**：Android、Windows、Linux、macOS 四构建 job 与 Publish GitHub Release 全部成功；上述 1–6 步（三平台便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/`--check`/`sha256sum -c`、发布上传）均由 CI 实际执行并通过；未发生首发失败或移标签。v0.5.2 发布时 `main`/`origin/main` 为 `74756be`；其 CI run 49970620695（attempt 1）三平台全部通过（macOS 1m54s、Ubuntu 1m20s、Windows 1m44s；Ubuntu/macOS 467/3、Windows 468/3）。以下为 v0.5.1 与历史 v0.5.0 的 CI 验证记录。

**v0.5.1 历史发布工作流（run 49896732520）实际验证**：

- `run 49896732520`（attempt 1）**一次成功**：Android、Windows、Linux、macOS 四构建 job 与 Publish GitHub Release 全部成功；上述 1–6 步（三平台便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/`--check`/`sha256sum -c`、发布上传）均由 CI 实际执行并通过；**未发生首发失败或移 tag**。
- v0.5.1 tag `da4607a` 的 main CI：run 49898139558（attempt 1）三平台全部通过（Ubuntu/macOS 466 passed/3 ignored，运行 469 项；Windows 467 passed/3 ignored，运行 470 项）。
- 仍属范围限制：真实跨发布版本升级未实测（CI 用 `99.0.0` 测试版本验证同 `AppId` 原地升级路径）；Authenticode 签名未做；Linux/macOS 无安装包；Android APK 未带 OFL 许可文件；T60（Windows `printto`/真实 CUPS/物理打印机未实测等）与 T81（仅 Windows 安装包范围）限制保留。

**v0.5.0 历史发布工作流（run 49874608103）实际验证**：

- `run 49874608103` **成功**：Android（修复后）、Windows、Linux、macOS 四构建 job 与 Publish GitHub Release 全部成功；上述 1–6 步（三平台便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/`--check`/`sha256sum -c`、发布上传）均由 CI 实际执行并通过。
- 首发 `run 49873126951` 仅 Android 因 `android/rust/Cargo.lock` 缺少 T57 新依赖（`--locked`）失败；Linux/Windows/macOS 构建与烟测通过但未创建 Release。修复 `ec33d2f` 同步 Android 锁文件（含 hanconv/pinyin/pdf-writer/ryu/subsetter 等），在未发布任何资产前将 v0.5.0 tag 从 `dc0d041` 移到 `ec33d2f` 重跑成功。
- Linux x64 / macOS ARM 便携包在对应 runner 的干净中文路径解压、运行与导出冒烟通过；release job 的 `SHA256SUMS` 生成、校验与上传通过；全新 GitHub runner 上 `.mm` 原本没有默认程序的分支由 `test-installer.ps1` 通过（本机 `.mm` 已有默认程序 `Freemind`，本地只实测了“保留既有默认程序”分支）。
- 仍属范围限制：真实跨发布版本升级未实测（CI 用 `99.0.0` 测试版本验证同 `AppId` 原地升级路径）；Authenticode 签名未做；Linux/macOS 无安装包；Android APK 未带 OFL 许可文件；最终 main CI run 49875694075：attempt 2 三平台 Test 全部通过（Linux：fmt + Clippy + test；Windows/macOS：test）；attempt 1 的 macOS Test 曾因排队 15 分钟无 runner 被系统取消（基础设施，不是断言失败），重试（attempt 2）成功；同提交 Release run 49874608103 成功。

## 6. 实测与发布验收记录（2026-12-17/18）

### v0.6.5 发布与资产验收（2026-12-18）

- GitHub Release [v0.6.5](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.5) 已正式发布（非草稿/非预发布），发布时间 **2026-12-18T13:17:04Z**（北京时间 2026-12-18 21:17:04）；v0.6.5 tag 指向 `f5d7528b98593112a2281c484a007d888d8cec1e`；当前正式发布改为 v0.6.5；v0.6.4（tag `57eb40a`，2026-12-18T00:33:25Z）及更早历史发布记录、资产表与 SHA-256 见 [RELEASES](../RELEASES.md)/[RELEASES_EN](../RELEASES_EN.md) 与下方记录。
- 发布工作流 run **50302009327（attempt 1）一次成功**：Windows、macOS、Linux、Android 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过，无失败重试；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- tag main CI run **50301994747（attempt 1）三平台全部通过**：Windows 520 passed/3 ignored（运行 523 项），Ubuntu/macOS 519 passed/3 ignored（运行 522 项）；静态 `#[test]` 524 项（3 ignored；v0.6.4 发布时 523，新增 1 项底栏布局回归测试）；Linux job 的 `perf`/`screenshot` 特性检查已实际执行并成功；本次发布后文档提交仅改文档与趋势图，不改变 tag 发布代码 `f5d7528` 或资产。
- 实际下载核验资产（字节数/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 一致；`SHA256SUMS` 500 B / `a71144366b0b143610d6f60dfb1f2a62eba38bfe575b61fb8dcbb7c539e2346b`）：
  - `freemind-rs-windows-x86_64.zip`：5,454,818 B；SHA-256 `6eff963120fe99d5cbf211954f046e6231c0a21634967af3c40c343b33fa951e`
  - `freemind-rs-0.6.5-windows-x86_64-setup.exe`：6,779,069 B；SHA-256 `3c13d38c498cdf96c279934ff0c493fd2f14eb4ccb81d9c72217cb79d4d658f2`
  - `freemind-rs-linux-x86_64.tar.gz`：7,139,146 B；SHA-256 `edefdc970f355a1637644424ccc9918e1f5082425700e602ff5ec0f294081349`
  - `freemind-rs-macos-arm64.zip`：5,231,103 B；SHA-256 `404ce0b5c64eb4cde1336e7af04bed8431af0509e3c4212c0c9dadd3114f77f7`
  - `freemind-rs-0.6.5-android-debug.apk`：21,621,197 B；SHA-256 `7c0d8882742ab28553139acaa97d459e2071e09de5e512bd5453124537ebeb15`
- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README（83,042 B；v0.6.4 为 82,240 B，v0.6.3 为 79,374 B）、`LICENSE`（1,071 B）、`demo.mm`（1,816 B）与 `licenses/OFL-NotoSansSC.txt`（4,387 B）；Windows 便携包在干净中文路径（含中文和空格）实际冒烟通过（`--help` exit 0、`--export html` exit 0 生成 33,122 B 离线 HTML，含 `<html`；本地提取复验）；便携包 exe 与安装器提取的 32×32 图标一致（logo；PNG 2,633 B / SHA-256 `2A1E6BA6DDAB61557A88CE57D87FCA833BC58870CB881A9EC18F1841B981CF85`）；Windows exe 8,902,656 B、Linux 二进制 13,697,960 B、macOS 二进制 7,978,768 B；Windows exe 与安装包未签名（NotSigned）；Android APK 为 `versionCode 13` / `versionName "0.6.5"`，仍 debug 签名且未带 OFL 文件，含 10 个 `ic_launcher`/`ic_launcher_round` mipmap 条目（5 档×2）与 `arm64-v8a`/`x86_64` 原生库，仅 legacy PNG 启动图标（未加自适应图标），构建自 tag `f5d7528`（含 `532e48d` 底部状态栏修复）；安装器仍由 Inno Setup 6.3+ 构建（要求 `assets/app-icon.ico` 存在）。
- 测试/资源：静态 `#[test]` 524 项（3 ignored；v0.6.4 发布时 523，新增 1 项底栏布局回归测试 `紧凑底栏在安卓与窄屏启用且缩放控件不挤压统计区`）；i18n 2164 条（静态 1695 + 模板 469；与 v0.6.4 同值）；本机无 adb 设备，未另行真机复测。
- 限制：未做独立安全审计；本机无 adb 设备，未另行真机复测；macOS 便携包仍是裸二进制，Finder 文件图标仍为系统默认（运行时 Dock 图标已设置）；Android 仅 legacy PNG 启动图标，未加自适应/主题图标；Windows exe/安装包未签名；Android APK 未带 OFL 许可文件；不声称全量 FreeMind 兼容。


### v0.6.4 发布与资产验收（2026-12-18）

- GitHub Release [v0.6.4](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.4) 已正式发布（非草稿/非预发布），发布时间 **2026-12-18T00:33:25Z**（北京时间 2026-12-18 08:33:25）；v0.6.4 tag 指向 `57eb40a9cadea5812539768387fb7e5efbd4eb64`；当前正式发布改为 v0.6.4；v0.6.3（tag `e3fbbc8`，2026-12-17T14:20:33Z）及更早历史发布记录、资产表与 SHA-256 见 [RELEASES](../RELEASES.md)/[RELEASES_EN](../RELEASES_EN.md) 与下方记录。
- 发布工作流 run **50191029390（attempt 1）一次成功**：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过，无失败重试；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- tag main CI run **50190989971（attempt 1）三平台全部通过**：Windows 519 passed/3 ignored（运行 522 项），Ubuntu/macOS 518 passed/3 ignored（运行 521 项）；静态 `#[test]` 523 项（3 ignored）；Linux job 的 `perf`/`screenshot` 特性检查已实际执行并成功；本次发布后文档提交仅改文档与趋势图，不改变 tag 发布代码 `57eb40a` 或资产。
- 实际下载核验资产（字节数/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 一致；`SHA256SUMS` 500 B / `ddd005ff81e8cace6b0ad2526d6a548582f99dedf9d4c30e1510e0ae962bffb9`）：
  - `freemind-rs-windows-x86_64.zip`：5,454,272 B；SHA-256 `dadf52de965588d65f513145777e381e0b74e4a44549653d01737b72df31c23d`
  - `freemind-rs-0.6.4-windows-x86_64-setup.exe`：6,778,190 B；SHA-256 `dd7b392f066899577863ad2709124a2850575dcd9f576627a974fbb72b2ce414`
  - `freemind-rs-linux-x86_64.tar.gz`：7,135,884 B；SHA-256 `b9690fd65d7f8f847f94f3ee3d5580b38a2674f0b006c4edfac8f28cbceec151`
  - `freemind-rs-macos-arm64.zip`：5,229,966 B；SHA-256 `e48e3c9dc7d213e460700d649cc865e9bf0b3a96ad0f9e3ac844303f1d691c09`
  - `freemind-rs-0.6.4-android-debug.apk`：21,618,589 B；SHA-256 `653ffae6080a8a705a5255e8c9e26f84a75876c21a891c749c60a58835b98b2d`
- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README（82,240 B；v0.6.3 为 79,374 B）、`LICENSE`（1,071 B）、`demo.mm`（1,816 B）与 `licenses/OFL-NotoSansSC.txt`（4,387 B）；Windows 便携包在干净中文路径（含中文和空格）实际冒烟通过（`--help` exit 0、`--export html` exit 0 生成 33,122 B 离线 HTML，含 `<html`；本地提取复验）；便携包 exe 与安装器提取的 32×32 图标一致（logo；PNG 2,633 B / SHA-256 `2A1E6BA6DDAB61557A88CE57D87FCA833BC58870CB881A9EC18F1841B981CF85`）；Windows exe 8,900,096 B、macOS 二进制 7,978,752 B、Linux 二进制 13,695,400 B；Windows exe 与安装包未签名（NotSigned）；Android APK 为 `versionCode 12` / `versionName "0.6.4"`，仍 debug 签名且未带 OFL 文件，含 10 个 `ic_launcher`/`ic_launcher_round` mipmap 条目（5 档×2）与 `arm64-v8a`/`x86_64` 原生库，仅 legacy PNG 启动图标（未加自适应图标）；安装器仍由 Inno Setup 6.3+ 构建（要求 `assets/app-icon.ico` 存在）。
- 测试/资源：静态 `#[test]` 523 项（3 ignored；v0.6.3 发布时 519，新增 4 项安全回归测试：`percent_decode面对中文与非法百分号不panic`、`zip解压拦截超限声明与deflate伪造大小炸弹`、`t60_windows打印参数校验与过期临时pdf清理`、`data_uri非ascii与含百分号中文路径不panic且图片缓存有界淘汰`）；i18n 2164 条（静态 1695 + 模板 469；与 v0.6.3 同值）。
- 限制：未做独立安全审计；macOS 便携包仍是裸二进制，Finder 文件图标仍为系统默认（运行时 Dock 图标已设置）；Android 仅 legacy PNG 启动图标，未加自适应/主题图标；Windows exe/安装包未签名；Android APK 未带 OFL 许可文件；不声称全量 FreeMind 兼容。


### v0.6.3 发布与资产验收（2026-12-17）

- GitHub Release [v0.6.3](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.3) 已正式发布（非草稿/非预发布），发布时间 **2026-12-17T14:20:33Z**（北京时间 2026-12-17 22:20:33）；v0.6.3 tag 指向 `e3fbbc8c41c3f7adb0993c0834c0edcde97fb3f9`；当前正式发布改为 v0.6.3；v0.6.2（tag `9f02482`，2026-12-17T10:47:18Z）及更早历史发布记录、资产表与 SHA-256 见 [RELEASES](../RELEASES.md)/[RELEASES_EN](../RELEASES_EN.md)。
- 发布工作流 run **50071000028（attempt 1）一次成功**：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过，无失败重试；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- tag main CI run **50070985325（attempt 1）三平台全部通过**：Ubuntu/macOS 514 passed/3 ignored（运行 517 项），Windows 515 passed/3 ignored（运行 518 项）；静态 `#[test]` 519 项（3 ignored）；Linux job 的 `perf`/`screenshot` 特性检查已实际执行并成功；本次发布后文档提交仅改文档，不改变 tag 发布代码 `e3fbbc8` 或资产。
- 实际下载核验资产（字节数/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check`、本地逐文件哈希与 GitHub API digest 一致；`SHA256SUMS` 500 B / `3621fe7b48635cd66a664f9f7bd0c21f5f1ab7e88365a1aef1bffd51cfd383a0`）：
  - `freemind-rs-windows-x86_64.zip`：5,080,824 B；SHA-256 `f467e667115ed8e8c0db06bf083cb8a079effc86cbffef22b8ec548a1308110e`
  - `freemind-rs-0.6.3-windows-x86_64-setup.exe`：6,215,241 B；SHA-256 `82f82541f934a5bd017d97b3cea2410f2bd8868de4efb523196c31fecdc2248b`
  - `freemind-rs-linux-x86_64.tar.gz`：6,895,113 B；SHA-256 `12d023c9529b10a8f09c9f24bab9127c9adca5433560d1f153f31faac173cbe2`
  - `freemind-rs-macos-arm64.zip`：4,984,402 B；SHA-256 `04aa42b2ca5154c16000bff752629f20351fb56f4d7dc83c7adf43859b0436c0`
  - `freemind-rs-0.6.3-android-debug.apk`：21,402,139 B；SHA-256 `39f4da0652f5d242ba20608f5833e01e39b85b4f44cab0cdb25da45430a96e0a`
- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README（79,374 B；v0.6.2 为 106,507 B）、LICENSE、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help` exit 0、`--export html` exit 0 生成 33,122 B 离线 HTML；本地提取复验）；Windows exe 与安装包未签名（NotSigned）；Android APK 仍 debug 签名且未带 OFL 文件。
- 测试/资源：静态 `#[test]` 519 项（3 ignored；v0.6.2 发布时 518，新增 1 项 `import` 测试 `t54_截断中央目录不panic`）；i18n 2164 条（静态 1695 + 模板 469；v0.6.2 同为 2164）。


### v0.6.1 发布与资产验收（2026-12-17）

- GitHub Release [v0.6.1](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.1) 已正式发布（非草稿/非预发布），发布时间 **2026-12-17T07:47:22Z**（北京时间 2026-12-17 15:47:22）；v0.6.1 tag 指向 `b44b7968e0911326e37018b8cd7361e8408d9b0f`；当前正式发布改为 v0.6.1；v0.6.0（tag 指向 `f2cb685`，2026-12-17T05:13:38Z，资产/校验和表；其发布工作流 49980316902 attempt 1 Maven 429→attempt 2 重试仅历史保留）、v0.5.2（tag 指向 `74756be`）、v0.5.1 与 v0.5.0 历史发布记录保留。
- 发布工作流 run **50002169503 首次尝试（attempt 1）一次成功、无失败重试**：Android APK、Linux、Windows、macOS 构建/打包、便携包冒烟、Windows 安装生命周期验证、上传与 Publish GitHub Release 全部通过；Windows 安装/升级/保留数据/取消关联/卸载生命周期由发布工作流在 Publish 前验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- 当前 `main`/`origin/main` 为 `b44b796`；其 main CI run **50004141601（attempt 1）三平台全部通过**（Ubuntu/macOS 510 passed/3 ignored，运行 513 项；Windows 511 passed/3 ignored，运行 514 项）；本次发布后文档提交仅改文档，不改变 tag 发布代码 `b44b796` 或资产。
- 版本升级（`84a049a`，包含在 v0.6.1 tag `b44b796` 中）：`Cargo.toml`/`android/rust/Cargo.toml` 为 `0.6.1`；`Cargo.lock`/`android/rust/Cargo.lock` 中 `freemind-rs`/`freemind-rs-android` 为 `0.6.1`；`android/app/build.gradle` 为 `versionCode 9` / `versionName "0.6.1"`；Android debug APK 为 versionCode 9/versionName 0.6.1，随 v0.6.1 发布（仍 debug 签名且未带 OFL）。
- 实际下载核验资产（字节数/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check` 及 GitHub API digest 一致；`SHA256SUMS` 500 B / `0afd18f440daacd1675d12663c9474817e6a5ffa6c92956fce5667857c6f814b`）：
  - `freemind-rs-windows-x86_64.zip`：5,086,534 B；SHA-256 `56f71ca4fae3dafbf0575f999815552bd3d222214734613938da7d67a70e6afe`
  - `freemind-rs-0.6.1-windows-x86_64-setup.exe`：6,218,129 B；SHA-256 `2b1084d290e6c111511627c290de2455c5673d0e64d8e2944418ced0a98fdd76`
  - `freemind-rs-linux-x86_64.tar.gz`：6,896,262 B；SHA-256 `d228626fbd74447fbc150e04795c49d4bd3e6be4c987fa99694fbcbf7d5156c5`
  - `freemind-rs-macos-arm64.zip`：4,990,914 B；SHA-256 `6043d30ae64de54e436ccfc39d2f0fe372fe1066ba512072e22d3dc2b026f523`
  - `freemind-rs-0.6.1-android-debug.apk`：21,380,987 B；SHA-256 `b0d5e31f3b7c9421dbd7cae25a294e46b4c8f483ad50b43957397eceb8e7ab8e`
- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README（99,914 B；v0.6.0 为 88,884 B）、LICENSE、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Windows exe 与安装包**未签名（NotSigned）**（SmartScreen 提示），macOS 便携包未签名；Android APK 仍 debug 签名且**未带 OFL 许可文件**；Linux/macOS 无安装器；T81 仅 Windows 安装包范围，**不是全平台安装包**；v0.6.1 图标选择小窗限制保留（无真实鼠标点击/屏幕截图手测、仅无头渲染+领域测试；无方向键/Enter/描述条；单击保持打开；首次右上；无 Esc/最近/收藏；调色板上限 240；顶部旧菜单被小窗开关取代）；v0.6.0 全部既有功能限制不变。
- 测试与 i18n：静态 `#[test]` 515 项（3 ignored；v0.6.0 为 514，新增 1 项应用测试 `t_icon_picker_小窗命令渲染与只读不改文档`）；Windows 本机/CI 511 passed、3 ignored（运行 514 项）；Linux Ubuntu 与 macOS CI 510 passed、3 ignored（运行 513 项）；i18n 2156 条（静态 1687 + 模板 469；v0.6.0 为 2147=1678+469，新增 9 静态、0 模板；v0.5.2 为 1876=1489+387；v0.5.0 实际 1867 条，旧 1833 已纠正）。
- 验收状态：T79/T80/T81 保持 `[x]`（T81 仅 Windows 安装包范围；v0.6.1 已正式发布并完成再发布验收：发布工作流 run 50002169503 attempt 1 一次成功；当前 main CI run 50004141601 attempt 1 三平台全部通过；资产/校验和核验与 Windows 便携包本地干净中文路径冒烟通过）；T36/T37/T40 等既有状态保持；T46、批次 21 五项 P1 功能与批次 22 图标选择小窗 `[x]` 带限制并已随 v0.6.1 发布；T57/T59/T60 `[x]` 带限制（T60 原限制保留）；T73 可选离线拼写检查未实现；T05–T78 既有状态不变；v0.6.0/v0.5.2/v0.5.1/v0.5.0 历史发布记录、资产表与校验和保留；不声称全量 FreeMind 兼容或真实硬件/真实 GUI 已验收。

### v0.6.0 历史发布与资产验收（2026-12-17）

- GitHub Release [v0.6.0](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.6.0) 已正式发布（非草稿/非预发布），发布时间 **2026-12-17T05:13:38Z**（北京时间 2026-12-17 13:13:38）；v0.6.0 tag 指向 `f2cb685`；当前正式发布改为 v0.6.0；v0.5.2（tag 指向 `74756be`，资产/校验和表）、v0.5.1 与 v0.5.0 历史发布记录保留。
- 发布工作流 run **49980316902 最终成功但非一次成功**：attempt 1 时 Android 作业在 `Assemble Android debug APK` 失败（Gradle 配置阶段访问 Maven Central 拉取 `kotlin-stdlib`/`httpmime` 等收到上游 HTTP 429 Too Many Requests；同一 attempt 的 Linux/Windows/macOS 构建、便携包 smoke、Windows 安装生命周期与上传均成功，Release 未发布、tag 未移动）；重跑失败作业 attempt 2 后 Android 构建、APK 上传与 Publish GitHub Release 全部成功，三平台产物与 `SHA256SUMS` 生成/校验/发布通过；Windows 安装生命周期由 attempt 2 在 Publish 前 Verify Windows installer lifecycle 验证通过；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- v0.6.0 发布时 `main`/`origin/main` 为 `f2cb685`；其 CI run **49982159462（attempt 1）三平台全部通过**（Ubuntu 1m25s、macOS 1m48s、Windows 2m4s；Ubuntu/macOS 509 passed/3 ignored，运行 512 项；Windows 510 passed/3 ignored，运行 513 项）；本次发布后文档提交仅改文档，不改变 tag 发布代码 `f2cb685` 或资产。
- 版本升级（`8e2c442`，包含在 v0.6.0 tag `f2cb685` 中）：`Cargo.toml`/`android/rust/Cargo.toml` 为 `0.6.0`；`Cargo.lock`/`android/rust/Cargo.lock` 中 `freemind-rs`/`freemind-rs-android` 为 `0.6.0`；`android/app/build.gradle` 为 `versionCode 8` / `versionName "0.6.0"`；Android debug APK 为 versionCode 8/versionName 0.6.0，随 v0.6.0 发布（仍 debug 签名且未带 OFL）。
- 实际下载核验资产（字节数/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check` 及 GitHub API digest 一致；`SHA256SUMS` 500 B / `059a808e820e7df3c87024fe578b9d571d6bad2e8d887f86e0bb009b227743df`）：
  - `freemind-rs-windows-x86_64.zip`：5,081,759 B；SHA-256 `eae67aa20b25df3889e50b96ab5b162babacb36493993b2e7fd3d1e8b4eb3a72`
  - `freemind-rs-0.6.0-windows-x86_64-setup.exe`：6,216,181 B；SHA-256 `4e8e7b84f2f022293b48ccbb3f5bb873036b95d8305c9e1331da0aea069cbf82`
  - `freemind-rs-linux-x86_64.tar.gz`：6,892,652 B；SHA-256 `b8f946c2c4ec8a4d061796b5c1c67e6129df0e919f672b60427b396f54d31dc8`
  - `freemind-rs-macos-arm64.zip`：4,986,486 B；SHA-256 `82229a32e8eec48f3b3463c3db03cbd5d1ca73bbd073f5b07fdb24cbe216f8b9`
  - `freemind-rs-0.6.0-android-debug.apk`：21,376,139 B；SHA-256 `1b7d6effc2f8b72e94575380fb37bbcf057b3e5fc18ef51ac15414fd3bddec5e`
- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README（88,884 B）、LICENSE、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL 存在）；Windows exe 与安装包**未签名（NotSigned）**（SmartScreen 提示），macOS 便携包未签名；Android APK 仍 debug 签名且**未带 OFL 许可文件**；Linux/macOS 无安装器；T81 仅 Windows 安装包范围，**不是全平台安装包**。
- 测试与 i18n：静态 `#[test]` 514 项（3 ignored；v0.5.2 为 472，新增 42 = 属性 13 + 多选 8 + patterns 8 + 克隆 6 + 过滤 7）；Windows 本机/CI 510 passed、3 ignored（运行 513 项）；Linux Ubuntu 与 macOS CI 509 passed、3 ignored（运行 512 项）；i18n 2147 条（静态 1678 + 模板 469；v0.5.2 为 1876=1489+387，新增 271；v0.5.0 实际 1867 条，旧 1833 已纠正）。
- 验收状态：T79/T80/T81 保持 `[x]`（T81 仅 Windows 安装包范围；v0.6.0 已正式发布并完成再发布验收：发布工作流 run 49980316902 attempt 1 Android HTTP 429 失败、attempt 2 重跑成功；v0.6.0 发布时 main CI run 49982159462 attempt 1 三平台全部通过；资产/校验和核验与 Windows 便携包本地干净中文路径冒烟通过）；T46 与批次 21 五项 P1 功能 `[x]` 带限制并已随 v0.6.0 发布；T57/T59/T60 `[x]` 带限制（T60 原限制保留）；T73 可选离线拼写检查未实现；T05–T78 既有状态不变；v0.5.2/v0.5.1/v0.5.0 历史发布记录与资产表保留；不声称全量 FreeMind 兼容或真实硬件/真实 GUI 已验收。

### v0.5.2 发布与资产验收（2026-12-17）

- GitHub Release [v0.5.2](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.2) 已正式发布（非草稿/非预发布），发布时间 **2026-12-17T03:47:21Z**（北京时间 2026-12-17 11:47:21）；v0.5.2 tag 指向 `74756be`；当前正式发布改为 v0.5.2；v0.5.1（tag 指向 `da4607a`，资产/校验和表）与 v0.5.0 历史发布记录保留。
- 发布工作流 run **49969713132**（attempt 1）**一次成功**（Android、Windows、Linux、macOS 四构建 job 与 Publish GitHub Release 全部成功；Windows/Linux/macOS 便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验/上传均成功）；**未发生首发失败或移标签**。Windows 安装生命周期由该 run 的 Verify Windows installer lifecycle 验证成功；Linux/macOS 无安装器，T81 仅 Windows 安装包范围。
- v0.5.2 发布时 `main`/`origin/main` 为 `74756be`；其 CI run **49970620695（attempt 1）三平台全部通过**（macOS 1m54s、Ubuntu 1m20s、Windows 1m44s；Ubuntu/macOS 467 passed/3 ignored，运行 470 项；Windows 468 passed/3 ignored，运行 471 项）。`f89c303` 的 CI run 49961554866（attempt 1）三平台全部通过；`eb78791` 仅版本号/锁文件、尚无单独 CI（本机英文 locale 468/3）；本次发布后文档提交仅改文档，不改变 tag 发布代码 `74756be` 或资产。
- 版本升级（`eb78791`，包含在 v0.5.2 tag `74756be` 中）：`Cargo.toml`/`android/rust/Cargo.toml` 为 `0.5.2`；`Cargo.lock`/`android/rust/Cargo.lock` 中 `freemind-rs`/`freemind-rs-android` 为 `0.5.2`；`android/app/build.gradle` 为 `versionCode 7` / `versionName "0.5.2"`。
- 实际下载核验资产（字节数/SHA-256 与 `SHA256SUMS`、`generate_checksums.py --check` 及 GitHub API digest 一致；`SHA256SUMS` 500 B / `389e2c07835c6662b083f85459fd30a704a8ac5cc735cb96644dd0ad53cf5b6e`）：
  - `freemind-rs-windows-x86_64.zip`：4,983,358 B；SHA-256 `3c743834e8c854961763e42a28870eb6528342ea5ac780829e2ad28e692eb08f`
  - `freemind-rs-0.5.2-windows-x86_64-setup.exe`：6,152,916 B；SHA-256 `9a2e05ec529943c4d00e78693ed986b3f573807b9767ba0a6aeae5f3b2ac772b`
  - `freemind-rs-linux-x86_64.tar.gz`：6,780,326 B；SHA-256 `bc970f274888228a16e1805699cefb4b226d8c97def664257320e7d677373fe2`
  - `freemind-rs-macos-arm64.zip`：4,893,294 B；SHA-256 `6c44b9b65f16c041bbc7b3ac91501090733ac87d4309a241e372c402f7f8f5e8`
  - `freemind-rs-0.5.2-android-debug.apk`：20,960,187 B；SHA-256 `77047fc990f4d2148aaec94d1bfa17e50e9776ad9d94ae7097b347ab26fac3c1`
- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README（71,908 B）、LICENSE、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL）；Windows exe 与安装包**未签名（NotSigned）**（SmartScreen 提示），macOS 便携包未签名；Android APK 仍 debug 签名且**未带 OFL 许可文件**；Linux/macOS 无安装器；T81 仅 Windows 安装包范围，**不是全平台安装包**。
- T46 修复（`f89c303`）：`FreemindApp::has_fold_control` 在“已折叠且有隐藏子节点”或“展开但仍有未过滤子节点”时显示控件（展开 `−` 点击收起，折叠显示隐藏子节点数）；叶子及子节点全被过滤隐藏的节点不显示；悬停提示“折叠/展开节点”，命中区域与绘制一致；仅改 `src/canvas.rs` + 回归测试 `t46_展开节点也有折叠控件而叶子与过滤后无可见子节点不显示`，无其它行为变化；不改变 `hidden_children` 导出标记、过滤/折叠状态、只读或撤销；已随 v0.5.2 发布。
- 测试与 i18n：静态 `#[test]` 472 项（3 ignored；v0.5.1 为 471，新增 1 项 T46 回归测试）；Windows 本机/CI 468 passed、3 ignored（运行 471 项）；Linux Ubuntu 与 macOS CI 467 passed、3 ignored（运行 470 项）；i18n 仍 1876 条（静态 1489 + 模板 387；本次悬停提示复用既有“折叠/展开节点”资源，未新增；v0.5.0 实际 1867 条，旧 1833 已纠正）。
- 验收状态：T79/T80/T81 保持 `[x]`（T81 仅 Windows 安装包范围；v0.5.2 已正式发布并完成再发布验收：发布工作流 run 49969713132 attempt 1 一次成功、v0.5.2 发布时 main CI run 49970620695 attempt 1 三平台全部通过、资产/校验和核验与 Windows 便携包本地干净中文路径冒烟通过；T79 的 T05/T27 原版互操作证据、本次未重跑完整原版 GUI 重开、T69/T70 性能沿用此前实测等限制保留）；T46 已 `[x]` 并补修复且已随 v0.5.2 发布；T57/T59/T60 `[x]`（带限制；T60 原限制保留）；T73 可选离线拼写检查未实现；T05–T78 既有状态不变；v0.5.1/v0.5.0 历史发布记录与资产表保留。

### v0.5.1 发布与资产验收（2026-12-17）

- GitHub Release [v0.5.1](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.1) 已正式发布（非草稿/非预发布），发布时间 **2026-12-16T20:31:51Z**（北京时间 2026-12-17 04:31:51）；v0.5.1 tag 指向 `da4607a`；v0.5.1 发布时 `main`/`origin/main` 为 `da4607a`（已推送）；本次发布后文档提交仅改文档，不改变 tag 发布代码 `da4607a`、版本或资产；v0.5.0 历史发布记录与资产表保留（tag `ec33d2f`，2026-12-16T18:43:58Z）。
- 发布工作流 run **49896732520**（attempt 1）**一次成功**（Android、Windows、Linux、macOS 四构建 job 与 Publish GitHub Release 全部成功；Windows/Linux/macOS 便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验/上传均成功）；**未发生首发失败或移 tag**。v0.5.1 tag `da4607a` 的 main CI：run **49898139558**（attempt 1）三平台全部通过（Ubuntu/macOS 466 passed/3 ignored，运行 469 项；Windows 467 passed/3 ignored，运行 470 项）。
- 版本升级（`3f2ce55`，包含在 v0.5.1 tag `da4607a` 中）：`Cargo.toml`、`android/rust/Cargo.toml` 为 `0.5.1`；`Cargo.lock`/`android/rust/Cargo.lock` 中 `freemind-rs`/`freemind-rs-android` 为 `0.5.1`；`android/app/build.gradle` 为 `versionCode 6` / `versionName "0.5.1"`。
- 实际下载核验资产（字节数/SHA-256 以 `SHA256SUMS` 为准，`generate_checksums.py --check` 与 GitHub API digest 一致；`SHA256SUMS` 500 B / `0c68057a5cdd511d8e6f8472b7c76feac902f4ff312ff098dc4e9378c6a4f457`）：
  - `freemind-rs-windows-x86_64.zip`：4,980,801 B；SHA-256 `61c204456acc299b755d6f36f810593f167ab5f40184066560f44e8be8ef030a`
  - `freemind-rs-0.5.1-windows-x86_64-setup.exe`：6,150,521 B；SHA-256 `f38438bcccd54f4ab802ff38b50ff0e493865faafb25de1d53451a1f8562d52c`
  - `freemind-rs-linux-x86_64.tar.gz`：6,777,724 B；SHA-256 `86c3116f54dfed7849bff46c37a0a154f6c8b3d25a0baa5c82b86de7b3d2323a`
  - `freemind-rs-macos-arm64.zip`：4,889,702 B；SHA-256 `24625bf34a58fc75969ea23f000645669cae69a3d2855d859ee438543d7b2e71`
  - `freemind-rs-0.5.1-android-debug.apk`：20,943,547 B；SHA-256 `ce9cc8c6b013bf1932c81a3047c3fc54cd3962ee567d220f8f58409aa90b5d8e`
- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README（65,460 B）、LICENSE、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows 便携包在干净中文路径实际冒烟通过（`--help`、`--export html`、demo/LICENSE/OFL）；Windows exe 与安装包**未签名（NotSigned）**（SmartScreen 提示），macOS 便携包未签名；Android APK 仍 debug 签名且**未带 OFL 许可文件**；Linux/macOS 无安装器；T81 仅 Windows 安装包范围，**不是全平台安装包**。
- 测试与 CI：静态 `#[test]` 471 项（原 464 + 新增 7 = print_unix 6 + app 1；3 ignored）；Windows 本机/CI 467 passed、3 ignored（运行 470 项）；Linux Ubuntu 与 macOS CI 466 passed、3 ignored（运行 469 项；Ubuntu/macOS 运行 `print_unix::tests::t60_unix_真实命令执行器执行与缺失命令 ... ok`）；平台专属测试使 Linux/Windows 总数相差 1；本地 fmt/Clippy（Rust 1.100）/英文 locale 通过。CI：当前 main `da4607a` 的 run 49898139558（attempt 1）三平台通过（Ubuntu/macOS 466/3、Windows 467/3）；历史：`808abeb` run 49889660487 attempt 1、`8ff1bcc` run 49881307455、`ec33d2f` run 49875694075 attempt 2 三平台通过（同提交 Release run 49874608103 成功）、`5b8a9c5` run 49870461025、`78fc9fb` run 49864295200 三平台通过。
- i18n 计数更正：当前 v0.5.1 实际 1876 条（静态 1489 + 模板 387；T60 Unix +4 静态/+5 模板）；v0.5.0 实际 1867 条（1485+382）；旧文档 1833 为多行 `(` 元组漏数的行数口径，已纠正。
- T60 系统打印（v0.5.1 已发布并标记 `[x]` 带限制）：`808abeb` 新增 Linux/macOS CUPS：新 `src/print_unix.rs`（1182 行）+ print.rs/app.rs/ui.rs/lib.rs/i18n_data.rs，无新依赖、未改 Cargo 版本；`lpstat -a` 枚举队列、`lpstat -d` 默认队列、`lp -d <queue> -P <pages> -- <tmp.pdf>` 分页提交（PDF 已按用户范围筛选为 1..N；`-P` 限制输出页）；队列名保守白名单、逐项 argv 无 shell；lpstat/lp 缺失、启动失败、非零退出、信号终止、无队列/无默认、无设备/空页数等错误提示与 UI CUPS 诊断；临时 PDF 在提交返回后清理；取消仍只保证提交前（T70 契约；交给 lp/OS 后无法取消）；Android/非 Windows 非 Unix 仅打印到文件；Windows 切片（5b8a9c5 起）保持 winspool/ShellExecuteW `"printto"` 路径。
- T60 限制/未验证（保留）：真实物理打印机和真实 CUPS 命令未在本机/CI 实际执行（测试用假执行器；Linux CI 另有 Unix-only 真实 Command 执行器/缺失命令测试）；Windows ShellExecute `printto` 仍未实测；CUPS 同步 `lpstat` 可能阻塞 UI；队列名白名单拒绝非 ASCII/额外标点；CUPS 返回即认为文件已被接收故随后清理；提交 OS 后不可取消；T59 固定全图全部展开、跨页缝可能切开节点、每页 360px 缩略图连续重建、真实鼠标按钮未逐一点击手测（截图/离屏渲染验证）等限制保留；Windows 切片既有临时打印 PDF 留在 `%TEMP%\freemind-rs-print` 不自动清理的记录保留，CUPS 路径在提交返回后清理。
- 验收状态：T79/T80/T81 保持 `[x]`（T81 仅 Windows 安装包范围；v0.5.1 已重新发布并完成再发布验收，资产/校验和核验与 Windows 便携包本地干净中文路径冒烟通过；T79 的 T05/T27 原版互操作证据、本次未重跑完整原版 GUI 重开、T69/T70 性能沿用此前实测等限制保留）；T57/T59 `[x]`（带限制）；T60 `[x]`（带限制）；T73 可选离线拼写检查未实现；T05–T78 既有状态不变。

### v0.5.0 发布与实际资产验收

- GitHub Release [v0.5.0](https://github.com/jjoji9600-lang/freemind-rs/releases/tag/v0.5.0) 已正式发布（非草稿/非预发布），发布时间 2026-12-16T18:43:58Z（北京时间 2026-12-17 02:43）；v0.5.0 tag 指向 `ec33d2f`，v0.5.0 发布时 `main`/`origin/main` 为 `ec33d2f`（已推送；v0.5.1 已发布，见上节；本段为 v0.5.0 历史记录）；此发布后文档更新仅改文档，不改变发布代码、tag 或资产；v0.4.0 历史记录保留。
- 发布工作流 `run 49874608103` **成功**（Android 修复后、Windows、Linux、macOS 构建与 Publish GitHub Release 全部成功；三平台便携包 smoke、Verify Windows installer lifecycle、`SHA256SUMS` 生成/校验/上传均成功）。首发 `run 49873126951` 仅 Android 因 `android/rust/Cargo.lock` 缺少 T57 新依赖（`--locked`）失败，Linux/Windows/macOS 构建与烟测通过但未创建 Release；修复 `ec33d2f` 同步 Android 锁文件（含 hanconv/pinyin/pdf-writer/ryu/subsetter 等），在未发布任何资产前将 v0.5.0 tag 从 `dc0d041` 移到 `ec33d2f` 重跑成功。
- 最终 CI：`ec33d2f` 的 main CI run 49875694075：attempt 2 三平台 Test 全部通过（Linux：fmt + Clippy + test；Windows/macOS：test）；attempt 1 的 macOS Test 曾因排队 15 分钟无 runner 被系统取消（基础设施，不是断言失败），重试（attempt 2）成功；同提交 Release run 49874608103 成功；已确认通过历史 CI：`5b8a9c5` run 49870461025、`78fc9fb` run 49864295200 三平台通过。
- 实际下载核验资产（字节数/SHA-256 以 `SHA256SUMS` 为准，`generate_checksums.py --check` 与 GitHub API digest 一致）：
  - `freemind-rs-windows-x86_64.zip`：4,977,492 B；SHA-256 `236978d0b03af1b896b81ae36ca560ea024f9f0cf991b086f6e18d64b5e7bc9d`
  - `freemind-rs-0.5.0-windows-x86_64-setup.exe`：6,146,757 B；SHA-256 `384eb940935ec53ae3ce84438f2ed1872872df7ca9c8aa733e344c2c3f9afeb0`
  - `freemind-rs-linux-x86_64.tar.gz`：6,770,294 B；SHA-256 `e11f5c9e9015f446927185500f0c5e91353bb1fcb3ded45a99f3d854d26e44c7`
  - `freemind-rs-macos-arm64.zip`：4,878,097 B；SHA-256 `0b80643f11d56d6993e8f3ee667b50e61856b58500cb525dda3d2faa2ebb19d7`
  - `freemind-rs-0.5.0-android-debug.apk`：20,940,347 B；SHA-256 `9f86547d14a1e4d49bada846920cdd9ac222dd773979c7602b05f7d8f4a07b07`
  - `SHA256SUMS`：500 B；SHA-256 `acaf7daf108145b209cac04befc1970e28b4bd4417c904ff70b8b8787459dfb5`
- 内容与签名：Windows zip、Windows 安装包、Linux tar.gz、macOS zip 均含程序、README、LICENSE、`demo.mm` 与 `licenses/OFL-NotoSansSC.txt`；Windows exe 与安装包**未签名（NotSigned）**（SmartScreen 提示），macOS 便携包未签名；Android APK 仍 debug 签名且**未带 OFL 许可文件**；Linux/macOS 无安装器（T81 仅 Windows 安装包范围，**不是全平台安装包**）。
- 验证：三平台便携包 CI 干净中文路径 smoke 通过（`--help`/`--export html`）；Windows 便携包本地干净中文路径 smoke 通过；CI run 49874608103 的 Verify Windows installer lifecycle 通过（安装/可选 `.mm` 关联/升级保留数据/取消关联/卸载清理且用户数据保留）；本机 release 构建/便携包冒烟/安装包构建/校验和生成通过；本机一次完整安装生命周期因 SmartScreen 交互提示中断（已清理、无安装）；历史本地 95cf252 验证保留作历史证据。
- 测试与验收：v0.5.0 发布时 main `cargo test --locked` **461 passed、3 ignored**（共 464 项），i18n 实际 1867（旧 1833 已纠正）；T79/T80/T81 均 `[x]`（T81 仅 Windows 安装包范围；T79 未在 v0.5.0 重跑完整原版 GUI 重开、T69/T70 性能沿用此前实测）；T60 当时仍 `[~]` 未完整（T60 Unix 后续于 808abeb 完成并在 v0.5.1 标记 `[x]`，见上节）；T73 可选离线拼写检查未实现；`ec33d2f` 的 main CI run 49875694075 attempt 2 三平台通过（attempt 1 的 macOS 因排队 15 分钟无 runner 被系统取消，基础设施；同提交 Release run 49874608103 成功）。

### 发布前本地验证（历史，95cf252）

基于当时最新 main（`95cf252`，含 T57 矢量 PDF 与随包字体），版本当时仍为 `0.4.0`：

- 工具：Rust/cargo 1.100.1（稳定版）、Inno Setup 6.7.3（本机按用户安装）、Python 3.12.4。
- 测试与检查：`cargo test --locked` → **448 passed / 0 failed / 3 ignored**
  （= T57 合入后 439 + 9 项新测试；T80/T81 未新增 Rust 测试）；
  `cargo clippy --locked --all-targets -- -D warnings` 通过（1.100.1）；
  `cargo build --release --locked` 通过（1.100.1）。
- 产物大小（本地构建）：`freemind-rs.exe` 8,269,312 字节；便携 zip 4,949,719 字节；
  安装包 6,130,370 字节（均未签名）。
- `verify_package.py` 对本机按 CI 步骤重建的 `freemind-rs-windows-x86_64.zip` 通过：干净中文路径解压、
  `--help`、中文路径 `--export html` 导出 33,122 字节非空 HTML、示例/README/LICENSE/字体许可存在性检查。
- `test-installer.ps1` 全流程通过（6 个步骤全部成功）：安装到中文路径、既有 `.mm` 默认程序 `Freemind`
  保持不变且打开方式登记生效、升级到测试版本 `99.0.0` 保留用户数据、取消关联后登记移除、
  重新关联后卸载清理程序文件/目录/快捷方式/卸载项/关联登记，模拟用户偏好与地图文档哈希不变；
  测试后宿主 `.mm` 默认、ProgID、卸载项、开始菜单快捷方式均恢复/清理干净。
- `generate_checksums.py` 生成、`--check` 与 Git `sha256sum -c SHA256SUMS` 三方一致；篡改检测返回非零；
  `actionlint 1.7.12` 对 `release.yml` 与 `ci.yml` 检查通过。
- 由于本机 `.mm` 原本已有默认程序，上述运行覆盖“不覆盖既有默认关联”分支；
  “原本无默认程序时写入并清理”分支与 Linux/macOS 冒烟、release 汇总由 GitHub Actions 验证。
- 发布前本地记录的限制（历史）：当时 GitHub Actions 发布工作流尚未运行；Authenticode 代码签名、Linux/macOS 安装包、Android APK 内字体 OFL 许可文件未实现。v0.5.0 发布后状态：发布工作流 run 49874608103 已成功、三平台便携包/Windows 安装生命周期/校验和已由 CI 验证；代码签名仍未做、Linux/macOS 仍无安装包、Android APK 仍无 OFL 许可文件；`ec33d2f` 的 main CI run 49875694075：attempt 2 三平台 Test 全部通过（Linux：fmt + Clippy + test；Windows/macOS：test）；attempt 1 的 macOS Test 曾因排队 15 分钟无 runner 被系统取消（基础设施，不是断言失败），重试（attempt 2）成功；同提交 Release run 49874608103 成功。
