# freemind-rs Android（实验性）/ Android (experimental)

## 中文

### 当前状态

- 已通过 Rust Android release 构建（`arm64-v8a`、`x86_64`）与 Gradle `assembleDebug`；APK 内包含两个 ABI 的 `libfreemind_rs_android.so`。
- 已在 Android 设备上启动到主界面（用户反馈截图）。真机截图确认顶部菜单栏与底部状态栏已避开系统栏/挖孔；软键盘中文输入与候选选词提交已确认可用（2026-12-16 用户真机反馈）。包装层使用仓库内 vendored 的 winit 0.30.13 和基于 GameTextInput 快照的 Preedit/Commit 转换（见下）。触屏画布已接入双指捏合缩放、双指平移及状态栏 + / - / 适应 按钮（2026-12-16 新增，尚待真机确认）。
- 尚未进行系统性的真机/模拟器回归验证。
- Android 文件选择器（SAF）、应用私有存储路径、系统剪贴板与分享等适配尚未完成。
- 使用 GameActivity（为输入法/IME 准备）；基础 IME 由包装层内的 vendored winit 补丁提供（见下）。渲染使用 eframe 默认的 glow 后端；rust-mobile 的 `agdk-eframe` 示例使用 wgpu；若真机启动遇到渲染问题，优先尝试启用 `eframe/wgpu` 并在 `android_main` 中设置 `Renderer::Wgpu`。

### 前置条件

- Rust 与 Android 目标：`aarch64-linux-android`、`x86_64-linux-android`
- `cargo-ndk`
- JDK 17+（本次使用 JDK 21）
- Android SDK：platform `android-36`、build-tools、platform-tools（本次 AGP 9.1.0 / Gradle 9.3.1）
- Android NDK：本次使用 `27.3.13750724`
- 环境变量：`JAVA_HOME`、`ANDROID_HOME`（或 `ANDROID_SDK_ROOT`）、`ANDROID_NDK_HOME`（或 `ANDROID_NDK_ROOT`）
- 网络：首次 Android Rust 构建需要下载 crates 依赖；winit 已放在仓库内，不再从 GitHub 拉取

### 构建

```powershell
# 仓库根目录；Android cdylib 由独立包装层构建
cd android/rust
cargo ndk -t arm64-v8a -t x86_64 -o ../app/src/main/jniLibs build --release

cd ..
.\gradlew.bat assembleDebug
```

- Linux / macOS：`./gradlew assembleDebug`。
- 产物：`android/app/build/outputs/apk/debug/app-debug.apk`。
- GitHub 上推送 `v*` 标签时，`.github/workflows/release.yml` 也会在 Ubuntu 上构建 Android 调试 APK，并作为 Release 资产上传（`freemind-rs-<版本>-android-debug.apk`）。
- 首次 Gradle 构建会下载 Gradle、AGP 与 AndroidX 依赖；首次 Android Rust 构建会下载 crates 依赖。
- `android/rust` 是独立 Cargo workspace，自带 `Cargo.lock`。核心库 `freemind-rs` 的 `android` feature 由包装层的 path 依赖自动启用，无需 `--features`；桌面构建不启用该 feature。
- `android/rust/vendor/winit` 是仓库内 vendored 的 winit 0.30.13（Apache-2.0，详见 `android/rust/vendor/README.md`），包装层通过 `[patch.crates-io]` 指向它；桌面根包不受影响。
- `android/app/src/main/jniLibs/` 是生成目录，已被 `.gitignore` 忽略；只运行 Gradle 而不同时执行 cargo-ndk，APK 将不包含 Rust 动态库。
- 如果此前按旧说明构建过，`jniLibs/` 里可能残留旧的 `libfreemind_rs.so`；请删除旧文件，避免 APK 同时打包无用库。

### 安装与启动

```powershell
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n io.github.jjoji9600.freemindrs/.MainActivity
```

应用 ID / namespace 为 `io.github.jjoji9600.freemindrs`，可在首次发布前调整。

真机已验证：双击节点进入编辑（或使用菜单打开编辑）后，用中文输入法输入拼音并选择候选词，最终文字会写入节点的内联编辑框（用户反馈截图）。退格/删除、换行、候选取消、物理键盘与键盘显隐仍待按需验证。

画布缩放：在画布上双指捏合/张开进行缩放（围绕触点中心）、双指同向拖动平移；触屏设备底部状态栏会显示 + / - / 适应 按钮。进入节点文字编辑时不触发双指缩放；缩略图区域仍按缩略图点击/拖动处理。该功能尚待真机确认。

### 实现说明

