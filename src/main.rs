//! 桌面/命令行二进制入口；核心逻辑在库 [`freemind_rs::run_desktop`] 中。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result<()> {
    freemind_rs::run_desktop()
}
