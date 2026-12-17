//! 测试分组：T59/T60 打印预览与系统打印

use super::integrations::run_ui_frame;
use super::key_event;
use super::run_shortcuts;
use super::t15_dir;
use super::t70_async::t70_app;
use super::t70_async::t70_wait_async;
use super::test_app;
use super::*;

// -----------------------------------------------------------------------
// T59/T60 打印预览与系统打印
// -----------------------------------------------------------------------

/// 打印测试用导图：根节点 + 多行子节点（足以拼成多页），含最末边缘节点。
fn print_test_map(root: &str, children: usize, prefix: &str) -> MindMap {
    let mut map = MindMap::with_root_text(root);
    for i in 0..children {
        map.add_child(1, format!("{prefix} {i:02} 分页内容"), None)
            .unwrap();
    }
    map.add_child(1, format!("{prefix} 最末边缘节点XYZ"), None)
        .unwrap();
    map
}

/// T59：打印预览窗口渲染真实页缩略图；预览页数 = 输出 PDF 页数；只读可预览且不改文档。
#[test]
fn t59_打印预览窗口与输出页数一致且只读不改文档() {
    let ctx = egui::Context::default();
    let mut app = t70_app();
    app.prefs.read_only = true;
    app.map = print_test_map("打印预览根节点", 70, "预览子节点");
    app.selected = Some(1);
    app.touch();
    let before = (
        app.dirty,
        app.map_rev,
        app.undo.len(),
        app.selected,
        app.map.root.text.clone(),
    );
    // 只读模式下通过命令表入口打开打印预览：命令可用且不修改文档。
    assert!(
        app.command_disabled_reason(CommandId::PrintPreview)
            .is_none(),
        "只读模式不应禁用打印预览"
    );
    app.execute_command(CommandId::PrintPreview, &ctx);
    assert!(app.print_dialog.is_some(), "应打开打印预览窗口");
    // 多页拼接：应生成多页真实缩略图
    app.print_dialog.as_mut().unwrap().options.fit = crate::print::PrintFit::Tile;
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.print_dialog_window(ctx);
    });
    assert!(app.print_dialog.is_some(), "仅渲染不应关闭打印窗口");
    let (plan, textures, options) = {
        let dialog = app.print_dialog.as_ref().expect("窗口应保持打开");
        let preview = dialog.preview.as_ref().expect("应生成预览缓存");
        assert!(preview.error.is_none(), "预览不应失败：{:?}", preview.error);
        let plan = preview.plan.as_ref().expect("应有分页计划").clone();
        (plan, preview.textures.len(), dialog.options.clone())
    };
    assert!(
        plan.page_count() >= 2,
        "宽导图应分多页：{}",
        plan.page_count()
    );
    assert_eq!(textures, plan.page_count(), "每页都应有真实缩略图纹理");
    // 全量输出 PDF 页数 = 预览页数；边缘节点文字都在输出中
    let indices: Vec<usize> = (0..plan.page_count()).collect();
    let pdf =
        crate::export::export_print_pdf(&app.map, &app.style, None, &options, &indices).unwrap();
    assert_eq!(
        crate::export_pdf::debug_page_count(&pdf),
        plan.page_count(),
        "预览页数应等于输出 PDF 页数"
    );
    let text = crate::export_pdf::debug_extract_text_all(&pdf);
    for needle in [
        "打印预览根节点",
        "预览子节点 00",
        "预览子节点 69",
        "预览子节点 最末边缘节点XYZ",
    ] {
        assert!(text.contains(needle), "输出应包含节点文字：{needle}");
    }
    // 单页适配：改设置后重新渲染 → 1 页、1 张缩略图
    app.print_dialog.as_mut().unwrap().options.fit = crate::print::PrintFit::SinglePage;
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.print_dialog_window(ctx);
    });
    let dialog = app.print_dialog.as_ref().unwrap();
    let preview = dialog.preview.as_ref().unwrap();
    assert_eq!(
        preview.plan.as_ref().unwrap().page_count(),
        1,
        "单页适配应只有 1 页"
    );
    assert_eq!(preview.textures.len(), 1, "单页适配应有 1 张真实缩略图");
    let single_pdf =
        crate::export::export_print_pdf(&app.map, &app.style, None, &dialog.options, &[0]).unwrap();
    assert_eq!(crate::export_pdf::debug_page_count(&single_pdf), 1);
    // 只读与文档状态完全不变
    assert!(app.prefs.read_only, "预览不应关闭只读模式");
    assert_eq!(
        (
            app.dirty,
            app.map_rev,
            app.undo.len(),
            app.selected,
            app.map.root.text.clone()
        ),
        before,
        "打印预览不得修改文档、撤销栈或选区"
    );
    app.close_print_dialog();
    assert!(app.print_dialog.is_none());
}

