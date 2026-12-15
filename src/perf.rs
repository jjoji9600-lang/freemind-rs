//! T68 性能基线工具（仅在 `perf` feature 下编译，不进入默认发布构建）。
//!
//! 两种模式：
//! - `freemind-rs --perf <wide|deep> <总节点数> [--write 输出.mm] [--budget-mib 6144]`
//!   无头：生成树、解析/打开、搜索、布局、拖拽落点重排、120 步撤销与峰值内存。
//! - `freemind-rs --perf-gui <wide|deep> <总节点数> [--write 输出.mm] [--warmup N] [--frames N]`
//!   真实窗口：启动到首帧、打开、空闲帧、注入拖拽状态后的整图重绘帧耗时。
//!
//! 内存为操作系统报告的进程工作集（Windows `PROCESS_MEMORY_COUNTERS`；
//! Linux `/proc/self/status` 的 VmRSS/VmHWM），非 Rust 堆精确统计。
//! 布局测量使用与内容规模相关的确定性近似文字宽度，不加载系统字体。

use crate::app::{Dragging, FreemindApp};
use crate::layout::{self, LayoutStyle};
use crate::mm;
use crate::model::{Node, NodeId};
use eframe::egui;
use std::fmt::Write as FmtWrite;
use std::fs;
use std::io::Write as IoWrite;
use std::path::PathBuf;
use std::time::Instant;

const UNDO_STEPS: usize = 120;
const DEFAULT_UNDO_BUDGET_MIB: u64 = 6144;

fn elapsed_ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn mib_text(bytes: Option<u64>) -> String {
    bytes
        .map(|value| format!("{:.1}", value as f64 / (1024.0 * 1024.0)))
        .unwrap_or_else(|| "n/a".to_string())
}

fn trace(message: &str) {
    if std::env::var_os("FREEMIND_PERF_TRACE").is_some() {
        eprintln!("perf_trace {message}");
        let _ = std::io::stderr().flush();
    }
}

/// 生成宽树、深树或诊断用纯链的 .mm 文本；`nodes` 含根节点。
///
/// 深树受解析器 200 层递归保护限制：使用 200 个节点的脊（最大允许深度）并在最深层
/// 扇出其余节点，这样 1k–100k 总节点数都能落在可加载的深树形状内。纯链用于暴露
/// “链长度超过深度上限即被拒绝”的失败点，不参与宽/深基准。
fn generate_tree_xml(shape: &str, nodes: usize) -> String {
    let mut xml = String::with_capacity(nodes.saturating_mul(32).max(256));
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<map version=\"1.0.1\">\n");
    xml.push_str("<node TEXT=\"性能根 目标\">\n");
    match shape {
        "wide" => {
            for index in 0..nodes.saturating_sub(1) {
                writeln!(&mut xml, "<node TEXT=\"节点 {index}\"/>").expect("String 写入不会失败");
            }
        }
        "chain" => {
            for index in 0..nodes.saturating_sub(1) {
                writeln!(&mut xml, "<node TEXT=\"节点 {index}\">").expect("String 写入不会失败");
            }
            for _ in 0..nodes.saturating_sub(1) {
                xml.push_str("</node>\n");
            }
        }
        _ => {
            let spine = nodes.min(200);
            for index in 0..spine.saturating_sub(1) {
                writeln!(&mut xml, "<node TEXT=\"节点 {index}\">").expect("String 写入不会失败");
            }
            for index in spine.saturating_sub(1)..nodes.saturating_sub(1) {
                writeln!(&mut xml, "<node TEXT=\"节点 {index}\"/>").expect("String 写入不会失败");
            }
            for _ in 0..spine.saturating_sub(1) {
                xml.push_str("</node>\n");
            }
        }
    }
    xml.push_str("</node>\n</map>\n");
    xml
}

fn approx_measure(node: &Node, font: f32) -> egui::Vec2 {
    egui::vec2(node.text.chars().count() as f32 * font * 0.6, font * 1.2)
}

/// 选一个存在同级兄弟的节点作为拖拽目标；纯链没有兄弟时回退到首个子节点。
fn find_sibling_target(node: &Node) -> Option<NodeId> {
    if node.children.len() > 1 {
        return Some(node.children[0].id);
    }
    for child in &node.children {
        if let Some(id) = find_sibling_target(child) {
            return Some(id);
        }
    }
    None
}

