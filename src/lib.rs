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
//!   格式支持：svg / pdf / opml / md / html / png / jpeg（html 为单文件离线 HTML；
//!   pdf 为单页矢量 PDF，文字可选中复制）

mod app;
mod async_task;
mod attributes;
mod canvas;
mod clone_persist;
mod commands;
mod export;
mod export_pdf;
mod filter;
mod i18n;
mod i18n_data;
mod icons;
mod import;
mod layout;
mod media;
mod mm;
mod model;
mod offline_html;
mod patterns;
#[cfg(feature = "perf")]
mod perf;
mod platform;
mod print;
// T60：Linux/macOS 的 CUPS 系统打印后端。测试构建在所有平台编译以便用注入执行器覆盖；
// Android 不启用 CUPS（保持“仅打印到文件”）。
#[cfg(any(test, all(unix, not(target_os = "android"))))]
mod print_unix;
mod rich;
mod templates;
mod text;
mod theme;
mod ui;
mod undo;
mod zh;

use std::path::{Path, PathBuf};

/// 应用窗口/任务栏图标（与 Windows exe 资源、Android 启动器共用同一 logo）。
fn app_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/app-icon.png"))
        .expect("内置应用图标 PNG 无效")
}

/// 桌面入口：解析命令行参数，执行 CLI 导出/帮助/性能工具，或启动 GUI。
pub fn run_desktop() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // T70/T73：命令行帮助与性能基准提示按系统语言翻译（缺翻译回退中文；GUI 启动后由界面偏好接管）。
    i18n::set_current(i18n::system_locale());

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
        Some("--perf") | Some("--perf-gui") | Some("--perf-t70")
    ) {
        attach_parent_console();
        if args[0] == "--perf" {
            let code = perf::run_headless(&args[1..]);
            std::process::exit(code);
        }
        if args[0] == "--perf-t70" {
            // T70：撤销历史新旧对比与异步打开/保存/导出的阻塞耗时基准。
            let code = perf::run_t70(&args[1..]);
            std::process::exit(code);
        }
        return perf::run_gui(&args[1..]);
    }

    // 打开图形界面：第一个参数如果是 .mm 文件则加载
    let initial_path = args.first().map(PathBuf::from);
    // 恢复上次窗口位置/尺寸/最大化状态（首次启动或读取失败时使用默认 1280×820）。
    let saved_window = app::saved_window_geometry();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size(saved_window.size.unwrap_or([1280.0, 820.0]))
        .with_min_inner_size([720.0, 480.0])
        .with_icon(app_icon())
        .with_title("思维导图 - freemind-rs");
    if let Some(pos) = saved_window.pos {
        viewport = viewport.with_position(pos);
    }
    if saved_window.maximized {
        viewport = viewport.with_maximized(true);
    }
    let options = eframe::NativeOptions {
        viewport,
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
    if args.len() < 3 {
        eprintln!(
            "用法：freemind-rs --export <svg|pdf|opml|md|html|png|jpeg> <输入.mm> <输出文件> [选项]"
        );
        std::process::exit(2);
    }
    let kind = args[0].as_str();
    let input = Path::new(&args[1]);
    let output = Path::new(&args[2]);
    // T55/T56 可选参数：范围、折叠、备注与位图尺寸/透明背景。
    // 默认使用 legacy()：保持折叠原样、含备注但不追加备注附录，使旧三参数调用输出与旧版语义一致。
    let mut options = export::ExportOptions::legacy();
    let mut bitmap = export::BitmapOptions::default();
    let branch_spec = match parse_export_flags(&args[3..], &mut options, &mut bitmap) {
        Ok(spec) => spec,
        Err((code, msg)) => {
            eprintln!("{msg}");
            std::process::exit(code);
        }
    };
    // 读入并解析一次：分支参数需要先定位节点，再按选项导出
    let bytes = match std::fs::read(input) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("导出失败：读取 {} 失败：{e}", input.display());
            std::process::exit(1);
        }
    };
    let map = match mm::parse(&bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("导出失败：{e:#}");
            std::process::exit(1);
        }
    };
    if let Some(spec) = branch_spec {
        match export::resolve_branch_spec(&map, &spec) {
            Ok(id) => options.scope = export::ExportScope::Branch(id),
            Err(e) => {
                eprintln!("导出失败：{e:#}");
                std::process::exit(1);
            }
        }
    }
    match export::export_map_to_file(&map, kind, output, input.parent(), &options, &bitmap) {
        Ok(()) => println!("已导出：{}", args[2]),
        Err(e) => {
            eprintln!("导出失败：{e:#}");
            std::process::exit(1);
        }
    }
}