/// T60：打印窗口页码范围校验、无打印机/设备无效处理（不启动任务）。
#[test]
fn t60_打印窗口页码范围与无打印机处理() {
    let ctx = egui::Context::default();
    let mut app = t70_app();
    app.map = print_test_map("打印根", 50, "节点");
    app.touch();
    app.open_print_preview();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.print_dialog_window(ctx);
    });
    // 默认单页适配：范围只能选第 1 页
    assert_eq!(app.print_dialog_pages().unwrap(), vec![0]);
    app.print_dialog.as_mut().unwrap().range = "2".to_string();
    let err = app.print_dialog_pages().unwrap_err();
    assert!(err.contains("超出范围"), "{err}");
    assert!(!app.confirm_print_dialog(&ctx), "非法页码不得启动打印任务");
    assert!(app
        .print_dialog
        .as_ref()
        .unwrap()
        .error
        .as_deref()
        .unwrap()
        .contains("超出范围"));
    assert!(!app.print_job_running());
    // 多页拼接：范围 1-2 校验通过
    app.print_dialog.as_mut().unwrap().options.fit = crate::print::PrintFit::Tile;
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.print_dialog_window(ctx);
    });
    let page_count = app
        .print_dialog
        .as_ref()
        .unwrap()
        .preview
        .as_ref()
        .unwrap()
        .plan
        .as_ref()
        .unwrap()
        .page_count();
    assert!(page_count >= 2, "多页拼接应至少 2 页：{page_count}");
    app.print_dialog.as_mut().unwrap().range = "1-2".to_string();
    assert_eq!(app.print_dialog_pages().unwrap(), vec![0, 1]);
    // 无打印机且无平台诊断：回退通用提示，不启动任务（也不会弹出保存对话框）
    app.print_dialog.as_mut().unwrap().to_printer = true;
    app.print_dialog.as_mut().unwrap().printers.clear();
    app.print_dialog.as_mut().unwrap().printer = None;
    app.print_dialog.as_mut().unwrap().printer_issue = None;
    assert!(!app.confirm_print_dialog(&ctx));
    assert_eq!(
        app.print_dialog.as_ref().unwrap().error.as_deref(),
        Some(crate::print::NO_PRINTER_MSG)
    );
    assert!(!app.print_job_running());
    // 平台诊断优先（例如 Unix 未安装 CUPS 命令）：明确显示具体原因，不启动任务
    let issue = "未找到 CUPS 命令 lpstat：请安装 CUPS 客户端（如 cups-client / cups）后重试，或改用“打印到文件（虚拟打印）”。";
    app.print_dialog.as_mut().unwrap().printer_issue = Some(issue.to_string());
    assert!(!app.confirm_print_dialog(&ctx));
    assert_eq!(
        app.print_dialog.as_ref().unwrap().error.as_deref(),
        Some(issue)
    );
    assert!(!app.print_job_running());
    // 有设备但选中的设备不在列表：明确错误
    app.print_dialog.as_mut().unwrap().printers = vec!["测试打印机".to_string()];
    app.print_dialog.as_mut().unwrap().printer = Some("不存在的设备".to_string());
    assert!(!app.confirm_print_dialog(&ctx));
    let err = app.print_dialog.as_ref().unwrap().error.clone().unwrap();
    assert!(err.contains("未找到打印设备"), "{err}");
    assert!(!app.print_job_running());
    // 关闭窗口
    app.close_print_dialog();
    assert!(app.print_dialog.is_none());
}

/// T60：打印设备枚举报告的应用规则（保留当前选择、默认/首个回退、无默认提示、无设备清空）。
#[test]
fn t60_打印设备刷新保留选择与默认回退() {
    let mut state = PrintDialogState {
        options: PrintOptions::default(),
        range: String::new(),
        to_printer: true,
        printers: Vec::new(),
        printer: None,
        printer_issue: None,
        preview: None,
        error: None,
    };
    // 首次枚举：采用系统默认打印队列
    state.apply_printer_report(crate::print::PrinterReport {
        printers: vec!["QueueA".to_string(), "QueueB".to_string()],
        default: Some("QueueB".to_string()),
        issue: None,
    });
    assert_eq!(
        state.printers,
        vec!["QueueA".to_string(), "QueueB".to_string()]
    );
    assert_eq!(state.printer.as_deref(), Some("QueueB"));
    assert!(state.printer_issue.is_none());
    // 用户改选后刷新设备：仍存在的选择优先于新的默认设备
    state.printer = Some("QueueA".to_string());
    state.apply_printer_report(crate::print::PrinterReport {
        printers: vec!["QueueA".to_string(), "QueueC".to_string()],
        default: Some("QueueC".to_string()),
        issue: None,
    });
    assert_eq!(
        state.printer.as_deref(),
        Some("QueueA"),
        "刷新应保留仍存在的选择"
    );
    // 当前选择消失：回退到默认设备
    state.apply_printer_report(crate::print::PrinterReport {
        printers: vec!["QueueC".to_string()],
        default: Some("QueueC".to_string()),
        issue: None,
    });
    assert_eq!(state.printer.as_deref(), Some("QueueC"));
    // 无默认设备：采用第一个设备，并保留“未设置默认队列”的诊断提示
    state.apply_printer_report(crate::print::PrinterReport {
        printers: vec!["QueueX".to_string(), "QueueY".to_string()],
        default: None,
        issue: Some("系统未设置默认打印队列，已选择第一个可用打印设备。".to_string()),
    });
    assert_eq!(state.printer.as_deref(), Some("QueueX"));
    assert!(state
        .printer_issue
        .as_deref()
        .unwrap()
        .contains("未设置默认打印队列"));
    // 默认设备不在列表中：忽略默认，回退第一个
    state.apply_printer_report(crate::print::PrinterReport {
        printers: vec!["QueueY".to_string()],
        default: Some("Ghost".to_string()),
        issue: None,
    });
    assert_eq!(state.printer.as_deref(), Some("QueueY"));
    // 无设备（如 Unix 未安装 CUPS 命令）：清空选择并保留诊断；不影响打印到文件
    state.apply_printer_report(crate::print::PrinterReport {
        printers: Vec::new(),
        default: None,
        issue: Some("未找到 CUPS 命令 lpstat：安装 CUPS 客户端后重试".to_string()),
    });
    assert!(state.printers.is_empty());
    assert_eq!(state.printer, None);
    assert_eq!(
        state.printer_issue.as_deref(),
        Some("未找到 CUPS 命令 lpstat：安装 CUPS 客户端后重试")
    );
    assert!(state.preview.is_none() && state.error.is_none());
}