- `src/lib.rs`：模块归属、共享的 `run_desktop`（桌面 CLI/GUI 启动），以及向 Android 包装层提供的 `run_android_ui` 与 `set_android_safe_area`；Android 入口不再在核心库中导出。
- `src/main.rs`：桌面/CLI 薄入口，负责调用 `freemind_rs::run_desktop()`。
- `src/platform.rs`：文件对话框封装；桌面使用 `rfd`，Android 暂返回 `None`，待 SAF/JNI 桥接后替换。`rfd` 仅对非 Android 目标启用（rfd 0.15 没有 Android 后端）。
- `android/rust`：独立 Cargo workspace，产出 cdylib `libfreemind_rs_android.so`，直接导出 `android_main` 与 JNI `nativeSetSafeArea`。
- Android IME 临时补丁：winit 0.30.13 的 Android 后端原本只调用 soft input 的显示/隐藏，不处理 GameActivity 的 `TextEvent`/`TextAction`，也不会发出 `WindowEvent::Ime`。包装层曾临时固定到上游 PR #4451，但该版本只把普通输入作为 `Preedit`，候选选词通常不会产生 `Commit`，因此选词后节点不更新。现已改为把 winit 0.30.13 源码放入 `android/rust/vendor/winit`（Apache-2.0），并在 `src/platform_impl/android/mod.rs`、`src/platform_impl/android/ime.rs` 中，按上游 PR #4837 / #4736 的思路，从 GameTextInput 快照计算新提交文本：
  - 记录已经提交给应用的文本，只发出新增的提交后缀；候选选词和直接追加文本都会产生 `Preedit(待提交文本)` + `Commit(文本)`；
  - 组合区发出 `Preedit`，取消组合时发出空 `Preedit`；
  - 动作键（如“完成”）提交剩余的预编辑并收起软键盘；
  - 该事件序列已用 egui 0.31 的事件级探针验证：`Commit` 前需要一次 `Preedit` 才能可靠落字。
- 由于 winit 0.30 没有 `Ime::DeleteSurrounding`，当前补丁不处理 IME 发起的删除/退格、光标/选区同步；动作键也不会合成 Enter 键。中文基础输入与候选提交已由真机确认；这些限制仍待进一步验证。
- 触屏缩放（核心库，适用于所有触摸屏）：`app.rs::zoom_about` 围绕触点中心缩放并限制在 0.15–4.0（滚轮 `zoom_at` 复用同一实现）；`canvas.rs::canvas_ui` 通过 egui `InputState::multi_touch()` 读取逐帧 `zoom_delta` / `translation_delta`，处理双指捏合与双指平移。第二指落下时取消已经开始的单指节点拖动/框选/落点，并在双指手势期间直至所有触点抬起前抑制画布单指指针与缩略图交互，避免 egui-winit 把首个触点模拟成鼠标后误拖、误点或额外平移；手势仅在画布内起手、未编辑节点文字且不在缩略图内时识别。
- 桌面根包仍使用 crates.io 的 winit 0.30.13，不受 vendored 代码影响；根 `Cargo.lock` 不变，`android/rust/Cargo.lock` 记录本地 winit 路径。待 winit 0.30 上游具备等效 IME 支持后，应删除 vendored 副本。
- `android/app/src/main/java/io/github/jjoji9600/freemindrs/MainActivity.java`：继承 `com.google.androidgamesdk.GameActivity`，静态加载 `freemind_rs_android`。
- 包装层 Cargo `[lib] name`、`System.loadLibrary` 与 manifest 的 `android.app.lib_name` 三处动态库名一致（当前为 `freemind_rs_android`）。
- Android 使用 GameActivity 是为了支持系统输入法；不要启用 prefab（会与 android-activity 自带的 native glue 冲突）。
- Android 系统栏/挖孔留白：`MainActivity.onCreate` 显式调用 `WindowCompat.setDecorFitsSystemWindows(false)`；`onApplyWindowInsets` 读取 `systemBars() | displayCutout()` 的 Insets，通过 JNI `nativeSetSafeArea` 传给 Rust。`platform::safe_area_insets` 按 `pixels_per_point` 换算成逻辑点，`top_bar`/`bottom_bar` 通过面板 `Frame` 的内边距避让；桌面端恒为 0。
- 触屏缩放入口：`ui.rs::bottom_bar` 在检测到触摸输入（`InputState::has_touch_screen()`）后，于缩放百分比旁显示可点按的 `+` / `-` / `适应` 按钮（复用 `zoom_by` 与 `fit_pending`）；桌面未收到触摸输入时不显示，帮助文本补充触屏说明。
- JNI 符号名依赖 Java 包名/类名（当前为 `io.github.jjoji9600.freemindrs.MainActivity`）；修改 namespace、applicationId 或类路径时，需同步更新 `android/rust/src/lib.rs` 的回调名与 Java 侧 native 声明。
- `src/text.rs` 已加入 Android 系统字体候选（Noto Sans CJK / Droid Sans Fallback），真机截图已确认中文显示正常。
- 依赖 `android-activity = "0.6"` 只在 Android 目标引入，用于 `AndroidApp` 入口与包装层类型；GameActivity 特性由 eframe feature 打开。
- 已知限制：偏好、备份与历史版本仍沿用桌面环境变量或临时目录；系统剪贴板、拖放、文件关联与触控交互尚未适配；IME（软键盘）安全区尚未纳入；顶部工具栏在窄屏仍会横向溢出；状态栏图标明暗尚未随主题同步；侧栏/画布未针对横屏挖孔做左右避让；基础中文输入与候选提交已在真机确认，IME 发起的删除/退格、光标移动、候选取消、物理键盘和键盘显隐仍待验证；触屏双指缩放/平移与底部 + / - / 适应 按钮已实现但尚待真机确认，节点文字编辑期间不触发双指缩放；minSdk 24 仅通过构建，未验证低版本设备运行；当前没有启动图标与 release 签名。