/// 运行无头性能基准；返回进程退出码。
pub fn run_headless(args: &[String]) -> i32 {
    if args.len() < 2 {
        eprintln!(
            "用法：freemind-rs --perf <wide|deep|chain> <总节点数> [--write 输出.mm] [--budget-mib 6144]"
        );
        return 2;
    }
    let shape = args[0].as_str();
    if !matches!(shape, "wide" | "deep" | "chain") {
        eprintln!("形状必须是 wide、deep 或 chain");
        return 2;
    }
    let nodes: usize = match args[1].parse() {
        Ok(value) if value >= 1 => value,
        _ => {
            eprintln!("节点数必须是正整数");
            return 2;
        }
    };
    let mut write_path: Option<PathBuf> = None;
    let mut budget_mib = DEFAULT_UNDO_BUDGET_MIB;
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--write" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("--write 需要输出路径");
                    return 2;
                }
                write_path = Some(PathBuf::from(&args[index]));
            }
            "--budget-mib" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("--budget-mib 需要数字");
                    return 2;
                }
                match args[index].parse::<u64>() {
                    Ok(value) => budget_mib = value,
                    Err(_) => {
                        eprintln!("--budget-mib 需要非负整数；0 表示不限制");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("未知参数：{other}");
                return 2;
            }
        }
        index += 1;
    }

    trace("headless phase=generate");
    let generate_start = Instant::now();
    let xml = generate_tree_xml(shape, nodes);
    let generate_ms = elapsed_ms(generate_start);
    let xml_bytes = xml.len();
    if let Some(path) = write_path {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(error) = fs::write(&path, &xml) {
            println!("mode=headless shape={shape} nodes={nodes} status=write_error");
            println!("error={error}");
            return 1;
        }
    }

    trace("headless phase=parse");
    let open_start = Instant::now();
    let map = match mm::parse(xml.as_bytes()) {
        Ok(map) => map,
        Err(error) => {
            println!("mode=headless shape={shape} nodes={nodes} status=parse_error");
            println!(
                "xml_bytes={xml_bytes} generate_ms={generate_ms:.2} open_ms={:.2}",
                elapsed_ms(open_start)
            );
            println!("error={error}");
            return 1;
        }
    };
    let open_ms = elapsed_ms(open_start);
    trace("headless phase=parse_done");

    let search_start = Instant::now();
    let hits = map.search("目标");
    let search_ms = elapsed_ms(search_start);
    let search_hits = hits.len();
    drop(hits);

    let style = LayoutStyle::default();
    let layout_start = Instant::now();
    let initial_layout = layout::layout(&map, &style, approx_measure);
    let layout_ms = elapsed_ms(layout_start);
    drop(initial_layout);
    trace("headless phase=layout_done");

    // 以“移动一个同级节点 + 全图重排”作为拖动落点后的逻辑帧上界；
    // 真实 UI 帧的渲染耗时见 --perf-gui 模式。
    let mut map = map;
    let target = find_sibling_target(&map.root).or_else(|| map.root.children.first().map(|n| n.id));
    let drag_frames = 3usize;
    let mut drag_moves = 0usize;
    trace("headless phase=drag");
    let drag_start = Instant::now();
    for frame in 0..drag_frames {
        if let Some(id) = target {
            if map.move_sibling(id, if frame % 2 == 0 { 1 } else { -1 }) {
                drag_moves += 1;
            }
        }
        let reflow = layout::layout(&map, &style, approx_measure);
        drop(reflow);
    }
    let drag_frame_ms = elapsed_ms(drag_start) / drag_frames as f64;
    trace("headless phase=drag_done");

    // 撤销峰值：当前图（working）+ 120 个完整 MindMap 快照，与 push_undo 的 120 步上限一致。
    // 工作集超过预算时主动停止并报告实际完成步数，避免在本机触发系统级 OOM。
    let before = memory_info();
    let ws_before = before.map(|(working_set, _)| working_set);
    let peak_before = before.map(|(_, peak)| peak);
    let budget_bytes = budget_mib.saturating_mul(1024 * 1024);
    let mut working = map;
    let mut undo = Vec::with_capacity(UNDO_STEPS);
    trace("headless phase=undo");
    let undo_start = Instant::now();
    let mut undo_steps = 0usize;
    for step in 0..UNDO_STEPS {
        if budget_bytes > 0 {
            if let Some((working_set, _)) = memory_info() {
                if working_set > budget_bytes {
                    break;
                }
            }
        }
        undo.push(working.clone());
        let root = working.root.id;
        if let Some(node) = working.find_mut(root) {
            node.text = format!("性能根 目标 撤销 {step}");
        }
        undo_steps = step + 1;
    }
    let undo_ms = elapsed_ms(undo_start);
    let after = memory_info();
    let ws_after = after.map(|(working_set, _)| working_set);
    let peak_after = after.map(|(_, peak)| peak);
    let undo_complete = undo_steps == UNDO_STEPS;
    trace("headless phase=undo_done");

    println!("mode=headless shape={shape} nodes={nodes} status=ok");
    println!("xml_bytes={xml_bytes} generate_ms={generate_ms:.2}");
    println!("open_ms={open_ms:.2}");
    println!("search_ms={search_ms:.2} search_hits={search_hits}");
    println!("layout_ms={layout_ms:.2}");
    println!("drag_frames={drag_frames} drag_frame_ms={drag_frame_ms:.2} drag_moves={drag_moves}");
    println!("undo_steps={undo_steps} undo_complete={undo_complete} undo_ms={undo_ms:.2}");
    println!(
        "ws_before_undo_mib={} ws_after_undo_mib={} peak_before_undo_mib={} peak_after_undo_mib={} budget_mib={budget_mib}",
        mib_text(ws_before),
        mib_text(ws_after),
        mib_text(peak_before),
        mib_text(peak_after),
    );
    drop(undo);
    0
}