/// T60：虚拟打印后台任务写出多页 PDF；取消任务不写文件；全程不改文档状态。
#[test]
fn t60_虚拟打印后台任务写出与取消() {
    let ctx = egui::Context::default();
    let dir = t15_dir("t60-print");
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.map = print_test_map("虚拟打印根", 60, "虚拟打印节点");
    app.touch();
    let before = (
        app.dirty,
        app.map_rev,
        app.undo.len(),
        app.selected,
        app.map.root.text.clone(),
    );
    let opts = crate::print::PrintOptions {
        fit: crate::print::PrintFit::Tile,
        scale: 1.0,
        ..crate::print::PrintOptions::default()
    };
    let plan = crate::export::print_plan(&app.map, &app.style, None, &opts).unwrap();
    assert!(plan.page_count() >= 2, "测试导图应拼成多页");

    // 取消：闸门阻塞后台任务，取消后不产生输出文件
    let gate = app.async_tasks.set_test_gate();
    let cancelled_path = dir.join("cancelled.pdf");
    app.start_print_job(
        crate::print::PrintJobKind::File {
            path: cancelled_path.clone(),
        },
        opts.clone(),
        String::new(),
        &ctx,
    );
    assert!(app.status.contains("正在准备打印"), "{}", app.status);
    assert!(app.print_job_running(), "应显示正在打印");
    app.cancel_print_job(&ctx);
    assert!(app.status.contains("已取消打印"), "{}", app.status);
    assert!(!app.print_job_running(), "取消后不应再有进行中的打印任务");
    gate.release();
    t70_wait_async(&mut app, &ctx);
    assert!(!cancelled_path.exists(), "已取消的打印不得写出文件");
    app.async_tasks.clear_test_gate();

    // 正常输出：页码范围 1-2 → 恰好 2 页
    let out = dir.join("range.pdf");
    app.start_print_job(
        crate::print::PrintJobKind::File { path: out.clone() },
        opts.clone(),
        "1-2".to_string(),
        &ctx,
    );
    assert!(app.status.contains("正在准备打印"), "{}", app.status);
    t70_wait_async(&mut app, &ctx);
    let bytes = std::fs::read(&out).expect("虚拟打印文件应写出");
    assert_eq!(&bytes[..8], b"%PDF-1.7");
    assert_eq!(
        crate::export_pdf::debug_page_count(&bytes),
        2,
        "页码范围 1-2 应只输出 2 页"
    );
    assert!(
        app.status.contains("打印文件已写出") && app.status.contains("2 页"),
        "{}",
        app.status
    );
    // 全量输出：PDF 页数 = 分页计划页数
    let all = dir.join("all.pdf");
    app.start_print_job(
        crate::print::PrintJobKind::File { path: all.clone() },
        opts.clone(),
        String::new(),
        &ctx,
    );
    t70_wait_async(&mut app, &ctx);
    let bytes = std::fs::read(&all).unwrap();
    assert_eq!(
        crate::export_pdf::debug_page_count(&bytes),
        plan.page_count(),
        "全量打印页数应等于分页计划页数"
    );
    // 文档、撤销栈、选区与脏标记完全不变
    assert_eq!(
        (
            app.dirty,
            app.map_rev,
            app.undo.len(),
            app.selected,
            app.map.root.text.clone()
        ),
        before,
        "打印任务不得修改文档状态"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// N-04：属性管理器操作（显示模式/字号/可见性/受限值/重命名/删除）、只读守卫、
/// 撤销与保存重开往返。
#[test]
fn t_n04_属性管理器受限值与撤销只读往返() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    app.select_only(a);

    // 节点属性赋值后，注册表管理器添加/管理属性名；显示模式与字号变更进入撤销
    app.set_node_attribute(a, "优先级", "高", AttributeDuplicatePolicy::Overwrite, &ctx);
    let undo_before = app.undo.len();
    app.add_attribute_registry_entry("优先级", &ctx);
    assert!(app.map.attribute_registry.is_visible("优先级"));
    assert_eq!(app.undo.len(), undo_before + 1);
    assert_eq!(app.attribute_registry_names(), vec!["优先级".to_string()]);

    app.set_attribute_view_mode(crate::model::AttributeRegistry::SHOW_SELECTED, &ctx);
    assert_eq!(
        app.map.attribute_registry.show_attributes,
        crate::model::AttributeRegistry::SHOW_SELECTED
    );
    app.set_attribute_registry_font_size(16, &ctx);
    assert_eq!(app.map.attribute_registry.font_size, 16);
    // 越界字号拒绝且不产生撤销
    let undo_n = app.undo.len();
    app.set_attribute_registry_font_size(100, &ctx);
    assert_eq!(app.map.attribute_registry.font_size, 16);
    assert_eq!(app.undo.len(), undo_n);
    // 撤销字号、显示模式；恢复后仍可继续
    app.do_undo(&ctx);
    assert_eq!(app.map.attribute_registry.font_size, 12);
    app.do_undo(&ctx);
    assert_eq!(
        app.map.attribute_registry.show_attributes,
        crate::model::AttributeRegistry::SHOW_ALL
    );
    app.do_redo(&ctx);
    assert_eq!(
        app.map.attribute_registry.show_attributes,
        crate::model::AttributeRegistry::SHOW_SELECTED
    );
    app.set_attribute_registry_font_size(16, &ctx);
    assert_eq!(app.map.attribute_registry.font_size, 16);

    // 全局限制属性名：未登记的新属性名被拒绝；已登记/节点已有名称可写
    app.set_attribute_registry_restricted(true, &ctx);
    assert!(app.map.attribute_registry.restricted);
    let undo_n = app.undo.len();
    app.set_node_attribute(a, "未登记", "x", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert!(app
        .map
        .find(a)
        .unwrap()
        .attributes
        .iter()
        .all(|(k, _)| k != "未登记"));
    assert_eq!(app.undo.len(), undo_n);
    app.set_node_attribute(a, "优先级", "低", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.map.find(a).unwrap().attributes[0].1, "低");

    // 限制取值：开启时用节点已有值初始化允许值（高/低）；不允许的值被拒绝
    app.set_attribute_entry_restricted("优先级", true, &ctx);
    assert!(app
        .map
        .attribute_registry
        .entry("优先级")
        .unwrap()
        .values
        .contains(&"低".to_string()));
    app.add_attribute_registry_value("优先级", "高", &ctx);
    let allowed = app
        .map
        .attribute_registry
        .entry("优先级")
        .unwrap()
        .values
        .clone();
    assert!(allowed.contains(&"高".to_string()) && allowed.contains(&"低".to_string()));
    let undo_n = app.undo.len();
    app.set_node_attribute(a, "优先级", "中", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.map.find(a).unwrap().attributes[0].1, "低");
    assert_eq!(app.undo.len(), undo_n);
    // 行内编辑与批量赋值同样受允许值限制
    app.edit_node_attribute(a, 0, "优先级", "中", &ctx);
    assert_eq!(app.map.find(a).unwrap().attributes[0].1, "低");
    app.multi_selected = vec![a];
    app.assign_attribute_to_selected("优先级", "中", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.map.find(a).unwrap().attributes[0].1, "低");

    // 管理允许值：添加“中”后可写入；移除后再次拒绝
    app.add_attribute_registry_value("优先级", "中", &ctx);
    app.set_node_attribute(a, "优先级", "中", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.map.find(a).unwrap().attributes[0].1, "中");
    app.remove_attribute_registry_value("优先级", "中", &ctx);
    app.set_node_attribute(a, "优先级", "中", AttributeDuplicatePolicy::Overwrite, &ctx);
    // 值未变化，仍保留“中”；改成已允许值再试“中”会被拒绝
    app.set_node_attribute(a, "优先级", "高", AttributeDuplicatePolicy::Overwrite, &ctx);
    let undo_n = app.undo.len();
    app.set_node_attribute(a, "优先级", "中", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app.map.find(a).unwrap().attributes[0].1, "高");
    assert_eq!(app.undo.len(), undo_n);

    // 重命名属性名：条目与所有节点上的同名属性同步修改；目标重名则拒绝
    app.rename_attribute_registry_entry("优先级", "级别", &ctx);
    assert!(app.map.attribute_registry.entry("优先级").is_none());
    let renamed = app.map.attribute_registry.entry("级别").unwrap();
    assert!(renamed.visible && renamed.restricted);
    assert_eq!(
        app.map.find(a).unwrap().attributes[0],
        ("级别".to_string(), "高".to_string())
    );
    // 重命名后允许值限制仍针对新名称生效
    app.set_node_attribute(a, "级别", "低", AttributeDuplicatePolicy::Overwrite, &ctx);
    app.add_attribute_registry_entry("负责人", &ctx);
    let undo_n = app.undo.len();
    app.rename_attribute_registry_entry("级别", "负责人", &ctx);
    assert!(app.map.attribute_registry.entry("级别").is_some());
    assert_eq!(app.undo.len(), undo_n);

    // 保存重开：注册表（显示模式、字号、全局限制、可见/受限/允许值）与节点属性往返
    let xml = mm::to_xml(&app.map).unwrap();
    assert!(xml.contains("<attribute_registry"));
    assert!(xml.contains("RESTRICTED=\"true\""));
    assert!(xml.contains("SHOW_ATTRIBUTES=\"selected\""));
    assert!(xml.contains("FONT_SIZE=\"16\""));
    assert!(xml.contains("<attribute_name NAME=\"级别\" VISIBLE=\"true\" RESTRICTED=\"true\">"));
    let reopened = mm::parse(xml.as_bytes()).unwrap();
    assert_eq!(reopened.attribute_registry, app.map.attribute_registry);
    assert_eq!(
        reopened.find(a).unwrap().attributes,
        app.map.find(a).unwrap().attributes
    );
    // 重开后的应用继续遵守受限值
    let mut app2 = test_app();
    app2.map = reopened;
    app2.select_only(a);
    app2.set_node_attribute(a, "级别", "中", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app2.map.find(a).unwrap().attributes[0].1, "低");
    app2.set_node_attribute(a, "级别", "高", AttributeDuplicatePolicy::Overwrite, &ctx);
    assert_eq!(app2.map.find(a).unwrap().attributes[0].1, "高");

    // 删除属性名：同时删除节点上的同名属性；撤销恢复
    let xml_before_delete = mm::to_xml(&app.map).unwrap();
    app.remove_attribute_registry_entry("级别", &ctx);
    assert!(app.map.attribute_registry.entry("级别").is_none());
    assert!(app.map.find(a).unwrap().attributes.is_empty());
    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before_delete);

    // 只读模式：所有管理器操作被拒绝，不改地图/撤销
    app.prefs.read_only = true;
    let before = mm::to_xml(&app.map).unwrap();
    let undo_before = app.undo.len();
    app.set_attribute_view_mode(crate::model::AttributeRegistry::SHOW_HIDE, &ctx);
    app.set_attribute_registry_font_size(20, &ctx);
    app.set_attribute_registry_restricted(false, &ctx);
    app.add_attribute_registry_entry("新属性", &ctx);
    app.set_attribute_entry_visible("级别", false, &ctx);
    app.set_attribute_entry_restricted("级别", false, &ctx);
    app.add_attribute_registry_value("级别", "新值", &ctx);
    app.rename_attribute_registry_entry("级别", "改名", &ctx);
    app.remove_attribute_registry_entry("级别", &ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert_eq!(app.undo.len(), undo_before);
}

/// N-03：属性表进入画布布局，并在 SVG / PNG / PDF 导出一致呈现；显示模式切换改变导出内容与尺寸。
#[test]
fn t_n03_属性表进入布局且导出一致() {
    let ctx = Context::default();
    let mut map = MindMap::with_root_text("根");
    let a = map.add_child(1, "甲", None).unwrap();
    map.find_mut(1).unwrap().attributes = vec![("负责人".into(), "甲".into())];
    map.find_mut(a).unwrap().attributes = vec![
        ("优先级".into(), "高".into()),
        ("隐藏项".into(), "保密".into()),
    ];
    map.attribute_registry.ensure_entry("优先级").visible = true;
    let mut app = test_app();
    app.map = map;
    app.selected = Some(a);
    app.multi_selected = vec![a];
    app.selection_anchor = Some(a);

    // 布局为属性表留出空间，属性矩形紧贴节点下方且位于边界内
    let lay = crate::layout::layout(&app.map, &app.style, |n, _font| {
        egui::vec2(n.text.chars().count() as f32 * 12.0, 16.0)
    });
    let a_attr = lay.boxes[&a].attr_rect.expect("甲应有属性表");
    assert!((a_attr.top() - lay.boxes[&a].rect.bottom()).abs() < 0.01);
    assert!(lay.bounds.contains_rect(a_attr));

    // 全部属性：SVG/PDF 同时包含可见与隐藏属性；PNG 可解码
    let svg_all = String::from_utf8(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
            .unwrap(),
    )
    .unwrap();
    assert!(svg_all.contains(">优先级</text>"));
    assert!(svg_all.contains(">隐藏项</text>"));
    assert!(svg_all.contains(">保密</text>"));
    let pdf_all = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Pdf), None)
        .unwrap();
    let pdf_text_all = crate::export_pdf::debug_extract_text(&pdf_all);
    for needle in ["优先级", "隐藏项", "保密", "负责人"] {
        assert!(pdf_text_all.contains(needle), "PDF 缺少属性文本：{needle}");
    }
    let png_all = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Png), None)
        .unwrap();
    let img_all = image::load_from_memory(&png_all).unwrap();

    // 仅可见属性：只显示注册表 VISIBLE=true 的“优先级”
    app.set_attribute_view_mode(crate::model::AttributeRegistry::SHOW_SELECTED, &ctx);
    let svg_sel = String::from_utf8(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
            .unwrap(),
    )
    .unwrap();
    assert!(svg_sel.contains(">优先级</text>"));
    assert!(!svg_sel.contains(">隐藏项</text>"));
    let pdf_sel = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Pdf), None)
        .unwrap();
    let pdf_text_sel = crate::export_pdf::debug_extract_text(&pdf_sel);
    assert!(pdf_text_sel.contains("优先级"));
    assert!(!pdf_text_sel.contains("隐藏项"));
    let png_sel = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Png), None)
        .unwrap();
    let img_sel = image::load_from_memory(&png_sel).unwrap();
    assert!(img_sel.height() < img_all.height());

    // 隐藏属性表：不包含任何属性文本，导图高度最小
    app.set_attribute_view_mode(crate::model::AttributeRegistry::SHOW_HIDE, &ctx);
    let svg_hide = String::from_utf8(
        app.export_dialog_bytes(&ExportDialogState::new(ExportKind::Svg), None)
            .unwrap(),
    )
    .unwrap();
    assert!(!svg_hide.contains(">优先级</text>"));
    assert!(!svg_hide.contains(">负责人</text>"));
    assert!(svg_hide.len() < svg_sel.len());
    let png_hide = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Png), None)
        .unwrap();
    let img_hide = image::load_from_memory(&png_hide).unwrap();
    assert!(img_hide.height() < img_sel.height());
    let pdf_hide = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Pdf), None)
        .unwrap();
    let pdf_text_hide = crate::export_pdf::debug_extract_text(&pdf_hide);
    assert!(!pdf_text_hide.contains("优先级"));
    assert!(!pdf_text_hide.contains("隐藏项"));

    // 显示为只读视图：导出不改文档与撤销栈
    assert!(app.undo.is_empty() || app.dirty);
}