### 后续

1. 在设备上验证触屏双指缩放/平移与状态栏 + / - / 适应 按钮；按需补测不同输入法与 IME 交互（删除/退格、光标移动、候选取消、换行、键盘显隐、物理键盘）；若 glow 后端与 GameActivity 组合有问题，再评估切换到 wgpu。
2. 跟踪 winit 上游 Android IME 进展（0.30 的 PR #4451，以及 master 的 PR #4837 / #4736）；当 winit 0.30 具备等效支持后删除 `android/rust/vendor/winit` 并恢复 crates.io 依赖。
3. 接入 SAF 文件打开/保存/导入导出、应用私有目录、系统剪贴板与分享。
4. 触控与 IME 体验、系统栏/安全区、图标/启动页、release 签名与打包流程。

## English

### Status

- Rust release builds for `arm64-v8a` and `x86_64` succeed, and Gradle `assembleDebug` produces a debug APK containing `libfreemind_rs_android.so` for both ABIs.
- The app has been launched to its main screen on an Android device (user feedback). Device screenshots confirm the top menu and bottom status bar avoid system bars/display cutouts, and soft-keyboard Chinese input with candidate selection is confirmed working (user feedback, 2026-12-16). The wrapper uses a vendored winit 0.30.13 with a GameTextInput snapshot-to-Preedit/Commit conversion (see below). The touch canvas now supports two-finger pinch zoom, two-finger pan, and touch status-bar + / - / Fit buttons (added 2026-12-16; still needs on-device confirmation).
- Systematic device/emulator regression testing has not been done.
- Android file picking (SAF), app-private storage paths, system clipboard, and sharing are not implemented yet.
- The shell uses GameActivity for IME support and eframe's default glow renderer. The vendored winit patch provides basic IME events. The rust-mobile `agdk-eframe` example uses wgpu; if the app fails to render on a device, try enabling `eframe/wgpu` and selecting `Renderer::Wgpu` in `android_main`.

### Build

Requirements: Rust Android targets (`aarch64-linux-android`, `x86_64-linux-android`), `cargo-ndk`, JDK 17+, Android SDK platform `android-36`, build-tools, platform-tools (this setup used AGP 9.1.0 / Gradle 9.3.1), NDK `27.3.13750724`, the usual `JAVA_HOME` / `ANDROID_HOME` / `ANDROID_NDK_HOME` environment variables, and network access for the first crates download. winit is vendored in the repository and is no longer fetched from GitHub.

```powershell
# Repository root: the Android cdylib is built by the standalone wrapper crate
cd android/rust
cargo ndk -t arm64-v8a -t x86_64 -o ../app/src/main/jniLibs build --release

cd ..
.\gradlew.bat assembleDebug
```

- On Linux / macOS use `./gradlew assembleDebug`.
- Output: `android/app/build/outputs/apk/debug/app-debug.apk`.
- When a `v*` tag is pushed to GitHub, `.github/workflows/release.yml` also builds the Android debug APK on Ubuntu and uploads it as a release asset (`freemind-rs-<version>-android-debug.apk`).
- The first Gradle build downloads Gradle, AGP, and AndroidX dependencies; the first Android Rust build downloads crates.
- `android/rust` is a standalone Cargo workspace with its own `Cargo.lock`. The core library's `android` feature is enabled by the wrapper's path dependency; desktop builds do not enable it. No `--features` flag is needed in the cargo-ndk command.
- `android/rust/vendor/winit` is winit 0.30.13 (Apache-2.0) with the Android IME patch; the wrapper points `[patch.crates-io]` at it. The desktop root package is unaffected.
- `android/app/src/main/jniLibs/` is generated and ignored by git. Running Gradle without the cargo-ndk step produces an APK without the Rust library.
- If you built using the older instructions, remove any stale `libfreemind_rs.so` files from `jniLibs/` so the APK does not package an obsolete library.