/// 运行真实窗口基准；首帧前调用 `open_path_with_backup` 并计时，随后测空闲帧与拖拽重绘帧。
pub fn run_gui(args: &[String]) -> eframe::Result<()> {
    if args.len() < 2 {
        eprintln!(
            "用法：freemind-rs --perf-gui <wide|deep|chain> <总节点数> [--write 输出.mm] [--warmup 2] [--frames 3]"
        );
        std::process::exit(2);
    }
    let shape_name = match args[0].as_str() {
        "wide" => "wide",
        "deep" => "deep",
        "chain" => "chain",
        _ => {
            eprintln!("形状必须是 wide、deep 或 chain");
            std::process::exit(2);
        }
    };
    let nodes: usize = match args[1].parse() {
        Ok(value) if value >= 1 => value,
        _ => {
            eprintln!("节点数必须是正整数");
            std::process::exit(2);
        }
    };
    let mut write_path: Option<PathBuf> = None;
    let mut warmup = 2usize;
    let mut drag_frames = 3usize;
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--write" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("--write 需要输出路径");
                    std::process::exit(2);
                }
                write_path = Some(PathBuf::from(&args[index]));
            }
            "--warmup" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("--warmup 需要数字");
                    std::process::exit(2);
                }
                match args[index].parse::<usize>() {
                    Ok(value) => warmup = value,
                    Err(_) => {
                        eprintln!("--warmup 需要非负整数");
                        std::process::exit(2);
                    }
                }
            }
            "--frames" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("--frames 需要数字");
                    std::process::exit(2);
                }
                match args[index].parse::<usize>() {
                    Ok(value) if value >= 1 => drag_frames = value,
                    _ => {
                        eprintln!("--frames 需要正整数");
                        std::process::exit(2);
                    }
                }
            }
            other => {
                eprintln!("未知参数：{other}");
                std::process::exit(2);
            }
        }
        index += 1;
    }

    let generate_start = Instant::now();
    let xml = generate_tree_xml(shape_name, nodes);
    let generate_ms = elapsed_ms(generate_start);
    let xml_bytes = xml.len();
    let path = write_path.unwrap_or_else(|| {
        PathBuf::from("target").join("perf").join(format!(
            "gui-tree-{shape_name}-{nodes}-{}.mm",
            std::process::id()
        ))
    });
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Err(error) = fs::write(&path, &xml) {
        eprintln!("写入基准树失败 {}：{error}", path.display());
        std::process::exit(1);
    }

    trace("gui phase=run_native");
    let start = Instant::now();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_title("freemind-rs perf"),
        ..Default::default()
    };
    eframe::run_native(
        "freemind-rs-perf",
        options,
        Box::new(move |cc| {
            Ok(Box::new(BenchApp::new(
                cc,
                path,
                shape_name,
                nodes,
                xml_bytes,
                generate_ms,
                warmup,
                drag_frames,
                start,
            )))
        }),
    )
}

struct BenchApp {
    inner: FreemindApp,
    path: Option<PathBuf>,
    shape: &'static str,
    nodes: usize,
    xml_bytes: usize,
    generate_ms: f64,
    warmup_target: usize,
    drag_target: usize,
    target_id: Option<NodeId>,
    started_drag: bool,
    startup_ms: Option<f64>,
    open_ms: Option<f64>,
    warmup_ms: Vec<f64>,
    drag_ms: Vec<f64>,
    start: Instant,
}

impl BenchApp {
    #[allow(clippy::too_many_arguments)]
    fn new(
        cc: &eframe::CreationContext<'_>,
        path: PathBuf,
        shape: &'static str,
        nodes: usize,
        xml_bytes: usize,
        generate_ms: f64,
        warmup: usize,
        drag_frames: usize,
        start: Instant,
    ) -> Self {
        let mut inner = FreemindApp::new(cc, None);
        // 基准使用固定窗口布局；不扫描/恢复草稿，避免覆盖层影响帧耗时。
        inner.prefs.show_outline = false;
        inner.prefs.show_inspector = false;
        inner.drafts_scanned = true;
        Self {
            inner,
            path: Some(path),
            shape,
            nodes,
            xml_bytes,
            generate_ms,
            warmup_target: warmup,
            drag_target: drag_frames,
            target_id: None,
            started_drag: false,
            startup_ms: None,
            open_ms: None,
            warmup_ms: Vec::new(),
            drag_ms: Vec::new(),
            start,
        }
    }