/// N-04：属性管理器窗口在普通/只读模式下无头渲染不 panic。
#[test]
fn t_n04_属性管理器窗口渲染冒烟() {
    let ctx = Context::default();
    let mut app = test_app();
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    app.map.find_mut(a).unwrap().attributes = vec![("优先级".into(), "高".into())];
    app.map.attribute_registry.ensure_entry("优先级").visible = true;
    app.map.attribute_registry.font_size = 14;
    app.select_only(a);
    app.open_attribute_manager();
    assert!(app.attr_editor.manager.open);
    app.attr_editor.manager.selected = Some("优先级".into());
    let input = || eframe::egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
        ..Default::default()
    };
    let out = ctx.run(input(), |ctx| app.show_windows(ctx));
    assert!(!out.shapes.is_empty(), "属性管理器窗口应产生绘制内容");
    assert!(app.attr_editor.manager.open, "仅渲染不应关闭属性管理器");
    // 只读模式同样可渲染（操作被禁用）
    app.prefs.read_only = true;
    let out = ctx.run(input(), |ctx| app.attribute_manager_window(ctx));
    assert!(!out.shapes.is_empty());
    app.attr_editor.manager.open = false;
}

#[test]
fn n01_样式模式命令槽位撤销时间戳只读与主选应用() {
    let ctx = Context::default();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("n01-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = test_app();
    app.prefs.config_path_override = Some(dir.join("prefs.txt"));
    let store = app.pattern_store_path();
    assert_eq!(store, dir.join("patterns.xml"));
    std::fs::write(
        &store,
        r##"<?xml version="1.0" encoding="UTF-8"?>
<patterns>
  <pattern name="Alert">
    <pattern_node_color value="#112233"/>
    <pattern_node_background_color value="#eef2ff"/>
    <pattern_node_style value="bubble"/>
    <pattern_node_font_name value="Arial"/>
    <pattern_node_font_bold value="true"/>
    <pattern_node_font_italic value="true"/>
    <pattern_node_font_size value="16"/>
    <pattern_icon value="idea"/>
    <pattern_edge_color value="#ff0000"/>
    <pattern_edge_style value="bezier"/>
    <pattern_edge_width value="3"/>
    <pattern_script value="alert(1)"/>
  </pattern>
  <pattern name="Child"><pattern_node_background_color value="#d1fae5"/></pattern>
  <pattern name="Tree">
    <pattern_node_color value="#222222"/>
    <pattern_child value="Child"/>
  </pattern>
  <pattern name="Clear">
    <pattern_node_color/>
    <pattern_node_font_bold/>
  </pattern>
</patterns>"##,
    )
    .unwrap();

    // 命令表默认：槽位 1..9 为 Ctrl+Alt+1..9，10..18 为 Ctrl+Shift+Alt+1..9，无冲突。
    let defaults = commands::default_bindings();
    let binding = |slot: u8| {
        defaults
            .iter()
            .find(|b| b.command == CommandId::ApplyPattern(slot))
            .unwrap_or_else(|| panic!("缺少槽位 {slot} 的默认绑定"))
            .shortcut
    };
    assert_eq!(binding(1), commands::Shortcut::parse("Ctrl+Alt+1").unwrap());
    assert_eq!(
        binding(10),
        commands::Shortcut::parse("Ctrl+Shift+Alt+1").unwrap()
    );
    assert!(commands::conflicts(&defaults).is_empty());

    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    let b = app.map.add_child(root, "B", None).unwrap();
    let a1 = app.map.add_child(a, "A1", None).unwrap();
    {
        let n = app.map.find_mut(a).unwrap();
        n.link = Some("https://example.com/a".into());
        n.note = Some("保留备注".into());
        n.attributes.push(("键".into(), "值".into()));
        n.icons = vec!["star".into()];
        n.created = Some("100".into());
        n.modified = Some("200".into());
    }
    for id in [b, a1] {
        let n = app.map.find_mut(id).unwrap();
        n.created = Some("100".into());
        n.modified = Some("200".into());
    }
    app.time_baseline = app.map.clone();
    app.dirty = false;
    let baseline_xml = mm::to_xml(&app.map).unwrap();

    // 通过命令槽位 1 应用 Alert：一条撤销、更新时间戳、保留内容/链接/备注/属性。
    app.select_only(a);
    app.execute_command(CommandId::ApplyPattern(1), &ctx);
    assert_eq!(app.undo.len(), 1);
    assert!(app.dirty);
    {
        let n = app.map.find(a).unwrap();
        assert_eq!(n.color.as_deref(), Some("#112233"));
        assert_eq!(n.background.as_deref(), Some("#eef2ff"));
        assert_eq!(n.style.as_deref(), Some("bubble"));
        assert_eq!(n.text, "A", "模式未含文字属性时不得改文字");
        assert_eq!(n.link.as_deref(), Some("https://example.com/a"));
        assert_eq!(n.note.as_deref(), Some("保留备注"));
        assert_eq!(n.attributes, vec![("键".to_string(), "值".to_string())]);
        assert_eq!(n.icons, vec!["star".to_string(), "idea".to_string()]);
        let font = n.font.as_ref().expect("应设置字体");
        assert_eq!(font.name.as_deref(), Some("Arial"));
        assert_eq!(font.size, Some(16.0));
        assert!(font.bold && font.italic);
        let edge = n.edge.as_ref().expect("应设置连线");
        assert_eq!(edge.color.as_deref(), Some("#ff0000"));
        assert_eq!(edge.style.as_deref(), Some("bezier"));
        assert_eq!(edge.width, Some(3.0));
        assert_eq!(n.created.as_deref(), Some("100"));
        assert_ne!(n.modified.as_deref(), Some("200"), "修改后应更新 MODIFIED");
    }
    assert!(app.status.contains("Alert") && app.status.contains("可撤销"));
    assert!(
        app.status.contains("脚本字段"),
        "提示脚本未执行：{}",
        app.status
    );
    assert_eq!(
        app.map.find(a1).unwrap().modified.as_deref(),
        Some("200"),
        "未变化后代不应更新时间"
    );
    assert_eq!(app.map.find(b).unwrap().modified.as_deref(), Some("200"));

    // 撤销完整恢复（含图标顺序/字体/连线/时间戳）；重做再恢复。
    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), baseline_xml);
    assert_eq!(app.map.find(a).unwrap().modified.as_deref(), Some("200"));
    app.do_redo(&ctx);
    assert_eq!(app.map.find(a).unwrap().color.as_deref(), Some("#112233"));
    assert_eq!(
        app.map.find(a).unwrap().icons,
        vec!["star".to_string(), "idea".to_string()]
    );

    // 重复应用同模式：无真实变化，不写撤销、不改时间戳。
    let undo_before = app.undo.len();
    let modified_before = app.map.find(a).unwrap().modified.clone();
    app.execute_command(CommandId::ApplyPattern(1), &ctx);
    assert_eq!(app.undo.len(), undo_before);
    assert!(app.status.contains("未产生变化"), "{}", app.status);
    assert_eq!(app.map.find(a).unwrap().modified, modified_before);

    // 含子样式模式：一次命令递归应用到直接孩子，单条撤销恢复全部。
    app.map.find_mut(a1).unwrap().background = None;
    app.map.find_mut(a1).unwrap().modified = Some("200".into());
    app.time_baseline = app.map.clone();
    let before_tree = mm::to_xml(&app.map).unwrap();
    app.execute_command(CommandId::ApplyPattern(3), &ctx);
    assert_eq!(app.undo.len(), undo_before + 1);
    assert_eq!(app.map.find(a).unwrap().color.as_deref(), Some("#222222"));
    assert_eq!(
        app.map.find(a1).unwrap().background.as_deref(),
        Some("#d1fae5")
    );
    assert_eq!(app.map.find(a).unwrap().text, "A");
    assert_ne!(
        app.map.find(a1).unwrap().modified.as_deref(),
        Some("200"),
        "子模式修改应更新后代 MODIFIED"
    );
    app.do_undo(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_tree);
    assert_eq!(app.map.find(a1).unwrap().modified.as_deref(), Some("200"));

    // 清除型字段：颜色恢复默认、粗体恢复 false，其它字体属性保留。
    app.execute_command(CommandId::ApplyPattern(4), &ctx);
    {
        let n = app.map.find(a).unwrap();
        assert_eq!(n.color, None);
        let font = n.font.as_ref().unwrap();
        assert!(!font.bold);
        assert!(font.italic && font.name.is_some());
    }
    app.do_undo(&ctx);
    assert_eq!(app.map.find(a).unwrap().color.as_deref(), Some("#112233"));

    // 多选时仅作用于当前主选节点（批量语义留给后续 E-01 统一迁移）。
    app.select_only(a);
    app.toggle_select_node(b);
    assert_eq!(app.selected, Some(b));
    let undo_before = app.undo.len();
    app.execute_command(CommandId::ApplyPattern(3), &ctx);
    assert_eq!(app.undo.len(), undo_before + 1);
    assert_eq!(app.map.find(b).unwrap().color.as_deref(), Some("#222222"));
    assert_eq!(
        app.map.find(a).unwrap().color.as_deref(),
        Some("#112233"),
        "未主选的 a 不应被修改"
    );

    // 只读：拒绝应用/命令，不改文档、不写撤销；禁用原因提示只读。
    app.prefs.read_only = true;
    app.select_only(a);
    let xml_before = mm::to_xml(&app.map).unwrap();
    let undo_before = app.undo.len();
    assert!(!app.apply_pattern_slot(0, &ctx));
    app.execute_command(CommandId::ApplyPattern(1), &ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
    assert_eq!(app.undo.len(), undo_before);
    assert!(app.status.contains("只读模式"), "{}", app.status);
    assert!(app
        .command_disabled_reason(CommandId::ApplyPattern(1))
        .unwrap_or_default()
        .contains("只读模式"));
    app.prefs.read_only = false;

    // 槽位越界：未定义提示，不改文档。
    app.select_only(a);
    assert!(!app.apply_pattern_slot(99, &ctx));
    assert!(
        app.status.contains("未定义第 100 个样式模式"),
        "{}",
        app.status
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), xml_before);
    // 未选节点：命令禁用且有提示。
    app.clear_selection();
    assert!(!app.apply_pattern_slot(0, &ctx));
    assert!(app.status.contains("请先选择"), "{}", app.status);
    assert!(app
        .command_disabled_reason(CommandId::ApplyPattern(1))
        .unwrap_or_default()
        .contains("未选择节点"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn n01_样式模式损坏文件拒绝应用管理窗口与英文界面() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("n01-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let prefs_path = dir.join("prefs.txt");
    std::fs::write(dir.join("patterns.xml"), "<patterns><broken>").unwrap();

    // 中文环境：损坏文件拒绝应用（不回退默认误套用），原文件不变。
    let ctx = Context::default();
    let mut app = test_app();
    app.prefs.config_path_override = Some(prefs_path.clone());
    let root = app.map.root.id;
    let a = app.map.add_child(root, "A", None).unwrap();
    app.select_only(a);
    let before_xml = mm::to_xml(&app.map).unwrap();
    assert!(!app.apply_pattern_slot(0, &ctx));
    assert!(app.status.contains("样式模式文件无效"), "{}", app.status);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);
    assert!(app.undo.is_empty());

    // 打开管理窗口并渲染（损坏提示在窗口内）；窗口打开时屏蔽快捷键。
    let store = app.pattern_store_path();
    crate::patterns::open_manager(&ctx, &store);
    assert!(crate::patterns::manager_is_open(&ctx));
    run_ui_frame(
        &ctx,
        Vec::new(),
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| {
            let path = app.pattern_store_path();
            crate::patterns::patterns_window(&path, ctx);
        },
    );
    assert!(crate::patterns::manager_is_open(&ctx));
    let nodes_before = app.map.total_nodes();
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Delete)],
        eframe::egui::Modifiers::default(),
    );
    assert_eq!(
        app.map.total_nodes(),
        nodes_before,
        "管理窗口打开时应屏蔽删除快捷键"
    );
    assert!(app.undo.is_empty());

    // 英文环境（新上下文重新加载）：错误与状态消息走英文资源。
    let ctx_en = Context::default();
    let mut app_en = test_app();
    app_en.prefs.language = Language::En;
    let _ = app_en.ui_lang();
    app_en.prefs.config_path_override = Some(prefs_path);
    let root_en = app_en.map.root.id;
    let a_en = app_en.map.add_child(root_en, "A", None).unwrap();
    app_en.select_only(a_en);
    assert!(!app_en.apply_pattern_slot(0, &ctx_en));
    assert!(
        app_en.status.contains("Invalid style pattern file"),
        "英文错误提示应已翻译：{}",
        app_en.status
    );
    let store_en = app_en.pattern_store_path();
    crate::patterns::open_manager(&ctx_en, &store_en);
    run_ui_frame(
        &ctx_en,
        Vec::new(),
        eframe::egui::Modifiers::default(),
        &mut app_en,
        |app, ctx| {
            let path = app.pattern_store_path();
            crate::patterns::patterns_window(&path, ctx);
        },
    );
    assert!(crate::patterns::manager_is_open(&ctx_en));
    // 清理线程本地语言，避免影响复用同一测试线程的其它用例。
    crate::i18n::set_current(crate::i18n::UiLocale::ZhCn);
    let _ = std::fs::remove_dir_all(&dir);
}
