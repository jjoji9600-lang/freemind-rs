//! 测试分组：T70 × T26：分屏窗格下的异步任务归属与取消

use super::t24_t25::write_tab_file;
use super::t26_panes_drag::cross_dir;
use super::t26_panes_drag::open_split_pair;
use super::t70_async::t70_app;
use super::t70_async::t70_wait_async;
use super::*;

// -----------------------------------------------------------------------
// T70 × T26：分屏窗格下的异步任务归属与取消
// -----------------------------------------------------------------------

/// T70 + T26：分屏下异步打开期间切换焦点窗格，结果只写回发起标签页（现在位于另一窗格），
/// 绝不写入焦点窗格的文档。
#[test]
fn t70_分屏异步打开只写回发起标签页不污染焦点窗格() {
    let ctx = Context::default();
    let dir = cross_dir("t70-split-open");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let gate = app.async_tasks.set_test_gate();
    app.open_path_async(&c, &ctx);
    assert_eq!(app.tabs.entries.len(), 3, "非空白焦点文档打开应新开标签页");
    // 新标签页正在加载；此时把焦点切到右侧窗格 B，加载中的标签页变成另一窗格文档。
    app.focus_pane(PaneSide::Right, &ctx);
    assert_eq!(app.map.root.text, "B根", "焦点窗格应为 B");
    assert_eq!(
        app.split_other_idx(),
        Some(2),
        "另一窗格显示加载中的新标签页"
    );
    gate.release();
    t70_wait_async(&mut app, &ctx);
    // 焦点窗格 B 不受影响；结果写回发起打开的标签页。
    assert_eq!(app.map.root.text, "B根", "旧任务不得写入焦点窗格文档");
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(app.tabs.entries[0].doc.map.root.text, "A根");
    let loaded = &app.tabs.entries[2].doc;
    assert_eq!(loaded.map.root.text, "C根");
    assert_eq!(loaded.file_path.as_deref(), Some(c.as_path()));
    assert!(!loaded.dirty);
    assert!(app.split_enabled(), "分屏状态保持");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T70 + T26：分屏下异步保存期间切换焦点，保存结果只更新原窗格文档与磁盘基线，
/// 焦点窗格文档不被误标为已保存。
#[test]
fn t70_分屏异步保存只更新原窗格文档与磁盘基线() {
    let ctx = Context::default();
    let dir = cross_dir("t70-split-save");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    // 焦点切到右侧 B 并编辑保存。
    app.focus_pane(PaneSide::Right, &ctx);
    app.map.root.text = "B改".into();
    app.touch();
    let gate = app.async_tasks.set_test_gate();
    assert!(app.save_document_async(&ctx));
    assert!(app.status.contains("正在保存"), "{}", app.status);
    // 保存进行中把焦点切回左侧 A：B 文档变为另一窗格（实时保存在 entries 中）。
    app.focus_pane(PaneSide::Left, &ctx);
    assert_eq!(app.split_other_idx(), Some(1));
    gate.release();
    t70_wait_async(&mut app, &ctx);
    // 焦点窗格 A 不受影响。
    assert_eq!(app.map.root.text, "A根");
    assert!(!app.dirty, "焦点窗格文档不应被误标为已保存之外的其它状态");
    // 原窗格 B 文档被标记为已保存，磁盘为发起保存时的快照。
    let b_doc = &app.tabs.entries[1].doc;
    assert_eq!(b_doc.map.root.text, "B改");
    assert!(!b_doc.dirty, "原窗格文档应标记为已保存");
    let saved = std::fs::read_to_string(&b).unwrap();
    assert!(saved.contains("B改"), "{saved}");
    assert_eq!(
        b_doc.disk_state.as_ref().map(|s| s.hash),
        Some(content_hash(saved.as_bytes()))
    );
    // 切换焦点后原 B 文档的历史快照由后台线程写出（T14）。
    let history_dir = dir.join("backups").join("history");
    assert!(history_dir.is_dir(), "异步保存应写入历史快照目录");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T70 + T26：分屏下关闭正在加载的空白标签页会取消任务，旧结果不会写入另一窗格。
#[test]
fn t70_分屏关闭加载中标签页取消任务且不污染另一窗格() {
    let ctx = Context::default();
    let dir = cross_dir("t70-split-close");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let gate = app.async_tasks.set_test_gate();
    app.open_path_async(&c, &ctx);
    assert_eq!(app.tabs.entries.len(), 3);
    app.close_tab_now(2);
    assert!(
        !app.async_tasks.has_pending(|kind, _| kind.is_open()),
        "关闭标签页应取消其后台打开任务"
    );
    assert_eq!(app.tabs.entries.len(), 2);
    gate.release();
    t70_wait_async(&mut app, &ctx);
    assert_eq!(app.map.root.text, "A根");
    assert!(app.split_enabled(), "关闭加载中的新标签页后分屏保持");
    assert_eq!(app.split_other_idx(), Some(1));
    assert_eq!(app.tabs.entries[1].doc.map.root.text, "B根");
    assert!(
        app.tabs
            .entries
            .iter()
            .all(|entry| entry.doc.map.root.text != "C根"),
        "已关闭标签页的打开结果不得写入任一窗格"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T70 + T26：分屏下异步导出按窗口发起时的文档生成文件；关闭发起标签页即取消且不写文件，
/// 切换焦点后旧任务不再更新当前焦点窗格的状态栏。
#[test]
fn t70_分屏异步导出不写错文档且关闭原标签页即取消() {
    let ctx = Context::default();
    let dir = cross_dir("t70-split-export");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let mut app = t70_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    // 成功导出：生成焦点窗格 A 的 Markdown；切换焦点后不再用旧任务覆盖 B 的状态栏。
    let out = dir.join("split-out.md");
    let gate = app.async_tasks.set_test_gate();
    app.start_export_job(
        ExportDialogState::new(ExportKind::Markdown),
        out.clone(),
        None,
        &ctx,
    );
    app.focus_pane(PaneSide::Right, &ctx);
    gate.release();
    t70_wait_async(&mut app, &ctx);
    let text = std::fs::read_to_string(&out).expect("导出文件应写出");
    assert!(text.contains("A根"), "{text}");
    assert!(!text.contains("B根"), "导出内容应来自发起任务时的文档 A");
    assert_eq!(app.map.root.text, "B根", "导出不得改动任一窗格文档");
    assert!(
        !app.status.contains("已导出"),
        "旧任务不得改写焦点窗格状态栏"
    );
    assert_eq!(app.tabs.entries[0].doc.map.root.text, "A根");
    assert!(!app.tabs.entries[0].doc.dirty);
    // 关闭正在导出的另一窗格标签页：任务取消，不写出文件、不污染剩余文档。
    app.focus_pane(PaneSide::Left, &ctx);
    let gate = app.async_tasks.set_test_gate();
    let cancelled = dir.join("split-cancelled.md");
    app.start_export_job(
        ExportDialogState::new(ExportKind::Markdown),
        cancelled.clone(),
        None,
        &ctx,
    );
    // 焦点切到 B 后，A 成为另一窗格标签页；关闭它应取消其导出任务。
    app.focus_pane(PaneSide::Right, &ctx);
    let a_idx = app
        .tabs
        .entries
        .iter()
        .position(|t| t.doc.map.root.text == "A根")
        .expect("A 文档应在另一窗格条目中");
    app.close_tab_now(a_idx);
    gate.release();
    t70_wait_async(&mut app, &ctx);
    assert!(!cancelled.exists(), "已取消的导出不得写出文件");
    assert_eq!(app.map.root.text, "B根", "关闭另一窗格文档不影响焦点窗格");
    let _ = std::fs::remove_dir_all(&dir);
}