    #[allow(clippy::exit)]
    fn print_and_exit(&self) -> ! {
        println!(
            "mode=gui shape={} nodes={} xml_bytes={} status=ok",
            self.shape, self.nodes, self.xml_bytes
        );
        println!("generate_ms={:.2}", self.generate_ms);
        println!("startup_ms={:.2}", self.startup_ms.unwrap_or(0.0));
        println!("open_ms={:.2}", self.open_ms.unwrap_or(0.0));
        println!(
            "idle_frame_ms={}",
            self.warmup_ms
                .last()
                .map(|value| format!("{value:.2}"))
                .unwrap_or_else(|| "n/a".to_string())
        );
        println!("warmup_frames={}", self.warmup_ms.len());
        println!("drag_frames={}", self.drag_ms.len());
        if !self.drag_ms.is_empty() {
            let min = self.drag_ms.iter().copied().fold(f64::INFINITY, f64::min);
            let max = self
                .drag_ms
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            let avg = self.drag_ms.iter().sum::<f64>() / self.drag_ms.len() as f64;
            println!(
                "drag_frame_min_ms={min:.2} drag_frame_avg_ms={avg:.2} drag_frame_max_ms={max:.2}"
            );
        }
        let _ = std::io::stdout().flush();
        std::process::exit(0);
    }
}

impl eframe::App for BenchApp {
    #[allow(clippy::exit)]
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.startup_ms.is_none() {
            self.startup_ms = Some(self.start.elapsed().as_secs_f64() * 1000.0);
        }
        if let Some(path) = self.path.take() {
            let open_start = Instant::now();
            trace("gui phase=open");
            self.inner.open_path_with_backup(&path, ctx);
            self.open_ms = Some(elapsed_ms(open_start));
            trace("gui phase=open_done");
            if self.inner.file_path.as_deref() != Some(path.as_path()) {
                println!(
                    "mode=gui shape={} nodes={} xml_bytes={} status=open_error",
                    self.shape, self.nodes, self.xml_bytes
                );
                println!("open_ms={:.2}", self.open_ms.unwrap_or(0.0));
                println!("detail={}", self.inner.status);
                let _ = std::io::stdout().flush();
                std::process::exit(1);
            }
            self.target_id = find_sibling_target(&self.inner.map.root)
                .or_else(|| self.inner.map.root.children.first().map(|node| node.id))
                .or(Some(self.inner.map.root.id));
        }
        let measured = self.warmup_ms.len() + self.drag_ms.len();
        let is_drag_frame = measured >= self.warmup_target;
        if is_drag_frame && self.drag_ms.is_empty() {
            trace("gui phase=drag");
        }
        if is_drag_frame {
            if let Some(id) = self.target_id {
                if !self.started_drag {
                    self.started_drag = true;
                    self.inner.select_only(id);
                }
                let pointer = if self.inner.canvas.is_finite() {
                    self.inner.canvas.center()
                } else {
                    egui::Pos2::ZERO
                };
                self.inner.drag = Some(Dragging {
                    id,
                    pointer,
                    copy: false,
                });
            }
        }
        let frame_start = Instant::now();
        eframe::App::update(&mut self.inner, ctx, frame);
        let frame_ms = elapsed_ms(frame_start);
        if is_drag_frame {
            self.drag_ms.push(frame_ms);
            if self.drag_ms.len() >= self.drag_target {
                self.print_and_exit();
            }
        } else {
            self.warmup_ms.push(frame_ms);
        }
        ctx.request_repaint();
    }
}

/// 当前工作集与峰值工作集（字节）。Linux 读取 `/proc/self/status`，Windows 使用进程计数器。
#[cfg(windows)]
fn memory_info() -> Option<(u64, u64)> {
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut std::ffi::c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }
    let mut counters = ProcessMemoryCounters {
        cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
        ..Default::default()
    };
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    if ok == 0 {
        None
    } else {
        Some((
            counters.working_set_size as u64,
            counters.peak_working_set_size as u64,
        ))
    }
}

#[cfg(target_os = "linux")]
fn memory_info() -> Option<(u64, u64)> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    fn value_kib(status: &str, key: &str) -> Option<u64> {
        status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|value| value.parse::<u64>().ok())
    }
    let rss = value_kib(&status, "VmRSS:")? * 1024;
    let peak = value_kib(&status, "VmHWM:")? * 1024;
    Some((rss, peak))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn memory_info() -> Option<(u64, u64)> {
    None
}
