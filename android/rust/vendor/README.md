# Vendored winit（Android IME 临时补丁）

- **来源**：winit 0.30.13（crates.io），许可证 Apache-2.0；上游 `LICENSE` 位于 `winit/LICENSE`。
- **用途**：winit 0.30.13 的 Android 后端尚未把 GameActivity 的软键盘文本转换为 `WindowEvent::Ime`。桌面根包仍使用 crates.io 的 winit 0.30.13；只有 `android/rust` 包装 crate 通过 `[patch.crates-io]` 使用本副本。
- **修改文件**：
  - 新增 `winit/src/platform_impl/android/ime.rs`：把 GameTextInput 快照转换为 `Ime::Preedit` / `Ime::Commit`；跟踪已提交文本，只发出新增提交后缀，并按 egui 0.31 的需要在 `Commit` 前发出一次 `Preedit`。
  - 修改 `winit/src/platform_impl/android/mod.rs`：在 Android 事件循环中处理 `TextEvent` / `TextAction`，处理 IME 开关和输入状态重置。
- **上游参考**：
  - winit PR #4451（0.30 分支的基础 Android IME 支持）；
  - winit PR #4837 与 #4736（master 上基于 GameTextInput 快照的提交/预编辑转换）。
  - 本副本只移植了 winit 0.30 可表达的部分；winit 0.30 没有 `Ime::DeleteSurrounding` 等 API。
- **当前限制**：IME 发起的删除/退格、光标/选区同步尚未处理；动作键只提交剩余预编辑并收起键盘，不合成 Enter。
- **真机确认**：2026-12-16 用户在 Android 真机确认中文软键盘输入与候选选词提交可用（诊断构建）。
- **移除条件**：winit 0.30 上游具备等效 Android IME 支持，或项目升级到已包含该支持的 winit 版本后，删除本目录并恢复 crates.io 依赖。
