//! 测试分组：T26 分屏与跨图拖放

use super::integrations::outline_cache_rows;
use super::integrations::outline_expected;
use super::integrations::run_shortcuts_with_input;
use super::integrations::run_ui_frame;
use super::key_event;
use super::run_shortcuts;
use super::t24_t25::tabs_dir;
use super::t24_t25::write_tab_file;
use super::t55_multitab::test_png;
use super::test_app;
use super::*;

// -----------------------------------------------------------------------
// T26 分屏与跨图拖放
// -----------------------------------------------------------------------

/// T26 测试目录（独立子目录，结束时清理）。
pub(super) fn cross_dir(name: &str) -> PathBuf {
    tabs_dir(&format!("cross-{name}"))
}

/// 写入一份原始 .mm XML 测试文件（T26 富文本/图片/ID 用例）。
fn write_xml_file(dir: &Path, name: &str, xml: &str) -> PathBuf {
    let path = dir.join(name);
    write_file_atomic(&path, xml.as_bytes()).unwrap();
    path
}

/// 按文字查找节点 id（测试树中各节点文字唯一）。
fn node_id_by_text(map: &MindMap, text: &str) -> NodeId {
    let mut found = None;
    map.for_each(|n| {
        if found.is_none() && n.text == text {
            found = Some(n.id);
        }
    });
    found.unwrap_or_else(|| panic!("节点不存在：{text}"))
}

/// 所有标签页显示名。
fn tab_names(app: &FreemindApp) -> Vec<String> {
    (0..app.tabs.entries.len())
        .map(|i| app.tab_display_name(i))
        .collect()
}

/// 打开两个文件并开启左右分屏：左侧/焦点为 a（标签页 0），右侧/另一窗格为 b（标签页 1）。
pub(super) fn open_split_pair(app: &mut FreemindApp, ctx: &Context, a: &Path, b: &Path) {
    app.open_path_with_backup(a, ctx);
    app.open_path_with_backup(b, ctx);
    app.switch_tab(0, ctx);
    app.set_split_enabled(true, ctx);
    assert!(app.split_enabled());
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.split_other_idx(), Some(1));
    assert_eq!(app.focused_pane(), PaneSide::Left);
}

/// 模拟一次跨图拖放（T26）：
/// - `swap_first = true`：源在焦点窗格、目标在另一窗格——按分屏渲染另一窗格的方式让出并恢复
///   焦点文档的 T46–T48 视图模式后临时换入目标窗格文档，结算后再换回；
/// - `swap_first = false`：目标就是当前焦点文档，源在另一窗格。
#[allow(clippy::too_many_arguments)]
fn simulate_cross_drag(
    app: &mut FreemindApp,
    ctx: &Context,
    swap_first: bool,
    source_uid: u64,
    drag_id: NodeId,
    target_node: NodeId,
    zone: DropZone,
) {
    simulate_cross_drag_with_view(
        app,
        ctx,
        swap_first,
        source_uid,
        drag_id,
        target_node,
        zone,
        None,
        None,
    );
}

/// 带源窗格专注/仅路径投影约束的跨图拖放模拟（T26 + T46/T47）：
/// `source_focus_root`/`source_path_only` 对应拖拽启动时源窗格记录的视图约束。
#[allow(clippy::too_many_arguments)]
fn simulate_cross_drag_with_view(
    app: &mut FreemindApp,
    ctx: &Context,
    swap_first: bool,
    source_uid: u64,
    drag_id: NodeId,
    target_node: NodeId,
    zone: DropZone,
    source_focus_root: Option<NodeId>,
    source_path_only: Option<NodeId>,
) {
    let view_modes = if swap_first {
        Some(app.take_view_modes_snapshot())
    } else {
        None
    };
    if swap_first {
        app.swap_focus_raw(false, false);
    }
    app.tabs.drag_source_uid = Some(source_uid);
    app.tabs.drag_source_focus_root = source_focus_root;
    app.tabs.drag_source_path_only = source_path_only;
    app.drag = Some(Dragging {
        id: drag_id,
        pointer: Pos2::ZERO,
        copy: false,
    });
    app.drop_target = Some(DropTarget {
        node_id: target_node,
        zone,
    });
    app.finish_drag(ctx);
    if swap_first {
        app.swap_focus_raw(false, false);
        if let Some(vm) = view_modes {
            app.restore_view_modes_snapshot(vm);
        }
    }
}

