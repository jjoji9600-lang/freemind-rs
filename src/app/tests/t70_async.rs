//! 测试分组：T70 异步加载/保存/导出、取消与文档代际校验

use super::t15_dir;
use super::t55_branch::t55_app_with_map;
use super::test_app;
use super::*;

// -----------------------------------------------------------------------
// T70 异步加载/保存/导出、取消与文档代际校验
// -----------------------------------------------------------------------

/// 等待所有后台任务结束并轮询应用结果（带超时，避免测试挂死）。
pub(super) fn t70_wait_async(app: &mut FreemindApp, ctx: &Context) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        app.poll_async_tasks(ctx);
        if !app.async_tasks.is_busy() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "后台任务未在超时内完成"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    app.poll_async_tasks(ctx);
}

/// T70 测试用应用：固定简体中文界面并在当前测试线程同步语言，避免 T73 语言状态跨测试串扰。
pub(super) fn t70_app() -> FreemindApp {
    let mut app = test_app();
    app.prefs.language = crate::i18n::Language::ZhCn;
    let _ = app.ui_lang();
    app
}

/// 写一个最小可解析的 `.mm` 测试文件。
fn t70_write_map(path: &Path, root: &str) {
    let xml =
        format!(r#"<map version="1.0.1"><node TEXT="{root}"><node TEXT="子节点"/></node></map>"#);
    write_file_atomic(path, xml.as_bytes()).unwrap();
}

#[test]
fn t70_异步打开不阻塞当前文档且切页后结果写回原标签页() {
    let ctx = Context::default();
    let dir = t15_dir("t70-open-switch");
    let a = dir.join("a.mm");
    let b = dir.join("b.mm");
    t70_write_map(&a, "文件A");
    t70_write_map(&b, "文件B");
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    let gate = app.async_tasks.set_test_gate();
    app.open_path_async(&a, &ctx);
    // 任务阻塞在闸门上：当前文档未被替换，状态栏提示正在打开，界面不被阻塞。
    assert_eq!(app.map.root.text, "根", "打开任务未完成前不得替换当前文档");
    assert!(app.status.contains("正在打开"), "{}", app.status);
    assert!(app.async_tasks.has_pending(|kind, _| kind.is_open()));
    // 打开进行中切到另一个标签页。
    app.append_fresh_tab(false);
    app.clear_interaction_transient();
    gate.release();
    t70_wait_async(&mut app, &ctx);
    // 当前活动的新空白标签页不被旧任务写入；结果写回发起打开的标签页。
    assert_eq!(
        app.map.root.text, "中心主题",
        "异步结果不得写入当前活动的新文档"
    );
    assert!(app.file_path.is_none());
    assert_eq!(app.tabs.entries.len(), 2);
    let first = &app.tabs.entries[0].doc;
    assert_eq!(first.map.root.text, "文件A");
    assert_eq!(first.file_path.as_deref(), Some(a.as_path()));
    assert!(!first.dirty);
    assert_eq!(first.map.root.children.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_异步打开新标签页后切回旧文档且结果只落新标签() {
    let ctx = Context::default();
    let dir = t15_dir("t70-open-newtab");
    let a = dir.join("a.mm");
    t70_write_map(&a, "文件A");
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.map.root.text = "已有内容".into();
    app.touch();
    let gate = app.async_tasks.set_test_gate();
    app.open_path_async(&a, &ctx);
    assert_eq!(
        app.tabs.entries.len(),
        2,
        "非空白标签页打开应新开标签页（T25）"
    );
    assert!(app.file_path.is_none(), "新标签页在加载完成前仍是空白");
    // 打开进行中切回原标签页。
    app.switch_tab(0, &ctx);
    gate.release();
    t70_wait_async(&mut app, &ctx);
    assert_eq!(app.map.root.text, "已有内容", "旧任务不得写入当前活动文档");
    let loaded = &app.tabs.entries[1].doc;
    assert_eq!(loaded.map.root.text, "文件A");
    assert_eq!(loaded.file_path.as_deref(), Some(a.as_path()));
    assert!(!loaded.dirty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_异步打开期间关闭标签页则丢弃结果不污染新文档() {
    let ctx = Context::default();
    let dir = t15_dir("t70-open-close");
    let a = dir.join("a.mm");
    t70_write_map(&a, "文件A");
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    let gate = app.async_tasks.set_test_gate();
    app.open_path_async(&a, &ctx);
    assert!(app.async_tasks.has_pending(|kind, _| kind.is_open()));
    // 直接关闭正在加载的空白标签页（未修改，无需确认）。
    app.close_tab_now(0);
    assert!(
        !app.async_tasks.has_pending(|kind, _| kind.is_open()),
        "关闭标签页应取消其后台打开任务"
    );
    assert_eq!(app.tabs.entries.len(), 1);
    gate.release();
    t70_wait_async(&mut app, &ctx);
    assert_eq!(
        app.map.root.text, "中心主题",
        "已关闭标签页的打开结果不得写入新文档"
    );
    assert_eq!(app.tabs.entries[0].doc.map.root.text, "中心主题");
    assert!(app.tabs.entries[0].doc.file_path.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_异步打开期间编辑同标签页则丢弃旧结果() {
    let ctx = Context::default();
    let dir = t15_dir("t70-open-edit");
    let a = dir.join("a.mm");
    t70_write_map(&a, "文件A");
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    let gate = app.async_tasks.set_test_gate();
    app.open_path_async(&a, &ctx);
    // 用户在加载完成前在同一个空白标签页里输入了内容。
    app.map.root.text = "用户输入".into();
    app.touch();
    let rev = app.map_rev;
    gate.release();
    t70_wait_async(&mut app, &ctx);
    assert_eq!(app.map.root.text, "用户输入", "旧打开结果不得覆盖用户编辑");
    assert_eq!(app.map_rev, rev);
    assert!(app.status.contains("已丢弃"), "{}", app.status);
    assert!(app.file_path.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_同一标签页重新打开只采纳最新任务() {
    let ctx = Context::default();
    let dir = t15_dir("t70-open-latest");
    let a = dir.join("a.mm");
    let b = dir.join("b.mm");
    t70_write_map(&a, "文件A");
    t70_write_map(&b, "文件B");
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    let gate = app.async_tasks.set_test_gate();
    app.open_path_async(&a, &ctx);
    app.open_path_async(&b, &ctx);
    gate.release();
    t70_wait_async(&mut app, &ctx);
    assert_eq!(app.map.root.text, "文件B", "旧打开任务的结果必须被取消");
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(app.tabs.entries.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_异步打开失败回退新开的空白标签页() {
    let ctx = Context::default();
    let dir = t15_dir("t70-open-fail");
    let missing = dir.join("missing.mm");
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.map.root.text = "已有内容".into();
    app.touch();
    app.open_path_async(&missing, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    t70_wait_async(&mut app, &ctx);
    assert_eq!(app.tabs.entries.len(), 1, "打开失败应回到原标签页");
    assert_eq!(app.map.root.text, "已有内容");
    assert!(app.status.contains("读取文件失败"), "{}", app.status);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_异步保存期间修改不标已保存且再次保存成功() {
    let ctx = Context::default();
    let dir = t15_dir("t70-save-edit");
    let path = dir.join("save.mm");
    write_file_atomic(
        &path,
        r#"<map version="1.0.1"><node TEXT="旧"/></map>"#.as_bytes(),
    )
    .unwrap();
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(path.clone());
    app.map.root.text = "第一次保存".into();
    app.touch();
    let gate = app.async_tasks.set_test_gate();
    assert!(app.save_document_async(&ctx));
    assert!(app.status.contains("正在保存"), "{}", app.status);
    assert!(app.dirty, "异步保存完成前必须保持未保存状态");
    // 保存进行中继续编辑：后台写入的是发起保存时的快照。
    app.map.root.text = "保存期间的新修改".into();
    app.touch();
    gate.release();
    t70_wait_async(&mut app, &ctx);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("第一次保存"), "{saved}");
    assert!(!saved.contains("保存期间的新修改"));
    assert!(app.dirty, "保存期间有新修改时必须仍为未保存");
    assert_eq!(app.map.root.text, "保存期间的新修改");
    assert!(app.status.contains("仍为未保存"), "{}", app.status);
    // 磁盘基线应更新为刚写入的快照，避免下一次保存误报外部修改冲突。
    assert_eq!(
        app.disk_state.as_ref().map(|s| s.hash),
        Some(content_hash(saved.as_bytes()))
    );
    // 再次保存（无闸门）应完成并标记为已保存，同时写入历史快照。
    app.async_tasks.clear_test_gate();
    assert!(app.save_document_async(&ctx));
    t70_wait_async(&mut app, &ctx);
    assert!(!app.dirty);
    assert!(app.status.contains("已保存"), "{}", app.status);
    let saved2 = std::fs::read_to_string(&path).unwrap();
    assert!(saved2.contains("保存期间的新修改"));
    let history_dir = dir.join("backups").join("history");
    let history_count = std::fs::read_dir(&history_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("mm"))
                .count()
        })
        .unwrap_or(0);
    assert!(history_count >= 1, "异步保存成功后应记录历史快照（T14）");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_异步保存切页后只更新原标签页() {
    let ctx = Context::default();
    let dir = t15_dir("t70-save-switch");
    let path = dir.join("save.mm");
    write_file_atomic(
        &path,
        r#"<map version="1.0.1"><node TEXT="旧"/></map>"#.as_bytes(),
    )
    .unwrap();
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(path.clone());
    app.map.root.text = "新内容".into();
    app.touch();
    let gate = app.async_tasks.set_test_gate();
    assert!(app.save_document_async(&ctx));
    // 保存进行中切到新标签页。
    app.append_fresh_tab(false);
    app.clear_interaction_transient();
    gate.release();
    t70_wait_async(&mut app, &ctx);
    // 当前活动的新标签页不受影响。
    assert_eq!(app.map.root.text, "中心主题");
    assert!(!app.dirty);
    assert!(app.file_path.is_none());
    // 原标签页在切换后更新为已保存状态。
    let doc = &app.tabs.entries[0].doc;
    assert_eq!(doc.map.root.text, "新内容");
    assert!(!doc.dirty, "原标签页应标记为已保存");
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("新内容"));
    assert_eq!(
        doc.disk_state.as_ref().map(|s| s.hash),
        Some(content_hash(saved.as_bytes()))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_异步保存期间关闭标签页不写回新文档也不写出文件() {
    let ctx = Context::default();
    let dir = t15_dir("t70-save-close");
    let path = dir.join("save.mm");
    let old_xml = r#"<map version="1.0.1"><node TEXT="旧"/></map>"#.as_bytes();
    write_file_atomic(&path, old_xml).unwrap();
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(path.clone());
    app.map.root.text = "新内容".into();
    app.touch();
    let gate = app.async_tasks.set_test_gate();
    assert!(app.save_document_async(&ctx));
    app.close_tab_now(0);
    gate.release();
    t70_wait_async(&mut app, &ctx);
    // 新标签页保持空白，未继承已关闭文档的状态。
    assert_eq!(app.map.root.text, "中心主题");
    assert!(app.file_path.is_none());
    assert!(!app.dirty);
    // 被取消的保存任务在写盘前退出，原文件保持不变。
    assert_eq!(std::fs::read(&path).unwrap(), old_xml);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_异步保存写入失败保持脏状态并提示() {
    let ctx = Context::default();
    let dir = t15_dir("t70-save-fail");
    let missing = dir.join("不存在的目录").join("demo.mm");
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.file_path = Some(missing.clone());
    app.map.root.text = "待保存内容".into();
    app.touch();
    assert!(app.save_document_async(&ctx));
    t70_wait_async(&mut app, &ctx);
    assert!(app.dirty, "写入失败后必须保持未保存状态");
    assert!(app.status.contains("写入失败"), "{}", app.status);
    assert!(!missing.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_异步导出完成后提示且不修改文档_关闭标签页则取消不写文件() {
    let ctx = Context::default();
    let dir = t15_dir("t70-export");
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    let before_dirty = app.dirty;
    let before_rev = app.map_rev;
    let before_selected = app.selected;
    // 成功导出：后台生成 Markdown 并写盘，文档状态完全不变。
    let out = dir.join("out.md");
    app.start_export_job(
        ExportDialogState::new(ExportKind::Markdown),
        out.clone(),
        None,
        &ctx,
    );
    assert!(app.status.contains("正在导出"), "{}", app.status);
    t70_wait_async(&mut app, &ctx);
    let text = std::fs::read_to_string(&out).expect("导出文件应写出");
    assert!(text.contains("根"), "{text}");
    assert!(app.status.contains("已导出"), "{}", app.status);
    assert_eq!(app.dirty, before_dirty);
    assert_eq!(app.map_rev, before_rev);
    assert_eq!(app.selected, before_selected);
    // 关闭标签页取消导出：写盘前检查取消标记，不产生输出文件。
    let gate = app.async_tasks.set_test_gate();
    let cancelled = dir.join("cancelled.md");
    app.start_export_job(
        ExportDialogState::new(ExportKind::Markdown),
        cancelled.clone(),
        None,
        &ctx,
    );
    app.close_tab_now(0);
    gate.release();
    t70_wait_async(&mut app, &ctx);
    assert!(!cancelled.exists(), "已取消的导出不得写出文件");
    assert_eq!(app.map.root.text, "中心主题", "旧导出任务不得写入新文档");
    assert!(!app.dirty);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T57 × T70/T55：PDF 导出接入现有后台导出任务契约。
///
/// - 同步入口（`export_dialog_bytes`）与异步入口生成完全相同的字节；
/// - 只读模式下仍可导出，且不修改文档/撤销/脏标记/修订号；
/// - 关闭发起导出的标签页会取消任务，写盘前检查取消标记，不产生输出文件，也不污染新文档。
#[test]
fn t57_异步导出pdf_只读可导出_取消不写文件且不改文档() {
    let ctx = Context::default();
    let dir = t15_dir("t57-export-async");
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.prefs.read_only = true; // 只读允许导出
    let before_dirty = app.dirty;
    let before_rev = app.map_rev;
    let before_selected = app.selected;
    let before_root = app.map.root.text.clone();
    let before_undo = app.undo.len();

    // 同步入口
    let sync = app
        .export_dialog_bytes(&ExportDialogState::new(ExportKind::Pdf), None)
        .expect("只读模式下 PDF 导出应成功");
    assert!(sync.starts_with(b"%PDF-1.7"));
    assert!(String::from_utf8_lossy(&sync).contains("/ToUnicode"));
    let extracted = crate::export_pdf::debug_extract_text(&sync);
    assert!(
        extracted.contains(&before_root),
        "PDF 应包含当前文档文字：{extracted}"
    );

    // 异步入口：后台线程生成并写盘，完成后提示；文档状态完全不变
    let out = dir.join("out.pdf");
    app.start_export_job(
        ExportDialogState::new(ExportKind::Pdf),
        out.clone(),
        None,
        &ctx,
    );
    assert!(app.status.contains("正在导出"), "{}", app.status);
    t70_wait_async(&mut app, &ctx);
    let bytes = std::fs::read(&out).expect("异步导出的 PDF 应写出");
    assert_eq!(bytes, sync, "同步/异步入口生成的 PDF 字节应一致");
    assert!(app.status.contains("已导出"), "{}", app.status);
    assert_eq!(app.dirty, before_dirty);
    assert_eq!(app.map_rev, before_rev);
    assert_eq!(app.selected, before_selected);
    assert_eq!(app.undo.len(), before_undo);
    assert_eq!(app.map.root.text, before_root);

    // 关闭标签页取消导出：门闩阻塞后台线程，写盘前取消检查应阻止写出
    let gate = app.async_tasks.set_test_gate();
    let cancelled = dir.join("cancelled.pdf");
    app.start_export_job(
        ExportDialogState::new(ExportKind::Pdf),
        cancelled.clone(),
        Some(dir.clone()),
        &ctx,
    );
    app.close_tab_now(0);
    gate.release();
    t70_wait_async(&mut app, &ctx);
    assert!(!cancelled.exists(), "已取消的 PDF 导出不得写出文件");
    // 关闭唯一标签页后应用回退到新的空白文档；被取消的旧导出任务不得改动它
    assert_eq!(app.map.root.text, "中心主题", "旧导出任务不得污染新文档");
    assert!(!app.dirty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t70_异步分支另存只读当前文档并写出分支() {
    let ctx = Context::default();
    let dir = t15_dir("t70-branch");
    let (mut app, a, _a1) = t55_app_with_map();
    app.prefs.language = crate::i18n::Language::ZhCn;
    let _ = app.ui_lang();
    app.backup_root = Some(dir.join("backups"));
    let before_rev = app.map_rev;
    let out = dir.join("branch-async.mm");
    app.start_branch_export_job(a, out.clone(), &ctx);
    assert!(app.status.contains("正在另存分支"), "{}", app.status);
    t70_wait_async(&mut app, &ctx);
    let bytes = std::fs::read(&out).expect("分支文件应写出");
    let parsed = mm::parse(&bytes).unwrap();
    assert_eq!(parsed.root.text, "目标分支");
    assert_eq!(parsed.root.children.len(), 1);
    assert!(app.status.contains("已另存分支"), "{}", app.status);
    assert_eq!(app.map_rev, before_rev, "导出不得修改当前文档");
    assert_eq!(app.map.root.text, "目标根");
    let _ = std::fs::remove_dir_all(&dir);
}
