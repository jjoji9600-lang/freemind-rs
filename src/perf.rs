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
use crate::export;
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

// ---------------------------------------------------------------------------
// T70 内存与异步基准（`--perf-t70`）：撤销历史新旧对比 + 打开/保存/导出的界面阻塞耗时
// ---------------------------------------------------------------------------

fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    values[values.len() / 2]
}

fn min_max(values: &[f64]) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for &value in values {
        min = min.min(value);
        max = max.max(value);
    }
    (min, max)
}

/// T70 基准入口：`--perf-t70 <undo|ops> ...`。
///
/// - `undo old|new <wide|deep> <节点数> [--steps 120] [--budget-mib 6144]`：
///   同进程分别测量旧式整图克隆撤销栈（`Vec<MindMap>`）与新式增量撤销栈（`UndoStack`）
///   在 120 步编辑下的耗时与工作集峰值；每个样本单独进程，避免互相影响。
/// - `ops <wide|deep> <节点数> [--reps 3] [--svg]`：
///   测量打开/保存/（可选）SVG 导出的“同步阻塞”与“异步 UI 阻塞/总耗时”；
///   异步打开只计提交任务耗时（读文件+解析在工作线程），异步保存/导出的 UI 阻塞含
///   交给工作线程前的地图快照克隆（这是当前实现仍需在 UI 线程完成的唯一重活）。
pub fn run_t70(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!(
            "{}",
            crate::ui_fmt!(
                "用法：freemind-rs --perf-t70 <undo old|new|ops> <wide|deep> <节点数> [--steps N] [--budget-mib N] [--reps N] [--svg]"
            )
        );
        return 2;
    }
    match args[0].as_str() {
        "undo" => run_t70_undo(&args[1..]),
        "ops" => run_t70_ops(&args[1..]),
        other => {
            eprintln!(
                "{}",
                crate::ui_fmt!("未知 T70 基准模式：{other}（支持 undo、ops）")
            );
            2
        }
    }
}

/// 解析形状参数（仅 wide/deep；chain 作为失败点诊断不属于 T70 撤销对比）。
fn t70_parse_shape(text: &str) -> Option<&'static str> {
    match text {
        "wide" => Some("wide"),
        "deep" => Some("deep"),
        _ => None,
    }
}