/// 解析 `--export` 的位置参数之后的选项（T55/T56）。
///
/// 返回可选的分支标识；错误为（退出码，中文错误信息）。不修改地图与文件系统。
fn parse_export_flags(
    args: &[String],
    options: &mut export::ExportOptions,
    bitmap: &mut export::BitmapOptions,
) -> Result<Option<String>, (i32, String)> {
    let mut branch_spec: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--current-fold" => options.fold = export::ExportFold::Current,
            "--expanded" => options.fold = export::ExportFold::Expanded,
            "--no-notes" => options.include_notes = false,
            "--notes-appendix" => options.notes_appendix = true,
            "--transparent" => bitmap.transparent = true,
            "--branch" => {
                i += 1;
                let Some(spec) = args.get(i) else {
                    return Err((2, "导出失败：--branch 需要一个节点标识".to_string()));
                };
                branch_spec = Some(spec.clone());
            }
            "--scale" | "--width" | "--height" => {
                i += 1;
                let Some(value) = args.get(i) else {
                    return Err((2, format!("导出失败：{flag} 需要一个数值")));
                };
                let parsed = match flag {
                    "--scale" => value
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .map(export::BitmapSize::Scale),
                    "--width" => value
                        .parse::<u32>()
                        .ok()
                        .filter(|v| *v > 0)
                        .map(export::BitmapSize::Width),
                    _ => value
                        .parse::<u32>()
                        .ok()
                        .filter(|v| *v > 0)
                        .map(export::BitmapSize::Height),
                };
                match parsed {
                    Some(size) => bitmap.size = size,
                    None => {
                        return Err((2, format!("导出失败：{flag} 的取值无效：{value}")));
                    }
                }
            }
            other => {
                return Err((
                    2,
                    format!(
                        "导出失败：未知的导出选项：{other}（可用 --branch <标识> / --current-fold / --expanded / --no-notes / --notes-appendix / --scale <倍率> / --width <像素> / --height <像素> / --transparent）"
                    ),
                ));
            }
        }
        i += 1;
    }
    Ok(branch_spec)
}

