//! freemind-rs：兼容 FreeMind (.mm) 的桌面思维导图编辑器。
//!
//! 用法：
//! - `freemind-rs [文件.mm]`           打开图形界面（可带一个 .mm 文件）
//! - `freemind-rs --export <格式> <输入.mm> <输出文件>`  无窗口批量导出
//!   格式支持：svg / opml / md

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod canvas;
mod export;
mod icons;
mod import;
mod layout;
mod mm;
mod model;
#[cfg(feature = "perf")]
mod perf;
mod rich;
mod text;
mod theme;
mod ui;

use std::path::Path;

fn main() -> eframe::Result<()> {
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
    let initial_path = args.first().map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([720.0, 480.0])
            .with_title("思维导图 - freemind-rs"),
        ..Default::default()
    };

    eframe::run_native(
        "freemind-rs",
        options,
        Box::new(move |cc| Ok(Box::new(app::FreemindApp::new(cc, initial_path.clone())))),
    )
}

fn run_export(args: &[String]) {
    if args.len() != 3 {
        eprintln!("用法：freemind-rs --export <svg|opml|md> <输入.mm> <输出文件>");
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
         freemind-rs --export <svg|opml|md> <输入.mm> <输出文件>  批量导出\n\n\
         示例：\n  \
         freemind-rs assets/demo.mm\n  \
         freemind-rs --export svg assets/demo.mm demo.svg\n"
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