#[test]
fn t26_分屏开关与焦点切换保持两侧文档不动() {
    let ctx = Context::default();
    let dir = cross_dir("toggle");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let uid_a = app.tabs.entries[0].uid;
    let uid_b = app.tabs.entries[1].uid;
    assert_eq!(
        app.split_pane_titles(),
        Some(("a.mm".to_string(), "b.mm".to_string()))
    );
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.tabs.entries[1].doc.map.root.text, "B根");
    assert_eq!(app.tabs.entries[1].doc.map.root.children.len(), 2);
    // A 选中 A二；切换焦点后该选区仍保存在 A 文档中
    let a_sel = app.map.root.children[1].id;
    app.select_only(a_sel);

    // 切换焦点到右侧：两侧文档原地不动，焦点文档变为 B
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.tabs.entries[0].doc.map.root.text, "A根");
    assert_eq!(
        app.tabs.entries[0].doc.selected,
        Some(a_sel),
        "A 的选区随文档保留"
    );
    assert_eq!(app.tabs.split.as_ref().unwrap().other_uid, uid_a);
    assert_eq!(
        app.split_pane_titles(),
        Some(("a.mm".to_string(), "b.mm".to_string()))
    );
    // F6 快捷键切回左侧
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F6)],
        eframe::egui::Modifiers::default(),
    );
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.selected, Some(a_sel));
    assert_eq!(app.tabs.split.as_ref().unwrap().other_uid, uid_b);

    // 焦点在右侧时关闭分屏：保留左侧窗格文档（A）作为单窗格焦点文档，标签页不丢失
    app.focus_pane(PaneSide::Right, &ctx);
    assert_eq!(app.tabs.active, 1);
    app.set_split_enabled(false, &ctx);
    assert!(!app.split_enabled());
    assert_eq!(app.tabs.entries.len(), 2, "关闭分屏不会关闭标签页");
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.focused_pane(), PaneSide::Left);

    // 只有一个标签页时开启分屏：另一窗格是新建的空白未命名标签页，原文档保持焦点
    let mut solo = test_app();
    solo.backup_root = Some(dir.join("backups-solo"));
    solo.tabs.session_path_override = Some(dir.join("session-solo.json"));
    solo.open_path_with_backup(&a, &ctx);
    assert_eq!(solo.tabs.entries.len(), 1);
    solo.set_split_enabled(true, &ctx);
    assert!(solo.split_enabled());
    assert_eq!(solo.tabs.entries.len(), 2);
    assert_eq!(solo.tabs.active, 0);
    assert_eq!(solo.map.root.text, "A根");
    assert_eq!(solo.split_other_idx(), Some(1));
    assert_eq!(solo.tab_display_name(1), "未命名");
    assert_eq!(solo.tabs.entries[1].doc.map.root.text, "中心主题");
    assert_eq!(
        solo.split_pane_titles(),
        Some(("a.mm".to_string(), "未命名".to_string()))
    );
    solo.set_split_enabled(false, &ctx);
    assert!(!solo.split_enabled());
    assert_eq!(solo.tabs.entries.len(), 2);
    assert_eq!(solo.tabs.active, 0);
    assert_eq!(solo.map.root.text, "A根");

    app.reset_transient_state();
    solo.reset_transient_state();
    drop(app);
    drop(solo);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏焦点隔离命令撤销搜索保存按焦点图作用() {
    let ctx = Context::default();
    let dir = cross_dir("focus");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let a_xml_before = std::fs::read_to_string(&a).unwrap();

    // 焦点 A：删除 A二（命令只作用于 A，一次撤销）
    let a2 = app.map.root.children[1].id;
    app.select_only(a2);
    app.delete_selected(&ctx);
    assert_eq!(app.map.root.children.len(), 1);
    assert!(app.dirty);
    assert_eq!(app.undo.len(), 1);
    // 另一窗格 B 完全未受影响
    {
        let bdoc = &app.tabs.entries[1].doc;
        assert_eq!(bdoc.map.root.children.len(), 2);
        assert!(!bdoc.dirty);
        assert!(bdoc.undo.is_empty());
        assert_eq!(bdoc.map.root.children[0].text, "B一");
    }

    // 切换到 B：删除 B一；撤销/搜索/选区都只作用于 B
    app.toggle_focus_pane(&ctx);
    let b1 = app.map.root.children[0].id;
    let b2 = app.map.root.children[1].id;
    app.select_only(b1);
    app.delete_selected(&ctx);
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.map.root.children.len(), 1);
    assert!(app.dirty);
    assert_eq!(app.undo.len(), 1);
    {
        let adoc = &app.tabs.entries[0].doc;
        assert!(adoc.dirty);
        assert_eq!(adoc.undo.len(), 1);
        assert_eq!(adoc.map.root.children.len(), 1);
        assert_eq!(adoc.map.root.text, "A根");
    }
    // B 上搜索
    app.open_search();
    app.search.query = "B二".into();
    app.refresh_search(false);
    let b_matches = app.search.matches.clone();
    assert_eq!(b_matches, vec![b2]);
    // 切到 A：A 的搜索仍是关闭状态（不继承 B 的搜索）
    app.toggle_focus_pane(&ctx);
    assert!(!app.search.open);
    assert!(app.search.query.is_empty());
    assert!(app.search.matches.is_empty());
    app.open_search();
    app.search.query = "A一".into();
    app.refresh_search(false);
    let a1 = app.map.root.children[0].id;
    assert_eq!(app.search.matches, vec![a1]);
    // 在 A 上撤销删除：A二恢复，B 的文档、撤销栈与搜索状态不受影响
    app.do_undo(&ctx);
    assert_eq!(app.map.root.children.len(), 2);
    assert_eq!(app.map.root.children[1].text, "A二");
    {
        let bdoc = &app.tabs.entries[1].doc;
        assert_eq!(bdoc.map.root.children.len(), 1);
        assert_eq!(bdoc.undo.len(), 1);
        assert_eq!(bdoc.search.query, "B二");
        assert!(bdoc.search.open);
        assert_eq!(bdoc.search.matches, b_matches);
    }
    // 切回 B：B 的搜索状态保留，不串用 A 的搜索
    app.toggle_focus_pane(&ctx);
    assert!(app.search.open);
    assert_eq!(app.search.query, "B二");
    assert_eq!(app.search.matches, b_matches);
    // B 再改一处并保存：只写 b.mm，a.mm 字节不变；A 文档仍未保存且保持脏标记
    app.map.root.text = "B根改".into();
    app.touch();
    assert!(app.save_document(&ctx));
    let saved_b = std::fs::read_to_string(&b).unwrap();
    assert!(saved_b.contains("B根改"));
    assert_eq!(std::fs::read_to_string(&a).unwrap(), a_xml_before);
    assert!(!app.dirty);
    assert!(app.tab_dirty(0));
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏标签页切换与关闭保持窗格互异() {
    let ctx = Context::default();
    let dir = cross_dir("tabs");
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
    app.switch_tab(0, &ctx);
    app.set_split_enabled(true, &ctx); // 左：a（焦点），右：b（下一个标签页）
    assert_eq!(app.split_other_idx(), Some(1));
    // 点击正显示在另一窗格的标签页 b：焦点切到右侧窗格，两侧文档不搬家
    app.switch_tab(1, &ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.split_other_idx(), Some(0));
    assert_eq!(app.tabs.entries[0].doc.map.root.text, "A根");
    assert_eq!(
        app.split_pane_titles(),
        Some(("a.mm".to_string(), "b.mm".to_string()))
    );
    // 点击第三个标签页 c：焦点窗格（右侧）切到 c，左侧仍为 a
    app.switch_tab(2, &ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.map.root.text, "C根");
    assert_eq!(app.split_other_idx(), Some(0));
    assert_eq!(
        app.split_pane_titles(),
        Some(("a.mm".to_string(), "c.mm".to_string()))
    );
    // 点击左侧窗格的标签页 a：焦点切回左侧
    app.switch_tab(0, &ctx);
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.split_other_idx(), Some(2));
    assert_eq!(
        app.split_pane_titles(),
        Some(("a.mm".to_string(), "c.mm".to_string()))
    );

    // 关闭焦点窗格标签页 a（干净）：焦点窗格改显剩余标签页 b（跳过另一窗格的 c）
    app.close_tab_request(0, &ctx);
    assert_eq!(tab_names(&app), vec!["b.mm", "c.mm"]);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.split_other_idx(), Some(1));
    assert_eq!(
        app.split_pane_titles(),
        Some(("b.mm".to_string(), "c.mm".to_string()))
    );
    // 关闭另一窗格的标签页 c（干净）：只剩 b，自动收起分屏
    app.close_tab_request(1, &ctx);
    assert_eq!(tab_names(&app), vec!["b.mm"]);
    assert!(!app.split_enabled());
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "B根");
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_另一窗格显示与固定排序拖动跟随() {
    let ctx = Context::default();
    let dir = cross_dir("other-tab");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let c = write_tab_file(&dir, "c.mm", "C根", &["C一"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a, &ctx);
    app.open_path_with_backup(&b, &ctx);
    app.open_path_with_backup(&c, &ctx);
    app.switch_tab(0, &ctx);

    // 无分屏时把 c 放到另一窗格：开启分屏，焦点仍为 a
    app.set_split_other_tab(2, &ctx);
    assert!(app.split_enabled());
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.split_other_idx(), Some(2));
    assert_eq!(
        app.split_pane_titles(),
        Some(("a.mm".to_string(), "c.mm".to_string()))
    );
    // 已有分屏时把另一窗格换成 b
    app.set_split_other_tab(1, &ctx);
    assert_eq!(app.split_other_idx(), Some(1));
    assert_eq!(
        app.split_pane_titles(),
        Some(("a.mm".to_string(), "b.mm".to_string()))
    );
    // 固定 c：标签页顺序变为 [c, a, b]，活动标签页与另一窗格都按 uid 跟随
    app.set_tab_pinned(2, true, &ctx);
    assert_eq!(tab_names(&app), vec!["c.mm", "a.mm", "b.mm"]);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.split_other_idx(), Some(2));
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.map.root.children.len(), 1);
    assert_eq!(app.tabs.entries[2].doc.map.root.text, "B根");
    assert_eq!(
        app.split_pane_titles(),
        Some(("a.mm".to_string(), "b.mm".to_string()))
    );
    // 拖动 b 到 a 之前：顺序变为 [c, b, a]；焦点仍为 a，另一窗格仍为 b
    app.move_tab(2, 1, false, &ctx);
    assert_eq!(tab_names(&app), vec!["c.mm", "b.mm", "a.mm"]);
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.split_other_idx(), Some(1));
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.tabs.entries[1].doc.map.root.text, "B根");
    assert_eq!(
        app.split_pane_titles(),
        Some(("a.mm".to_string(), "b.mm".to_string()))
    );
    // 固定标签页仍拒绝直接关闭，另一窗格与顺序不变
    app.close_tab_request(0, &ctx);
    assert_eq!(tab_names(&app), vec!["c.mm", "b.mm", "a.mm"]);
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.split_other_idx(), Some(1));
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_跨图拖放默认复制子树且源图不变() {
    let ctx = Context::default();
    let dir = cross_dir("copy-core");
    let src_xml = r##"<map version="1.0.1"><node TEXT="源根">
  <node TEXT="分支甲" ID="ID_branch" COLOR="#ff0000" BACKGROUND_COLOR="#eef2ff" LINK="https://example.com/x" POSITION="right">
    <richcontent TYPE="NODE"><html><head></head><body><p><b>分支甲</b></p></body></html></richcontent>
    <richcontent TYPE="NOTE"><html><head></head><body><p>备注文本</p></body></html></richcontent>
    <font NAME="SansSerif" SIZE="14"/>
    <icon BUILTIN="bookmark"/>
    <cloud COLOR="#cccccc"/>
    <attribute NAME="优先级" VALUE="高"/>
    <arrowlink DESTINATION="ID_child2" COLOR="#00ff00"/>
    <node TEXT="子一" ID="ID_c1"><node TEXT="孙一" ID="ID_grand"/></node>
    <node TEXT="子二" ID="ID_child2"/>
  </node>
  <node TEXT="旁支" POSITION="left"/>
</node></map>"##;
    let dst_xml = r##"<map version="1.0.1"><node TEXT="目标根">
  <node TEXT="目标一" ID="ID_branch"><node TEXT="目标二" FOLDED="true"/></node>
  <node TEXT="目标旁支"/>
</node></map>"##;
    let a = write_xml_file(&dir, "a.mm", src_xml);
    let b = write_xml_file(&dir, "b.mm", dst_xml);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let src_before = mm::to_xml(&app.map).unwrap();
    let src_total = app.map.total_nodes();
    let source_uid = app.tabs.entries[0].uid;
    let target_idx = app.split_other_idx().unwrap();
    let dst_before = mm::to_xml(&app.tabs.entries[target_idx].doc.map).unwrap();
    let dst_nodes_before = app.tabs.entries[target_idx].doc.map.total_nodes();
    let mut old_ids = Vec::new();
    app.tabs.entries[target_idx]
        .doc
        .map
        .for_each(|n| old_ids.push(n.id));
    let t2 = node_id_by_text(&app.tabs.entries[target_idx].doc.map, "目标二");
    assert!(
        app.tabs.entries[target_idx]
            .doc
            .map
            .find(t2)
            .unwrap()
            .folded
    );
    let src_branch = node_id_by_text(&app.map, "分支甲");
    app.select_only(src_branch);

    // 跨图拖放到折叠的“目标二”下（Into）：默认复制整棵子树
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        src_branch,
        t2,
        DropZone::Into,
    );
    // 源图：内容、脏标记、撤销栈均不变
    assert_eq!(mm::to_xml(&app.map).unwrap(), src_before, "源图不得被修改");
    assert_eq!(app.map.total_nodes(), src_total);
    assert!(!app.dirty);
    assert!(app.undo.is_empty());
    assert_eq!(app.file_path.as_deref(), Some(a.as_path()));
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    assert!(app.status.contains("源图未修改"), "{}", app.status);

    // 目标图：一次撤销、新节点获得独立运行期 ID 与完整内容
    let tgt = &app.tabs.entries[target_idx].doc;
    assert!(tgt.dirty);
    assert_eq!(tgt.undo.len(), 1);
    assert!(tgt.redo.is_empty());
    assert_eq!(tgt.map.total_nodes(), dst_nodes_before + 4);
    assert!(!tgt.map.find(t2).unwrap().folded, "目标父节点应自动展开");
    let new_branch_id = node_id_by_text(&tgt.map, "分支甲");
    assert!(
        !old_ids.contains(&new_branch_id),
        "复制节点必须使用新运行期 ID"
    );
    assert_eq!(
        tgt.map.find(t2).unwrap().children.len(),
        1,
        "目标二原有 0 个子节点，复制后应追加 1 个"
    );
    let nb = tgt.map.find(new_branch_id).unwrap();
    assert_eq!(nb.note.as_deref(), Some("备注文本"));
    assert!(nb.note_html.as_deref().unwrap().contains("<p>备注文本</p>"));
    assert!(nb.rich_html.as_deref().unwrap().contains("<b>分支甲</b>"));
    assert_eq!(nb.color.as_deref(), Some("#ff0000"));
    assert_eq!(nb.background.as_deref(), Some("#eef2ff"));
    assert_eq!(nb.link.as_deref(), Some("https://example.com/x"));
    assert_eq!(
        nb.attributes,
        vec![("优先级".to_string(), "高".to_string())]
    );
    assert!(nb.icons.iter().any(|i| i == "bookmark"));
    assert!(nb.font.is_some());
    assert!(nb.cloud.is_some());
    assert_eq!(
        nb.file_id, None,
        "复制节点清除文件内 ID，避免与目标图 ID 冲突"
    );
    assert!(
        nb.arrowlinks.is_empty(),
        "沿用既有复制规则：清除全部箭头链接（含子树内部箭头）"
    );
    assert!(nb.save_risks.is_empty());
    assert_eq!(nb.position, None, "插入到非根层级时清除根级 POSITION");
    assert_eq!(
        nb.children
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        vec!["子一", "子二"]
    );
    assert_eq!(nb.children[0].children[0].text, "孙一");
    assert_eq!(nb.children[0].file_id, None);
    assert_eq!(nb.children[0].children[0].file_id, None);
    assert!(nb.children[0].children[0].arrowlinks.is_empty());
    // 目标图原有节点 ID 保持不变（含与源图同名的文件内 ID）
    for &id in &old_ids {
        assert!(tgt.map.find(id).is_some(), "目标图原有节点应保留");
    }
    assert_eq!(
        tgt.map
            .find(node_id_by_text(&tgt.map, "目标一"))
            .unwrap()
            .file_id
            .as_deref(),
        Some("ID_branch"),
        "目标图原有文件内 ID 不受复制影响"
    );
    // 运行期 ID 唯一且 next_id 已越过全部节点
    let mut ids = Vec::new();
    tgt.map.for_each(|n| {
        ids.push(n.id);
    });
    let unique: HashSet<NodeId> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "复制后运行期 ID 必须唯一");
    let mut probe = tgt.map.clone();
    let probe_root = probe.root.id;
    let probe_id = probe.add_child(probe_root, "探针", None).unwrap();
    assert!(
        !ids.contains(&probe_id),
        "复制后新分配的运行期 ID 不应与已有节点冲突"
    );
    // 复制后选中新节点并请求可见
    assert_eq!(tgt.selected, Some(new_branch_id));
    assert_eq!(tgt.multi_selected, vec![new_branch_id]);
    assert_eq!(tgt.ensure_visible_pending, Some(new_branch_id));
    // 目标图的一次撤销可整体还原这次跨图复制
    app.toggle_focus_pane(&ctx); // 焦点切到目标（右侧）
    assert_eq!(app.map.root.text, "目标根");
    app.do_undo(&ctx);
    assert_eq!(
        mm::to_xml(&app.map).unwrap(),
        dst_before,
        "撤销应还原目标图"
    );
    assert_eq!(app.redo.len(), 1);
    assert_eq!(
        mm::to_xml(&app.tabs.entries[0].doc.map).unwrap(),
        src_before
    );

    // 反向场景：目标就是焦点窗格、源在另一窗格；根级 RootRight 落点追加并保留 right 分支方向
    let src_idx = app.split_other_idx().unwrap();
    let src_uid2 = app.tabs.entries[src_idx].uid;
    let src_branch_other = node_id_by_text(&app.tabs.entries[src_idx].doc.map, "分支甲");
    let dst_root = app.map.root.id;
    simulate_cross_drag(
        &mut app,
        &ctx,
        false,
        src_uid2,
        src_branch_other,
        dst_root,
        DropZone::RootRight,
    );
    let children = &app.map.root.children;
    assert_eq!(children.len(), 3);
    let appended = &children[2];
    assert_eq!(appended.text, "分支甲");
    assert_eq!(appended.position.as_deref(), Some("right"));
    assert_eq!(appended.file_id, None);
    assert!(appended.arrowlinks.is_empty());
    assert_eq!(app.undo.len(), 1, "成功的跨图复制产生一次撤销记录");
    // 源文档（另一窗格）仍保持不变
    assert_eq!(
        mm::to_xml(&app.tabs.entries[src_idx].doc.map).unwrap(),
        src_before
    );
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_跨图批量拖拽按文档顺序复制并处理根级落点() {
    let ctx = Context::default();
    let dir = cross_dir("copy-batch");
    let src_xml = r##"<map version="1.0.1"><node TEXT="源根">
  <node TEXT="A"><node TEXT="A1"/></node>
  <node TEXT="B"/>
  <node TEXT="C"/>
</node></map>"##;
    let dst_xml = r##"<map version="1.0.1"><node TEXT="目标根">
  <node TEXT="T"/>
</node></map>"##;
    let a = write_xml_file(&dir, "a.mm", src_xml);
    let b = write_xml_file(&dir, "b.mm", dst_xml);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let src_before = mm::to_xml(&app.map).unwrap();
    let source_uid = app.tabs.entries[0].uid;
    let target_idx = app.split_other_idx().unwrap();
    let t_node = node_id_by_text(&app.tabs.entries[target_idx].doc.map, "T");
    // 源多选 A、A1（A 的后代）、B：顶层组应为 [A, B]（按文档顺序，忽略 A1）
    let na = node_id_by_text(&app.map, "A");
    let na1 = node_id_by_text(&app.map, "A1");
    let nb = node_id_by_text(&app.map, "B");
    app.select_only(na);
    app.toggle_select_node(na1);
    app.toggle_select_node(nb);
    assert_eq!(app.drag_group_for(na), vec![na, nb]);

    // 跨图拖到 T 之前（Before）：在根级按顺序插入 [A, B] 到 T 之前
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        na,
        t_node,
        DropZone::Before,
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), src_before, "源图不变");
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let texts: Vec<&str> = tgt
            .map
            .root
            .children
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        assert_eq!(texts, vec!["A", "B", "T"]);
        assert_eq!(tgt.map.root.children[0].children.len(), 1);
        assert_eq!(tgt.map.root.children[0].children[0].text, "A1");
        assert_eq!(tgt.map.root.children[1].children.len(), 0);
        assert_eq!(tgt.undo.len(), 1);
        assert_eq!(tgt.selected, Some(tgt.map.root.children[0].id));
        assert_eq!(
            tgt.multi_selected,
            vec![tgt.map.root.children[0].id, tgt.map.root.children[1].id],
            "批量复制后选中全部新顶层节点"
        );
    }
    // 源图仍是多选；改为只选 C，再跨图拖到目标根右侧（RootRight）
    let nc = node_id_by_text(&app.map, "C");
    app.select_only(nc);
    let dst_root = app.tabs.entries[target_idx].doc.map.root.id;
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        nc,
        dst_root,
        DropZone::RootRight,
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), src_before, "源图仍不变");
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let texts: Vec<&str> = tgt
            .map
            .root
            .children
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        assert_eq!(texts, vec!["A", "B", "T", "C"]);
        let c_node = tgt.map.root.children.last().unwrap();
        assert_eq!(c_node.text, "C");
        assert_eq!(c_node.position.as_deref(), Some("right"));
        assert_eq!(tgt.undo.len(), 2);
    }
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_跨图复制图片资源不覆盖且源文件不变() {
    let ctx = Context::default();
    let dir = cross_dir("resources");
    let src_dir = dir.join("src");
    let dst_dir = dir.join("dst");
    std::fs::create_dir_all(src_dir.join("images")).unwrap();
    std::fs::create_dir_all(dst_dir.join("images")).unwrap();
    std::fs::write(src_dir.join("images").join("pic.png"), b"SOURCE-PIC").unwrap();
    std::fs::write(src_dir.join("images").join("note.png"), b"NOTE-SRC").unwrap();
    // 目标目录已有同名图片：不得覆盖
    std::fs::write(dst_dir.join("images").join("pic.png"), b"TARGET-PIC").unwrap();
    let src_xml = r##"<map version="1.0.1"><node TEXT="源根">
  <node TEXT="图片节点"><richcontent TYPE="NODE"><html><head></head><body><p><img src="images/pic.png"/></p></body></html></richcontent></node>
  <node TEXT="备注图片"><richcontent TYPE="NOTE"><html><head></head><body><p><img src="images/note.png"/></p></body></html></richcontent></node>
</node></map>"##;
    let dst_xml = r##"<map version="1.0.1"><node TEXT="目标根"><node TEXT="落点"/></node></map>"##;
    let a = write_xml_file(&src_dir, "a.mm", src_xml);
    let b = write_xml_file(&dst_dir, "b.mm", dst_xml);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let src_before = mm::to_xml(&app.map).unwrap();
    let source_uid = app.tabs.entries[0].uid;
    let target_idx = app.split_other_idx().unwrap();
    let drop_node = node_id_by_text(&app.tabs.entries[target_idx].doc.map, "落点");

    // 第一次：复制“图片节点”（标题图片 images/pic.png）→ 目标已有 pic.png，应生成 pic-1.png
    let img_node = node_id_by_text(&app.map, "图片节点");
    app.select_only(img_node);
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        img_node,
        drop_node,
        DropZone::Into,
    );
    assert!(app.status.contains("图片资源"), "{}", app.status);
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let copied = tgt.map.find(node_id_by_text(&tgt.map, "图片节点")).unwrap();
        let rich = copied.rich_html.as_deref().unwrap();
        assert!(
            rich.contains("src=\"images/pic-1.png\""),
            "标题图片引用应改写为新相对路径：{rich}"
        );
        assert!(!rich.contains("src=\"images/pic.png\""));
        assert_eq!(tgt.undo.len(), 1);
    }
    assert_eq!(
        std::fs::read(dst_dir.join("images").join("pic.png")).unwrap(),
        b"TARGET-PIC",
        "目标图已有同名图片不得被覆盖"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("images").join("pic-1.png")).unwrap(),
        b"SOURCE-PIC"
    );
    assert_eq!(
        std::fs::read(src_dir.join("images").join("pic.png")).unwrap(),
        b"SOURCE-PIC",
        "源图片文件不得被修改或删除"
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), src_before, "源图不变");

    // 第二次：复制“备注图片”（备注 HTML 中的 images/note.png）→ 目标无同名文件，保持 images/note.png
    let note_node = node_id_by_text(&app.map, "备注图片");
    app.select_only(note_node);
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        note_node,
        drop_node,
        DropZone::Into,
    );
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let copied = tgt.map.find(node_id_by_text(&tgt.map, "备注图片")).unwrap();
        let note = copied.note_html.as_deref().unwrap();
        assert!(note.contains("src=\"images/note.png\""), "{note}");
        assert_eq!(tgt.undo.len(), 2);
    }
    assert_eq!(
        std::fs::read(dst_dir.join("images").join("note.png")).unwrap(),
        b"NOTE-SRC"
    );
    assert_eq!(
        std::fs::read(src_dir.join("images").join("note.png")).unwrap(),
        b"NOTE-SRC"
    );

    // 第三次：再次复制“图片节点” → 不得覆盖 pic.png / pic-1.png，生成 pic-2.png
    app.select_only(img_node);
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        img_node,
        drop_node,
        DropZone::Into,
    );
    assert_eq!(
        std::fs::read(dst_dir.join("images").join("pic-2.png")).unwrap(),
        b"SOURCE-PIC"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("images").join("pic-1.png")).unwrap(),
        b"SOURCE-PIC"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("images").join("pic.png")).unwrap(),
        b"TARGET-PIC"
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), src_before, "源图仍不变");
    assert!(app.undo.is_empty());
    assert!(!app.dirty);

    // 未保存目标图：相对图片引用改写为源文件绝对路径（不复制文件、不覆盖源资源）
    let mut app2 = test_app();
    app2.backup_root = Some(dir.join("backups2"));
    app2.tabs.session_path_override = Some(dir.join("session2.json"));
    app2.open_path_with_backup(&a, &ctx);
    let pick = node_id_by_text(&app2.map, "图片节点");
    app2.select_only(pick);
    app2.set_split_enabled(true, &ctx); // 唯一标签页 → 另一窗格新开空白未命名文档
    assert_eq!(app2.tabs.entries.len(), 2);
    app2.toggle_focus_pane(&ctx); // 焦点切到右侧空白未命名目标
    assert_eq!(app2.focused_pane(), PaneSide::Right);
    assert!(app2.file_path.is_none());
    assert_eq!(app2.map.root.text, "中心主题");
    let source_uid2 = app2.tabs.entries[0].uid;
    app2.tabs.drag_source_uid = Some(source_uid2);
    app2.drag = Some(Dragging {
        id: pick,
        pointer: Pos2::ZERO,
        copy: false,
    });
    let target_root = app2.map.root.id;
    app2.drop_target = Some(DropTarget {
        node_id: target_root,
        zone: DropZone::Into,
    });
    app2.finish_drag(&ctx);
    assert!(app2.dirty);
    assert_eq!(app2.undo.len(), 1);
    let abs_src = src_dir.join("images").join("pic.png");
    // 相对引用按原样拼接在源地图目录后（保留 `images/pic.png` 的斜杠写法）
    let expected_abs = src_dir.join("images/pic.png").display().to_string();
    let copied = app2
        .map
        .find(node_id_by_text(&app2.map, "图片节点"))
        .unwrap();
    assert!(
        copied.rich_html.as_deref().unwrap().contains(&expected_abs),
        "未保存目标图应把相对图片引用改写为绝对路径以便显示：{:?}",
        copied.rich_html
    );
    assert!(abs_src.is_file(), "源图片文件仍存在");
    app.reset_transient_state();
    app2.reset_transient_state();
    drop(app);
    drop(app2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_跨图复制资源失败回滚不删源且撤销重做栈不变() {
    let ctx = Context::default();
    let dir = cross_dir("resource-fail");
    let src_dir = dir.join("src");
    let dst_dir = dir.join("dst");
    std::fs::create_dir_all(src_dir.join("images")).unwrap();
    std::fs::create_dir_all(src_dir.join("sub")).unwrap();
    std::fs::write(src_dir.join("images").join("ok.png"), b"OK-IMG").unwrap();
    std::fs::write(src_dir.join("sub").join("x.png"), b"SUB-IMG").unwrap();
    std::fs::create_dir_all(src_dir.join("images").join("bad.png")).unwrap();
    let external = dir.join("external").join("ext.png");
    std::fs::create_dir_all(external.parent().unwrap()).unwrap();
    std::fs::write(&external, b"EXT-IMG").unwrap();
    std::fs::create_dir_all(&dst_dir).unwrap();
    // 目标 sub 位置被普通文件占据：第一张 images/ok.png 复制成功后，第二张 sub/x.png 的目录创建失败。
    std::fs::write(dst_dir.join("sub"), b"blocker").unwrap();
    let src_xml = format!(
        r##"<map version="1.0.1"><node TEXT="源根">
  <node TEXT="双图"><richcontent TYPE="NODE"><html><head></head><body><p><img src="images/ok.png"/><img src="sub/x.png"/></p></body></html></richcontent></node>
  <node TEXT="缺图"><richcontent TYPE="NODE"><html><head></head><body><p><img src="images/ok.png"/><img src="images/missing.png"/><img src="images/bad.png"/></p></body></html></richcontent></node>
  <node TEXT="外图"><richcontent TYPE="NODE"><html><head></head><body><p><img src="{}"/></p></body></html></richcontent></node>
</node></map>"##,
        external.display()
    );
    let dst_xml = r##"<map version="1.0.1"><node TEXT="目标根"><node TEXT="落点"/></node></map>"##;
    let a = write_xml_file(&src_dir, "a.mm", &src_xml);
    let b = write_xml_file(&dst_dir, "b.mm", dst_xml);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a, &ctx);
    app.open_path_with_backup(&b, &ctx);
    // 在目标图（当前焦点）上制造一条可重做记录：改写后再撤销
    app.push_undo();
    app.map.root.children[0].text = "落点改".into();
    app.touch();
    app.do_undo(&ctx);
    let target_idx = app.tabs.active;
    assert_eq!(app.redo.len(), 1);
    let target_dirty_before = app.dirty;
    let target_xml_before = mm::to_xml(&app.map).unwrap();
    let drop_node = node_id_by_text(&app.map, "落点");
    // 切回源图并开启分屏（左：源，右：目标）
    app.switch_tab(0, &ctx);
    app.set_split_enabled(true, &ctx);
    assert_eq!(app.split_other_idx(), Some(target_idx));
    let src_xml_before = mm::to_xml(&app.map).unwrap();
    let source_uid = app.tabs.entries[0].uid;
    let double_img = node_id_by_text(&app.map, "双图");
    app.select_only(double_img);

    // 1) 目标子目录被文件挡住 → 第二张图复制失败：已复制的第一张 images/ok.png 必须清理，
    //    目标文档、撤销/重做栈、源图均不变。
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        double_img,
        drop_node,
        DropZone::Into,
    );
    assert!(app.status.contains("跨图复制失败"), "{}", app.status);
    assert!(app.status.contains("文档未修改"), "{}", app.status);
    assert_eq!(mm::to_xml(&app.map).unwrap(), src_xml_before, "源图不变");
    assert!(!app.dirty && app.undo.is_empty());
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        assert_eq!(
            mm::to_xml(&tgt.map).unwrap(),
            target_xml_before,
            "目标图不变"
        );
        assert_eq!(tgt.undo.len(), 0, "失败不得留下撤销记录");
        assert_eq!(tgt.redo.len(), 1, "失败不得破坏目标图重做栈");
        assert_eq!(tgt.dirty, target_dirty_before);
    }
    let images_dir = dst_dir.join("images");
    if images_dir.is_dir() {
        let leftovers: Vec<_> = std::fs::read_dir(&images_dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert!(
            leftovers.is_empty(),
            "失败的跨图复制必须清理本次已复制的文件：{leftovers:?}"
        );
    }
    assert_eq!(
        std::fs::read(src_dir.join("images").join("ok.png")).unwrap(),
        b"OK-IMG",
        "源图片文件不得被删除或修改"
    );
    assert_eq!(
        std::fs::read(src_dir.join("sub").join("x.png")).unwrap(),
        b"SUB-IMG"
    );
    assert_eq!(std::fs::read(dst_dir.join("sub")).unwrap(), b"blocker");

    // 2) 缺失文件/目录按 T31 迁移规则记入 missing、保留原引用，不阻断节点复制。
    std::fs::remove_file(dst_dir.join("sub")).unwrap();
    let missing_node = node_id_by_text(&app.map, "缺图");
    app.select_only(missing_node);
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        missing_node,
        drop_node,
        DropZone::Into,
    );
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    assert!(app.status.contains("缺失 2"), "{}", app.status);
    assert_eq!(mm::to_xml(&app.map).unwrap(), src_xml_before, "源图不变");
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let copied = tgt.map.find(node_id_by_text(&tgt.map, "缺图")).unwrap();
        let rich = copied.rich_html.as_deref().unwrap();
        assert!(rich.contains("src=\"images/ok.png\""), "{rich}");
        assert!(rich.contains("src=\"images/missing.png\""), "{rich}");
        assert!(rich.contains("src=\"images/bad.png\""), "{rich}");
        assert_eq!(tgt.undo.len(), 1);
        assert_eq!(tgt.redo.len(), 0);
        assert!(tgt.dirty);
    }
    assert_eq!(
        std::fs::read(dst_dir.join("images").join("ok.png")).unwrap(),
        b"OK-IMG"
    );
    let target_xml_after_missing = mm::to_xml(&app.tabs.entries[target_idx].doc.map).unwrap();

    // 3) 目标 images 位置被普通文件占据（外部绝对资源写入 images/）→ 无法创建目录，整体放弃。
    std::fs::remove_dir_all(dst_dir.join("images")).unwrap();
    std::fs::write(dst_dir.join("images"), b"blocker").unwrap();
    let ext_node = node_id_by_text(&app.map, "外图");
    app.select_only(ext_node);
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        ext_node,
        drop_node,
        DropZone::Into,
    );
    assert!(app.status.contains("无法创建图片目录"), "{}", app.status);
    assert!(app.status.contains("文档未修改"), "{}", app.status);
    assert_eq!(mm::to_xml(&app.map).unwrap(), src_xml_before);
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        assert_eq!(
            mm::to_xml(&tgt.map).unwrap(),
            target_xml_after_missing,
            "失败不得留下半套目标修改"
        );
        assert_eq!(tgt.undo.len(), 1);
    }
    assert_eq!(std::fs::read(dst_dir.join("images")).unwrap(), b"blocker");
    assert_eq!(std::fs::read(&external).unwrap(), b"EXT-IMG");
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_跨图拖放失败不改源或目标且拒绝根节点() {
    let ctx = Context::default();
    let dir = cross_dir("drop-fail");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let src_before = mm::to_xml(&app.map).unwrap();
    let source_uid = app.tabs.entries[0].uid;
    let target_idx = app.split_other_idx().unwrap();
    let dst_before = mm::to_xml(&app.tabs.entries[target_idx].doc.map).unwrap();
    let target_node = node_id_by_text(&app.tabs.entries[target_idx].doc.map, "B一");
    let src_root = app.map.root.id;
    let src_child = node_id_by_text(&app.map, "A一");
    let unchanged = |app: &FreemindApp| {
        assert_eq!(mm::to_xml(&app.map).unwrap(), src_before);
        let tgt = &app.tabs.entries[target_idx].doc;
        assert_eq!(mm::to_xml(&tgt.map).unwrap(), dst_before);
        assert!(tgt.undo.is_empty() && tgt.redo.is_empty());
        assert!(!tgt.dirty);
        assert!(!app.dirty && app.undo.is_empty());
    };

    // 源根节点不能跨图拖放
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        src_root,
        target_node,
        DropZone::Into,
    );
    assert!(
        app.status.contains("根节点/专注临时根不能跨图拖放"),
        "{}",
        app.status
    );
    unchanged(&app);

    // 目标节点不存在（陈旧落点）
    app.select_only(src_child);
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        src_child,
        999_999,
        DropZone::Into,
    );
    assert!(app.status.contains("目标节点不存在"), "{}", app.status);
    unchanged(&app);

    // 源标签页 uid 不存在（源已关闭）
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        424_242,
        src_child,
        target_node,
        DropZone::Before,
    );
    assert!(app.status.contains("源标签页已关闭"), "{}", app.status);
    unchanged(&app);

    // 源节点不存在
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        777_777,
        target_node,
        DropZone::After,
    );
    assert!(app.status.contains("源节点已不存在"), "{}", app.status);
    unchanged(&app);

    // 失败后仍可正常跨图复制（状态未被污染）：拖到 B一 之后
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        src_child,
        target_node,
        DropZone::After,
    );
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    let tgt = &app.tabs.entries[target_idx].doc;
    let texts: Vec<&str> = tgt
        .map
        .root
        .children
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(texts, vec!["B一", "A一"]);
    assert_eq!(tgt.undo.len(), 1);
    assert_eq!(mm::to_xml(&app.map).unwrap(), src_before, "源图仍不变");
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏会话保存与重启还原() {
    let ctx = Context::default();
    let dir = cross_dir("session-split");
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
    first.switch_tab(0, &ctx);
    first.set_split_enabled(true, &ctx); // 左 a（焦点），右 b
    first.view = View {
        pan: Vec2::new(5.0, 6.0),
        zoom: 1.25,
    };
    first.toggle_focus_pane(&ctx); // 焦点切到右侧 b
    assert_eq!(first.focused_pane(), PaneSide::Right);
    first.view = View {
        pan: Vec2::new(-2.0, 3.0),
        zoom: 0.9,
    };
    first.save_session();
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&session).unwrap()).unwrap();
    // 焦点切到右侧后活动标签页为 b（索引 1），另一窗格是 a（索引 0）
    assert_eq!(json["split"]["other"], 0);
    assert_eq!(json["split"]["focus_right"], true);
    assert_eq!(json["active"], 1);
    drop(first);

    let mut second = test_app();
    second.backup_root = Some(dir.join("backups"));
    second.tabs.session_path_override = Some(session.clone());
    assert!(second.restore_session(&ctx));
    assert!(second.split_enabled());
    assert_eq!(second.focused_pane(), PaneSide::Right);
    assert_eq!(second.tabs.active, 1);
    assert_eq!(second.split_other_idx(), Some(0));
    assert_eq!(second.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(second.map.root.text, "B根");
    assert_eq!(second.view.zoom, 0.9);
    assert_eq!(second.view.pan, Vec2::new(-2.0, 3.0));
    assert_eq!(
        second.split_pane_titles(),
        Some(("a.mm".to_string(), "b.mm".to_string()))
    );
    assert_eq!(second.tabs.entries[0].doc.map.root.text, "A根");
    assert_eq!(second.tabs.entries[0].doc.view.zoom, 1.25);
    assert_eq!(second.tabs.entries[0].doc.view.pan, Vec2::new(5.0, 6.0));
    // 切回左侧：a 的视图保留
    second.toggle_focus_pane(&ctx);
    assert_eq!(second.focused_pane(), PaneSide::Left);
    assert_eq!(second.tabs.active, 0);
    assert_eq!(second.map.root.text, "A根");
    assert_eq!(second.view.zoom, 1.25);
    // 关闭分屏后保存：会话 split 为 null；旧格式会话仍按单窗格还原
    second.set_split_enabled(false, &ctx);
    second.save_session();
    let plain: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&session).unwrap()).unwrap();
    assert!(plain["split"].is_null());
    drop(second);
    let mut third = test_app();
    third.backup_root = Some(dir.join("backups"));
    third.tabs.session_path_override = Some(session.clone());
    assert!(third.restore_session(&ctx));
    assert!(!third.split_enabled());
    assert_eq!(third.tabs.active, 0);
    assert_eq!(third.map.root.text, "A根");
    assert_eq!(tab_names(&third), vec!["a.mm", "b.mm", "c.mm"]);
    third.reset_transient_state();
    drop(third);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏下关闭未保存标签页与退出保存全部() {
    let ctx = Context::default();
    let dir = cross_dir("close-save");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);

    // 焦点切到右侧 b 并修改：关闭当前标签页需确认，可取消
    app.toggle_focus_pane(&ctx);
    app.map.root.children[0].text = "B改".into();
    app.touch();
    app.close_tab_request(1, &ctx);
    assert!(app.tabs.pending_close.is_some());
    assert_eq!(tab_names(&app), vec!["a.mm", "b.mm"]);
    app.cancel_close_tab(&ctx);
    assert!(app.tabs.pending_close.is_none());
    assert!(app.dirty);
    assert!(app.split_enabled());
    assert!(!std::fs::read_to_string(&b).unwrap().contains("B改"));
    // 保存并关闭：只写 b.mm，关闭后只剩左侧 a，分屏自动收起
    app.close_tab_request(1, &ctx);
    assert!(app.confirm_close_tab_save(&ctx));
    assert!(std::fs::read_to_string(&b).unwrap().contains("B改"));
    assert_eq!(tab_names(&app), vec!["a.mm"]);
    assert!(!app.split_enabled());
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "A根");
    assert!(!app.dirty);

    // 两个窗格都未保存时退出：逐个保存全部标签页，任一成功后才允许关闭
    let mut app2 = test_app();
    app2.backup_root = Some(dir.join("backups2"));
    app2.tabs.session_path_override = Some(dir.join("session2.json"));
    open_split_pair(&mut app2, &ctx, &a, &b);
    app2.map.root.children[0].text = "A改2".into();
    app2.touch();
    app2.toggle_focus_pane(&ctx);
    app2.map.root.children[0].text = "B改2".into();
    app2.touch();
    assert!(app2.tab_dirty(0) && app2.tab_dirty(1));
    app2.show_close_dialog = true;
    assert!(app2.close_after_save(&ctx));
    assert!(app2.allow_close);
    assert!(!app2.show_close_dialog);
    assert!(!app2.tab_dirty(0) && !app2.tab_dirty(1));
    assert!(std::fs::read_to_string(&a).unwrap().contains("A改2"));
    assert!(std::fs::read_to_string(&b).unwrap().contains("B改2"));
    assert_eq!(app2.tabs.entries.len(), 2);
    app.reset_transient_state();
    app2.reset_transient_state();
    drop(app);
    drop(app2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏整帧渲染与点击另一窗格切换焦点() {
    use eframe::egui::{pos2, vec2, RawInput, Rect};
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let dir = cross_dir("frame");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
    let raw = |events: Vec<egui::Event>| RawInput {
        screen_rect: Some(screen),
        events,
        focused: true,
        ..Default::default()
    };
    // 第一帧：左右两个窗格同时渲染（焦点左 = a；右 = b），不崩溃、不改焦点
    let _ = ctx.run(raw(vec![]), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if app.split_enabled() {
                app.split_canvas_ui(ui, ctx);
            } else {
                app.canvas_ui(ui, ctx);
            }
        });
    });
    assert!(app.split_enabled());
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.tabs.active, 0);
    // 第二帧：在右侧窗格空白处按下鼠标 → 登记焦点请求，帧末切换到右侧窗格
    let press = pos2(540.0, 740.0);
    let events = vec![
        egui::Event::PointerMoved(press),
        egui::Event::PointerButton {
            pos: press,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        },
    ];
    let _ = ctx.run(raw(events), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if app.split_enabled() {
                app.split_canvas_ui(ui, ctx);
            } else {
                app.canvas_ui(ui, ctx);
            }
        });
        app.apply_pending_pane_focus(ctx);
    });
    assert_eq!(app.tabs.pending_pane_focus, None);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.file_path.as_deref(), Some(b.as_path()));
    assert_eq!(app.tabs.entries[0].doc.map.root.text, "A根");
    assert_eq!(app.split_other_idx(), Some(0));
    assert_eq!(
        app.split_pane_titles(),
        Some(("a.mm".to_string(), "b.mm".to_string()))
    );
    // 第三帧：在左侧窗格按下 → 焦点切回左侧
    let press_left = pos2(80.0, 740.0);
    let events = vec![
        egui::Event::PointerMoved(press_left),
        egui::Event::PointerButton {
            pos: press_left,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        },
    ];
    let _ = ctx.run(raw(events), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if app.split_enabled() {
                app.split_canvas_ui(ui, ctx);
            } else {
                app.canvas_ui(ui, ctx);
            }
        });
        app.apply_pending_pane_focus(ctx);
    });
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "A根");
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏跨窗格鼠标拖放全程默认复制() {
    use eframe::egui::{pos2, vec2, PointerButton, RawInput, Rect};
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let dir = cross_dir("frame-drag");
    let src_xml = r##"<map version="1.0.1"><node TEXT="源根"><node TEXT="源节点"><node TEXT="源子节点"/></node></node></map>"##;
    let dst_xml = r##"<map version="1.0.1"><node TEXT="目标根"><node TEXT="落点"/></node></map>"##;
    let a = write_xml_file(&dir, "a.mm", src_xml);
    let b = write_xml_file(&dir, "b.mm", dst_xml);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let src_before = mm::to_xml(&app.map).unwrap();
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
    // 与 split_canvas_ui 相同的分屏矩形：CentralPanel 默认 8px 内边距，中间 6px 分隔缝
    let full = Rect::from_min_max(pos2(8.0, 8.0), pos2(992.0, 792.0));
    let mid = full.center().x;
    let left_rect = Rect::from_min_max(full.min, pos2(mid - 3.0, full.max.y));
    let right_rect = Rect::from_min_max(pos2(mid + 3.0, full.min.y), full.max);
    let render = |ctx: &Context, app: &mut FreemindApp, events: Vec<egui::Event>| {
        let raw = RawInput {
            screen_rect: Some(screen),
            events,
            focused: true,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if app.split_enabled() {
                    app.split_canvas_ui(ui, ctx);
                } else {
                    app.canvas_ui(ui, ctx);
                }
            });
            app.apply_pending_pane_focus(ctx);
        });
    };
    // 第一帧：建立两窗格布局
    render(&ctx, &mut app, vec![]);
    assert_eq!(app.canvas, left_rect, "左窗格画布矩形应与分屏计算一致");
    let src_id = node_id_by_text(&app.map, "源节点");
    let src_world = app.layout.boxes.get(&src_id).expect("源节点应已布局").rect;
    let src_pos = app.view.rect_to_screen(app.canvas, src_world).center();
    let (tgt_id, tgt_pos) = {
        let tgt = &app.tabs.entries[1].doc;
        let id = node_id_by_text(&tgt.map, "落点");
        let world = tgt
            .layout
            .boxes
            .get(&id)
            .expect("目标窗格节点应已布局")
            .rect;
        let pos = right_rect.center() + tgt.view.pan + world.center().to_vec2() * tgt.view.zoom;
        (id, pos)
    };
    assert!(left_rect.contains(src_pos), "{src_pos:?}");
    assert!(right_rect.contains(tgt_pos), "{tgt_pos:?}");
    // 帧 2：在源节点上按下鼠标
    render(
        &ctx,
        &mut app,
        vec![
            egui::Event::PointerMoved(src_pos),
            egui::Event::PointerButton {
                pos: src_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    assert!(app.drag.is_none(), "尚未移动，不应开始拖拽");
    // 帧 3：按住并移动超过阈值 → 开始拖拽，记录源文档 uid
    render(
        &ctx,
        &mut app,
        vec![egui::Event::PointerMoved(src_pos + vec2(14.0, 0.0))],
    );
    assert!(app.drag.is_some(), "按住节点移动应开始拖拽");
    let src_uid = app.tabs.entries[0].uid;
    assert_eq!(app.tabs.drag_source_uid, Some(src_uid));
    // 帧 4：拖到另一窗格的目标节点上 → 目标窗格计算落点（Into）
    render(&ctx, &mut app, vec![egui::Event::PointerMoved(tgt_pos)]);
    assert_eq!(app.tabs.drag_source_uid, Some(src_uid), "拖拽源 uid 不变");
    match app.drop_target {
        Some(drop) => {
            assert_eq!(drop.node_id, tgt_id);
            assert_eq!(drop.zone, DropZone::Into);
        }
        None => panic!("拖到另一窗格目标节点上应产生落点"),
    }
    // 帧 5：在目标节点上释放 → 跨图复制（源图不变，目标一次撤销）
    render(
        &ctx,
        &mut app,
        vec![
            egui::Event::PointerMoved(tgt_pos),
            egui::Event::PointerButton {
                pos: tgt_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            },
        ],
    );
    assert!(app.drag.is_none());
    assert!(app.tabs.drag_source_uid.is_none());
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    assert_eq!(mm::to_xml(&app.map).unwrap(), src_before, "源图不变");
    assert!(!app.dirty && app.undo.is_empty());
    {
        let tgt = &app.tabs.entries[1].doc;
        let target = tgt.map.find(tgt_id).unwrap();
        assert_eq!(target.children.len(), 1);
        assert_eq!(target.children[0].text, "源节点");
        assert_eq!(target.children[0].children[0].text, "源子节点");
        assert_eq!(tgt.undo.len(), 1);
        assert!(tgt.dirty);
        assert_eq!(tgt.selected, Some(target.children[0].id));
    }
    // 帧 6：清理指针状态
    render(&ctx, &mut app, vec![egui::Event::PointerGone]);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏媒体窗口与只读守卫及导航查看导出() {
    use crate::media;
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let dir = cross_dir("media-ro");
    let src_dir = dir.join("src");
    let dst_dir = dir.join("dst");
    std::fs::create_dir_all(src_dir.join("images")).unwrap();
    std::fs::write(src_dir.join("images").join("pic.png"), b"SRC-PIC").unwrap();
    std::fs::create_dir_all(&dst_dir).unwrap();
    let a_xml = r##"<map version="1.0.1"><node TEXT="A源根">
  <node TEXT="图片节点"><richcontent TYPE="NODE"><html><head></head><body><p><img src="images/pic.png"/></p></body></html></richcontent></node>
</node></map>"##;
    let b_xml = r##"<map version="1.0.1"><node TEXT="B目标根"><node TEXT="B一"/><node TEXT="B二"/></node></map>"##;
    let a = write_xml_file(&src_dir, "a.mm", a_xml);
    let b = write_xml_file(&dst_dir, "b.mm", b_xml);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let source_uid = app.tabs.entries[0].uid;
    let target_idx = app.split_other_idx().unwrap();

    // A（焦点左）：打开图片查看器/附件列表/待清理预览，填写颜色输入草稿与过滤条件。
    let a_img = node_id_by_text(&app.map, "图片节点");
    app.open_image_viewer("images/pic.png", Some(a_img));
    app.show_resources = true;
    app.pending_cleanup = Some(CleanupPreview {
        base_dir: src_dir.clone(),
        files: vec![media::UnusedFile {
            path: src_dir.join("unused.png"),
            name: "unused.png".into(),
            size: 3,
        }],
    });
    app.color_inputs.bg = "#ab".into();
    app.color_inputs.bg_err = true;
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];

    // 切到 B：A 的媒体窗口、外观草稿、过滤条件不串到 B。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.map.root.text, "B目标根");
    assert!(app.image_viewer.is_none() && !app.show_resources);
    assert!(app.pending_cleanup.is_none());
    assert!(app.color_inputs.bg.is_empty() && !app.color_inputs.bg_err);
    assert!(app.filter.conditions.is_empty() && !app.filter.active);

    // B：设置自己的媒体窗口/颜色草稿，并制造一条可重做记录（编辑后撤销）。
    let b_one = node_id_by_text(&app.map, "B一");
    app.open_image_viewer("images/b.png", Some(b_one));
    app.show_resources = true;
    app.pending_cleanup = Some(CleanupPreview {
        base_dir: dst_dir.clone(),
        files: vec![media::UnusedFile {
            path: dst_dir.join("unused.png"),
            name: "unused.png".into(),
            size: 3,
        }],
    });
    app.color_inputs.bg = "#cd".into();
    app.push_undo();
    app.map.find_mut(b_one).unwrap().text = "B一改".into();
    app.touch();
    app.do_undo(&ctx);
    assert_eq!(app.redo.len(), 1);
    assert_eq!(app.map.find(b_one).unwrap().text, "B一");

    // 分屏整帧渲染（临时换入 A 渲染另一窗格）不得清掉 B 的媒体窗口/外观草稿/
    // 导出对话框，也不得把 B 的状态写进 A 条目。
    use eframe::egui::{pos2, vec2, RawInput, Rect};
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
    app.open_export_dialog(ExportKind::Png);
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(screen),
            focused: true,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if app.split_enabled() {
                    app.split_canvas_ui(ui, ctx);
                } else {
                    app.canvas_ui(ui, ctx);
                }
            });
            app.apply_pending_pane_focus(ctx);
        },
    );
    assert_eq!(app.map.root.text, "B目标根");
    assert_eq!(
        app.image_viewer.as_ref().map(|v| v.src.as_str()),
        Some("images/b.png")
    );
    assert!(app.show_resources && app.pending_cleanup.is_some());
    assert_eq!(app.color_inputs.bg, "#cd");
    assert!(
        app.export_dialog.is_some(),
        "临时渲染另一窗格不得关闭焦点文档导出对话框"
    );
    {
        let a_doc = &app.tabs.entries[0].doc;
        assert_eq!(a_doc.map.root.text, "A源根");
        assert_eq!(
            a_doc.image_viewer.as_ref().map(|v| v.src.as_str()),
            Some("images/pic.png")
        );
        assert!(a_doc.show_resources && a_doc.pending_cleanup.is_some());
        assert_eq!(a_doc.color_inputs.bg, "#ab");
    }

    // T47 只读：退出并清理写入类弹窗/颜色草稿（含另一窗格文档），保留查看器/附件列表。
    app.toggle_read_only(&ctx);
    assert!(app.prefs.read_only);
    assert!(app.status.contains("只读模式"));
    assert!(app.pending_cleanup.is_none());
    assert!(app.image_viewer.is_some() && app.show_resources);
    assert!(app.color_inputs.bg.is_empty());
    {
        let a_doc = &app.tabs.entries[0].doc;
        assert!(a_doc.pending_cleanup.is_none());
        assert!(a_doc.image_viewer.is_some() && a_doc.show_resources);
        assert!(a_doc.color_inputs.bg.is_empty());
    }

    // 只读禁止外观/图标/云框写入：原树、撤销重做栈不变并提示。
    let before = mm::to_xml(&app.map).unwrap();
    let undo_before = app.undo.len();
    let redo_before = app.redo.len();
    app.update_node_look(b_one, "改背景", &ctx, |n| {
        n.background = Some("#112233".into());
    });
    app.toggle_node_icon(b_one, "idea", &ctx);
    app.set_node_cloud(b_one, Some("#00ff00".into()), &ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before);
    assert_eq!(app.undo.len(), undo_before);
    assert_eq!(app.redo.len(), redo_before);
    assert!(
        app.status.contains("只读模式") && app.status.contains("禁止"),
        "{}",
        app.status
    );

    // 只读仍可导航：切换焦点/专注/过滤/打开导出与查看器。
    app.open_export_dialog(ExportKind::Png);
    assert!(app.export_dialog.is_some());
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.map.root.text, "A源根");
    assert_eq!(
        app.image_viewer.as_ref().map(|v| v.src.as_str()),
        Some("images/pic.png"),
        "另一窗格文档媒体窗口按文档恢复查看"
    );
    assert!(app.show_resources);
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    app.select_only(b_one);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(b_one));
    app.exit_focus(&ctx);
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    let _ = app.apply_filter(&ctx);
    assert!(app.filter.active, "只读允许过滤查看");
    app.clear_filter(&ctx);
    app.open_image_viewer("images/read.png", Some(b_one));
    assert_eq!(
        app.image_viewer.as_ref().map(|v| v.src.as_str()),
        Some("images/read.png")
    );

    // 只读下跨图拖放（含资源写入）被阻止：源/目标、撤销/重做栈不变，目标目录不产生文件。
    let a_img_id = node_id_by_text(&app.tabs.entries[0].doc.map, "图片节点");
    app.tabs.entries[0].doc.selected = Some(a_img_id);
    app.tabs.entries[0].doc.multi_selected = vec![a_img_id];
    let src_before = mm::to_xml(&app.tabs.entries[0].doc.map).unwrap();
    let dst_before = mm::to_xml(&app.map).unwrap();
    let redo_before_drag = app.redo.len();
    simulate_cross_drag(
        &mut app,
        &ctx,
        false,
        source_uid,
        a_img_id,
        b_one,
        DropZone::Into,
    );
    assert!(
        app.status.contains("只读模式") && app.status.contains("拖动节点"),
        "{}",
        app.status
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), dst_before);
    assert_eq!(
        mm::to_xml(&app.tabs.entries[0].doc.map).unwrap(),
        src_before
    );
    assert_eq!(app.undo.len(), undo_before);
    assert_eq!(app.redo.len(), redo_before_drag);
    assert!(
        !dst_dir.join("images").exists(),
        "只读不得复制图片资源到目标目录"
    );

    // 关闭只读后同样操作成功：跨图复制节点并复用 media.rs 规则复制图片资源。
    app.toggle_read_only(&ctx);
    assert!(!app.prefs.read_only);
    simulate_cross_drag(
        &mut app,
        &ctx,
        false,
        source_uid,
        a_img_id,
        b_one,
        DropZone::Into,
    );
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    assert!(app.status.contains("图片资源"), "{}", app.status);
    {
        let copied = app
            .map
            .find(node_id_by_text(&app.map, "图片节点"))
            .expect("目标应新增复制节点");
        assert!(copied
            .rich_html
            .as_deref()
            .unwrap()
            .contains("images/pic.png"));
        assert_eq!(app.undo.len(), undo_before + 1);
        assert_eq!(app.redo.len(), 0, "正常提交清空目标重做栈");
    }
    assert_eq!(
        std::fs::read(dst_dir.join("images").join("pic.png")).unwrap(),
        b"SRC-PIC"
    );
    assert_eq!(
        std::fs::read(src_dir.join("images").join("pic.png")).unwrap(),
        b"SRC-PIC"
    );
    assert_eq!(
        mm::to_xml(&app.tabs.entries[0].doc.map).unwrap(),
        src_before
    );
    let _ = target_idx;
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏与大纲编辑互斥及视图模式切换清理() {
    let ctx = Context::default();
    let dir = cross_dir("outline-split");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.open_path_with_backup(&a, &ctx);
    app.open_path_with_backup(&b, &ctx);
    app.switch_tab(0, &ctx);
    assert_eq!(app.map.root.text, "A根");

    // 1) 独占大纲编辑中开启分屏：退出大纲模式并清掉大纲瞬态，焦点文档仍是 A。
    app.set_outline_mode(true, &ctx);
    assert!(app.outline_mode);
    let a1 = node_id_by_text(&app.map, "A一");
    app.outline_pending_focus = Some(a1);
    app.outline_batch_note_open = true;
    app.outline_batch_note = "未提交的大纲批注".into();
    app.set_split_enabled(true, &ctx);
    assert!(app.split_enabled());
    assert!(!app.outline_mode, "分屏与独占大纲编辑互斥");
    assert!(app.outline_pending_focus.is_none());
    assert!(!app.outline_batch_note_open && app.outline_batch_note.is_empty());
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.split_other_idx(), Some(1));
    assert_eq!(app.tabs.entries[1].doc.map.root.text, "B根");

    // 2) 分屏中进入大纲编辑：收起分屏但保留当前焦点文档（A）为单窗格焦点，B 仍留在标签页。
    app.set_outline_mode(true, &ctx);
    assert!(app.outline_mode);
    assert!(!app.split_enabled(), "进入大纲编辑应收起分屏");
    assert_eq!(app.tabs.entries.len(), 2);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.tabs.entries[1].doc.map.root.text, "B根");

    // 3) 切换标签页按 T46–T48 契约清理视图模式瞬态；B 上进入大纲后再开启分屏同样退出大纲。
    app.switch_tab(1, &ctx);
    assert!(!app.outline_mode && !app.outline_batch_note_open);
    assert_eq!(app.map.root.text, "B根");
    app.set_outline_mode(true, &ctx);
    app.outline_batch_note_open = true;
    app.outline_batch_note = "B批注".into();
    app.set_split_enabled(true, &ctx);
    assert!(app.split_enabled());
    assert!(!app.outline_mode);
    assert!(!app.outline_batch_note_open && app.outline_batch_note.is_empty());
    assert_eq!(app.tabs.active, 1);
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.split_other_idx(), Some(0));

    // 4) 焦点切换按契约清理专注/仅路径/投影缓存（视图状态），两侧文档内容不变。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "A根");
    let a_one = node_id_by_text(&app.map, "A一");
    let a_before = mm::to_xml(&app.map).unwrap();
    app.select_only(a_one);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(a_one));
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.map.root.text, "B根");
    assert!(
        app.focus_root.is_none() && app.path_only.is_none() && app.view_projection.is_none(),
        "切换焦点应清理专注/仅路径/投影缓存"
    );
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "A根");
    assert!(
        app.focus_root.is_none(),
        "切回后不恢复上一焦点文档的视图模式瞬态"
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_before);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏帧渲染让出专注投影并保留焦点视图模式() {
    use eframe::egui::{pos2, vec2, RawInput, Rect};
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let dir = cross_dir("frame-view");
    let a = write_xml_file(
        &dir,
        "a.mm",
        r##"<map version="1.0.1"><node TEXT="A根"><node TEXT="A分支"><node TEXT="A子一"/><node TEXT="A子二"/></node><node TEXT="A旁支"/></node></map>"##,
    );
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let branch = node_id_by_text(&app.map, "A分支");
    let a_before = mm::to_xml(&app.map).unwrap();
    app.select_only(branch);
    app.enter_focus(&ctx);
    app.refresh_view_projection();
    assert_eq!(app.focus_root, Some(branch));
    assert_eq!(app.display_map().root.id, branch);
    assert!(app
        .display_map()
        .find(node_id_by_text(&app.map, "A旁支"))
        .is_none());
    app.open_export_dialog(ExportKind::Png);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(screen),
            focused: true,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.split_canvas_ui(ui, ctx);
            });
        },
    );
    // 帧后焦点文档的专注投影/导出对话框原样保留，另一窗格 B 以其完整地图布局。
    assert_eq!(app.focus_root, Some(branch));
    assert_eq!(app.display_map().root.id, branch);
    assert!(app.path_only.is_none());
    assert!(app.view_projection.is_some());
    assert!(app.export_dialog.is_some());
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_before);
    {
        let b_doc = &app.tabs.entries[1].doc;
        let b1 = node_id_by_text(&b_doc.map, "B一");
        let b2 = node_id_by_text(&b_doc.map, "B二");
        assert!(
            b_doc.layout.boxes.contains_key(&b1),
            "另一窗格应按完整文档布局"
        );
        assert!(b_doc.layout.boxes.contains_key(&b2));
    }
    // 点另一窗格切换焦点后，专注投影按契约清理，B 全图可交互。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.focus_root.is_none() && app.display_map().root.id == app.map.root.id);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_跨图复制暂存图片与未保存目标注册独立_token() {
    use crate::media;
    let ctx = Context::default();
    let dir = cross_dir("pending");
    let src_dir = dir.join("src");
    let dst_dir = dir.join("dst");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&dst_dir).unwrap();
    let png = test_png(4, 3, [10, 20, 30, 255]);
    let tok = media::register_pending_image("shot.png", png.clone());
    let src_xml = format!(
        r##"<map version="1.0.1"><node TEXT="源根">
  <node TEXT="暂存图"><richcontent TYPE="NODE"><html><head></head><body><p><img src="{}"/></p></body></html></richcontent></node>
</node></map>"##,
        tok
    );
    let dst_xml = r##"<map version="1.0.1"><node TEXT="目标根"><node TEXT="落点"/></node></map>"##;
    let a = write_xml_file(&src_dir, "a.mm", &src_xml);
    let b = write_xml_file(&dst_dir, "b.mm", dst_xml);

    // 1) 已保存目标：暂存图片写入目标 images/ 并改写为相对路径；源 token 不消费、源图不变。
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let src_before = mm::to_xml(&app.map).unwrap();
    let source_uid = app.tabs.entries[0].uid;
    let target_idx = app.split_other_idx().unwrap();
    let drop_node = node_id_by_text(&app.tabs.entries[target_idx].doc.map, "落点");
    let node = node_id_by_text(&app.map, "暂存图");
    app.select_only(node);
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        node,
        drop_node,
        DropZone::Into,
    );
    assert!(app.status.contains("图片资源"), "{}", app.status);
    assert!(app.status.contains("复制 1"), "{}", app.status);
    assert_eq!(
        std::fs::read(dst_dir.join("images").join("shot.png")).unwrap(),
        png,
        "暂存图片应写入目标目录 images/shot.png"
    );
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let copied = tgt.map.find(node_id_by_text(&tgt.map, "暂存图")).unwrap();
        let rich = copied.rich_html.as_deref().unwrap();
        assert!(rich.contains("src=\"images/shot.png\""), "{rich}");
        assert!(!rich.contains(&tok), "目标图不应继续引用源文档的暂存 token");
        assert_eq!(tgt.undo.len(), 1);
    }
    assert!(
        media::pending_image_bytes(&tok).is_some(),
        "源文档暂存 token 不被消费"
    );
    assert_eq!(
        mm::to_xml(&app.map).unwrap(),
        src_before,
        "源图不改写、不变"
    );
    assert!(app
        .map
        .find(node)
        .unwrap()
        .rich_html
        .as_deref()
        .unwrap()
        .contains(&tok));

    // 2) 未保存目标：暂存图片注册为新的独立 token，保存目标时才落盘；源 token 保持可用。
    let mut app2 = test_app();
    app2.backup_root = Some(dir.join("backups2"));
    app2.tabs.session_path_override = Some(dir.join("session2.json"));
    app2.open_path_with_backup(&a, &ctx);
    let src_node = node_id_by_text(&app2.map, "暂存图");
    app2.set_split_enabled(true, &ctx);
    assert_eq!(app2.tabs.entries.len(), 2);
    app2.toggle_focus_pane(&ctx);
    assert_eq!(app2.focused_pane(), PaneSide::Right);
    assert!(app2.file_path.is_none(), "右侧为未命名目标");
    let src_uid2 = app2.tabs.entries[0].uid;
    app2.tabs.entries[0].doc.selected = Some(src_node);
    app2.tabs.entries[0].doc.multi_selected = vec![src_node];
    let target_root = app2.map.root.id;
    simulate_cross_drag(
        &mut app2,
        &ctx,
        false,
        src_uid2,
        src_node,
        target_root,
        DropZone::Into,
    );
    assert!(app2.status.contains("已跨图复制"), "{}", app2.status);
    let copied = app2.map.find(node_id_by_text(&app2.map, "暂存图")).unwrap();
    let rich = copied.rich_html.as_deref().unwrap();
    assert!(rich.contains("pending-image://"), "{rich}");
    let new_tok = media::html_image_srcs(rich)
        .into_iter()
        .find(|s| media::is_pending_image(s))
        .expect("应引用新的待保存 token");
    assert_ne!(new_tok, tok, "未保存目标应使用独立的新 token");
    assert_eq!(media::pending_image_bytes(&new_tok).unwrap().0, png);
    assert!(
        media::pending_image_bytes(&tok).is_some(),
        "源 token 仍可用"
    );
    assert_eq!(app2.undo.len(), 1);
    // 目标保存时（finalize_pending_images）新 token 写入其 images/ 并改写节点引用。
    let out_dir = dir.join("unsaved-out");
    let mapping = media::finalize_pending_images(&mut app2.map, &out_dir, true).unwrap();
    assert!(mapping.contains_key(&new_tok));
    assert_eq!(
        std::fs::read(out_dir.join("images").join("shot.png")).unwrap(),
        png
    );
    let saved = app2.map.find(node_id_by_text(&app2.map, "暂存图")).unwrap();
    assert!(saved
        .rich_html
        .as_deref()
        .unwrap()
        .contains("src=\"images/shot.png\""));
    assert!(
        media::pending_image_bytes(&tok).is_some(),
        "消费目标新 token 不影响源 token"
    );
    app.reset_transient_state();
    app2.reset_transient_state();
    drop(app);
    drop(app2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏过滤外观时间颜色草稿按文档隔离且跨图复制刷新过滤() {
    let ctx = Context::default();
    let dir = cross_dir("filter-look");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A红", "A蓝"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B红", "B蓝"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let target_idx = app.split_other_idx().unwrap();
    let source_uid = app.tabs.entries[0].uid;

    // A：T32 外观 + T36 图标编辑（真实变化写撤销/时间），并填写未提交颜色输入草稿。
    let a_red = node_id_by_text(&app.map, "A红");
    let a_blue = node_id_by_text(&app.map, "A蓝");
    app.update_node_look(a_red, "设红底", &ctx, |n| {
        n.background = Some("#ff0000".into());
    });
    app.toggle_node_icon(a_red, "idea", &ctx);
    app.update_node_look(a_blue, "设蓝底", &ctx, |n| {
        n.background = Some("#0000ff".into());
    });
    app.color_inputs.bg = "#12".into();
    app.color_inputs.bg_err = true;
    app.attr_editor.node = Some(a_red);
    app.attr_editor.edit_key = "kdraft".into();
    let a_look_before = mm::to_xml(&app.map).unwrap();
    let a_red_modified = app.map.find(a_red).unwrap().modified.clone();
    let a_undo_len = app.undo.len();
    assert!(a_undo_len >= 3);

    // 切焦点到 B：A 的外观/时间/过滤/颜色草稿/属性编辑器草稿都不串到 B。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.color_inputs.bg.is_empty() && !app.color_inputs.bg_err);
    assert!(app.attr_editor.edit_key.is_empty());
    assert!(!app.filter.active && app.filter.conditions.is_empty());

    // B：给 B红 加图标后按 T23 图标条件过滤（B蓝 被隐藏）。
    let b_red = node_id_by_text(&app.map, "B红");
    let b_blue = node_id_by_text(&app.map, "B蓝");
    app.toggle_node_icon(b_red, "idea", &ctx);
    let b_red_modified_before = app.map.find(b_red).unwrap().modified.clone();
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    let matched = app.apply_filter(&ctx);
    assert_eq!(matched, 1);
    assert!(!app.map.find(b_red).unwrap().filter_hidden);
    assert!(app.map.find(b_blue).unwrap().filter_hidden);

    // 切回 A：A 的过滤未激活、外观/颜色草稿/属性草稿原样恢复；B 的过滤状态保存在条目里。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.map.root.text, "A根");
    assert!(!app.filter.active && app.filter.conditions.is_empty());
    assert_eq!(app.color_inputs.bg, "#12");
    assert!(app.color_inputs.bg_err);
    assert_eq!(app.attr_editor.edit_key, "kdraft");
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_look_before);
    assert_eq!(app.undo.len(), a_undo_len);
    assert_eq!(app.map.find(a_red).unwrap().icons, vec!["idea".to_string()]);
    assert_eq!(
        app.map.find(a_red).unwrap().background.as_deref(),
        Some("#ff0000")
    );

    // 从 A 跨图复制 A红 到 B（B 的图标过滤仍激活）：新节点清掉源视图标记后按目标过滤重算，
    // 匹配图标条件的 A红 可见并进入 filter.matches，原 B蓝 仍隐藏；源 A 不变。
    let target_root = app.tabs.entries[target_idx].doc.map.root.id;
    app.select_only(a_red);
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        a_red,
        target_root,
        DropZone::Into,
    );
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        assert!(tgt.filter.active);
        let copied = tgt.map.find(node_id_by_text(&tgt.map, "A红")).unwrap();
        assert_eq!(copied.background.as_deref(), Some("#ff0000"));
        assert_eq!(copied.icons, vec!["idea".to_string()]);
        assert!(!copied.filter_hidden, "匹配目标过滤的新节点应可见");
        assert!(tgt.filter.matches.contains(&copied.id));
        assert!(
            tgt.map
                .find(node_id_by_text(&tgt.map, "B蓝"))
                .unwrap()
                .filter_hidden
        );
        assert_eq!(tgt.undo.len(), 2, "B 图标编辑 + 跨图复制各一条撤销");
        // T41：复制节点保留源节点已有修改时间；目标原有节点时间不被本次复制波及。
        assert_eq!(copied.modified, a_red_modified);
        assert!(copied.created.is_some(), "缺失创建时间时由目标补记");
        assert_eq!(
            tgt.map
                .find(node_id_by_text(&tgt.map, "B红"))
                .unwrap()
                .modified,
            b_red_modified_before
        );
    }
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_look_before, "源 A 不变");
    assert!(!app.filter.active, "源 A 过滤不串");
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏专注仅路径与过滤约束跨图源节点及专注根落点() {
    let ctx = Context::default();
    let dir = cross_dir("views");
    let a = write_xml_file(
        &dir,
        "a.mm",
        r##"<map version="1.0.1"><node TEXT="A根"><node TEXT="X"><node TEXT="X1"><node TEXT="X1a"/></node></node><node TEXT="Y"><node TEXT="Y1"/></node></node></map>"##,
    );
    let b = write_xml_file(
        &dir,
        "b.mm",
        r##"<map version="1.0.1"><node TEXT="B根"><node TEXT="B分支"><node TEXT="B1"/></node></node></map>"##,
    );
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let source_uid = app.tabs.entries[0].uid;
    let target_idx = app.split_other_idx().unwrap();
    let (b_root, b_branch) = {
        let tgt = &app.tabs.entries[target_idx].doc;
        (tgt.map.root.id, node_id_by_text(&tgt.map, "B分支"))
    };
    let b_before = mm::to_xml(&app.tabs.entries[target_idx].doc.map).unwrap();
    let x = node_id_by_text(&app.map, "X");
    let x1 = node_id_by_text(&app.map, "X1");
    let y = node_id_by_text(&app.map, "Y");

    // 1) A 专注 X：投影外节点 Y 与专注根 X 自身均不能跨图复制；A 的专注状态帧后恢复。
    app.select_only(x);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(x));
    let a_before = mm::to_xml(&app.map).unwrap();
    // 直接构造投影外的选区（真实交互下点击不可见节点不会发生；选择 API 会自动退出专注）。
    app.selected = Some(y);
    app.multi_selected = vec![y];
    app.selection_anchor = Some(y);
    simulate_cross_drag_with_view(
        &mut app,
        &ctx,
        true,
        source_uid,
        y,
        b_root,
        DropZone::Into,
        Some(x),
        None,
    );
    assert!(
        app.status.contains("源节点已不存在或不在当前视图内"),
        "{}",
        app.status
    );
    assert_eq!(app.focus_root, Some(x), "临时渲染另一窗格后应恢复专注");
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_before);
    assert_eq!(
        mm::to_xml(&app.tabs.entries[target_idx].doc.map).unwrap(),
        b_before
    );
    assert!(app.tabs.entries[target_idx].doc.undo.is_empty());
    app.select_only(x);
    simulate_cross_drag_with_view(
        &mut app,
        &ctx,
        true,
        source_uid,
        x,
        b_root,
        DropZone::Into,
        Some(x),
        None,
    );
    assert!(
        app.status.contains("根节点/专注临时根不能跨图拖放"),
        "{}",
        app.status
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_before);
    assert_eq!(
        mm::to_xml(&app.tabs.entries[target_idx].doc.map).unwrap(),
        b_before
    );

    // 2) 投影内 X1 可复制整棵子树；A 专注保持，B 目标图完整不变（除新增节点）。
    app.select_only(x1);
    simulate_cross_drag_with_view(
        &mut app,
        &ctx,
        true,
        source_uid,
        x1,
        b_root,
        DropZone::Into,
        Some(x),
        None,
    );
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    assert_eq!(app.focus_root, Some(x));
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_before);
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let copied = tgt.map.find(node_id_by_text(&tgt.map, "X1")).unwrap();
        assert_eq!(copied.children[0].text, "X1a");
        assert!(!tgt.map.root.children.iter().any(|c| c.text == "Y"));
        assert_eq!(tgt.undo.len(), 1);
    }
    app.exit_focus(&ctx);
    assert!(app.focus_root.is_none());

    // 3) 仅路径 Y1：路径外 X 拒绝；路径上的 Y 可复制（整棵子树）。
    app.select_only(node_id_by_text(&app.map, "Y1"));
    app.show_only_path_cmd(&ctx);
    assert_eq!(app.path_only, Some(node_id_by_text(&app.map, "Y1")));
    app.refresh_view_projection();
    let path_target = app.path_only;
    let a_before_path = mm::to_xml(&app.map).unwrap();
    // 直接构造路径投影外的选区，验证跨图拖拽按源窗格仅路径投影拒绝（选择 API 会自动清理路径过滤）。
    app.selected = Some(x);
    app.multi_selected = vec![x];
    app.selection_anchor = Some(x);
    simulate_cross_drag_with_view(
        &mut app,
        &ctx,
        true,
        source_uid,
        x,
        b_root,
        DropZone::Into,
        None,
        path_target,
    );
    assert!(
        app.status.contains("源节点已不存在或不在当前视图内"),
        "{}",
        app.status
    );
    assert_eq!(app.path_only, path_target, "临时渲染后恢复仅路径视图");
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_before_path);
    app.select_only(y);
    simulate_cross_drag_with_view(
        &mut app,
        &ctx,
        true,
        source_uid,
        y,
        b_root,
        DropZone::Into,
        None,
        path_target,
    );
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    assert_eq!(app.path_only, path_target);
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_before_path);
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let copied = tgt.map.find(node_id_by_text(&tgt.map, "Y")).unwrap();
        assert_eq!(copied.children[0].text, "Y1");
        assert_eq!(tgt.undo.len(), 2);
    }
    app.go_home(&ctx);
    assert!(app.path_only.is_none());

    // 4) T23 过滤隐藏：隐藏节点不能作为拖出源/组成员；匹配节点复制到目标后隐藏标记清空，
    //    源过滤状态保持不变。
    app.update_node_look(x1, "设红底", &ctx, |n| {
        n.background = Some("#ff0000".into());
    });
    app.filter.conditions = vec![FilterCondition::Color {
        field: crate::model::FilterColorField::Background,
        hex: "#ff0000".into(),
    }];
    assert_eq!(app.apply_filter(&ctx), 1);
    assert!(app.map.find(y).unwrap().filter_hidden);
    assert!(!app.map.find(x1).unwrap().filter_hidden);
    app.selected = Some(y);
    app.multi_selected = vec![y];
    app.selection_anchor = Some(y);
    simulate_cross_drag_with_view(
        &mut app,
        &ctx,
        true,
        source_uid,
        y,
        b_root,
        DropZone::Into,
        None,
        None,
    );
    assert!(
        app.status.contains("源节点已不存在或不在当前视图内"),
        "{}",
        app.status
    );
    // 多选 [X1(可见), Y(隐藏)]：Y 被排除，只复制 X1 子树。
    app.selected = Some(x1);
    app.multi_selected = vec![x1, y];
    app.selection_anchor = Some(x1);
    let target_children_before = app.tabs.entries[target_idx].doc.map.root.children.len();
    simulate_cross_drag_with_view(
        &mut app,
        &ctx,
        true,
        source_uid,
        x1,
        b_root,
        DropZone::Into,
        None,
        None,
    );
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    assert!(app.filter.active, "源过滤视图不被复制操作修改");
    assert!(app.map.find(y).unwrap().filter_hidden);
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let names: Vec<&str> = tgt
            .map
            .root
            .children
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        assert!(names.contains(&"X1"));
        assert_eq!(
            names.iter().filter(|n| **n == "Y").count(),
            1,
            "隐藏的 Y 不得作为本次拖出的组成员参与复制"
        );
        assert_eq!(
            tgt.map.root.children.len(),
            target_children_before + 1,
            "本次只复制可见的 X1"
        );
        let mut all_visible = true;
        tgt.map.for_each(|n| {
            if n.filter_hidden {
                all_visible = false;
            }
        });
        assert!(all_visible, "复制到无过滤的目标文档不应携带 filter_hidden");
        assert_eq!(tgt.undo.len(), 3);
    }
    app.clear_filter(&ctx);
    assert!(!app.filter.active && !app.map.find(y).unwrap().filter_hidden);

    // 5) 目标 B 专注 B分支：根区块落点插入到专注临时根下（position 清空、真实根不变）。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "B根");
    app.select_only(b_branch);
    app.enter_focus(&ctx);
    assert_eq!(app.focus_root, Some(b_branch));
    let src_idx = app.split_other_idx().unwrap();
    app.tabs.entries[src_idx].doc.selected = Some(x1);
    app.tabs.entries[src_idx].doc.multi_selected = vec![x1];
    app.tabs.entries[src_idx].doc.selection_anchor = Some(x1);
    let a_src_before = mm::to_xml(&app.tabs.entries[src_idx].doc.map).unwrap();
    let b_root_children_before = app.map.root.children.len();
    let b_branch_children_before = app.map.find(b_branch).unwrap().children.len();
    simulate_cross_drag_with_view(
        &mut app,
        &ctx,
        false,
        source_uid,
        x1,
        b_branch,
        DropZone::RootRight,
        None,
        None,
    );
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    assert_eq!(app.focus_root, Some(b_branch), "目标专注视图保持");
    assert_eq!(
        mm::to_xml(&app.tabs.entries[src_idx].doc.map).unwrap(),
        a_src_before
    );
    {
        let branch = app.map.find(b_branch).unwrap();
        assert_eq!(branch.children.len(), b_branch_children_before + 1);
        let copied = branch.children.last().unwrap();
        assert_eq!(copied.text, "X1");
        assert!(
            copied.position.is_none(),
            "非真实根的根区块落点不写分支方向"
        );
        assert_eq!(copied.children[0].text, "X1a");
        assert_eq!(app.map.root.children.len(), b_root_children_before);
        assert_eq!(app.undo.len(), 4);
    }
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏备注草稿富文本标题与常驻备注面板按文档隔离() {
    let ctx = Context::default();
    let dir = cross_dir("notes-split");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let a1 = node_id_by_text(&app.map, "A一");
    let a_before = mm::to_xml(&app.map).unwrap();

    // A：常驻备注未保存草稿 + 富文本标题编辑器缓冲/链接输入（T27/T28）。
    app.select_only(a1);
    assert!(app.set_note_panel_draft(a1, "<p>A草稿<b>x</b></p>"));
    app.prefs.show_notes_panel = true;
    app.open_rich_editor(a1, &ctx);
    assert!(app.rich_editor.is_some());
    app.rich_editor.as_mut().unwrap().link_url = "https://a.example".into();
    assert_eq!(
        app.note_panel_markup(a1).as_deref(),
        Some("<p>A草稿<b>x</b></p>")
    );

    // 焦点切到 B：备注草稿/富文本标题编辑缓冲/链接输入/选区均按文档隔离不串。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.note_panel.drafts.is_empty());
    assert!(app.rich_editor.is_none());
    assert!(app.note_panel.link_url.is_empty());
    assert_eq!(app.selected, Some(app.map.root.id));

    // B：独立草稿与编辑器输入。
    let b1 = node_id_by_text(&app.map, "B一");
    app.select_only(b1);
    assert!(app.set_note_panel_draft(b1, "<p>B草稿</p>"));
    app.open_rich_editor(b1, &ctx);
    app.rich_editor.as_mut().unwrap().link_url = "https://b.example".into();
    let b_before = mm::to_xml(&app.map).unwrap();

    // T47 只读（B 焦点）：清 B 及另一窗格/后台文档的备注草稿、富文本编辑器与颜色输入草稿；
    // 查看/导航保留，内容不变。
    app.color_inputs.bg = "#12".into();
    app.toggle_read_only(&ctx);
    assert!(app.prefs.read_only);
    assert!(app.note_panel.drafts.is_empty());
    assert!(app.rich_editor.is_none());
    assert!(app.color_inputs.bg.is_empty());
    {
        let a_doc = &app.tabs.entries[0].doc;
        assert!(a_doc.note_panel.drafts.is_empty());
        assert!(a_doc.note_panel.link_url.is_empty());
        assert!(a_doc.rich_editor.is_none());
    }
    assert_eq!(mm::to_xml(&app.map).unwrap(), b_before);
    // 只读阻止备注/标题/编辑器写入（含草稿接口），不改变文档且给出提示。
    assert!(!app.set_note_panel_draft(b1, "<p>只读草稿</p>"));
    assert!(!app.apply_note_panel_edit(b1, "<p>只读保存</p>", &ctx));
    app.open_rich_editor(b1, &ctx);
    assert!(app.rich_editor.is_none(), "只读不得打开富文本编辑");
    app.apply_rich_edit(b1, "<b>只读标题</b>", &ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), b_before);
    assert!(app.status.contains("只读模式"), "{}", app.status);
    // 只读仍可切焦点查看另一文档：A 内容为原树，草稿已被只读清理，不串到 B。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_before);
    assert!(app.note_panel.drafts.is_empty());
    assert!(app.rich_editor.is_none());
    assert!(app.note_panel_markup(a1).is_some());

    // 关闭只读：两文档各自编辑草稿/标题输入，焦点切换与另一窗格渲染互不串草稿。
    app.toggle_read_only(&ctx);
    assert!(!app.prefs.read_only);
    app.select_only(a1);
    assert!(app.set_note_panel_draft(a1, "<p>A新草稿</p>"));
    app.open_rich_editor(a1, &ctx);
    assert!(app.rich_editor.is_some());
    app.rich_editor.as_mut().unwrap().link_url = "https://a2".into();
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.note_panel.drafts.is_empty());
    assert!(app.rich_editor.is_none());
    app.select_only(b1);
    assert!(app.set_note_panel_draft(b1, "<p>B新草稿</p>"));
    app.open_rich_editor(b1, &ctx);
    app.rich_editor.as_mut().unwrap().link_url = "https://b2".into();
    let b_map_before_title = mm::to_xml(&app.map).unwrap();

    app.toggle_focus_pane(&ctx);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(
        app.note_panel.drafts.get(&a1).map(|d| d.html.as_str()),
        Some("<p>A新草稿</p>"),
        "切回 A 应恢复 A 的备注草稿"
    );
    assert_eq!(
        app.rich_editor.as_ref().map(|e| e.link_url.as_str()),
        Some("https://a2"),
        "切回 A 应恢复 A 的富文本标题编辑输入"
    );
    assert_eq!(
        app.tabs.entries[1]
            .doc
            .note_panel
            .drafts
            .get(&b1)
            .map(|d| d.html.as_str()),
        Some("<p>B新草稿</p>"),
        "B 的草稿保存在其文档中不丢失"
    );
    // 应用 A 的标题与备注编辑：只改 A；B 文档（含草稿）保持原样。
    app.apply_rich_edit(a1, "<b>A新标题</b>", &ctx);
    let a_title = app.map.find(a1).unwrap();
    assert!(a_title
        .rich_html
        .as_deref()
        .unwrap()
        .contains("<b>A新标题</b>"));
    assert!(app.apply_note_panel_edit(a1, "<p>A已保存备注</p>", &ctx));
    assert!(
        !app.note_panel.drafts.contains_key(&a1),
        "保存备注后清除 A 草稿"
    );
    assert_eq!(
        mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(),
        b_map_before_title,
        "B 文档不受 A 的标题/备注编辑影响"
    );
    assert!(app.set_note_panel_draft(a1, "<p>A再草稿</p>"));

    // 切到 B：B 草稿与富文本编辑器输入保持；A 的标题/备注编辑已写进 A 文档条目。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(
        app.note_panel.drafts.get(&b1).map(|d| d.html.as_str()),
        Some("<p>B新草稿</p>")
    );
    assert_eq!(
        app.rich_editor.as_ref().map(|e| e.link_url.as_str()),
        Some("https://b2")
    );
    assert!(app.tabs.entries[0]
        .doc
        .map
        .find(a1)
        .unwrap()
        .rich_html
        .as_deref()
        .unwrap()
        .contains("<b>A新标题</b>"));
    assert!(app.tabs.entries[0]
        .doc
        .map
        .find(a1)
        .unwrap()
        .note
        .as_deref()
        .unwrap()
        .contains("A已保存备注"));

    // 收起常驻备注面板（全局展开状态）：丢弃所有文档（含另一窗格/后台标签页）的未保存草稿，
    // 重新展开后旧草稿不会复活。
    app.close_notes_panel(&ctx);
    assert!(app.note_panel.drafts.is_empty());
    assert!(app.tabs.entries[0].doc.note_panel.drafts.is_empty());
    assert!(app.tabs.entries[1].doc.note_panel.drafts.is_empty());
    app.set_notes_panel_visible(true, &ctx);
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.map.root.text, "A根");
    assert!(app.note_panel.drafts.is_empty(), "重新展开后草稿不复活");
    app.set_notes_panel_visible(false, &ctx);
    app.toggle_focus_pane(&ctx);
    app.toggle_focus_pane(&ctx);

    // 复杂表格备注在分屏中仍按只读查看（T28）：草稿与保存均拒绝，原内容不变。
    let complex_note =
        "<html><body><table><tr><td rowspan=\"2\">合并</td></tr></table></body></html>";
    app.map.find_mut(a1).unwrap().note_html = Some(complex_note.to_string());
    app.map.find_mut(a1).unwrap().note = Some("合并".into());
    let complex_before = mm::to_xml(&app.map).unwrap();
    assert!(app.note_panel_read_only(a1));
    assert!(!app.set_note_panel_draft(a1, "<p>改写表格</p>"));
    assert!(!app.apply_note_panel_edit(a1, "<p>改写表格</p>", &ctx));
    assert!(app.status.contains("复杂表格"), "{}", app.status);
    assert_eq!(mm::to_xml(&app.map).unwrap(), complex_before);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏界面语言共享且不翻译文档与按文档状态隔离() {
    let ctx = Context::default();
    let dir = cross_dir("i18n-split");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A中文", "A备注"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B中文", "B备注"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    app.prefs.language = Language::ZhCn;
    open_split_pair(&mut app, &ctx, &a, &b);
    let a1 = node_id_by_text(&app.map, "A中文");
    let a_xml = mm::to_xml(&app.map).unwrap();
    let names_before = tab_names(&app);
    app.select_only(a1);
    app.search.open = true;
    app.search.query = "A中".into();
    app.search.matches = vec![a1];
    app.filter.open = true;
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    assert!(app.set_note_panel_draft(a1, "<p>A草稿</p>"));

    // 切换到英文界面：只影响界面资源；文档内容/标签页标题/备注草稿/检索状态不被翻译或改写。
    app.set_ui_language(Language::En);
    assert_eq!(app.ui_lang(), UiLocale::En);
    assert_eq!(
        i18n::tr(app.ui_lang(), "左右分屏（双窗格对比）"),
        "Split View (Side by Side)"
    );
    assert_eq!(i18n::tr(app.ui_lang(), "当前焦点"), "Focus");
    assert_eq!(i18n::tr(app.ui_lang(), "左侧"), "Left");
    assert_eq!(i18n::tr(app.ui_lang(), "右侧"), "Right");
    assert_eq!(i18n::tr(app.ui_lang(), "关闭分屏"), "Close Split View");
    assert_eq!(i18n::tr(UiLocale::ZhCn, "当前焦点"), "当前焦点");
    assert_eq!(
        mm::to_xml(&app.map).unwrap(),
        a_xml,
        "界面语言不改文档/用户内容"
    );
    assert_eq!(tab_names(&app), names_before);
    assert_eq!(app.map.find(a1).unwrap().text, "A中文");
    assert_eq!(app.selected, Some(a1));
    assert!(app.search.open && app.search.query == "A中");
    assert!(app.filter.open && app.filter.conditions.len() == 1);
    assert_eq!(
        app.note_panel.drafts.get(&a1).map(|d| d.html.as_str()),
        Some("<p>A草稿</p>")
    );
    assert!(!app.dirty && app.undo.is_empty());

    // 焦点切到 B：界面语言偏好全局共享（仍为英文）；A 的搜索/过滤/选区/备注草稿不串到 B。
    app.toggle_focus_pane(&ctx);
    assert_eq!(
        app.ui_lang(),
        UiLocale::En,
        "语言偏好为全局界面偏好，窗格共享"
    );
    assert_eq!(app.map.root.text, "B根");
    assert!(!app.search.open && app.search.query.is_empty());
    assert!(!app.filter.open && app.filter.conditions.is_empty());
    assert!(app.note_panel.drafts.is_empty());
    assert_eq!(app.selected, Some(app.map.root.id));
    let b1 = node_id_by_text(&app.map, "B中文");
    app.select_only(b1);
    app.search.open = true;
    app.search.query = "B中".into();
    app.search.matches = vec![b1];
    app.filter.open = true;
    app.filter.conditions = vec![FilterCondition::Color {
        field: crate::model::FilterColorField::Background,
        hex: "#00ff00".into(),
    }];
    assert!(app.set_note_panel_draft(b1, "<p>B草稿</p>"));
    app.set_ui_language(Language::ZhCn);
    assert_eq!(app.ui_lang(), UiLocale::ZhCn);
    assert_eq!(app.map.root.text, "B根", "切换语言不翻译文档标题");
    assert_eq!(
        app.note_panel.drafts.get(&b1).map(|d| d.html.as_str()),
        Some("<p>B草稿</p>")
    );
    app.set_ui_language(Language::En);
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.ui_lang(), UiLocale::En);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.selected, Some(a1));
    assert!(app.search.open && app.search.query == "A中" && app.search.matches == vec![a1]);
    assert!(
        app.filter.open
            && app.filter.conditions
                == vec![FilterCondition::Icon {
                    icon: "idea".into()
                }]
    );
    assert_eq!(
        app.note_panel.drafts.get(&a1).map(|d| d.html.as_str()),
        Some("<p>A草稿</p>")
    );
    {
        let b_doc = &app.tabs.entries[1].doc;
        assert!(b_doc.search.open && b_doc.search.query == "B中");
        assert!(b_doc.filter.open && b_doc.filter.conditions.len() == 1);
        assert!(b_doc.note_panel.drafts.contains_key(&b1));
        assert_eq!(b_doc.selected, Some(b1));
    }
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_xml);
    assert!(!app.dirty && app.undo.is_empty());

    // 英文界面下 F6 快捷键切换窗格焦点仍生效。
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F6)],
        eframe::egui::Modifiers::default(),
    );
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.ui_lang(), UiLocale::En);

    // i18n 与只读/导出/媒体/大纲配合：只读不改语言偏好且仍可导出、查看图片；
    // 进入大纲编辑收起分屏且不改变界面语言；退出恢复画布。
    app.toggle_read_only(&ctx);
    assert!(app.prefs.read_only);
    app.open_export_dialog(ExportKind::Png);
    assert!(app.export_dialog.is_some());
    app.open_image_viewer("images/x.png", Some(a1));
    assert!(app.image_viewer.is_some());
    app.set_ui_language(Language::ZhCn);
    assert_eq!(app.ui_lang(), UiLocale::ZhCn, "只读仍可切换界面语言查看");
    app.toggle_read_only(&ctx);
    assert!(!app.prefs.read_only);
    app.set_ui_language(Language::En);
    let names = tab_names(&app);
    app.set_outline_mode(true, &ctx);
    assert!(app.outline_mode);
    assert!(!app.split_enabled());
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(tab_names(&app), names);
    assert_eq!(app.ui_lang(), UiLocale::En);
    app.set_outline_mode(false, &ctx);
    assert!(!app.outline_mode);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏直接键入与ime焦点按窗格隔离且取消后可继续输入() {
    use eframe::egui::{pos2, vec2, RawInput, Rect};
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let dir = cross_dir("typing-split");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let a1 = node_id_by_text(&app.map, "A一");
    let b1 = node_id_by_text(&app.tabs.entries[1].doc.map, "B一");
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
    let render = |app: &mut FreemindApp, time: f64, events: Vec<egui::Event>| {
        let raw = RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            focused: true,
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if app.split_enabled() {
                    app.split_canvas_ui(ui, ctx);
                } else {
                    app.canvas_ui(ui, ctx);
                }
            });
            app.apply_pending_pane_focus(ctx);
        });
    };

    // 焦点左窗格 A：预热一帧后直接键入进入编辑（A 选中节点），不写 A二/B。
    render(&mut app, 1.0, vec![]);
    app.select_only(a1);
    render(&mut app, 1.1, vec![egui::Event::Text("新".into())]);
    {
        let ed = app
            .editing
            .as_ref()
            .expect("分屏焦点窗格直接键入应进入编辑");
        assert_eq!(ed.id, a1);
        assert_eq!(ed.buf, "A一新");
    }
    assert_eq!(app.tabs.entries[1].doc.map.find(b1).unwrap().text, "B一");
    // 取消后下一帧直接键入仍可进入编辑（T71 释放 pane-left 编辑框焦点，不被 wants_keyboard_input 拦截）。
    app.cancel_edit(&ctx);
    render(&mut app, 1.2, vec![egui::Event::Text("再".into())]);
    {
        let ed = app
            .editing
            .as_ref()
            .expect("取消后直接键入应可再次进入编辑");
        assert_eq!(ed.id, a1);
        assert_eq!(ed.buf, "A一再");
    }
    app.cancel_edit(&ctx);
    app.select_only(a1);
    render(&mut app, 1.3, vec![egui::Event::Text("改".into())]);
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(a1).unwrap().text, "A一改");
    assert_eq!(app.tabs.entries[1].doc.map.find(b1).unwrap().text, "B一");

    // 切焦点到右窗格 B：直接键入进入 B 的编辑；取消后再次键入同样可用（验证 pane-right 焦点释放），
    // 且不串写 A。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "B根");
    render(&mut app, 2.0, vec![]);
    app.select_only(b1);
    render(&mut app, 2.1, vec![egui::Event::Text("改".into())]);
    {
        let ed = app.editing.as_ref().expect("右窗格直接键入应进入编辑");
        assert_eq!(ed.id, b1);
        assert_eq!(ed.buf, "B一改");
    }
    app.cancel_edit(&ctx);
    render(&mut app, 2.2, vec![egui::Event::Text("再".into())]);
    {
        let ed = app.editing.as_ref().expect("右窗格取消后应可直接键入");
        assert_eq!(ed.id, b1);
        assert_eq!(ed.buf, "B一再");
    }
    // IME 组合帧内 Enter/Esc 不应提交或取消节点编辑（T71 + 分屏右窗格）。
    render(
        &mut app,
        2.3,
        vec![
            egui::Event::Ime(egui::ImeEvent::Preedit("hou".into())),
            egui::Event::Key {
                key: eframe::egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            },
        ],
    );
    assert!(
        app.editing.is_some(),
        "IME 组合中的 Esc 不应取消分屏窗格节点编辑"
    );
    app.commit_edit(&ctx);
    assert_eq!(app.map.find(b1).unwrap().text, "B一再");
    assert_eq!(app.tabs.entries[0].doc.map.find(a1).unwrap().text, "A一改");
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏格式刷仅作用焦点文档且切焦清理与只读阻止套用清除() {
    use eframe::egui::{pos2, vec2, RawInput, Rect};
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let dir = cross_dir("style-brush-split");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二", "A三"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let a1 = node_id_by_text(&app.map, "A一");
    let a2 = node_id_by_text(&app.map, "A二");
    let a3 = node_id_by_text(&app.map, "A三");
    let b_before = mm::to_xml(&app.tabs.entries[1].doc.map).unwrap();

    // A：给 A一 设置外观并复制格式刷；分屏帧渲染另一窗格时格式刷瞬态保留且不影响 B。
    app.select_only(a1);
    app.update_node_look(a1, "设红底", &ctx, |n| {
        n.background = Some("#ff0000".into());
    });
    assert!(app.copy_node_style(a1, &ctx));
    assert!(app.style_brush.is_some());
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(screen),
            time: Some(1.0),
            focused: true,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if app.split_enabled() {
                    app.split_canvas_ui(ui, ctx);
                } else {
                    app.canvas_ui(ui, ctx);
                }
            });
            app.apply_pending_pane_focus(ctx);
        },
    );
    assert!(
        app.style_brush.is_some(),
        "分屏帧渲染不应丢失焦点文档格式刷"
    );
    assert_eq!(mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(), b_before);
    // 在 A 内套用到 A二：只改 A二，B 不变。
    app.select_only(a2);
    assert_eq!(app.apply_style_to_selected(&ctx, false), 1);
    assert_eq!(
        app.map.find(a2).unwrap().background.as_deref(),
        Some("#ff0000")
    );
    assert_eq!(mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(), b_before);

    // 再次复制格式刷后切焦点到 B：格式刷按文档切换清理，B 无法套用 A 的样式；
    // A 文档与撤销栈不被 B 的操作污染。
    app.select_only(a1);
    assert!(app.copy_node_style(a1, &ctx));
    let a_before_switch = mm::to_xml(&app.map).unwrap();
    let a_undo_before = app.undo.len();
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.style_brush.is_none(), "切焦必须清理格式刷瞬态");
    let b1 = node_id_by_text(&app.map, "B一");
    app.select_only(b1);
    assert_eq!(app.apply_style_to_selected(&ctx, false), 0);
    assert!(app.status.contains("尚未复制样式"), "{}", app.status);
    assert_eq!(mm::to_xml(&app.map).unwrap(), b_before);
    assert_eq!(
        mm::to_xml(&app.tabs.entries[0].doc.map).unwrap(),
        a_before_switch
    );
    assert_eq!(app.tabs.entries[0].doc.undo.len(), a_undo_before);

    // 切回 A：无残留格式刷；进入只读会清理瞬态；只读允许复制样式查看但阻止套用/清除。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert!(app.style_brush.is_none());
    app.select_only(a1);
    assert!(app.copy_node_style(a1, &ctx));
    app.toggle_read_only(&ctx);
    assert!(app.prefs.read_only);
    assert!(app.style_brush.is_none(), "进入只读清理格式刷瞬态");
    assert!(app.copy_node_style(a1, &ctx), "只读仍可复制样式查看");
    assert!(app.style_brush.is_some());
    app.select_only(a3);
    let ro_before = mm::to_xml(&app.map).unwrap();
    let ro_undo = app.undo.len();
    assert_eq!(app.apply_style_to_selected(&ctx, false), 0);
    assert!(
        app.status.contains("只读模式") && app.status.contains("套用格式刷"),
        "{}",
        app.status
    );
    app.clear_style_brush(&ctx);
    assert!(
        app.status.contains("只读模式") && app.status.contains("取消格式刷"),
        "{}",
        app.status
    );
    assert!(app.style_brush.is_some(), "只读阻止清除格式刷");
    assert_eq!(mm::to_xml(&app.map).unwrap(), ro_before);
    assert_eq!(app.undo.len(), ro_undo);
    assert!(app.map.find(a3).unwrap().background.is_none());
    assert_eq!(mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(), b_before);

    // 退出只读后可清除并重新套用到 A三；B 始终不变。
    app.toggle_read_only(&ctx);
    assert!(!app.prefs.read_only);
    app.clear_style_brush(&ctx);
    assert!(app.style_brush.is_none());
    assert!(app.copy_node_style(a1, &ctx));
    app.select_only(a3);
    assert_eq!(app.apply_style_to_selected(&ctx, false), 1);
    assert_eq!(
        app.map.find(a3).unwrap().background.as_deref(),
        Some("#ff0000")
    );
    assert_eq!(mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(), b_before);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏模板新建与导图主题共享且保留其它窗格文档() {
    use eframe::egui::{pos2, vec2, RawInput, Rect};
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let dir = cross_dir("theme-template-split");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let a_xml = mm::to_xml(&app.map).unwrap();
    let b_xml = mm::to_xml(&app.tabs.entries[1].doc.map).unwrap();

    // T34 导图主题/自定义配色是共享应用偏好：两窗格渲染一致，不改文档/撤销/时间。
    let ui_theme_before = app.prefs.theme;
    app.set_map_theme(&ctx, MapTheme::Business);
    assert_eq!(app.prefs.map_theme, MapTheme::Business);
    assert_eq!(app.style.map_theme, MapTheme::Business);
    let bg = egui::Color32::from_rgb(0x11, 0x22, 0x33);
    let root_fill = egui::Color32::from_rgb(0x44, 0x55, 0x66);
    let accent = egui::Color32::from_rgb(0x77, 0x88, 0x99);
    app.set_custom_map_colors(&ctx, bg, root_fill, accent);
    assert_eq!(app.prefs.map_theme, MapTheme::Custom);
    assert_eq!(app.style.map_theme, MapTheme::Custom);
    assert_eq!(
        app.prefs.custom_map_theme.background,
        crate::theme::to_hex(bg)
    );
    assert_eq!(
        app.style.custom_map_theme.background,
        crate::theme::to_hex(bg)
    );
    assert_eq!(
        app.style.custom_map_theme.root_fill,
        crate::theme::to_hex(root_fill)
    );
    assert_eq!(
        app.style.custom_map_theme.accent,
        crate::theme::to_hex(accent)
    );
    assert_eq!(app.prefs.theme, ui_theme_before, "导图主题与界面深浅独立");
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(screen),
            time: Some(1.0),
            focused: true,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if app.split_enabled() {
                    app.split_canvas_ui(ui, ctx);
                } else {
                    app.canvas_ui(ui, ctx);
                }
            });
            app.apply_pending_pane_focus(ctx);
        },
    );
    assert_eq!(app.prefs.map_theme, MapTheme::Custom);
    assert_eq!(app.style.map_theme, MapTheme::Custom);
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_xml);
    assert_eq!(mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(), b_xml);
    // 切焦到 B：主题共享偏好保持；文档与选中/编辑状态各自隔离。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.prefs.map_theme, MapTheme::Custom);
    assert_eq!(app.style.map_theme, MapTheme::Custom);
    assert_eq!(mm::to_xml(&app.map).unwrap(), b_xml);
    app.toggle_focus_pane(&ctx);
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_xml);

    // T34 模板新建：当前非空白页 → 追加新的未保存副本并聚焦；原 A/B 标签页与分屏另一窗格不变。
    app.action_new_from_template(TemplateKind::Meeting, &ctx);
    assert_eq!(app.tabs.entries.len(), 3);
    assert_eq!(app.tabs.active, 2);
    assert!(app.split_enabled());
    assert_eq!(app.split_other_idx(), Some(1));
    assert_eq!(mm::to_xml(&app.tabs.entries[0].doc.map).unwrap(), a_xml);
    assert_eq!(mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(), b_xml);
    assert!(app.file_path.is_none() && app.dirty && app.undo.is_empty());
    assert_eq!(app.tabs.entries[1].doc.undo.len(), 0);
    assert!(!app.tabs.entries[0].doc.dirty);
    let tpl1 = mm::to_xml(&app.map).unwrap();
    assert_ne!(app.map.root.text, "A根");
    // 同一模板再次新建：追加另一副本，模板定义不被前一副本修改影响。
    app.action_new_from_template(TemplateKind::Meeting, &ctx);
    assert_eq!(app.tabs.entries.len(), 4);
    assert_eq!(app.tabs.active, 3);
    assert!(app.split_enabled());
    assert_eq!(app.split_other_idx(), Some(1));
    assert_eq!(mm::to_xml(&app.tabs.entries[2].doc.map).unwrap(), tpl1);
    assert_eq!(mm::to_xml(&app.map).unwrap(), tpl1);
    assert_eq!(mm::to_xml(&app.tabs.entries[0].doc.map).unwrap(), a_xml);
    assert_eq!(mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(), b_xml);

    // 空白未命名标签页：模板直接填充该页（不新增标签页），其它标签与另一窗格 B 保留。
    let blank_idx = app.append_fresh_tab(false);
    assert_eq!(app.tabs.active, blank_idx);
    assert_eq!(app.tabs.entries.len(), 5);
    assert!(app.split_enabled());
    assert_eq!(app.split_other_idx(), Some(1));
    app.action_new_from_template(TemplateKind::Project, &ctx);
    assert_eq!(app.tabs.entries.len(), 5, "空白页从模板新建不新增标签页");
    assert_eq!(app.tabs.active, blank_idx);
    assert!(app.split_enabled());
    assert_eq!(app.split_other_idx(), Some(1));
    let expected_project = mm::to_xml(&crate::templates::build(TemplateKind::Project)).unwrap();
    assert_eq!(mm::to_xml(&app.map).unwrap(), expected_project);
    assert_eq!(mm::to_xml(&app.tabs.entries[2].doc.map).unwrap(), tpl1);
    assert_eq!(mm::to_xml(&app.tabs.entries[0].doc.map).unwrap(), a_xml);
    assert_eq!(mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(), b_xml);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_跨图复制自定义图标迁移与只读阻止导入及未保存目标注册独立token() {
    use crate::icons;
    let ctx = Context::default();
    let dir = cross_dir("custom-icons");
    let src_dir = dir.join("src");
    let dst_dir = dir.join("dst");
    let upload = dir.join("upload");
    std::fs::create_dir_all(src_dir.join("icons")).unwrap();
    std::fs::create_dir_all(dst_dir.join("icons")).unwrap();
    std::fs::create_dir_all(&upload).unwrap();
    let png1 = test_png(8, 8, [200, 30, 30, 255]);
    let png2 = test_png(8, 8, [30, 30, 200, 255]);
    let png_pend = test_png(8, 8, [30, 200, 30, 255]);
    let upload_shot = upload.join("shot.png");
    let upload_pend = upload.join("pend.png");
    std::fs::write(&upload_shot, &png1).unwrap();
    std::fs::write(&upload_pend, &png_pend).unwrap();
    // 目标已有同名图标但内容不同：不得覆盖。
    std::fs::write(dst_dir.join("icons").join("shot.png"), &png2).unwrap();
    let a = write_tab_file(&src_dir, "a.mm", "A根", &["图标节点", "待定图标"]);
    let b = write_tab_file(&dst_dir, "b.mm", "B根", &["B一"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let source_uid = app.tabs.entries[0].uid;
    let target_idx = app.split_other_idx().unwrap();
    let icon_node = node_id_by_text(&app.map, "图标节点");
    let pend_node = node_id_by_text(&app.map, "待定图标");
    let b_root = app.tabs.entries[target_idx].doc.map.root.id;

    // A：导入本地自定义图标到已保存地图 → icons/shot.png；并追加缺失图标与暂存图标引用。
    app.select_only(icon_node);
    let code = app
        .import_custom_icon_file(&upload_shot, &ctx)
        .expect("应导入本地自定义图标");
    assert_eq!(code, "user:shot.png");
    assert_eq!(
        std::fs::read(src_dir.join("icons").join("shot.png")).unwrap(),
        png1
    );
    app.map
        .find_mut(icon_node)
        .unwrap()
        .icons
        .push("user:missing.png".into());
    let pending = icons::import_custom_icon(None, &upload_pend).unwrap();
    let pend_tok = pending.code.clone();
    assert!(icons::is_pending_icon(&pend_tok));
    app.map
        .find_mut(pend_node)
        .unwrap()
        .icons
        .push(pend_tok.clone());
    let a_xml = mm::to_xml(&app.map).unwrap();
    let a_undo = app.undo.len();

    // 1) 已保存目标：本地图标复制并因同名不同内容改名（图标代码改写），缺失保留并报告；
    //    暂存图标物化到目标 icons/ 并改写为 user:，源 token 不消费，源文档不变。
    app.select_only(icon_node);
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        icon_node,
        b_root,
        DropZone::Into,
    );
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    assert!(app.status.contains("自定义图标"), "{}", app.status);
    assert!(app.status.contains("复制 1"), "{}", app.status);
    assert!(app.status.contains("缺失 1"), "{}", app.status);
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let copied = tgt.map.find(node_id_by_text(&tgt.map, "图标节点")).unwrap();
        assert_eq!(
            copied.icons,
            vec![
                "user:shot-2.png".to_string(),
                "user:missing.png".to_string()
            ]
        );
        assert_eq!(tgt.undo.len(), 1);
        assert_eq!(tgt.map.root.children[0].text, "B一", "目标原节点保留");
        assert_eq!(tgt.map.root.children.len(), 2);
    }
    assert_eq!(
        std::fs::read(dst_dir.join("icons").join("shot.png")).unwrap(),
        png2,
        "目标已有同名不同内容图标不得被覆盖"
    );
    assert_eq!(
        std::fs::read(dst_dir.join("icons").join("shot-2.png")).unwrap(),
        png1
    );
    assert_eq!(
        std::fs::read(src_dir.join("icons").join("shot.png")).unwrap(),
        png1,
        "源图标文件不变"
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_xml, "源图不变");
    assert_eq!(app.undo.len(), a_undo);
    assert_eq!(
        app.map.find(icon_node).unwrap().icons,
        vec!["user:shot.png".to_string(), "user:missing.png".to_string()]
    );

    app.select_only(pend_node);
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        pend_node,
        b_root,
        DropZone::Into,
    );
    assert!(app.status.contains("自定义图标"), "{}", app.status);
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        let copied = tgt.map.find(node_id_by_text(&tgt.map, "待定图标")).unwrap();
        assert_eq!(copied.icons.len(), 1);
        let copied_code = &copied.icons[0];
        assert_eq!(copied_code, "user:pend.png");
        assert_eq!(
            std::fs::read(dst_dir.join("icons").join("pend.png")).unwrap(),
            png_pend
        );
        assert_eq!(tgt.undo.len(), 2);
    }
    assert!(
        icons::pending_icon_bytes(&pend_tok).is_some(),
        "物化到目标后源暂存 token 仍可用"
    );
    assert!(app.map.find(pend_node).unwrap().icons.contains(&pend_tok));
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_xml);

    // T47 只读阻止导入自定义图标，不写文件、不改文档/撤销栈。
    app.select_only(icon_node);
    app.map
        .find_mut(icon_node)
        .unwrap()
        .icons
        .push("user:only-a.png".into());
    // 为避免上方“源图不变”断言受直接测试夹具影响，先记录当前源图与撤销。
    let ro_src_before = mm::to_xml(&app.map).unwrap();
    let ro_undo = app.undo.len();
    app.toggle_read_only(&ctx);
    assert!(app.prefs.read_only);
    assert!(
        app.import_custom_icon_file(&upload_pend, &ctx).is_none(),
        "只读阻止图标导入"
    );
    assert!(
        app.status.contains("只读模式") && app.status.contains("导入自定义图标"),
        "{}",
        app.status
    );
    assert!(!src_dir.join("icons").join("pend.png").exists());
    assert_eq!(mm::to_xml(&app.map).unwrap(), ro_src_before);
    assert_eq!(app.undo.len(), ro_undo);
    app.toggle_read_only(&ctx);
    assert!(!app.prefs.read_only);

    // 2) 未保存目标：本地图标与源暂存图标都注册为新的独立 token（可显示；保存时物化），
    //    不共享源文档/源 token 生命周期。
    let mut app2 = test_app();
    app2.backup_root = Some(dir.join("backups2"));
    app2.tabs.session_path_override = Some(dir.join("session.json"));
    app2.open_path_with_backup(&a, &ctx);
    let icon_node2 = node_id_by_text(&app2.map, "图标节点");
    let pend_node2 = node_id_by_text(&app2.map, "待定图标");
    app2.select_only(icon_node2);
    assert_eq!(
        app2.import_custom_icon_file(&upload_shot, &ctx).as_deref(),
        Some("user:shot.png")
    );
    let tok2 = icons::import_custom_icon(None, &upload_pend).unwrap().code;
    app2.map
        .find_mut(pend_node2)
        .unwrap()
        .icons
        .push(tok2.clone());
    let src_before2 = mm::to_xml(&app2.map).unwrap();
    let src_uid2 = app2.tabs.entries[0].uid;
    app2.set_split_enabled(true, &ctx);
    assert_eq!(app2.tabs.entries.len(), 2);
    app2.toggle_focus_pane(&ctx);
    assert_eq!(app2.focused_pane(), PaneSide::Right);
    assert!(app2.file_path.is_none());
    let target_root = app2.map.root.id;
    app2.tabs.entries[0].doc.selected = Some(icon_node2);
    app2.tabs.entries[0].doc.multi_selected = vec![icon_node2];
    app2.tabs.entries[0].doc.selection_anchor = Some(icon_node2);
    simulate_cross_drag(
        &mut app2,
        &ctx,
        false,
        src_uid2,
        icon_node2,
        target_root,
        DropZone::Into,
    );
    assert!(app2.status.contains("已跨图复制"), "{}", app2.status);
    assert!(app2.status.contains("自定义图标"), "{}", app2.status);
    let copied_icon = app2
        .map
        .find(node_id_by_text(&app2.map, "图标节点"))
        .unwrap();
    assert_eq!(copied_icon.icons.len(), 1);
    let new_tok_a = copied_icon.icons[0].clone();
    assert!(icons::is_pending_icon(&new_tok_a));
    assert_ne!(new_tok_a, "user:shot.png");
    assert_eq!(icons::pending_icon_bytes(&new_tok_a).unwrap().0, png1);
    assert_eq!(
        app2.tabs.entries[0].doc.map.find(icon_node2).unwrap().icons,
        vec!["user:shot.png".to_string()]
    );
    assert_eq!(app2.undo.len(), 1);

    app2.tabs.entries[0].doc.selected = Some(pend_node2);
    app2.tabs.entries[0].doc.multi_selected = vec![pend_node2];
    app2.tabs.entries[0].doc.selection_anchor = Some(pend_node2);
    simulate_cross_drag(
        &mut app2,
        &ctx,
        false,
        src_uid2,
        pend_node2,
        target_root,
        DropZone::Into,
    );
    assert!(app2.status.contains("自定义图标"), "{}", app2.status);
    let copied_pend = app2
        .map
        .find(node_id_by_text(&app2.map, "待定图标"))
        .unwrap();
    let new_tok_b = copied_pend.icons[0].clone();
    assert!(icons::is_pending_icon(&new_tok_b));
    assert_ne!(new_tok_b, tok2, "未保存目标应使用独立暂存 token");
    assert_eq!(icons::pending_icon_bytes(&new_tok_b).unwrap().0, png_pend);
    assert!(
        icons::pending_icon_bytes(&tok2).is_some(),
        "源 token 不被消费"
    );
    assert_eq!(app2.undo.len(), 2);
    assert_eq!(
        mm::to_xml(&app2.tabs.entries[0].doc.map).unwrap(),
        src_before2,
        "源文档不变"
    );
    assert!(app2.tabs.entries[0]
        .doc
        .map
        .find(pend_node2)
        .unwrap()
        .icons
        .contains(&tok2));
    // 目标保存时（prepare_save_icons）新 token 物化到目标 icons/ 并改写为 user:。
    let out_dir = dir.join("unsaved-out");
    let report = icons::prepare_save_icons(&mut app2.map, None, &out_dir, true).unwrap();
    assert!(report.copied >= 2, "应写入新 token 图标：{report:?}");
    assert_eq!(
        std::fs::read(out_dir.join("icons").join("shot.png")).unwrap(),
        png1
    );
    assert_eq!(
        std::fs::read(out_dir.join("icons").join("pend.png")).unwrap(),
        png_pend
    );
    let saved_icon = app2
        .map
        .find(node_id_by_text(&app2.map, "图标节点"))
        .unwrap();
    assert_eq!(saved_icon.icons, vec!["user:shot.png".to_string()]);
    let saved_pend = app2
        .map
        .find(node_id_by_text(&app2.map, "待定图标"))
        .unwrap();
    assert_eq!(saved_pend.icons, vec!["user:pend.png".to_string()]);
    assert!(
        icons::pending_icon_bytes(&tok2).is_some(),
        "物化目标新 token 不影响源 token"
    );
    app.reset_transient_state();
    app2.reset_transient_state();
    drop(app);
    drop(app2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏链接箭头编辑克隆与链接历史按文档隔离及只读守卫() {
    use eframe::egui::{pos2, vec2, RawInput, Rect};
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let dir = cross_dir("links-clone-split");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一", "A二"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一", "B二"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let source_uid = app.tabs.entries[0].uid;
    let target_idx = app.split_other_idx().unwrap();
    let a1 = node_id_by_text(&app.map, "A一");
    let a2 = node_id_by_text(&app.map, "A二");

    // A：链接管理窗口 + 箭头编辑窗口 + 克隆组 + 提示/外部打开确认。
    app.select_only(a1);
    app.open_link_editor(&ctx);
    assert!(app.link_editor.is_some());
    app.link_editor.as_mut().unwrap().new_link = "#A草稿".into();
    assert!(app.add_node_link(a1, "https://a.example", &ctx));
    app.select_only(a1);
    app.add_arrowlink(a1, a2, &ctx);
    app.open_arrow_editor(a1, 0, &ctx);
    assert!(app.arrow_editor.is_some());
    app.arrow_editor.as_mut().unwrap().color = "#123456".into();
    app.link_notice = Some("A链接提示".into());
    app.pending_link_open = Some(PendingLinkOpen {
        kind: LinkOpenKind::Url,
        raw: "https://a.example".into(),
        target: "https://a.example".into(),
        path: None,
    });
    app.select_only(a1);
    app.clone_selected_branch(&ctx);
    let a_clone = app.selected.expect("A 应选中新克隆");
    assert_ne!(a_clone, a1);
    assert_eq!(app.map.clone_group_count(), 1);
    app.clone_notice = Some("A克隆提示".into());
    let a_state_xml = mm::to_xml(&app.map).unwrap();

    // 切焦点到 B：B 不继承 A 的链接/箭头编辑窗口、提示、外部打开确认与克隆关系；
    // A 的这些状态保存在自身 Document 条目中。
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "B根");
    assert!(app.link_editor.is_none());
    assert!(app.arrow_editor.is_none());
    assert!(app.pending_link_open.is_none());
    assert!(app.link_notice.is_none());
    assert!(app.clone_notice.is_none());
    assert_eq!(app.map.clone_group_count(), 0);
    {
        let a_doc = &app.tabs.entries[0].doc;
        assert_eq!(
            a_doc.link_editor.as_ref().map(|e| e.new_link.as_str()),
            Some("#A草稿")
        );
        assert_eq!(
            a_doc.arrow_editor.as_ref().map(|e| e.color.as_str()),
            Some("#123456")
        );
        assert_eq!(
            a_doc.pending_link_open.as_ref().map(|p| p.target.as_str()),
            Some("https://a.example")
        );
        assert_eq!(a_doc.link_notice.as_deref(), Some("A链接提示"));
        assert_eq!(a_doc.clone_notice.as_deref(), Some("A克隆提示"));
        assert_eq!(a_doc.map.clone_group_count(), 1);
        assert_eq!(mm::to_xml(&a_doc.map).unwrap(), a_state_xml);
    }

    // B：建立自己的链接/箭头编辑窗口、提示与克隆组。
    let b1 = node_id_by_text(&app.map, "B一");
    let b2 = node_id_by_text(&app.map, "B二");
    app.select_only(b1);
    app.open_link_editor(&ctx);
    app.link_editor.as_mut().unwrap().new_link = "#B草稿".into();
    app.add_node_link(b1, "https://b.example", &ctx);
    app.select_only(b1);
    app.add_arrowlink(b1, b2, &ctx);
    app.open_arrow_editor(b1, 0, &ctx);
    app.arrow_editor.as_mut().unwrap().color = "#654321".into();
    app.link_notice = Some("B链接提示".into());
    app.select_only(b2);
    app.clone_selected_branch(&ctx);
    let b_clone = app.selected.expect("B 应选中新克隆");
    assert_eq!(app.map.clone_group_count(), 1);
    app.clone_notice = Some("B克隆提示".into());
    let b_state_xml = mm::to_xml(&app.map).unwrap();

    // 分屏整帧渲染（临时换入 A 渲染另一窗格）：两侧编辑窗口/提示/克隆关系保持各自文档。
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(screen),
            time: Some(1.0),
            focused: true,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if app.split_enabled() {
                    app.split_canvas_ui(ui, ctx);
                } else {
                    app.canvas_ui(ui, ctx);
                }
            });
            app.apply_pending_pane_focus(ctx);
        },
    );
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(
        app.link_editor.as_ref().map(|e| e.new_link.as_str()),
        Some("#B草稿")
    );
    assert_eq!(
        app.arrow_editor.as_ref().map(|e| e.color.as_str()),
        Some("#654321")
    );
    assert_eq!(app.link_notice.as_deref(), Some("B链接提示"));
    assert_eq!(app.clone_notice.as_deref(), Some("B克隆提示"));
    assert_eq!(app.map.clone_group_count(), 1);
    assert_eq!(mm::to_xml(&app.map).unwrap(), b_state_xml);
    {
        let a_doc = &app.tabs.entries[0].doc;
        assert_eq!(
            a_doc.link_editor.as_ref().map(|e| e.new_link.as_str()),
            Some("#A草稿")
        );
        assert_eq!(
            a_doc.arrow_editor.as_ref().map(|e| e.color.as_str()),
            Some("#123456")
        );
        assert_eq!(a_doc.link_notice.as_deref(), Some("A链接提示"));
        assert_eq!(a_doc.clone_notice.as_deref(), Some("A克隆提示"));
        assert_eq!(mm::to_xml(&a_doc.map).unwrap(), a_state_xml);
    }

    // T38 链接历史跨标签页共享但跳转作用对象是活动文档：从 B 后退到 A（A 正在另一窗格）
    // 应切换焦点到左窗格 A 并定位目标，A 的编辑窗口/克隆关系随文档恢复，B 状态保留。
    app.link_history.back.push(LinkLocation {
        path: Some(a.clone()),
        file_id: None,
        runtime_id: a1,
        title: "A一".into(),
    });
    app.link_back(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.selected, Some(a1));
    assert!(app.status.contains("链接后退到"), "{}", app.status);
    assert!(app.link_history.back.is_empty());
    assert!(!app.link_history.forward.is_empty());
    assert_eq!(
        app.link_editor.as_ref().map(|e| e.new_link.as_str()),
        Some("#A草稿")
    );
    assert_eq!(
        app.arrow_editor.as_ref().map(|e| e.color.as_str()),
        Some("#123456")
    );
    assert_eq!(
        app.pending_link_open.as_ref().map(|p| p.target.as_str()),
        Some("https://a.example")
    );
    assert_eq!(app.link_notice.as_deref(), Some("A链接提示"));
    assert_eq!(app.map.clone_group_count(), 1);
    assert_eq!(
        mm::to_xml(&app.tabs.entries[target_idx].doc.map).unwrap(),
        b_state_xml,
        "B 文档与编辑状态不因 A 的跳转改变"
    );
    // 前进回 B：同样聚焦另一窗格中的 B 并恢复其选中与状态。
    app.link_forward(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "B根");
    assert_eq!(app.selected, Some(b_clone));
    assert_eq!(
        app.link_editor.as_ref().map(|e| e.new_link.as_str()),
        Some("#B草稿")
    );

    // T47 只读：关闭两侧链接/箭头编辑窗口与待确认外部打开；阻止克隆/解除/链接/箭头写入，
    // 导航/查看/复制仍可用；两侧文档、撤销栈、克隆关系不变。
    let ro_before = mm::to_xml(&app.map).unwrap();
    let ro_undo = app.undo.len();
    app.toggle_read_only(&ctx);
    assert!(app.prefs.read_only);
    assert!(app.link_editor.is_none());
    assert!(app.arrow_editor.is_none());
    assert!(app.pending_link_open.is_none());
    {
        let a_doc = &app.tabs.entries[0].doc;
        assert!(a_doc.link_editor.is_none());
        assert!(a_doc.arrow_editor.is_none());
        assert!(a_doc.pending_link_open.is_none());
    }
    app.select_only(b2);
    app.clone_selected_branch(&ctx);
    assert!(
        app.status.contains("只读模式") && app.status.contains("创建克隆节点"),
        "{}",
        app.status
    );
    app.detach_clone_selected(&ctx);
    assert!(
        app.status.contains("只读模式") && app.status.contains("解除克隆关系"),
        "{}",
        app.status
    );
    assert!(!app.add_node_link(b1, "https://ro.example", &ctx));
    assert!(
        app.status.contains("只读模式") && app.status.contains("添加节点链接"),
        "{}",
        app.status
    );
    assert!(!app.remove_node_link(b1, 0, &ctx));
    assert!(
        app.status.contains("只读模式") && app.status.contains("删除节点链接"),
        "{}",
        app.status
    );
    // 只读可打开箭头窗口查看，但提交表单被阻止且不改文档。
    app.open_arrow_editor(b1, 0, &ctx);
    let state = app.arrow_editor.clone().expect("只读可查看箭头编辑窗口");
    assert!(!app.apply_arrow_editor_form(&ctx, &state));
    assert!(
        app.status.contains("只读模式") && app.status.contains("编辑箭头链接"),
        "{}",
        app.status
    );
    assert_eq!(mm::to_xml(&app.map).unwrap(), ro_before);
    assert_eq!(app.undo.len(), ro_undo);
    assert_eq!(app.map.clone_group_count(), 1);
    // 只读下链接历史导航仍可切换焦点到另一窗格文档。
    app.link_history.back.push(LinkLocation {
        path: Some(a.clone()),
        file_id: None,
        runtime_id: a1,
        title: "A一".into(),
    });
    app.link_back(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(app.selected, Some(a1));

    // 退出只读后可继续克隆；跨图复制含克隆成员的节点按普通复制处理：
    // 目标副本不加入克隆组、不同步源，源克隆关系/文档不变。
    app.toggle_read_only(&ctx);
    assert!(!app.prefs.read_only);
    let a_groups_before = app.map.clone_group_count();
    app.select_only(a2);
    app.clone_selected_branch(&ctx);
    assert_eq!(app.map.clone_group_count(), a_groups_before + 1);
    let a_after_clone = mm::to_xml(&app.map).unwrap();
    let a_undo_after = app.undo.len();
    app.select_only(a_clone);
    let b_root = app.tabs.entries[target_idx].doc.map.root.id;
    let b_groups_before = app.tabs.entries[target_idx].doc.map.clone_group_count();
    let b_undo_before = app.tabs.entries[target_idx].doc.undo.len();
    simulate_cross_drag(
        &mut app,
        &ctx,
        true,
        source_uid,
        a_clone,
        b_root,
        DropZone::Into,
    );
    assert!(app.status.contains("已跨图复制"), "{}", app.status);
    assert_eq!(
        mm::to_xml(&app.map).unwrap(),
        a_after_clone,
        "源图与克隆关系不变"
    );
    assert_eq!(app.undo.len(), a_undo_after);
    {
        let tgt = &app.tabs.entries[target_idx].doc;
        assert_eq!(
            tgt.map.clone_group_count(),
            b_groups_before,
            "跨图复制不把目标副本加入克隆组"
        );
        let copied = tgt.map.find(node_id_by_text(&tgt.map, "A一")).unwrap();
        assert!(
            !tgt.map.is_clone_member(copied.id),
            "目标副本为普通独立节点"
        );
        assert_eq!(tgt.undo.len(), b_undo_before + 1);
    }
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏布局缩略图与大纲缓存字体版本按文档隔离及筛选主题大纲协同() {
    use eframe::egui::{self, pos2, vec2};
    let ctx = Context::default();
    crate::text::install_fonts(&ctx);
    let dir = cross_dir("t69-split-caches");
    let a = write_tab_file(&dir, "a.mm", "占位A", &["x"]);
    let b = write_tab_file(&dir, "b.mm", "占位B", &["y"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);

    // T69 + T26：两文档使用相同的 map_rev=7 与根 id=1，但结构、折叠、视图和选区不同。
    let mut map_a = MindMap::with_root_text("A 根");
    let a_kept = map_a.add_child(1, "A 匹配", None).unwrap();
    map_a.find_mut(a_kept).unwrap().icons.push("idea".into());
    let a_hidden = map_a.add_child(1, "A 隐藏分支", None).unwrap();
    for i in 0..12 {
        map_a
            .add_child(a_hidden, format!("A 隐藏 {i}"), None)
            .unwrap();
    }
    let mut map_b = MindMap::with_root_text("B 根");
    let b_branch = map_b.add_child(1, "B 分支", None).unwrap();
    for i in 0..4 {
        map_b
            .add_child(b_branch, format!("B 子 {i}"), None)
            .unwrap();
    }
    let visible_a = map_a.visible_nodes();
    let visible_b = map_b.visible_nodes();
    assert_ne!(visible_a, visible_b);
    assert_eq!((map_a.root.id, map_b.root.id), (1, 1));

    // A（焦点窗格/扁平字段）
    app.map = map_a;
    app.map_rev = 7;
    app.layout_rev = 0;
    app.fit_pending = false;
    app.view = View {
        pan: vec2(24.0, -18.0),
        zoom: 1.4,
    };
    app.layout = Layout::default();
    app.layout_cache = LayoutCache::default();
    app.minimap_cache = None;
    app.outline_cache = None;
    app.layout_font_epoch = 0;
    app.select_only(a_kept);
    // B（另一窗格文档条目）
    {
        let d = &mut app.tabs.entries[1].doc;
        d.map = map_b;
        d.map_rev = 7;
        d.layout_rev = 0;
        d.fit_pending = false;
        d.view = View {
            pan: vec2(-10.0, 5.0),
            zoom: 0.8,
        };
        d.layout = Layout::default();
        d.layout_cache = LayoutCache::default();
        d.minimap_cache = None;
        d.outline_cache = None;
        d.layout_font_epoch = 0;
        d.selected = Some(b_branch);
        d.multi_selected = vec![b_branch];
        d.selection_anchor = Some(b_branch);
    }
    app.prefs.show_outline = true;
    app.prefs.show_minimap = true;

    let doc_rows = |d: &Document| -> Vec<(NodeId, u32, bool, bool, String)> {
        d.outline_cache
            .as_ref()
            .expect("文档大纲缓存应已建立")
            .rows
            .iter()
            .map(|r| (r.id, r.depth, r.has_children, r.folded, r.label.clone()))
            .collect()
    };
    let frame = |app: &mut FreemindApp| -> usize {
        let _ = crate::ui::take_outline_rendered_rows();
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 820.0))),
                ..Default::default()
            },
            |ctx| {
                app.outline_panel(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    if app.split_enabled() {
                        app.split_canvas_ui(ui, ctx);
                    } else {
                        app.canvas_ui(ui, ctx);
                    }
                });
                app.apply_pending_pane_focus(ctx);
            },
        );
        out.shapes.len()
    };

    // 首帧（分屏）：两窗格分别建立自己的布局/缩略图/大纲缓存与测量统计。
    assert!(frame(&mut app) > 0);
    let rows_a = outline_cache_rows(&app);
    assert_eq!(rows_a, outline_expected(&app.map));
    assert_eq!(app.layout.boxes.len(), visible_a);
    assert_eq!(
        app.layout_cache.measure_stats(),
        (0, visible_a as u64),
        "焦点窗格应只测量自己的可见节点"
    );
    let a_outline_ptr = std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize;
    let a_mini_ptr = app.minimap_cache.as_ref().unwrap().shape_ptr();
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().cached_versions(),
        (app.layout_rev, 7, 1, visible_a)
    );
    let a_epoch = app.layout_font_epoch;
    let b_mini_ptr = {
        let d = &app.tabs.entries[1].doc;
        // 另一窗格只画画布（不画左侧大纲面板），因此其大纲缓存可以尚未建立，
        // 但绝不能出现焦点文档 A 的大纲行缓存。
        if let Some(c) = &d.outline_cache {
            let rows: Vec<_> = c
                .rows
                .iter()
                .map(|r| (r.id, r.depth, r.has_children, r.folded, r.label.clone()))
                .collect();
            assert_eq!(rows, outline_expected(&d.map), "B 大纲缓存应属于 B 文档");
            assert_ne!(rows.len(), rows_a.len());
        }
        assert_eq!(d.layout.boxes.len(), visible_b);
        assert_eq!(
            d.layout_cache.measure_stats(),
            (0, visible_b as u64),
            "另一窗格应只测量自己的可见节点"
        );
        let mini = d.minimap_cache.as_ref().expect("B 缩略图缓存应随文档保存");
        assert_eq!(mini.cached_versions(), (d.layout_rev, 7, 1, visible_b));
        mini.shape_ptr()
    };
    assert_ne!(a_mini_ptr, b_mini_ptr, "两窗格不得共用缩略图形状缓存");

    // 字体 epoch 随 Document 暂存/恢复：切入 B 得到 B 的 epoch（且不继承 A 的大纲缓存），
    // 渲染 B 后建立 B 自己的大纲缓存；切回 A 恢复 A 的 epoch 与 A 的大纲行缓存。
    app.tabs.entries[1].doc.layout_font_epoch = 77;
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.layout_font_epoch, 77, "切焦应恢复 B 的字体版本");
    assert!(app.outline_cache.is_none(), "B 不得继承 A 的大纲行缓存");
    assert_eq!(app.minimap_cache.as_ref().unwrap().shape_ptr(), b_mini_ptr);
    assert_eq!(app.layout.boxes.len(), visible_b);
    {
        let d = &app.tabs.entries[0].doc;
        assert_eq!(doc_rows(d), outline_expected(&d.map));
        assert_eq!(d.layout_font_epoch, a_epoch);
        assert_eq!(
            std::sync::Arc::as_ptr(&d.outline_cache.as_ref().unwrap().rows) as usize,
            a_outline_ptr
        );
    }
    assert!(frame(&mut app) > 0);
    let rows_b = outline_cache_rows(&app);
    assert_eq!(rows_b, outline_expected(&app.map));
    let b_outline_ptr = std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize;
    assert_ne!(rows_a, rows_b);
    assert_ne!(a_outline_ptr, b_outline_ptr, "两窗格不得共用大纲行缓存");
    {
        let d = &app.tabs.entries[0].doc;
        assert_eq!(doc_rows(d), rows_a, "B 聚焦渲染不得改写 A 的大纲缓存");
        assert_eq!(
            std::sync::Arc::as_ptr(&d.outline_cache.as_ref().unwrap().rows) as usize,
            a_outline_ptr
        );
    }
    app.toggle_focus_pane(&ctx);
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.layout_font_epoch, a_epoch, "切回 A 恢复 A 的字体版本");
    assert_eq!(outline_cache_rows(&app), rows_a);
    assert_eq!(
        std::sync::Arc::as_ptr(&app.outline_cache.as_ref().unwrap().rows) as usize,
        a_outline_ptr
    );
    assert_eq!(app.minimap_cache.as_ref().unwrap().shape_ptr(), a_mini_ptr);
    assert_eq!(app.layout.boxes.len(), visible_a);
    {
        let d = &app.tabs.entries[1].doc;
        assert_eq!(doc_rows(d), rows_b);
        assert_eq!(
            std::sync::Arc::as_ptr(&d.outline_cache.as_ref().unwrap().rows) as usize,
            b_outline_ptr
        );
    }

    // 再次整帧渲染（临时换入 B）：A/B 缓存仍各归其文档；主题切换后缓存输入与版本仍一致。
    assert!(frame(&mut app) > 0);
    assert_eq!(outline_cache_rows(&app), rows_a);
    assert_eq!(app.layout.boxes.len(), visible_a);
    {
        let d = &app.tabs.entries[1].doc;
        assert_eq!(doc_rows(d), rows_b);
        assert_eq!(d.layout.boxes.len(), visible_b);
    }
    app.set_map_theme(&ctx, MapTheme::Business);
    assert!(frame(&mut app) > 0);
    assert_eq!(app.style.map_theme, MapTheme::Business);
    assert_eq!(outline_cache_rows(&app), rows_a);
    assert_eq!(app.layout.boxes.len(), visible_a);
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().cached_versions(),
        (app.layout_rev, 7, 1, visible_a)
    );
    {
        let d = &app.tabs.entries[1].doc;
        assert_eq!(doc_rows(d), rows_b);
        assert_eq!(d.layout.boxes.len(), visible_b);
        assert_eq!(
            d.minimap_cache.as_ref().unwrap().cached_versions(),
            (d.layout_rev, 7, 1, visible_b)
        );
    }

    // A 应用条件过滤：A 的布局/大纲/缩略图只隐藏 A 的节点；B 仍完整渲染、缓存不变。
    app.filter.conditions = vec![FilterCondition::Icon {
        icon: "idea".into(),
    }];
    app.apply_filter(&ctx);
    let visible_filtered = app.map.visible_nodes();
    assert!(visible_filtered < visible_a);
    assert!(app.map.find(a_hidden).unwrap().filter_hidden);
    assert!(frame(&mut app) > 0);
    let rows_a_filtered = outline_cache_rows(&app);
    assert_eq!(rows_a_filtered, outline_expected(&app.map));
    assert!(!rows_a_filtered
        .iter()
        .any(|r| r.4 == "A 隐藏分支" || r.4.starts_with("A 隐藏 ")));
    assert_eq!(app.layout.boxes.len(), visible_filtered);
    assert_eq!(
        app.minimap_cache.as_ref().unwrap().cached_versions(),
        (app.layout_rev, app.map_rev, 1, visible_filtered)
    );
    {
        let d = &app.tabs.entries[1].doc;
        assert_eq!(doc_rows(d), rows_b, "A 的过滤不得影响 B 的大纲缓存");
        assert_eq!(d.layout.boxes.len(), visible_b, "A 的过滤不得影响 B 的布局");
        assert_eq!(
            d.minimap_cache.as_ref().unwrap().cached_versions(),
            (d.layout_rev, d.map_rev, 1, visible_b)
        );
    }

    // 独占大纲编辑与分屏互斥：进入大纲编辑收起分屏并显示 A 过滤后的大纲缓存；
    // 重新开启分屏退出大纲编辑，两窗格恢复各自缓存且不串用。
    app.set_outline_mode(true, &ctx);
    assert!(app.outline_mode && !app.split_enabled());
    assert!(frame(&mut app) > 0);
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    {
        let d = &app.tabs.entries[1].doc;
        assert_eq!(doc_rows(d), rows_b);
    }
    app.set_split_enabled(true, &ctx);
    assert!(app.split_enabled() && !app.outline_mode);
    assert!(frame(&mut app) > 0);
    assert_eq!(outline_cache_rows(&app), outline_expected(&app.map));
    assert_eq!(app.layout.boxes.len(), visible_filtered);
    {
        let d = &app.tabs.entries[1].doc;
        assert_eq!(doc_rows(d), rows_b);
        assert_eq!(d.layout.boxes.len(), visible_b);
    }
    // 只读切换后缓存仍按文档隔离且与当前显示图一致。
    let before_ro_rows = outline_cache_rows(&app);
    app.toggle_read_only(&ctx);
    assert!(app.prefs.read_only);
    assert!(frame(&mut app) > 0);
    assert_eq!(outline_cache_rows(&app), before_ro_rows);
    {
        let d = &app.tabs.entries[1].doc;
        assert_eq!(doc_rows(d), rows_b);
    }
    app.toggle_read_only(&ctx);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn t26_分屏命令表快捷键上下文命令面板与首选项兼容() {
    use crate::commands::{self, CommandContext, CommandId};
    let ctx = Context::default();
    let dir = cross_dir("commands-split");
    let a = write_tab_file(&dir, "a.mm", "A根", &["A一"]);
    let b = write_tab_file(&dir, "b.mm", "B根", &["B一"]);
    let mut app = test_app();
    app.backup_root = Some(dir.join("backups"));
    app.tabs.session_path_override = Some(dir.join("session.json"));
    open_split_pair(&mut app, &ctx, &a, &b);
    let a_xml = mm::to_xml(&app.map).unwrap();
    let b_xml = mm::to_xml(&app.tabs.entries[1].doc.map).unwrap();

    // 命令表：F6 默认绑定“切换焦点窗格”，与其它命令无默认冲突。
    let f6 = commands::Shortcut::parse("F6").unwrap();
    let bindings = app.prefs.bindings();
    assert!(
        commands::conflicts(&bindings).is_empty(),
        "默认快捷键不应有冲突"
    );
    assert!(matches!(
        commands::resolve(&bindings, f6, CommandContext::Canvas),
        commands::Resolve::One(CommandId::SwitchPaneFocus)
    ));
    // 输入框聚焦时 F6 不触发（命令作用域为画布）；无输入聚焦时才切换焦点窗格。
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F6)],
        eframe::egui::Modifiers::default(),
        true,
    );
    assert_eq!(
        app.focused_pane(),
        PaneSide::Left,
        "输入框聚焦时 F6 不应切焦"
    );
    run_shortcuts_with_input(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F6)],
        eframe::egui::Modifiers::default(),
        false,
    );
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "B根");

    // 命令面板：在分屏中执行窗格/分屏命令只作用于当前焦点窗格，文档不被改写。
    let palette = |query: &str| PaletteState {
        query: query.into(),
        selected: 0,
        focus_pending: false,
        notice: String::new(),
    };
    app.palette = Some(palette("焦点切到左窗格"));
    run_ui_frame(
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.command_palette_window(ctx),
    );
    assert!(app.palette.is_none(), "执行命令后命令面板应关闭");
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.map.root.text, "A根");
    app.palette = Some(palette("切换焦点窗格"));
    run_ui_frame(
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.command_palette_window(ctx),
    );
    assert_eq!(app.focused_pane(), PaneSide::Right);
    assert_eq!(app.map.root.text, "B根");
    app.palette = Some(palette("左右分屏"));
    run_ui_frame(
        &ctx,
        vec![key_event(eframe::egui::Key::Enter)],
        eframe::egui::Modifiers::default(),
        &mut app,
        |app, ctx| app.command_palette_window(ctx),
    );
    assert!(app.palette.is_none());
    assert!(!app.split_enabled(), "命令面板应执行关闭左右分屏");
    // 焦点在右侧时关闭分屏按既有 T26 语义保留左侧窗格文档作为单窗格焦点。
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.map.root.text, "A根", "关闭分屏保留左侧窗格文档");
    assert_eq!(mm::to_xml(&app.map).unwrap(), a_xml);
    assert_eq!(mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(), b_xml);
    assert_eq!(app.tabs.entries.len(), 2);
    // 命令执行入口重新开启分屏：另一窗格选下一个标签页 B，焦点文档 A 不动。
    app.execute_command(CommandId::ToggleSplitView, &ctx);
    assert!(app.split_enabled());
    assert_eq!(app.focused_pane(), PaneSide::Left);
    assert_eq!(app.map.root.text, "A根");
    assert_eq!(mm::to_xml(&app.tabs.entries[1].doc.map).unwrap(), b_xml);

    // 冲突检测：把“左右分屏”也绑到 F6；F6 分发提示冲突且两命令均不执行。
    app.prefs
        .key_bindings
        .insert(CommandId::ToggleSplitView, f6);
    let conflicts = commands::conflicts(&app.prefs.bindings());
    let conflict = conflicts
        .iter()
        .find(|c| c.shortcut == f6)
        .expect("F6 应报告冲突");
    assert!(conflict.commands.contains(&CommandId::SwitchPaneFocus));
    assert!(conflict.commands.contains(&CommandId::ToggleSplitView));
    let focus_before = app.focused_pane();
    let split_before = app.split_enabled();
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F6)],
        eframe::egui::Modifiers::default(),
    );
    assert!(
        app.status.contains("快捷键冲突")
            && app.status.contains("切换焦点窗格")
            && app.status.contains("左右分屏"),
        "{}",
        app.status
    );
    assert_eq!(app.focused_pane(), focus_before, "冲突时不得切换焦点");
    assert_eq!(app.split_enabled(), split_before, "冲突时不得切换分屏");

    // 自定义覆盖：把切换焦点窗格改为 F7，旧 F6 不再触发，新 F7 生效。
    app.prefs.key_bindings.clear();
    app.prefs.key_bindings.insert(
        CommandId::SwitchPaneFocus,
        commands::Shortcut::parse("F7").unwrap(),
    );
    let focus_before = app.focused_pane();
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F6)],
        eframe::egui::Modifiers::default(),
    );
    assert_eq!(app.focused_pane(), focus_before, "覆盖后旧 F6 不应触发");
    run_shortcuts(
        &mut app,
        &ctx,
        vec![key_event(eframe::egui::Key::F7)],
        eframe::egui::Modifiers::default(),
    );
    assert_ne!(app.focused_pane(), focus_before, "F7 应切换焦点窗格");

    // 首选项严格解析/序列化：新增命令的稳定键可持久化并完整回读。
    app.prefs.key_bindings.clear();
    app.prefs.key_bindings.insert(
        CommandId::SwitchPaneFocus,
        commands::Shortcut::parse("Ctrl+Shift+F7").unwrap(),
    );
    app.prefs.key_bindings.insert(
        CommandId::ToggleSplitView,
        commands::Shortcut::parse("F8").unwrap(),
    );
    let text = app.prefs.to_text();
    assert!(
        text.contains("keybind.view.switch_pane_focus=Ctrl+Shift+F7"),
        "{text}"
    );
    assert!(text.contains("keybind.view.toggle_split=F8"), "{text}");
    let parsed = AppPrefs::from_text(&text);
    assert_eq!(
        parsed.key_bindings.get(&CommandId::SwitchPaneFocus),
        app.prefs.key_bindings.get(&CommandId::SwitchPaneFocus)
    );
    assert_eq!(
        parsed.key_bindings.get(&CommandId::ToggleSplitView),
        app.prefs.key_bindings.get(&CommandId::ToggleSplitView)
    );
    app.prefs.key_bindings.clear();

    // 只读 + 命令执行：写命令在焦点文档被阻止且不串另一窗格；切焦命令是导航仍可用。
    app.toggle_read_only(&ctx);
    assert!(app.prefs.read_only);
    let focus_before = app.focused_pane();
    let before_xml = mm::to_xml(&app.map).unwrap();
    app.execute_command(CommandId::CloneBranch, &ctx);
    assert!(
        app.status.contains("只读模式") && app.status.contains("创建克隆节点"),
        "{}",
        app.status
    );
    assert_eq!(app.focused_pane(), focus_before);
    assert_eq!(mm::to_xml(&app.map).unwrap(), before_xml);
    app.execute_command(CommandId::SwitchPaneFocus, &ctx);
    assert_ne!(
        app.focused_pane(),
        focus_before,
        "只读仍可用命令切换窗格焦点"
    );
    app.toggle_read_only(&ctx);
    assert!(!app.prefs.read_only);
    app.reset_transient_state();
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}