fn print_help() {
    println!(
        "freemind-rs - FreeMind 兼容的思维导图编辑器\n\n\
         用法：\n  \
         freemind-rs [文件.mm]                          打开图形界面\n  \
         freemind-rs --export <svg|pdf|opml|md|html|png|jpeg> <输入.mm> <输出文件> [选项]  批量导出\n  \
         （html：单文件离线 HTML；png/jpeg：离屏整图位图；pdf：单页矢量 PDF，文字可选中复制）\n  \
         默认：保持文档折叠原样、含备注但不追加备注附录（与旧版 svg/opml/md/html 输出一致）\n  \
         选项：--branch <标识> 只导出分支（先序序号/文件内 ID/唯一标题）\n    \
         --current-fold 折叠分支的后代不导出  --expanded 全部展开  --no-notes 不含备注\n    \
         --notes-appendix 为 svg/pdf/png/jpeg 追加备注附录（默认关闭，保持旧 SVG 输出）\n    \
         --scale <倍率> 位图倍率（默认 2）  --width <像素>  --height <像素>  --transparent 透明背景（PNG）\n\n\
         示例：\n  \
         freemind-rs assets/demo.mm\n  \
         freemind-rs --export svg assets/demo.mm demo.svg\n  \
         freemind-rs --export pdf assets/demo.mm demo.pdf --notes-appendix\n  \
         freemind-rs --export html assets/demo.mm demo.html\n  \
         freemind-rs --export png assets/demo.mm demo.png --scale 2 --transparent\n  \
         freemind-rs --export png assets/demo.mm branch.png --branch 2 --current-fold --width 2000\n"
    );
    // T70：性能与内存基准用法（随系统语言显示，缺英文资源时回退中文原文）。
    println!(
        "{}",
        crate::i18n::trc("T70 性能与内存基准（需以 --features perf 构建）：\n  freemind-rs --perf-t70 undo old|new <wide|deep> <节点数> [--steps 120] [--budget-mib 6144]\n  freemind-rs --perf-t70 ops <wide|deep> <节点数> [--reps 3] [--svg]\n    比较旧式整图撤销与增量撤销的工作集/耗时；ops 测打开/保存/SVG 导出的同步阻塞与异步 UI 阻塞")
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

#[cfg(test)]
mod tests {
    use super::*;

    fn cli(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    /// T55/T56：命令行导出选项解析（默认值保持旧行为；范围/折叠/备注/位图选项与错误路径）。
    #[test]
    fn t55_命令行导出选项解析() {
        // 默认（legacy）：全图、保持折叠原样、含备注但不追加备注附录、位图 2 倍不透明
        let mut options = export::ExportOptions::legacy();
        let mut bitmap = export::BitmapOptions::default();
        assert!(parse_export_flags(&[], &mut options, &mut bitmap)
            .unwrap()
            .is_none());
        assert_eq!(options.scope, export::ExportScope::Whole);
        assert_eq!(options.fold, export::ExportFold::Preserve);
        assert!(options.include_notes);
        assert!(!options.notes_appendix);
        assert_eq!(bitmap.size, export::BitmapSize::Scale(2.0));
        assert!(!bitmap.transparent);

        // 组合选项
        let branch = parse_export_flags(
            &cli(&[
                "--branch",
                "ID_abc",
                "--current-fold",
                "--no-notes",
                "--notes-appendix",
                "--width",
                "1600",
                "--transparent",
            ]),
            &mut options,
            &mut bitmap,
        )
        .unwrap();
        assert_eq!(branch.as_deref(), Some("ID_abc"));
        assert_eq!(options.fold, export::ExportFold::Current);
        assert!(!options.include_notes);
        assert!(options.notes_appendix);
        assert_eq!(bitmap.size, export::BitmapSize::Width(1600));
        assert!(bitmap.transparent);

        // --expanded 可显式恢复；--scale / --height 覆盖尺寸
        assert!(parse_export_flags(
            &cli(&["--expanded", "--scale", "3.5"]),
            &mut options,
            &mut bitmap
        )
        .unwrap()
        .is_none());
        assert_eq!(options.fold, export::ExportFold::Expanded);
        assert_eq!(bitmap.size, export::BitmapSize::Scale(3.5));
        assert!(
            parse_export_flags(&cli(&["--height", "900"]), &mut options, &mut bitmap)
                .unwrap()
                .is_none()
        );
        assert_eq!(bitmap.size, export::BitmapSize::Height(900));

        // 错误路径：退出码 2 与可读错误信息
        let err =
            parse_export_flags(&cli(&["--scale", "0"]), &mut options, &mut bitmap).unwrap_err();
        assert_eq!(err.0, 2);
        assert!(err.1.contains("取值无效"), "{}", err.1);
        let err = parse_export_flags(&cli(&["--unknown"]), &mut options, &mut bitmap).unwrap_err();
        assert_eq!(err.0, 2);
        assert!(err.1.contains("未知的导出选项"), "{}", err.1);
        let err = parse_export_flags(&cli(&["--branch"]), &mut options, &mut bitmap).unwrap_err();
        assert_eq!(err.0, 2);
        assert!(err.1.contains("--branch"), "{}", err.1);
        let err = parse_export_flags(&cli(&["--width"]), &mut options, &mut bitmap).unwrap_err();
        assert_eq!(err.0, 2);
    }

    /// T55：命令行 `--branch` 标识解析（先序序号 / 文件内 ID / 唯一标题及错误）。
    #[test]
    fn t55_分支标识解析() {
        let mut m = crate::model::MindMap::with_root_text("根");
        let a = m.add_child(1, "甲", None).unwrap();
        let b = m.add_child(1, "乙", None).unwrap();
        m.find_mut(a).unwrap().file_id = Some("ID_a".into());
        // 先序序号：根=1，甲=2，乙=3
        assert_eq!(export::resolve_branch_spec(&m, "1").unwrap(), 1);
        assert_eq!(export::resolve_branch_spec(&m, "2").unwrap(), a);
        assert_eq!(export::resolve_branch_spec(&m, "3").unwrap(), b);
        // 文件内 ID 与唯一标题
        assert_eq!(export::resolve_branch_spec(&m, "ID_a").unwrap(), a);
        assert_eq!(export::resolve_branch_spec(&m, "乙").unwrap(), b);
        // 超出范围 / 找不到 / 空标识
        assert!(export::resolve_branch_spec(&m, "9").is_err());
        assert!(export::resolve_branch_spec(&m, "不存在").is_err());
        assert!(export::resolve_branch_spec(&m, "  ").is_err());
        // 标题重名需要改用序号或 ID
        let _ = m.add_child(1, "乙", None).unwrap();
        let err = export::resolve_branch_spec(&m, "乙").unwrap_err();
        assert!(err.to_string().contains("多个节点"), "{err}");
    }
}