### Run

```powershell
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n io.github.jjoji9600.freemindrs/.MainActivity
```

Confirmed on a device: double-tap a node to edit it (or use the menu), then type pinyin and select a candidate with the Chinese keyboard; the final text is written into the node's inline editor (user feedback screenshot). Backspace/deletion, newline, candidate cancellation, hardware keyboards, and keyboard show/hide still need testing as needed.

Canvas zoom: pinch in/out on the canvas to zoom around the touch centroid, and drag with two fingers to pan; touch devices show + / - / Fit buttons in the bottom status bar. Pinch zoom is disabled while editing node text, and touches starting in the minimap keep minimap behavior. This feature still needs on-device confirmation.

### Implementation

- `src/lib.rs`: module ownership, shared `run_desktop`, and the `run_android_ui` / `set_android_safe_area` APIs used by the Android wrapper. The Android entry point is no longer exported from the core library.
- `src/main.rs`: thin desktop/CLI entry point.
- `android/rust`: standalone Cargo workspace producing the cdylib `libfreemind_rs_android.so`; it exports `android_main` and the JNI `nativeSetSafeArea` callback.
- **Android IME workaround**: winit 0.30.13's Android backend only shows/hides soft input; it drops GameActivity `TextEvent`/`TextAction` and emits no `WindowEvent::Ime`. An earlier pin to upstream PR #4451 mapped ordinary input only to `Preedit`; candidate selection usually produced no `Commit`, so the node did not update. The wrapper now uses a vendored copy of winit 0.30.13 (`android/rust/vendor/winit`, Apache-2.0) with a new Android backend implementation in `src/platform_impl/android/{mod.rs,ime.rs}`, following the GameTextInput snapshot approach of upstream PRs #4837 / #4736:
  - track committed text and emit only the newly committed suffix; candidate selection and direct append produce `Preedit(pending text)` + `Commit(text)`;
  - composing regions produce `Preedit`, cancellation clears it, and action keys commit pending preedit and hide the soft keyboard;
  - an event-level probe with egui 0.31 confirmed that a `Preedit` before `Commit` is required for reliable insertion.
- winit 0.30 has no `Ime::DeleteSurrounding`, so IME-initiated deletions/backspace and cursor/selection synchronization are not handled; the action key does not synthesize an Enter key. Basic Chinese input and candidate commits have been confirmed on a device; these limitations still need further verification.
- Touch zoom (core library, for all touch screens): `app.rs::zoom_about` scales around the touch centroid with clamping to 0.15–4.0 (`zoom_at` reuses it). `canvas.rs::canvas_ui` reads egui `InputState::multi_touch()` for per-frame `zoom_delta` / `translation_delta` to handle pinch zoom and two-finger pan. When the second finger lands, any in-progress single-finger node drag/marquee/drop target is cancelled, and single-pointer canvas + minimap interaction is suppressed until all touches are released, so egui-winit's emulated primary pointer cannot drag, click, or pan on its own. The gesture is recognized only when it starts in the canvas, outside the minimap, and no node text editor is active.
- Touch zoom controls: `ui.rs::bottom_bar` shows tappable + / - / Fit buttons next to the zoom percentage once any touch input has been seen (`InputState::has_touch_screen()`), reusing `zoom_by` and `fit_pending`; desktop layouts without touch input are unchanged. Help text mentions the touch gestures.
- The desktop root package still uses winit 0.30.13 from crates.io; the root `Cargo.lock` is unchanged, while `android/rust/Cargo.lock` records the local winit path. Remove the vendored copy once winit 0.30 upstream has equivalent IME support.
- `MainActivity` loads `freemind_rs_android`; the wrapper's Cargo library name, `System.loadLibrary`, and the manifest's `android.app.lib_name` all match.
- JNI symbol names depend on the Java package/class name (`io.github.jjoji9600.freemindrs.MainActivity`). Update `android/rust/src/lib.rs` and the Java native declaration if the namespace or class path changes.

Known limitations: preferences, backups, and version history still use desktop environment variables/temp paths; system clipboard, drag-and-drop, file associations, and touch interaction are not adapted; IME safe-area insets are not included yet; the top toolbar still overflows horizontally on narrow screens; status-bar icon appearance is not synchronized with the app theme; side panels/canvas do not avoid display cutouts on the sides in landscape; basic Chinese input and candidate commits have been confirmed on a device, while IME-initiated deletion/backspace, cursor movement, candidate cancellation, hardware keyboards, and keyboard show/hide still need testing; touch pinch zoom/pan and the + / - / Fit status-bar buttons are implemented but still need on-device confirmation, and pinch zoom is disabled while editing node text; minSdk 24 has only been build-validated; there is no launcher icon or release signing yet.