fn run_t70_undo(args: &[String]) -> i32 {
    // args: <old|new> <shape> <nodes> [--steps N] [--budget-mib N]
    if args.len() < 3 {
        eprintln!(
            "{}",
            crate::ui_fmt!(
                "用法：freemind-rs --perf-t70 undo <old|new> <wide|deep> <节点数> [--steps 120] [--budget-mib 6144]"
            )
        );
        return 2;
    }
    let mode = args[0].as_str();
    if !matches!(mode, "old" | "new") {
        eprintln!("{}", crate::ui_fmt!("undo 模式必须是 old 或 new"));
        return 2;
    }
    let Some(shape) = t70_parse_shape(&args[1]) else {
        eprintln!("{}", crate::ui_fmt!("形状必须是 wide 或 deep"));
        return 2;
    };
    let nodes: usize = match args[2].parse() {
        Ok(value) if value >= 1 => value,
        _ => {
            eprintln!("{}", crate::ui_fmt!("节点数必须是正整数"));
            return 2;
        }
    };
    let mut steps = UNDO_STEPS;
    let mut budget_mib = DEFAULT_UNDO_BUDGET_MIB;
    let mut index = 3;
    while index < args.len() {
        match args[index].as_str() {
            "--steps" => {
                index += 1;
                match args.get(index).and_then(|v| v.parse::<usize>().ok()) {
                    Some(value) if value >= 1 => steps = value,
                    _ => {
                        eprintln!("{}", crate::ui_fmt!("--steps 需要正整数"));
                        return 2;
                    }
                }
            }
            "--budget-mib" => {
                index += 1;
                match args.get(index).and_then(|v| v.parse::<u64>().ok()) {
                    Some(value) => budget_mib = value,
                    None => {
                        eprintln!(
                            "{}",
                            crate::ui_fmt!("--budget-mib 需要非负整数；0 表示不限制")
                        );
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("{}", crate::ui_fmt!("未知参数：{other}"));
                return 2;
            }
        }
        index += 1;
    }

    let xml = generate_tree_xml(shape, nodes);
    let open_start = Instant::now();
    let map = match mm::parse(xml.as_bytes()) {
        Ok(map) => map,
        Err(error) => {
            println!("mode=t70-undo kind={mode} shape={shape} nodes={nodes} status=parse_error");
            println!("error={error}");
            return 1;
        }
    };
    let open_ms = elapsed_ms(open_start);
    drop(xml);
    let mut working = map;
    let budget_bytes = budget_mib.saturating_mul(1024 * 1024);
    let before = memory_info();
    let ws_before = before.map(|(ws, _)| ws);
    let peak_before = before.map(|(_, peak)| peak);

    let mut undo_old: Vec<crate::model::MindMap> = Vec::with_capacity(UNDO_STEPS);
    let mut undo_new = crate::undo::UndoStack::new();
    let undo_start = Instant::now();
    let mut undo_steps = 0usize;
    let mut push_total_ms = 0.0f64;
    for step in 0..steps {
        if budget_bytes > 0 {
            if let Some((working_set, _)) = memory_info() {
                if working_set > budget_bytes {
                    break;
                }
            }
        }
        // 与 app.rs 的 push_undo / do_undo 一致：压入的是“编辑前”的当前地图，
        // 随后修改根文字模拟一次编辑；历史快照不包含搜索折叠覆盖与过滤隐藏。
        match mode {
            "old" => {
                undo_old.push(working.clone());
                if undo_old.len() > UNDO_STEPS {
                    undo_old.remove(0);
                }
            }
            _ => {
                let push_start = Instant::now();
                undo_new.push_from(&working, &[]);
                push_total_ms += elapsed_ms(push_start);
            }
        }
        let root = working.root.id;
        if let Some(node) = working.find_mut(root) {
            node.text = format!("性能根 目标 撤销 {step}");
        }
        undo_steps = step + 1;
    }
    let undo_ms = elapsed_ms(undo_start);
    let after = memory_info();
    let ws_after = after.map(|(ws, _)| ws);
    let peak_after = after.map(|(_, peak)| peak);
    let delta = match (ws_before, ws_after) {
        (Some(a), Some(b)) => Some(b.saturating_sub(a)),
        _ => None,
    };

    // 新实现额外验证一次弹出：返回完整地图并能还原到编辑前内容。
    let mut pop_ms = None;
    let mut pop_ok = None;
    if mode == "new" && undo_steps > 0 {
        let pop_start = Instant::now();
        if let Some(popped) = undo_new.pop() {
            pop_ms = Some(elapsed_ms(pop_start));
            // 第 k 次压栈保存的是“第 k 次编辑前”的状态：第 0 步是初始根文字，
            // 第 1 步是“撤销 0”，依此类推；弹出栈顶即最后一次压栈的快照。
            let expected_text = if undo_steps >= 2 {
                format!("性能根 目标 撤销 {}", undo_steps - 2)
            } else {
                "性能根 目标".to_string()
            };
            pop_ok = Some(popped.root.text == expected_text && popped.total_nodes() == nodes);
        }
    }

    println!("mode=t70-undo kind={mode} shape={shape} nodes={nodes} status=ok");
    println!("open_ms={open_ms:.2}");
    println!(
        "undo_steps={undo_steps} undo_complete={} undo_ms={undo_ms:.2} avg_step_ms={:.2}",
        undo_steps == steps,
        if undo_steps > 0 {
            undo_ms / undo_steps as f64
        } else {
            0.0
        }
    );
    if mode == "new" && undo_steps > 0 {
        println!(
            "undo_push_ms={push_total_ms:.2} undo_push_avg_ms={:.2} undo_other_ms={:.2}",
            push_total_ms / undo_steps as f64,
            undo_ms - push_total_ms
        );
    }
    println!(
        "ws_before_mib={} ws_after_mib={} delta_mib={} peak_before_mib={} peak_after_mib={} budget_mib={budget_mib}",
        mib_text(ws_before),
        mib_text(ws_after),
        mib_text(delta),
        mib_text(peak_before),
        mib_text(peak_after),
    );
    if let Some(ms) = pop_ms {
        println!(
            "undo_pop_ms={ms:.2} undo_pop_ok={}",
            pop_ok.unwrap_or(false)
        );
    }
    if mode == "new" {
        let (records, chunks, snapshots) = undo_new.storage_stats();
        println!("undo_records={records} undo_chunks={chunks} undo_snapshots={snapshots}");
    }
    0
}

fn run_t70_ops(args: &[String]) -> i32 {
    // args: <shape> <nodes> [--reps N] [--svg]
    if args.len() < 2 {
        eprintln!(
            "{}",
            crate::ui_fmt!(
                "用法：freemind-rs --perf-t70 ops <wide|deep> <节点数> [--reps 3] [--svg]"
            )
        );
        return 2;
    }
    let Some(shape) = t70_parse_shape(&args[0]) else {
        eprintln!("{}", crate::ui_fmt!("形状必须是 wide 或 deep"));
        return 2;
    };
    let nodes: usize = match args[1].parse() {
        Ok(value) if value >= 1 => value,
        _ => {
            eprintln!("{}", crate::ui_fmt!("节点数必须是正整数"));
            return 2;
        }
    };
    let mut reps = 3usize;
    let mut measure_svg = false;
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--reps" => {
                index += 1;
                match args.get(index).and_then(|v| v.parse::<usize>().ok()) {
                    Some(value) if value >= 1 => reps = value,
                    _ => {
                        eprintln!("{}", crate::ui_fmt!("--reps 需要正整数"));
                        return 2;
                    }
                }
            }
            "--svg" => measure_svg = true,
            other => {
                eprintln!("{}", crate::ui_fmt!("未知参数：{other}"));
                return 2;
            }
        }
        index += 1;
    }

    let dir = PathBuf::from("target").join("perf-t70");
    if let Err(error) = fs::create_dir_all(&dir) {
        eprintln!(
            "{}",
            crate::ui_fmt!("创建 T70 基准目录失败 {}：{error}", dir.display())
        );
        return 1;
    }
    let input = dir.join(format!("ops-{shape}-{nodes}-{}.mm", std::process::id()));
    let xml = generate_tree_xml(shape, nodes);
    if let Err(error) = fs::write(&input, &xml) {
        eprintln!(
            "{}",
            crate::ui_fmt!("写入基准树失败 {}：{error}", input.display())
        );
        return 1;
    }
    drop(xml);

    // 1) 同步打开：读文件 + 解析（与 write_file/load_file 原先在 UI 线程做的重活一致）。
    let mut open_sync = Vec::with_capacity(reps);
    let mut keep_map = None;
    for _ in 0..reps {
        let start = Instant::now();
        let bytes = match fs::read(&input) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("{}", crate::ui_fmt!("读取基准树失败：{error}"));
                return 1;
            }
        };
        let map = match mm::parse(&bytes) {
            Ok(map) => map,
            Err(error) => {
                eprintln!("{}", crate::ui_fmt!("解析基准树失败：{error}"));
                return 1;
            }
        };
        open_sync.push(elapsed_ms(start));
        keep_map = Some(map);
    }
    let map = keep_map.expect("reps >= 1");
    let ws_after_open = memory_info().map(|(ws, _)| ws);

    // 2) 异步打开：提交任务耗时（UI 阻塞）与从提交到结果可取回的总耗时。
    let mut open_submit = Vec::with_capacity(reps);
    let mut open_total = Vec::with_capacity(reps);
    for _ in 0..reps {
        let mut tasks: crate::async_task::AsyncTasks<u64> = crate::async_task::AsyncTasks::new();
        let worker_path = input.clone();
        let start = Instant::now();
        let _job = tasks.spawn(
            crate::async_task::JobKind::Open {
                path: input.clone(),
                created_tab: false,
                prev_tab_uid: None,
            },
            0,
            0,
            || {},
            move |_cancel| {
                let Ok(bytes) = fs::read(&worker_path) else {
                    return 0;
                };
                match mm::parse(&bytes) {
                    Ok(map) => map.total_nodes() as u64,
                    Err(_) => 0,
                }
            },
        );
        open_submit.push(elapsed_ms(start));
        let completed = wait_async_tasks(&mut tasks);
        open_total.push(elapsed_ms(start));
        if !completed {
            eprintln!("{}", crate::ui_fmt!("异步打开任务超时"));
            return 1;
        }
    }

    // 3) 保存：快照克隆、序列化、原子写；同步总耗时与异步 UI 阻塞/总耗时对比。
    let out_dir = dir.join(format!("ops-{shape}-{nodes}-out-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out_dir);
    if let Err(error) = fs::create_dir_all(&out_dir) {
        eprintln!("{}", crate::ui_fmt!("创建基准输出目录失败：{error}"));
        return 1;
    }
    let save_path = out_dir.join("save.mm");
    let mut clone_ms = Vec::with_capacity(reps);
    for _ in 0..reps {
        let start = Instant::now();
        let snapshot = map.clone();
        clone_ms.push(elapsed_ms(start));
        drop(snapshot);
    }
    let mut serialize_ms = Vec::with_capacity(reps);
    let mut serialized = None;
    for _ in 0..reps {
        let start = Instant::now();
        let xml = match mm::to_xml(&map) {
            Ok(xml) => xml,
            Err(error) => {
                eprintln!("{}", crate::ui_fmt!("序列化失败：{error}"));
                return 1;
            }
        };
        serialize_ms.push(elapsed_ms(start));
        serialized = Some(xml);
    }
    let serialized = serialized.expect("reps >= 1");
    let mut write_ms = Vec::with_capacity(reps);
    for _ in 0..reps {
        let start = Instant::now();
        if let Err(error) = crate::app::write_file_atomic(&save_path, serialized.as_bytes()) {
            eprintln!("{}", crate::ui_fmt!("同步写入失败：{error}"));
            return 1;
        }
        write_ms.push(elapsed_ms(start));
    }
    let mut save_async_ui = Vec::with_capacity(reps);
    let mut save_async_total = Vec::with_capacity(reps);
    for _ in 0..reps {
        let mut tasks: crate::async_task::AsyncTasks<u64> = crate::async_task::AsyncTasks::new();
        let worker_path = save_path.clone();
        let start = Instant::now();
        // 异步保存仍需要在 UI 线程取地图快照（其余序列化、写盘、历史快照在线程中完成）。
        let snapshot = map.clone();
        let _job = tasks.spawn(
            crate::async_task::JobKind::Save {
                path: save_path.clone(),
            },
            0,
            0,
            || {},
            move |_cancel| {
                let Ok(xml) = mm::to_xml(&snapshot) else {
                    return 0;
                };
                match crate::app::write_file_atomic(&worker_path, xml.as_bytes()) {
                    Ok(()) => xml.len() as u64,
                    Err(_) => 0,
                }
            },
        );
        save_async_ui.push(elapsed_ms(start));
        let completed = wait_async_tasks(&mut tasks);
        save_async_total.push(elapsed_ms(start));
        if !completed {
            eprintln!("{}", crate::ui_fmt!("异步保存任务超时"));
            return 1;
        }
    }

    // 4) 可选：SVG 导出（布局测量 + 序列化 + 写盘）同步与异步对比。
    let mut svg_sync = Vec::new();
    let mut svg_async_ui = Vec::new();
    let mut svg_async_total = Vec::new();
    let mut svg_bytes = 0usize;
    if measure_svg {
        let style = LayoutStyle::default();
        let options = export::ExportOptions::default();
        let svg_path = out_dir.join("export.svg");
        for _ in 0..reps {
            let start = Instant::now();
            let snapshot = map.clone();
            let svg = match export::export_svg_with_options(&snapshot, &style, None, &options) {
                Ok(svg) => svg,
                Err(error) => {
                    eprintln!("{}", crate::ui_fmt!("SVG 导出失败：{error}"));
                    return 1;
                }
            };
            svg_bytes = svg.len();
            if let Err(error) = crate::app::write_file_atomic(&svg_path, svg.as_bytes()) {
                eprintln!("{}", crate::ui_fmt!("SVG 写入失败：{error}"));
                return 1;
            }
            svg_sync.push(elapsed_ms(start));
        }
        for _ in 0..reps {
            let mut tasks: crate::async_task::AsyncTasks<u64> =
                crate::async_task::AsyncTasks::new();
            let worker_path = svg_path.clone();
            let start = Instant::now();
            let snapshot = map.clone();
            let style = style.clone();
            let _job = tasks.spawn(
                crate::async_task::JobKind::Export {
                    path: svg_path.clone(),
                },
                0,
                0,
                || {},
                move |_cancel| {
                    let Ok(svg) =
                        export::export_svg_with_options(&snapshot, &style, None, &options)
                    else {
                        return 0;
                    };
                    match crate::app::write_file_atomic(&worker_path, svg.as_bytes()) {
                        Ok(()) => svg.len() as u64,
                        Err(_) => 0,
                    }
                },
            );
            svg_async_ui.push(elapsed_ms(start));
            let completed = wait_async_tasks(&mut tasks);
            svg_async_total.push(elapsed_ms(start));
            if !completed {
                eprintln!("{}", crate::ui_fmt!("异步 SVG 导出任务超时"));
                return 1;
            }
        }
    }

    let after = memory_info();
    let peak = after.map(|(_, peak)| peak);
    let ws = after.map(|(ws, _)| ws);
    let (open_sync_min, open_sync_max) = min_max(&open_sync);
    let (open_submit_min, open_submit_max) = min_max(&open_submit);
    let (save_async_ui_min, save_async_ui_max) = min_max(&save_async_ui);
    println!("mode=t70-ops shape={shape} nodes={nodes} status=ok reps={reps}");
    println!(
        "open_sync_ms={:.2} open_sync_min_ms={open_sync_min:.2} open_sync_max_ms={open_sync_max:.2}",
        median(&mut open_sync)
    );
    println!(
        "open_async_submit_ms={:.2} open_async_submit_min_ms={open_submit_min:.2} open_async_submit_max_ms={open_submit_max:.2} open_async_total_ms={:.2}",
        median(&mut open_submit),
        median(&mut open_total)
    );
    let clone_med = median(&mut clone_ms);
    let serialize_med = median(&mut serialize_ms);
    let write_med = median(&mut write_ms);
    println!(
        "save_clone_ms={clone_med:.2} save_serialize_ms={serialize_med:.2} save_write_ms={write_med:.2} save_sync_total_ms={:.2}",
        clone_med + serialize_med + write_med
    );
    println!(
        "save_async_ui_ms={:.2} save_async_ui_min_ms={save_async_ui_min:.2} save_async_ui_max_ms={save_async_ui_max:.2} save_async_total_ms={:.2}",
        median(&mut save_async_ui),
        median(&mut save_async_total)
    );
    if measure_svg {
        let (svg_ui_min, svg_ui_max) = min_max(&svg_async_ui);
        println!(
            "svg_bytes={svg_bytes} svg_sync_total_ms={:.2} svg_async_ui_ms={:.2} svg_async_ui_min_ms={svg_ui_min:.2} svg_async_ui_max_ms={svg_ui_max:.2} svg_async_total_ms={:.2}",
            median(&mut svg_sync),
            median(&mut svg_async_ui),
            median(&mut svg_async_total)
        );
    }
    println!(
        "ws_after_open_mib={} ws_mib={} peak_mib={}",
        mib_text(ws_after_open),
        mib_text(ws),
        mib_text(peak),
    );
    let _ = fs::remove_file(&input);
    let _ = fs::remove_dir_all(&out_dir);
    0
}

/// 等待后台任务完成（T70 基准辅助；最多 10 分钟）。
fn wait_async_tasks<T>(tasks: &mut crate::async_task::AsyncTasks<T>) -> bool {
    let deadline = Instant::now() + std::time::Duration::from_secs(600);
    loop {
        if !tasks.take_finished().is_empty() {
            return true;
        }
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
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
