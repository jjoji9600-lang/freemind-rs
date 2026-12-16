//! freemind-rs：兼容 FreeMind `.mm` 的思维导图编辑器核心库。
//!
//! 桌面二进制与 Android 包装动态库共用此库：
//! - 桌面入口由 `src/main.rs` 调用 [`run_desktop`]；
//! - Android 入口 `android_main` 与 JNI 回调位于独立包装 crate `android/rust`，
//!   它通过本库的 [`run_android_ui`] / [`set_android_safe_area`] 驱动界面。
//!
//! 命令行用法：
//! - `freemind-rs [文件.mm]`           打开图形界面（可带一个 .mm 文件）
//! - `freemind-rs --export <格式> <输入.mm> <输出文件>`  无窗口批量导出
//!   格式支持：svg / opml / md / html（html 为单文件离线 HTML，含静态大纲与交互导图）

mod app;
mod canvas;
mod export;
mod icons;
mod import;
mod layout;
mod mm;
mod model;
mod offline_html;
#[cfg(feature = "perf")]
mod perf;
mod platform;
mod rich;
mod text;
mod theme;
mod ui;

use std::path::{Path, PathBuf};

/// 桌面入口：解析命令行参数，执行 CLI 导出/帮助/性能工具，或启动 GUI。
pub fn run_desktop() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // 命令行导出模式（不打开窗口）
    if matches!(args.first().map(String::as_str), Some("--export")) {
        attach_parent_console();
        run_export(&args[1..]);
        return Ok(());
    }
    if matches!(
        args.first().map(String::as_str),
        Some("--help") | Some("-h")
    ) {
        attach_parent_console();
        print_help();
        return Ok(());
    }
    // T68 性能基线工具；仅启用 `perf` feature 时可用。
    #[cfg(feature = "perf")]
    if matches!(
        args.first().map(String::as_str),
        Some("--perf") | Some("--perf-gui")
    ) {
        attach_parent_console();
        if args[0] == "--perf" {
            let code = perf::run_headless(&args[1..]);
            std::process::exit(code);
        }
        return perf::run_gui(&args[1..]);
    }

    // 打开图形界面：第一个参数如果是 .mm 文件则加载
    let initial_path = args.first().map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([720.0, 480.0])
            .with_title("思维导图 - freemind-rs"),
        ..Default::default()
    };
    run_gui(initial_path, options)
}

/// 启动 eframe GUI（桌面与 Android 共用）。
fn run_gui(initial_path: Option<PathBuf>, options: eframe::NativeOptions) -> eframe::Result<()> {
    eframe::run_native(
        "freemind-rs",
        options,
        Box::new(move |cc| Ok(Box::new(app::FreemindApp::new(cc, initial_path.clone())))),
    )
}

/// Android 包装动态库启动入口：创建并运行 eframe GUI。
///
/// 最终符号 `android_main` 定义在 `android/rust` 包装 crate 中；Activity 重建时
/// 会再次调用，因此每次都应创建新的 eframe 应用实例。
#[cfg(target_os = "android")]
pub fn run_android_ui(app: android_activity::AndroidApp) {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_title("freemind-rs"),
        android_app: Some(app),
        ..Default::default()
    };
    if let Err(err) = run_gui(None, options) {
        eprintln!("freemind-rs Android 启动失败：{err:?}");
    }
}

/// 更新 Android 系统栏/挖孔留白（物理像素）。
///
/// JNI 导出函数位于 `android/rust` 包装 crate，由 Java `MainActivity` 的
/// `nativeSetSafeArea` 回调调用；桌面构建不包含此函数。
#[cfg(target_os = "android")]
pub fn set_android_safe_area(left: i32, top: i32, right: i32, bottom: i32) {
    platform::set_android_safe_area_px(left, top, right, bottom);
}

fn run_export(args: &[String]) {
    if args.len() != 3 {
        eprintln!("用法：freemind-rs --export <svg|opml|md|html> <输入.mm> <输出文件>");
        std::process::exit(2);
    }
    match export::export_headless(Path::new(&args[1]), &args[0], Path::new(&args[2])) {
        Ok(()) => println!("已导出：{}", args[2]),
        Err(e) => {
            eprintln!("导出失败：{e:#}");
            std::process::exit(1);
        }
    }
}

fn print_help() {
    println!(
        "freemind-rs - FreeMind 兼容的思维导图编辑器\n\n\
         用法：\n  \
         freemind-rs [文件.mm]                          打开图形界面\n  \
         freemind-rs --export <svg|opml|md|html> <输入.mm> <输出文件>  批量导出\n  \
         （html：单文件离线 HTML，含静态大纲与交互导图）\n\n\
         示例：\n  \
         freemind-rs assets/demo.mm\n  \
         freemind-rs --export svg assets/demo.mm demo.svg\n  \
         freemind-rs --export html assets/demo.mm demo.html\n"
    );
}

/// Windows Release 版采用 GUI 子系统（双击不弹黑框），命令行模式下附着父终端以正常输出。
#[cfg(windows)]
fn attach_parent_console() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
    }
    // 已有控制台或输出被重定向时可能返回 0，安全忽略即可
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}
