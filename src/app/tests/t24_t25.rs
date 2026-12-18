//! 测试分组：T24 多文档状态隔离 / T25 标签页与会话

use super::backup_mm_files;
use super::key_event;
use super::run_shortcuts;
use super::test_app;
use super::*;

// -----------------------------------------------------------------------
// T24 多文档状态隔离 / T25 标签页与会话
// -----------------------------------------------------------------------

/// T24/T25 测试目录（每个测试独立子目录，结束时清理）。
pub(super) fn tabs_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("t25-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 写入一个“根 + 子节点列表”的 .mm 测试文件（T24/T25）。
pub(super) fn write_tab_file(dir: &Path, name: &str, root: &str, children: &[&str]) -> PathBuf {
    let path = dir.join(name);
    let mut xml = format!(r#"<map version="1.0.1"><node TEXT="{root}">"#);
    for c in children {
        xml.push_str(&format!(r#"<node TEXT="{c}"/>"#));
    }
    xml.push_str("</node></map>");
    write_file_atomic(&path, xml.as_bytes()).unwrap();
    path
}

#[test]
fn t24_切换标签页十次文档状态互不串用() {
    use eframe::egui::vec2;

    let ctx = Context::default();
    let dir = tabs_dir("isolation");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二", "A三"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));

    // 标签页 0：打开 A（复用初始空白标签页）
    app.open_path_with_backup(&a, &ctx);
    assert_eq!(app.tabs.entries.len(), 1, "空白未命名标签页应被复用");
    let a_sel = app.map.root.children[1].id;
    // 两次编辑，形成 2 条撤销记录
    app.push_undo();
    app.map.root.children[2].text = "A三改".into();
    app.touch();
    app.push_undo();
    app.map.root.children[1].text = "A二改".into();
    app.touch();
    app.select_only(a_sel);
    app.view = View {
        pan: vec2(11.5, -7.25),
        zoom: 1.6,
    };
    app.last_autosave_rev = 77;
    app.last_autosave_time = 123.5;
    app.open_search();
    app.search.query = "A二改".into();
    app.refresh_search(false);
    let a_matches = app.search.matches.clone();
    assert_eq!(a_matches, vec![a_sel], "A 的搜索命中应指向 A 的节点");
    // 在 A 上打开备注编辑草稿（未保存），切换后不得出现在 B
    app.open_note_editor(&ctx);
    app.note_editor.as_mut().unwrap().buf = "A备注草稿".into();
    assert!(app.dirty);
    assert_eq!(app.undo.len(), 2);

    // 新标签页打开 B（当前标签页已命名，不复用）
    app.open_path_with_backup(&b, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(app.map.root.text, "B根");
    assert!(!app.dirty, "新标签页不应继承 A 的脏标记");
    assert!(app.undo.is_empty());
    assert!(
        app.search.query.is_empty() && !app.search.open,
        "不继承 A 的搜索"
    );
    assert!(app.note_editor.is_none(), "不继承 A 的备注编辑草稿");
    assert_eq!(app.view.zoom, 1.0, "不继承 A 的缩放");
    assert_eq!(app.view.pan, Vec2::ZERO, "不继承 A 的平移");
    assert_eq!(app.last_autosave_rev, 1);
    // B 上做一次编辑与自己的搜索/视图
    let b_sel = app.map.root.children[0].id;
    app.push_undo();
    app.map.root.children[0].text = "B一改".into();
    app.touch();
    app.select_only(b_sel);
    app.view = View {
        pan: vec2(-3.0, 4.0),
        zoom: 0.8,
    };
    app.open_search();
    app.search.query = "B一改".into();
    app.refresh_search(false);
    let b_matches = app.search.matches.clone();
    assert_eq!(b_matches, vec![b_sel]);
    assert_eq!(app.undo.len(), 1);
    assert!(app.dirty);

    // 来回切换十次：每次核对两边的路径、内容、脏标记、撤销栈、选区、搜索、草稿与视图
    for round in 0..10 {
        app.switch_tab(0, &ctx);
        assert_eq!(app.tabs.active, 0, "round {round}");
        assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
        assert_eq!(app.map.root.text, "A根");
        assert_eq!(app.map.root.children[1].text, "A二改");
        assert_eq!(app.map.root.children[2].text, "A三改");
        assert_eq!(app.selected, Some(a_sel));
        assert_eq!(app.map.find(a_sel).unwrap().text, "A二改");
        assert!(app.dirty, "A 应保持脏标记");
        assert_eq!(app.undo.len(), 2, "A 的撤销栈独立");
        assert_eq!(app.redo.len(), 0);
        assert!(app.search.open);
        assert_eq!(app.search.query, "A二改");
        assert_eq!(app.search.matches, a_matches);
        assert_eq!(app.view.zoom, 1.6);
        assert_eq!(app.view.pan, vec2(11.5, -7.25));
        assert_eq!(app.last_autosave_rev, 77, "A 的草稿时间戳独立");
        assert_eq!(app.last_autosave_time, 123.5);
        assert_eq!(
            app.note_editor.as_ref().map(|e| e.buf.as_str()),
            Some("A备注草稿"),
            "A 的未保存备注草稿切回后仍在"
        );
        assert_eq!(app.note_editor.as_ref().map(|e| e.id), Some(a_sel));

        app.switch_tab(1, &ctx);
        assert_eq!(app.tabs.active, 1, "round {round}");
        assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
        assert_eq!(app.map.root.text, "B根");
        assert_eq!(app.map.root.children[0].text, "B一改");
        assert_eq!(app.selected, Some(b_sel));
        assert_eq!(app.map.find(b_sel).unwrap().text, "B一改");
        assert!(app.dirty, "B 应保持脏标记");
        assert_eq!(app.undo.len(), 1, "B 的撤销栈独立");
        assert_eq!(app.redo.len(), 0);
        assert!(app.search.open);
        assert_eq!(app.search.query, "B一改");
        assert_eq!(app.search.matches, b_matches);
        assert_eq!(app.view.zoom, 0.8);
        assert_eq!(app.view.pan, vec2(-3.0, 4.0));
        assert_eq!(app.last_autosave_rev, 1, "A 的草稿时间戳未串到 B");
        assert!(app.note_editor.is_none(), "A 的备注草稿未串到 B");
    }

    // B 的撤销/重做只作用于 B 自己的地图
    app.switch_tab(1, &ctx);
    app.do_undo(&ctx);
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.map.root.children[0].text, "B一");
    app.do_redo(&ctx);
    assert_eq!(app.map.root.children[0].text, "B一改");
    // A 的撤销栈未被 B 的撤销/重做改动
    app.switch_tab(0, &ctx);
    assert_eq!(app.undo.len(), 2);

    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t24_新建标签页保留原文档且切换前提交行内编辑() {
    let ctx = Context::default();
    let dir = tabs_dir("new-tab");
    let mut app = test_app();
    app.tabs.session_path_override = Some(dir.join("session.json"));
    let root = app.map.root.id;
    let child = app.map.add_child(root, "原节点", None).unwrap();
    app.select_only(child);
    app.start_edit(child, false, false);
    app.editing.as_mut().unwrap().buf = "编辑后的文字".into();

    // 有进行中的行内编辑：新建前先提交编辑，再开新标签页，原文档保留
    app.action_new(&ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.map.root.text, "中心主题");
    assert!(!app.dirty);
    assert_eq!(
        app.tabs.entries[0].doc.map.find(child).unwrap().text,
        "编辑后的文字",
        "切换前应提交行内编辑"
    );
    assert!(app.tabs.entries[0].doc.dirty);
    assert_eq!(app.tabs.entries[0].doc.undo.len(), 1);

    // 新标签页本身就是空白未命名文档：再次新建复用当前空白页，不堆积空标签页（日常新建为干净空白导图）
    app.action_new(&ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.map.root.text, "中心主题");
    assert_eq!(app.map.root.children.len(), 0);
    assert!(!app.dirty);

    // 切回原标签页：编辑结果、选区与撤销栈保留
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "根");
    assert_eq!(app.map.find(child).unwrap().text, "编辑后的文字");
    assert_eq!(app.selected, Some(child));
    assert!(app.dirty);
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.view.zoom, 1.0);

    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t25_crl_tab循环切换与ctrl_w关闭及ctrl_shift_t恢复() {
    let ctx = Context::default();
    let dir = tabs_dir("shortcuts");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a, &ctx);
    app.open_path_with_backup(&b, &ctx);
    app.open_path_with_backup(&c, &ctx);
    assert_eq!(app.tabs.entries.len(), 3);
    assert_eq!(app.tabs.active, 2);

    let ctrl = eframe::egui::Modifiers {
        command: true,
        ..Default::default()
    };
    let ctrl_shift = eframe::egui::Modifiers {
        command: true,
        shift: true,
        ..Default::default()
    };
    // Ctrl+Tab 从末尾循环到开头
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Tab)],
        ctrl,
    );
    assert_eq!(app.tabs.active, 0);
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Tab)],
        ctrl,
    );
    assert_eq!(app.tabs.active, 1);
    // Ctrl+Shift+Tab 反向切换
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::Tab)],
        ctrl_shift,
    );
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "A根");

    // Ctrl+W 关闭当前干净的 A
    run_shortcuts(&mut app, &ctx, vec![key_event(eframe::egui::Key::W)], ctrl);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tab_display_name(0), "b.mm");
    assert_eq!(app.tab_display_name(1), "c.mm");
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert!(!app.tabs.closed.is_empty());

    // Ctrl+Shift+T 恢复关闭的 A（干净的已保存文件从磁盘重新读取）
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::T)],
        ctrl_shift,
    );
    assert_eq!(app.tabs.entries.len(), 3);
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
    assert_eq!(app.map.root.text, "A根");
    assert!(app.status.contains("已恢复关闭的标签页"));

    // 关闭唯一/最后一个标签页也会保留一个空白未命名标签页
    app.close_tab_request(1, &ctx); // 清理 b
    assert_eq!(app.tabs.entries.len(), 2);
    app.close_tab_request(0, &ctx); // 清理 c
    assert_eq!(app.tabs.entries.len(), 1);
    app.close_tab_request(0, &ctx); // 清理 a → 剩余空白标签页
    assert_eq!(app.tabs.entries.len(), 1);
    assert!(app.file_path.is_none());
    assert_eq!(app.map.root.text, "中心主题");
    assert!(!app.dirty);
    assert_eq!(app.tabs.closed.len(), 3);

    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t25_关闭未保存标签页可取消保存或丢弃并恢复() {
    let ctx = Context::default();
    let dir = tabs_dir("close-confirm");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let c = write_tab_file(&dir, "c.mm", "C根", &["C一", "C二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a, &ctx);
    app.open_path_with_backup(&b, &ctx);
    // B 改成未保存
    app.map.root.children[0].text = "B一未保存".into();
    app.touch();
    assert!(app.dirty);

    // 第一次请求关闭：弹出确认，标签页与磁盘文件均未变化
    app.close_tab_request(1, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert!(app.tabs.pending_close.is_some());
    assert_eq!(app.pending_close_tab_index(), Some(1));
    // 取消：保留标签页、内容与脏状态
    app.cancel_close_tab(&ctx);
    assert!(app.tabs.pending_close.is_none());
    assert_eq!(app.tabs.entries.len(), 2);
    assert!(app.dirty);
    assert!(app.status.contains("已取消关闭标签页"));
    assert!(!std::fs::read_to_string(&b).unwrap().contains("B一未保存"));

    // 再次请求并“保存并关闭”：先写回 b 再关闭
    app.close_tab_request(1, &ctx);
    assert!(app.confirm_close_tab_save(&ctx));
    assert_eq!(app.tabs.entries.len(), 1);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
    assert!(!app.dirty);
    assert!(std::fs::read_to_string(&b).unwrap().contains("B一未保存"));
    // 恢复关闭的 b：干净已保存文件从磁盘重载，保留已保存内容
    assert!(app.reopen_closed_tab(&ctx));
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(app.map.root.children[0].text, "B一未保存");
    assert!(!app.dirty);

    // 打开 C 并改成未保存后“不保存并关闭”：内容进草稿备份，磁盘 C 不变
    app.open_path_with_backup(&c, &ctx);
    assert_eq!(app.tabs.entries.len(), 3);
    let c_sel = app.map.root.children[1].id;
    app.push_undo();
    app.map.root.children[1].text = "C二未保存".into();
    app.touch();
    app.select_only(c_sel);
    app.close_tab_request(2, &ctx);
    assert!(app.tabs.pending_close.is_some());
    app.confirm_close_tab_discard(&ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert!(!std::fs::read_to_string(&c).unwrap().contains("C二未保存"));
    let backups = backup_mm_files(&dir);
    assert!(
        backups
            .iter()
            .any(|p| std::fs::read_to_string(p).unwrap().contains("C二未保存")),
        "不保存关闭前应把未保存内容写入草稿备份"
    );
    assert!(app.status.contains("已备份到"));

    // 恢复关闭的 C：未保存文档用内存快照恢复，内容、选区、撤销栈与脏标记都保留
    assert!(app.reopen_closed_tab(&ctx));
    assert_eq!(app.tabs.entries.len(), 3);
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.file_path.as_deref(), Some(c.as_path()));
    assert_eq!(app.map.root.text, "C根");
    assert_eq!(app.map.root.children[1].text, "C二未保存");
    assert_eq!(app.selected, Some(c_sel));
    assert!(app.dirty, "恢复的未保存文档仍标记为脏");
    assert!(!app.undo.is_empty(), "恢复的未保存文档保留撤销栈");
    assert!(app.status.contains("已恢复关闭的标签页"));

    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t25_固定标签页排最前拒绝关闭并限制拖动排序() {
    let ctx = Context::default();
    let dir = tabs_dir("pin-order");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a, &ctx);
    app.open_path_with_backup(&b, &ctx);
    app.open_path_with_backup(&c, &ctx);
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.map.root.text, "C根");

    // 固定 b：固定标签页排到最前，活动文档仍为 c
    app.set_tab_pinned(1, true, &ctx);
    assert_eq!(
        (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
        vec!["b.mm", "a.mm", "c.mm"]
    );
    assert!(app.tabs.entries[0].pinned);
    assert_eq!(app.tabs.active, 2, "固定/移动不应改变活动文档");
    assert_eq!(app.map.root.text, "C根");
    assert!(app.status.contains("已固定标签页"));

    // 固定标签页拒绝直接关闭（不弹确认、不改变列表）
    app.close_tab_request(0, &ctx);
    assert_eq!(app.tabs.entries.len(), 3);
    assert!(app.tabs.pending_close.is_none());
    assert!(app.status.contains("已固定"));

    // 固定标签页不能拖到普通组之后（落点被夹回固定组）
    app.move_tab(0, 2, false, &ctx);
    assert_eq!(
        (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
        vec!["b.mm", "a.mm", "c.mm"],
        "固定标签页应留在固定组内"
    );
    assert_eq!(app.tabs.active, 2);

    // 再固定 a：固定组内顺序为 b、a
    app.set_tab_pinned(1, true, &ctx);
    assert_eq!(
        (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
        vec!["b.mm", "a.mm", "c.mm"]
    );
    assert_eq!(app.tabs.active, 2);
    // 固定组内拖动排序：把 b 拖到 a 之后 → a、b、c
    app.move_tab(0, 1, true, &ctx);
    assert_eq!(
        (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
        vec!["a.mm", "b.mm", "c.mm"]
    );
    assert_eq!(app.tabs.active, 2, "排序后活动标签页仍跟随 c");
    assert_eq!(app.map.root.text, "C根");

    // 取消固定 b 后 b 进入普通组；再把 c 拖到 b 前 → a、c、b
    app.set_tab_pinned(1, false, &ctx);
    assert_eq!(
        (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
        vec!["a.mm", "b.mm", "c.mm"]
    );
    app.move_tab(2, 1, false, &ctx);
    assert_eq!(
        (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
        vec!["a.mm", "c.mm", "b.mm"]
    );
    assert_eq!(app.tabs.active, 1, "活动标签页索引跟随 c 移动");
    assert_eq!(app.file_path.as_deref(), Some(c.as_path()));
    assert_eq!(app.map.root.text, "C根");
    // 普通标签页不能拖到固定组之前
    app.move_tab(1, 0, false, &ctx);
    assert_eq!(
        (0..3).map(|i| app.tab_display_name(i)).collect::<Vec<_>>(),
        vec!["a.mm", "c.mm", "b.mm"],
        "普通标签页不能插到固定组之前"
    );

    // 固定/取消固定活动标签页（a）：活动文档不变，取消固定后仍保留内容
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "A根");
    app.toggle_pin_active_tab(&ctx);
    assert!(!app.tabs.entries[0].pinned);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.file_path.as_deref(), Some(a.as_path()));

    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t25_会话保存与重启还原顺序固定与视图() {
    let ctx = Context::default();
    let dir = tabs_dir("session");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
    let session = dir.join("session.json");

    let mut first = test_app();
    first.backup_root = Some(dir.join("backups"));
    first.tabs.session_path_override = Some(session.clone());
    first.open_path_with_backup(&a, &ctx);
    first.open_path_with_backup(&b, &ctx);
    first.open_path_with_backup(&c, &ctx);
    assert_eq!(first.tabs.entries.len(), 3);

    // 各标签页不同视图：a(1.25, 5/6)、c(.75, -8/2.5)，固定 b 并给 b 自己的视图
    first.switch_tab(0, &ctx);
    first.view = View {
        pan: Vec2::new(5.0, 6.0),
        zoom: 1.25,
    };
    first.switch_tab(2, &ctx);
    first.view = View {
        pan: Vec2::new(-8.0, 2.5),
        zoom: 0.75,
    };
    first.set_tab_pinned(1, true, &ctx);
    assert_eq!(first.tabs.active, 2, "固定 b 后活动仍为 c");
    first.switch_tab(0, &ctx); // b 移到索引 0
    assert_eq!(first.file_path.as_deref(), Some(b.as_path()));
    first.view = View {
        pan: Vec2::new(1.0, 2.0),
        zoom: 1.1,
    };
    first.save_session();
    let text = std::fs::read_to_string(&session).expect("会话文件应写入");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["version"], 1);
    assert_eq!(json["active"], 0);
    assert_eq!(json["tabs"].as_array().unwrap().len(), 3);
    assert!(json["tabs"][0]["pinned"].as_bool().unwrap());
    drop(first);

    // 重启：还原顺序（固定组在前）、固定状态、活动标签页与各页视图
    let mut second = test_app();
    second.backup_root = Some(dir.join("backups"));
    second.tabs.session_path_override = Some(session.clone());
    assert!(second.restore_session(&ctx));
    assert_eq!(second.tabs.entries.len(), 3);
    assert_eq!(
        (0..3)
            .map(|i| second.tab_display_name(i))
            .collect::<Vec<_>>(),
        vec!["b.mm", "a.mm", "c.mm"]
    );
    assert!(second.tabs.entries[0].pinned);
    assert!(!second.tabs.entries[1].pinned && !second.tabs.entries[2].pinned);
    assert_eq!(second.tabs.active, 0);
    assert_eq!(second.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(second.map.root.text, "B根");
    assert_eq!(second.view.zoom, 1.1);
    assert_eq!(second.view.pan, Vec2::new(1.0, 2.0));
    assert!(!second.tabs.session_dirty);
    assert!(second.status.contains("已还原上次的 3 个标签页"));

    second.switch_tab(1, &ctx);
    assert_eq!(second.map.root.text, "A根");
    assert_eq!(second.view.zoom, 1.25);
    assert_eq!(second.view.pan, Vec2::new(5.0, 6.0));
    second.switch_tab(2, &ctx);
    assert_eq!(second.map.root.text, "C根");
    assert_eq!(second.view.zoom, 0.75);
    assert_eq!(second.view.pan, Vec2::new(-8.0, 2.5));

    // 切换活动标签页后保存会话，再次重启应还原到新的活动标签页
    second.save_session();
    drop(second);
    let mut third = test_app();
    third.backup_root = Some(dir.join("backups"));
    third.tabs.session_path_override = Some(session.clone());
    assert!(third.restore_session(&ctx));
    assert_eq!(third.tabs.entries.len(), 3);
    assert_eq!(third.tabs.active, 2);
    assert_eq!(third.file_path.as_deref(), Some(c.as_path()));
    assert_eq!(third.view.zoom, 0.75);

    // 视图变化且指针空闲时自动落盘会话（拖动中延后，由 maybe_save_session 控制）
    third.view = View {
        pan: Vec2::new(3.0, 4.0),
        zoom: 2.0,
    };
    third.maybe_save_session(&ctx);
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&session).unwrap()).unwrap();
    assert_eq!(saved["active"], 2);
    assert_eq!(saved["tabs"][2]["zoom"], 2.0);
    assert_eq!(saved["tabs"][2]["pan"][0], 3.0);

    drop(third);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t25_会话还原跳过缺失或损坏文件() {
    let ctx = Context::default();
    let dir = tabs_dir("session-missing");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
    let session = dir.join("session.json");
    let mut first = test_app();
    first.backup_root = Some(dir.join("backups"));
    first.tabs.session_path_override = Some(session.clone());
    first.open_path_with_backup(&a, &ctx);
    first.open_path_with_backup(&b, &ctx);
    first.open_path_with_backup(&c, &ctx);
    first.save_session();
    drop(first);
    // b 被外部删除，c 被写坏；只有 a 仍可还原
    std::fs::remove_file(&b).unwrap();
    let broken = "<map version=\"1.0.1\"><node";
    write_file_atomic(&c, broken.as_bytes()).unwrap();

    let mut second = test_app();
    second.backup_root = Some(dir.join("backups"));
    second.tabs.session_path_override = Some(session.clone());
    assert!(second.restore_session(&ctx));
    assert_eq!(second.tabs.entries.len(), 1);
    assert_eq!(second.tabs.active, 0);
    assert_eq!(second.file_path.as_deref(), Some(a.as_path()));
    assert_eq!(second.map.root.text, "A根");
    assert!(second.status.contains("已跳过"), "{}", second.status);
    assert_eq!(
        std::fs::read_to_string(&c).unwrap(),
        broken,
        "损坏文件不应被改写"
    );

    // 会话文件全部无效时返回 false 且不破坏当前文档
    second.restore_session(&ctx); // 仍只有 a 有效，可再次还原
    std::fs::remove_file(&a).unwrap();
    let before = second.map.root.text.clone();
    assert!(!second.restore_session(&ctx));
    assert_eq!(second.map.root.text, before);

    second.reset_transient_state();
    drop(second);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t25_关闭多个未保存标签页可取消且全部保存才退出() {
    let ctx = Context::default();
    let dir = tabs_dir("close-all");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a, &ctx);
    app.open_path_with_backup(&b, &ctx);
    // 两个标签页都改成未保存
    app.map.root.children[0].text = "B未保存".into();
    app.touch();
    app.switch_tab(0, &ctx);
    app.map.root.children[0].text = "A未保存".into();
    app.touch();
    assert_eq!(app.dirty_tab_names().len(), 2);

    // 模拟系统关闭窗口请求：有未保存标签页时弹出退出确认并取消本次关闭
    let close_raw = eframe::egui::RawInput {
        viewports: std::iter::once((
            eframe::egui::ViewportId::ROOT,
            eframe::egui::ViewportInfo {
                events: vec![eframe::egui::ViewportEvent::Close],
                ..Default::default()
            },
        ))
        .collect(),
        focused: true,
        ..Default::default()
    };
    let _ = ctx.run(close_raw, |ctx| app.handle_close_request(ctx));
    assert!(app.show_close_dialog);
    assert!(!app.allow_close);

    // 取消退出：窗口保持、两个标签页仍脏、磁盘文件均未改动
    app.cancel_close_dialog(&ctx);
    assert!(!app.show_close_dialog);
    assert!(!app.allow_close);
    assert_eq!(app.dirty_tab_names().len(), 2);
    assert!(!std::fs::read_to_string(&a).unwrap().contains("A未保存"));
    assert!(!std::fs::read_to_string(&b).unwrap().contains("B未保存"));

    // 保存并退出：第二页保存失败时中止退出，第一页已保存、第二页仍脏且窗口不关
    app.switch_tab(1, &ctx);
    let good_b = app.file_path.clone().unwrap();
    app.file_path = Some(dir.join("missing-dir").join("b.mm"));
    app.switch_tab(0, &ctx);
    app.show_close_dialog = true;
    assert!(!app.close_after_save(&ctx));
    assert!(!app.allow_close);
    assert!(app.show_close_dialog, "保存失败应保留退出确认窗口");
    assert_eq!(app.tabs.active, 1, "应停保存失败的标签页方便处理");
    assert!(!app.tab_dirty(0));
    assert!(app.tab_dirty(1));
    assert!(std::fs::read_to_string(&a).unwrap().contains("A未保存"));
    assert!(!std::fs::read_to_string(&b).unwrap().contains("B未保存"));
    assert!(app.status.contains("写入失败"));

    // 修正第二页路径后再次保存并退出：全部写入成功才允许关闭
    app.file_path = Some(good_b.clone());
    assert!(app.close_after_save(&ctx));
    assert!(app.allow_close);
    assert!(!app.show_close_dialog);
    assert!(!app.tab_dirty(0) && !app.tab_dirty(1));
    assert!(std::fs::read_to_string(&b).unwrap().contains("B未保存"));

    // 不保存退出：允许关闭、不写入文档文件（会话仍落盘）
    app.allow_close = false;
    app.map.root.children[0].text = "B再改".into();
    app.touch();
    app.switch_tab(0, &ctx);
    app.map.root.children[0].text = "A再改".into();
    app.touch();
    app.show_close_dialog = true;
    app.discard_and_close();
    assert!(app.allow_close);
    assert!(!app.show_close_dialog);
    assert!(!std::fs::read_to_string(&a).unwrap().contains("A再改"));
    assert!(!std::fs::read_to_string(&b).unwrap().contains("B再改"));
    assert!(dir.join("session.json").is_file());

    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t25_再次打开已打开文件切换标签页且不重复加载() {
    let ctx = Context::default();
    let dir = tabs_dir("reopen-existing");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a, &ctx);
    app.open_path_with_backup(&b, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    // b 有未保存修改
    app.map.root.children[0].text = "B未保存".into();
    app.touch();
    let backups_before = backup_mm_files(&dir).len();

    // 再次打开 a：切换到已有标签页，不新增标签页、不产生备份、不重载内容
    app.open_path_with_backup(&a, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
    assert_eq!(app.map.root.text, "A根");
    assert!(!app.dirty);
    assert!(app.status.contains("沿用当前文档"));
    assert_eq!(
        backup_mm_files(&dir).len(),
        backups_before,
        "切换到已打开标签页不应产生额外备份"
    );

    // 再次打开 b：切回仍带未保存修改的标签页，内容不变
    app.open_path_with_backup(&b, &ctx);
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(app.map.root.children[0].text, "B未保存");
    assert!(app.dirty);
    assert!(!std::fs::read_to_string(&b).unwrap().contains("B未保存"));

    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t25_收藏与最近文件偏好往返且分开关联() {
    let a = PathBuf::from("C:/maps/甲.mm");
    let b = PathBuf::from("C:/maps/乙.mm");
    let c = PathBuf::from("C:/maps/丙.mm");
    let mut prefs = AppPrefs::default();
    assert!(!prefs.is_favorite(&a));
    // 收藏在内存中切换：再次收藏同路径去重并置顶
    assert!(prefs.toggle_favorite(&a));
    assert!(prefs.is_favorite(&a));
    assert!(prefs.toggle_favorite(&b));
    assert!(prefs.toggle_favorite(&c));
    assert_eq!(prefs.favorite_files, vec![c.clone(), b.clone(), a.clone()]);
    assert!(!prefs.toggle_favorite(&b));
    assert!(!prefs.is_favorite(&b));
    assert_eq!(prefs.favorite_files, vec![c.clone(), a.clone()]);
    assert!(!prefs.toggle_favorite(&a), "再次切换应取消收藏");
    assert_eq!(prefs.favorite_files, vec![c.clone()]);
    assert!(prefs.toggle_favorite(&a), "重新收藏应置顶且不重复");
    assert_eq!(prefs.favorite_files, vec![a.clone(), c.clone()]);

    // 最近文件与收藏分开保存、分别回读
    prefs.recent_files = vec![c.clone(), b.clone()];
    let text = prefs.to_text();
    assert!(text.contains("recent="));
    assert!(text.contains("favorite="));
    let loaded = AppPrefs::from_text(&text);
    assert_eq!(loaded.recent_files, vec![c.clone(), b.clone()]);
    assert_eq!(loaded.favorite_files, vec![a.clone(), c.clone()]);
    assert!(loaded.is_favorite(&a));
    assert!(!loaded.is_favorite(&b));
    // 清空最近记录不影响收藏
    let mut cleared = loaded.clone();
    cleared.recent_files.clear();
    assert!(cleared.is_favorite(&a));
    // 收藏最多保留 20 个，重复路径只记录一次
    let many: String = (0..25)
        .map(|i| format!("favorite=C:/maps/{i}.mm\n"))
        .collect::<String>()
        + "favorite=C:/maps/0.mm\n";
    let parsed = AppPrefs::from_text(&many);
    assert_eq!(parsed.favorite_files.len(), 20);
    assert_eq!(parsed.favorite_files[0], PathBuf::from("C:/maps/0.mm"));
    assert_eq!(parsed.favorite_files[1], PathBuf::from("C:/maps/1.mm"));
}
